// Spielunterbrechung (Flitzer, Pyrotechnik auf dem Platz): Hinweis unten mit Countdown.
// Überspringen, wenn jeder Spieler seinen Bestätigen-Knopf (= Pass-Taste) drückt – je Gerät mit eigenem Symbol.
import { input, ACTIONS } from './input.js';
import { family, keyLabel, buttonGlyph } from './hints.js';
import { esc } from './wuefl.js';

const KIND = { streaker: ['directions_run', 'Flitzer auf dem Platz – das Spiel ist unterbrochen'], pyro: ['local_fire_department', 'Pyrotechnik auf dem Platz – das Spiel ist unterbrochen'] };
let ctx = null;
let st = null; // { kind, until, base: Map(device → presses), voted: Set(device) }
let el = null;

/** ctx: { match, sendCommand, localAssigns() } */
export function init(c) {
  ctx = c;
  st = null;
  el = document.getElementById('hud-interrupt');
  if (el) el.hidden = true;
}

const PASS = ACTIONS.indexOf('pass');
function glyph(dev) {
  if (family(dev) === 'kb') return `<kbd class="glyph key">${keyLabel(input.bindings[dev === 'kb2' ? 'kb2' : 'kb1'].pass)}</kbd>`;
  return buttonGlyph(dev, input.padMap(dev).pass);
}

export function onEvent(e) {
  if (e.t === 'interruption') {
    const base = new Map();
    for (const a of ctx.localAssigns()) base.set(a.device, input.devices.get(a.device)?.presses[PASS] ?? 0);
    st = { kind: e.kind, until: performance.now() + e.seconds * 1000, base, voted: new Set() };
    render();
  } else if (e.t === 'resume') {
    st = null;
    if (el) el.hidden = true;
  }
}

function render() {
  if (!el || !st) return;
  const left = Math.max(0, Math.ceil((st.until - performance.now()) / 1000));
  // einmal aufbauen, danach nur Countdown und Haken ändern (kein Flackern)
  if (!st.built) {
    const [icon, text] = KIND[st.kind] || ['pause', 'Spielunterbrechung'];
    const devs = ctx.localAssigns();
    el.innerHTML = `<div class="int-card">
      <b><span class="msr">${icon}</span> ${esc(text)} <i class="int-left">${left} s</i></b>
      <div class="int-skip">Überspringen: ${devs.map((a) => `<span class="int-dev" data-dev="${esc(a.device)}">${glyph(a.device)}
        ${esc(input.list().find((d) => d.id === a.device)?.name || a.device)}<span class="msr int-ok">check</span></span>`).join('')}
      </div></div>`;
    el.hidden = false;
    st.built = true;
  }
  const l = el.querySelector('.int-left');
  if (l && l.textContent !== `${left} s`) l.textContent = `${left} s`;
  el.querySelectorAll('.int-dev').forEach((d) => d.classList.toggle('ok', st.voted.has(d.dataset.dev)));
}

/** jedes Bild: Tastendrücke prüfen, Countdown aktualisieren */
export function tick() {
  if (!st) return;
  let changed = false;
  for (const a of ctx.localAssigns()) {
    const now = input.devices.get(a.device)?.presses[PASS] ?? 0;
    if (!st.voted.has(a.device) && now !== st.base.get(a.device)) {
      st.voted.add(a.device);
      ctx.sendCommand({ t: 'skip_interruption', slot: a.slot });
      changed = true;
    }
  }
  if (changed || ctx.match.frame % 10 === 0) render();
  if (performance.now() > st.until + 3000) { st = null; if (el) el.hidden = true; }
}
