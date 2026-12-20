// Spielablauf im Browser: Eingaben ans Spiel, Anzeige, Ton, Pause, Online-Sync.
import * as training from './training.js';
import * as diag from './diag.js';
import { engine } from './engine.js';
import { input } from './input.js';
import * as hud from './hud.js';
import * as audio from './audio.js';
import { banner } from './wuefl.js';
import { settings } from './state.js';
import * as ui from './ui.js';
import { intro, matchLoader } from './loading.js';
import * as replay from './replay.js';
import * as ctlhelp from './ctlhelp.js';
import * as commentary from './commentary.js';
import * as quicksub from './quicksub.js';
import * as interrupt from './interrupt.js';

/** Plätze, die an diesem Bildschirm gesteuert werden (online nur der eigene) */
function localAssigns() {
  if (match.mode === 'local') return match.assignments;
  return match.assignments.filter((a) => a.team === match.myTeam).map((a) => ({ ...a, device: a.device || input.lastDevice }));
}

export const match = {
  active: false,
  mode: 'local', // 'local' | 'host' | 'guest'
  cfg: null,
  assignments: [], // [{ device, slot, team }]
  session: null,
  roster: null,
  hud: null,
  lastSnap: null,
  paused: false,
  ended: false,
  frame: 0,
  myTeam: 0,
  loading: false, // Intro/Ladebildschirm läuft
};

/**
 * Spiel starten: Engine baut die Szene (pausiert), dabei Mini-Intro und Ladebildschirm.
 * waitFor: optionales Promise, auf das zusätzlich gewartet wird (Online: Gegner geladen).
 */
export async function startMatch(cfg, { mode = 'local', assignments = [], session = null, myTeam = 0, waitFor = null } = {}) {
  hinted.clear();
  replay.reset();
  Object.assign(match, { active: true, loading: true, mode, cfg, assignments, session, roster: null, hud: null, lastSnap: null, paused: false, ended: false, frame: 0, myTeam });
  ui.hideAll();
  input.mode = 'menu';
  audio.unlock();
  engine.setCamera(settings.camera);
  engine.setQuality(settings.quality);
  engine.setStickMode(settings.stickMode || 'attack');
  diag.log('match_start', { mode, home: cfg.home?.name, away: cfg.away?.name, rules: cfg.rules, weather: cfg.weather, assignments: assignments.map((a) => ({ device: a.device, team: a.team })) });
  engine.startMatch(cfg, mode === 'guest');
  if (mode !== 'guest') engine.setPaused(true);
  engine.setIntro(true);
  audio.music('intro');
  await intro(cfg);
  await matchLoader(engine, cfg, waitFor);
  if (!match.active) return; // abgebrochen
  engine.setIntro(false);
  if (mode !== 'guest') engine.setPaused(false);
  match.loading = false;
  hud.mount([cfg.home, cfg.away]);
  interrupt.init({ match, sendCommand, localAssigns });
  quicksub.init({
    match,
    sendCommand,
    myTeams,
    deviceTeam: (dev) => {
      if (match.mode !== 'local') return match.myTeam;
      const a = match.assignments.find((x) => x.device === dev) || (dev.startsWith('kb') ? match.assignments.find((x) => x.device?.startsWith('kb')) : null);
      return a ? a.team : null;
    },
  });
  input.mode = 'game';
  audio.music(null);
  // im Training kein Kommentar
  if (!cfg.training) {
    commentary.start(cfg);
    setTimeout(() => commentary.intro(), 600);
  }
  audio.crowdStart();
  audio.whistle('short');
}

export function stopMatch() {
  diag.log('match_end', { score: match.hud?.score, minute: match.hud?.minute });
  match.active = false;
  engine.endMatch();
  hud.unmount();
  audio.crowdStop();
  commentary.stop();
  audio.music('menu');
  input.mode = 'menu';
  if (match.session) { match.session.close(); match.session = null; }
}

/** Eigene Mannschaft(en) – wem gehören Wechsel/Taktik in diesem Gerät */
export function myTeams() {
  if (match.mode === 'local') {
    const t = new Set(match.assignments.map((a) => a.team));
    return t.size ? [...t] : [0, 1];
  }
  return [match.myTeam];
}

export function setPaused(p, { remote = false } = {}) {
  if (match.paused !== p) diag.log('pause', { on: p, remote });
  match.paused = p;
  if (match.mode !== 'guest') engine.setPaused(p);
  if (match.session && !remote) match.session.send({ t: 'pause', paused: p });
  input.mode = p ? 'menu' : 'game';
  commentary.pause(p);
  if (p) ui.show('pause');
  else ui.hideAll();
}

