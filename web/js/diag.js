// Test-Protokoll (Einstellungen → Allgemein → „Test-Protokoll“): schreibt beim Spielen mit, was für
// die Fehlersuche wichtig ist – Ruckler, springende Spieler/Ball, Steuerungswechsel, Ereignisse
// (aus der Engine, siehe game/src/sim/diag.rs), dazu JavaScript-Fehler, Bildrate, Menüs und
// selbst gesetzte Markierungen („Moment markieren“, Taste F8).
// Desktop-App: Datei je Sitzung in ~/.local/share/wkick/protokolle/, im Browser: zum Herunterladen.
import { settings } from './state.js';
import { engine } from './engine.js';
import { input } from './input.js';

const tauri = () => window.__TAURI_INTERNALS__?.invoke;
let session = null; // { name, lines, pending, path }
let timer = null;
let rafPrev = 0;
const t0 = performance.now();

const now = () => Math.round(performance.now() - t0);
export const enabled = () => settings.diagLog === 'on';
export const path = () => session?.path || '';
export const lineCount = () => session?.lines.length || 0;

function stamp() {
  const d = new Date();
  const p = (n) => String(n).padStart(2, '0');
  return `${d.getFullYear()}-${p(d.getMonth() + 1)}-${p(d.getDate())}_${p(d.getHours())}-${p(d.getMinutes())}-${p(d.getSeconds())}`;
}

/** eine Zeile ins Protokoll (Art + Daten) */
export function log(k, data = {}) {
  if (!session) return;
  const line = JSON.stringify({ ms: now(), k, ...data });
  session.lines.push(line);
  session.pending.push(line);
  if (session.lines.length > 60000) session.lines.splice(0, 10000);
}

async function flush() {
  if (!session) return;
  const eng = engine.diag?.();
  if (eng) {
    for (const l of eng.split('\n')) {
      if (!l) continue;
      // Engine-Zeilen: Zeitstempel der Oberfläche dazu
      const line = `{"ms":${now()},"src":"engine",${l.slice(1)}`;
      session.lines.push(line);
      session.pending.push(line);
    }
  }
  if (!session.pending.length) return;
  const text = session.pending.join('\n');
  session.pending = [];
  const inv = tauri();
  if (inv) {
    try { session.path = await inv('diag_write', { name: session.name, text }); } catch (e) { console.warn('Protokoll:', e); }
  }
}

function frameWatch(ts) {
  if (!session) return;
  if (rafPrev && ts - rafPrev > 120) log('ui_hitch', { ms: Math.round(ts - rafPrev) });
  rafPrev = ts;
  requestAnimationFrame(frameWatch);
}

/** Sitzung beginnen (beim Einschalten bzw. beim Start der App, wenn eingeschaltet) */
export function start() {
  if (session || !enabled()) return;
  session = { name: `sitzung-${stamp()}.jsonl`, lines: [], pending: [], path: '' };
  engine.setDiag?.(true);
  log('session', {
    version: engine.version?.() || '', ua: navigator.userAgent, screen: [screen.width, screen.height, devicePixelRatio],
    settings: { ...settings, lobbyUrl: undefined, playerName: undefined },
    pads: (navigator.getGamepads?.() || []).filter(Boolean).map((p) => p.id),
  });
  timer = setInterval(flush, 1000);
  requestAnimationFrame(frameWatch);
}

export function stop() {
  if (!session) return;
  log('session_end');
  flush();
  clearInterval(timer);
  engine.setDiag?.(false);
  session = null;
}

/** Einstellung geändert */
export function apply() { if (enabled()) start(); else stop(); }

/** Moment markieren („hier war etwas komisch“) */
export function mark(note = '') {
  if (!session) return false;
  log('mark', { note, hud: engine.hud?.() });
  flush();
  return true;
}

/** Protokoll herunterladen (Browser) bzw. Pfad der Datei (Desktop) */
export async function save() {
  if (!session) return null;
  await flush();
  if (tauri() && session.path) return session.path;
  const a = document.createElement('a');
  a.href = URL.createObjectURL(new Blob([session.lines.join('\n') + '\n'], { type: 'application/x-ndjson' }));
  a.download = session.name;
  a.click();
  return session.name;
}

window.__wkickDiag = (k, d) => log(k, d);
// Eingaben: Controller-Knöpfe roh, Menü-Navigation, Geräte
input.addEventListener('padbutton', (e) => log('pad_button', e.detail));
input.addEventListener('nav', (e) => log('nav', e.detail));
input.addEventListener('device', (e) => log('device', e.detail));

// JavaScript-Fehler und Warnungen mitschreiben
window.addEventListener('error', (e) => log('js_error', { msg: String(e.message), at: `${e.filename}:${e.lineno}:${e.colno}` }));
window.addEventListener('unhandledrejection', (e) => log('js_reject', { msg: String(e.reason?.message || e.reason) }));
for (const lvl of ['error', 'warn']) {
  const orig = console[lvl].bind(console);
  console[lvl] = (...a) => {
    if (session) log('console_' + lvl, { msg: a.map((x) => (x instanceof Error ? x.message : typeof x === 'string' ? x : JSON.stringify(x))).join(' ').slice(0, 500) });
    orig(...a);
  };
}
window.addEventListener('gamepadconnected', (e) => log('pad_connect', { id: e.gamepad.id, index: e.gamepad.index }));
window.addEventListener('gamepaddisconnected', (e) => log('pad_disconnect', { id: e.gamepad.id, index: e.gamepad.index }));
window.addEventListener('keydown', (e) => {
  if (e.key === 'F8' && session) {
    e.preventDefault();
    mark('F8');
    import('./wuefl.js').then((w) => w.banner?.('Moment im Test-Protokoll markiert', 'info', 1500)).catch(() => {});
  }
});
