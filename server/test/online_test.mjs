// Online-Test ohne Browser: startet die PHP-Lobby (php -S), lässt einen Host ein Spiel mit Code
// eröffnen und einen Gast mit diesem Code beitreten – mit genau dem Client-Code des Spiels
// (web/js/net/lobby.js + peer.js). Danach läuft eine echte WebRTC-Verbindung (Datenkanäle "rel"
// und "fast"); geprüft werden Befehle, Spielzustände in Spieltempo und die Laufzeit hin und zurück.
//   cd server/test && npm install && npm test
import { spawn } from 'node:child_process';
import { mkdtempSync, rmSync, cpSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';
import wrtc from '@roamhq/wrtc';

const here = dirname(fileURLToPath(import.meta.url));
const PORT = 8099;

// Browser-Umgebung, soweit der Spiel-Code sie braucht
globalThis.RTCPeerConnection = wrtc.RTCPeerConnection;
const store = new Map();
globalThis.localStorage = { getItem: (k) => store.get(k) ?? null, setItem: (k, v) => store.set(k, String(v)) };

// Lobby mit frischer Datenbank in einem Temp-Ordner
const dir = mkdtempSync(join(tmpdir(), 'wkick-lobby-'));
cpSync(join(here, '..', 'api.php'), join(dir, 'api.php'));
const php = spawn('php', ['-S', `127.0.0.1:${PORT}`, '-t', dir], { stdio: 'ignore' });
const cleanup = () => { php.kill(); rmSync(dir, { recursive: true, force: true }); };
process.on('exit', cleanup);
await new Promise((r) => setTimeout(r, 600));

const { settings } = await import('../../web/js/state.js');
settings.lobbyUrl = `http://127.0.0.1:${PORT}/api.php`;
const { lobby, Poller } = await import('../../web/js/net/lobby.js');
const { Peer } = await import('../../web/js/net/peer.js');

let failed = 0;
const check = (ok, what) => { console.log(`${ok ? 'OK  ' : 'FEHLER'} ${what}`); if (!ok) failed++; };
const rejects = async (p) => { try { await p; return null; } catch (e) { return e.message; } };
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

// ---------------------------------------------------------------- Lobby
const pub = await lobby.host('Öffentlich', true, '');
const list = await lobby.list();
check(list.games.some((g) => g.lobby === pub.lobby), 'offenes Spiel steht in der Liste');
const h = await lobby.host('Florian', false, 'Flo-Test');
check(h.code === 'flo-test', `eigener Code wird kleingeschrieben übernommen (${h.code})`);
check(!(await lobby.list()).games.some((g) => g.lobby === h.lobby), 'Spiel mit Code steht nicht in der Liste');
check(/vergeben/.test(await rejects(lobby.host('Andere', false, 'flo-test')) || ''), 'gleicher Code ist gesperrt, solange das Spiel offen ist');
check(/kurz/.test(await rejects(lobby.host('X', false, 'ab')) || ''), 'zu kurzer Code wird abgelehnt');
check(/nicht gefunden/.test(await rejects(lobby.join('', 'gibtsnicht', 'Gast')) || ''), 'falscher Code: nicht gefunden');

// ---------------------------------------------------------------- Verbindung (wie Session.connect)
const ice = (await lobby.ice()).iceServers;
check(Array.isArray(ice) && ice.length > 0, 'ICE-Server-Liste');
// ohne Internet: nur lokale Kandidaten (STUN wäre hier nicht erreichbar)
const localIce = [{ urls: 'stun:127.0.0.1:9' }];

function client(role, id, token) {
  const peer = new Peer(role, (d) => lobby.send(id, token, d).catch((e) => console.warn(e.message)), localIce);
  const got = { rel: [], fast: [] };
  peer.addEventListener('message', (e) => got.rel.push(e.detail));
  peer.addEventListener('fast', (e) => got.fast.push(e.detail));
  const opened = new Promise((r) => peer.addEventListener('open', r));
  const poller = new Poller(id, token, (msgs) => {
    for (const m of msgs) {
      if (m.type === 'joined' && role === 'host') peer.start();
      else peer.onSignal(m).catch((e) => console.warn('Signal', e.message));
    }
  });
  return { peer, got, opened, poller };
}

const t0 = Date.now();
const host = client('host', h.lobby, h.token);
const g = await lobby.join('', 'FLO-TEST', 'Gast');
check(g.host_name === 'Florian', 'Gast tritt mit Code bei (Groß-/Kleinschreibung egal) und sieht den Host-Namen');
check(/voll/.test(await rejects(lobby.join('', 'flo-test', 'Dritter')) || ''), 'dritter Spieler: Spiel ist voll');
const guest = client('guest', g.lobby, g.token);
const timeout = sleep(20000).then(() => 'timeout');
const res = await Promise.race([Promise.all([host.opened, guest.opened]), timeout]);
check(res !== 'timeout', `WebRTC-Verbindung steht nach ${((Date.now() - t0) / 1000).toFixed(1)} s`);
host.poller.stop(); guest.poller.stop();
if (res === 'timeout') { console.log('Abbruch'); process.exit(1); }
await lobby.state(h.lobby, h.token, 'playing');

// ---------------------------------------------------------------- Spielprotokoll
host.peer.send({ t: 'hello', name: 'Florian' });
guest.peer.send({ t: 'hello', name: 'Gast' });
await sleep(300);
check(guest.got.rel.some((m) => m.t === 'hello' && m.name === 'Florian'), 'Befehl Host → Gast (zuverlässiger Kanal)');
check(host.got.rel.some((m) => m.t === 'hello' && m.name === 'Gast'), 'Befehl Gast → Host');

// Spielzustand: 30 pro Sekunde, Größe wie ein echter Snapshot (22 Spieler, Ball, Schiedsrichter …)
const SNAP = 900;
let rtt = [];
guest.peer.addEventListener('fast', (e) => {
  if (e.detail.kind === 'snap') guest.peer.sendFast('pad', new Float32Array([e.detail.data[0], 0, 0, 0]));
});
host.peer.addEventListener('fast', (e) => {
  if (e.detail.kind === 'pad') rtt.push(performance.now() - e.detail.data[0]);
});
const f = new Float32Array(SNAP);
for (let k = 0; k < 150; k++) {
  f[0] = performance.now();
  for (let i = 1; i < SNAP; i++) f[i] = Math.sin(k + i);
  host.peer.sendFast('snap', f);
  await sleep(33);
}
await sleep(400);
const snaps = guest.got.fast.filter((x) => x.kind === 'snap');
check(snaps.length >= 140, `Spielzustände beim Gast angekommen: ${snaps.length}/150`);
check(snaps.every((s) => s.data.length === SNAP), 'Spielzustände vollständig');
rtt.sort((a, b) => a - b);
const med = rtt[rtt.length >> 1] ?? Infinity;
check(rtt.length >= 140 && med < 50, `Eingaben zurück beim Host: ${rtt.length}, Laufzeit hin+zurück Median ${med.toFixed(1)} ms`);

// Ende
await lobby.state(h.lobby, h.token, 'closed');
host.peer.close(); guest.peer.close();
console.log(failed ? `\n${failed} Fehler` : '\nAlles OK');
process.exit(failed ? 1 : 0);