/** Befehl (Wechsel/Taktik) – Gast schickt ihn an den Host */
export function sendCommand(cmd) {
  if (match.mode === 'guest') {
    match.session?.send({ t: 'command', cmd });
    return true;
  }
  return engine.command(cmd);
}

input.addEventListener('pause', () => {
  if (!match.active || match.ended || match.loading) return;
  if (!match.paused) setPaused(true);
});

const RAIN = { rain: 1, snow: 0.2 };

function handleEvents(evs) {
  for (const e of evs) {
    switch (e.t) {
      case 'whistle': audio.whistle(e.kind); break;
      case 'camera_cut': hud.cameraCut(); break;
      case 'kick':
        audio.kick(e.power);
        if ((e.kind === 'shot' || e.kind === 'header_shot' || e.kind === 'volley') && e.goal_dist < 30) audio.ooh(e.goal_dist < 16 ? 1.2 : 0.7, true);
        break;
      case 'bounce': if (e.v > 3) audio.thud(Math.min(0.3, e.v / 30), 500); break;
      case 'post': case 'bar': audio.post(); audio.ooh(1.4); hud.showTicker(e.t === 'post' ? 'Pfosten!' : 'Latte!'); break;
      case 'net': audio.thud(0.2, 250); break;
      case 'splash': audio.thud(0.15, 1500); break;
      case 'goal':
        audio.cheer();
        setTimeout(() => audio.chant(1.4), 3500);
        hud.showTicker(`TOR! ${e.scorer}${e.own_goal ? ' (Eigentor)' : ''} – ${e.minute}.`, 4000);
        break;
      case 'save': audio.ooh(1); if (!e.caught) audio.applause(2, 0.6); hud.showTicker(e.caught ? `${e.keeper} hält!` : `Parade von ${e.keeper}!`); break;
      case 'foul': if (e.team === 1 || e.penalty) audio.boo(e.penalty ? 1.3 : 0.7); hud.showTicker(e.penalty ? `Elfmeter! Foul von ${e.player}` : e.advantage ? 'Vorteil!' : `Foul von ${e.player}`); break;
      case 'card': {
        const c = { yellow: 'Gelbe Karte', red: 'Rote Karte', yellow_red: 'Gelb-Rot' }[e.color];
        banner(`${c}: ${e.player}`, e.color === 'yellow' ? 'warning' : 'error', 3500);
        break;
      }
      case 'injury': {
        const sev = { knock: 'angeschlagen', hurt: 'verletzt – Wechsel empfohlen', serious: 'schwer verletzt – muss raus!' }[e.severity];
        if (e.severity !== 'knock' && myTeams().includes(e.team)) banner(`${e.player} ${sev}`, e.severity === 'serious' ? 'error' : 'warning', 5000);
        else hud.showTicker(`${e.player} ${sev}`);
        break;
      }
      case 'offside': hud.showTicker(`Abseits: ${e.player}`); break;
      case 'sub': audio.applause(2.5, 0.7); hud.showTicker(`Wechsel: ${e.on} für ${e.off}`, 3000); break;
      case 'slip': hud.showTicker(`${e.player} rutscht weg`, 1500); break;
      case 'added_time': hud.showTicker(`+${e.minutes} Minuten Nachspielzeit`, 3000); break;
      case 'half_time': audio.applause(4, 1); hud.showTicker('Halbzeit', 3000); break;
      case 'message': hud.showTicker(e.text, 1800); break;
      case 'error': banner(e.text, 'warning'); break;
      case 'full_time':
        match.ended = true;
        setTimeout(() => { input.mode = 'menu'; ui.show('result'); }, 3500);
        break;
      default:
    }
  }
}

// Wechselvorschläge während des Spiels (einmal pro Spieler und Grund)
const hinted = new Set();
function tiredHints() {
  const r = match.roster;
  if (!r || match.paused) return;
  for (const t of myTeams()) {
    const T = r.teams[t];
    const left = r.rules.max_subs < 0 ? 99 : r.rules.max_subs - T.subs_used - T.pending.length;
    if (left <= 0 || !T.bench.length) continue;
    for (const p of T.lineup) {
      if (!p) continue;
      const key = `${p.idx}:${p.max_stamina < 0.5 ? 'sehr' : 'm'}`;
      if (p.max_stamina < 0.6 && !hinted.has(key)) {
        hinted.add(key);
        hud.showTicker(`Wechselvorschlag ${T.short}: ${p.name} ist ${p.max_stamina < 0.5 ? 'sehr ' : ''}müde (${Math.round(p.max_stamina * 100)} %) – Pause drücken`, 4000);
        return;
      }
    }
  }
}

function frame() {
  requestAnimationFrame(frame);
  input.poll();
  if (!match.active || match.loading) return;
  match.frame++;
  const s = match.session;

  // Eingaben → Spiel
  if (match.mode === 'local') {
    for (const a of match.assignments) {
      const p = input.pad(a.device);
      if (p) engine.setPad(a.slot, match.paused ? [0, 0, 0, ...p.slice(3)] : p);
    }
  } else {
    const mine = input.merged(match.assignments.map((a) => a.device));
    if (match.mode === 'host') {
      engine.setPad(0, mine);
      if (s?.remotePad) engine.setPad(1, s.remotePad);
    } else {
      s?.sendFast('pad', mine);
    }
  }

  // Zustand lesen
  const h = engine.hud();
  if (h) { match.hud = h; hud.update(h); training.hud(h); if (!match.paused && !match.cfg?.training) commentary.tick(h); }
  // ab und zu stimmen die Fans einen Gesang an
  if (!match.paused && Math.random() < 1 / (60 * 55)) audio.chant(0.8);
  if (!match.paused) interrupt.tick();
  if (!match.paused) ctlhelp.draw(engine.ctlScreen(), localAssigns(), match.hud?.possession, match.hud?.phase === 0 && match.hud?.set_piece !== 'kick_off' ? match.hud?.set_piece_team : null);
  let evs = engine.events();
  if (match.mode !== 'guest') {
    const snap = engine.snapshot();
    match.lastSnap = snap;
    if (!match.paused) replay.record(snap);
  }
  if (match.mode === 'host') {
    const snap = match.lastSnap;
    if (s && match.frame % 2 === 0 && snap?.length) s.sendFast('snap', snap);
    if (s && evs.length) s.send({ t: 'events', evs });
    if (s && match.frame % 30 === 0) s.send({ t: 'roster', roster: engine.roster() });
  }
  if (match.mode === 'guest') {
    evs = evs.filter((e) => e.t === 'error'); // Ereignisse kommen vom Host
    if (s?.pendingEvents.length) { evs.push(...s.pendingEvents); s.pendingEvents.length = 0; }
  }
  if (match.mode !== 'guest' && match.frame % 20 === 0) {
    match.roster = engine.roster();
    hud.setRoster(match.roster);
    tiredHints();
  } else if (match.mode === 'guest' && s?.roster) {
    match.roster = s.roster;
    hud.setRoster(match.roster);
  }
  if (match.mode === 'guest' && s?.lastSnap && s.lastSnap !== match._recSnap) { match._recSnap = s.lastSnap; replay.record(s.lastSnap); replay.record(s.lastSnap); }
  for (const e of evs) {
    replay.onEvent(e, match.hud?.minute ?? 0);
    commentary.onEvent(e);
    interrupt.onEvent(e);
    if ((e.t === 'set_piece' && ['corner', 'throw_in', 'goal_kick', 'free_kick', 'indirect_free_kick'].includes(e.kind)) || (e.t === 'foul' && !e.advantage)) quicksub.offer();
    else if (e.t === 'kick' || e.t === 'goal') quicksub.close();
  }
  handleEvents(evs);
  const snap = match.mode === 'guest' ? s?.lastSnap : match.lastSnap;
  if (snap && snap.length >= 24) {
    hud.drawRadar(snap, hud.snapControllers(snap));
    // Publikum: Stimmung aus der Spielsituation (Torgefahr, Standards, Tore, ruhige Phasen)
    const bx = Math.abs(snap[12]);
    const mood = engine.crowdLevel() ?? Math.max(0, (bx - 25) / 28);
    audio.crowdLevel(mood, RAIN[match.cfg.weather?.kind] ? match.cfg.weather.intensity * RAIN[match.cfg.weather.kind] : 0);
    crowdChants(mood);
  }
}

requestAnimationFrame(frame);

/** Gesänge: bei anhaltend guter Stimmung immer wieder, in ruhigen Phasen ab und zu zum Anfeuern */
let chantHigh = 0, chantNext = 0;
function crowdChants(mood) {
  const now = performance.now() / 1000;
  chantHigh = mood > 0.6 ? chantHigh + 1 / 60 : 0;
  if (now < chantNext) return;
  if (chantHigh > 4) { audio.chant(0.6 + mood * 0.5); chantNext = now + 12 + Math.random() * 8; }
  else if (mood < 0.15 && Math.random() < 0.002) { audio.chant(0.5); chantNext = now + 25; }
}
