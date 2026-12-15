// Anzeige während des Spiels: Spielstand, Uhr, gesteuerte Spieler mit Ausdauer,
// Schusskraft, Radar und Ereignis-Ticker.
import { esc } from './wuefl.js';
import * as ctlhelp from './ctlhelp.js';
import { settings } from './state.js';

const SLOT_COLORS = ['#3b8cff', '#ff4a4a', '#4cf06b', '#ffd93b'];
let el = null;
let radar = null;
let names = ['', ''];
let colors = ['#c00', '#00c'];
let teamOf = new Map();
let ticker = null;

export function mount(teams) {
  el = document.getElementById('hud');
  names = teams.map((t) => t.short);
  colors = teams.map((t) => t.kit?.shirt || '#888');
  el.innerHTML = `
    <div class="hud-score card">
      <span class="hud-team"><i style="background:${esc(colors[0])}"></i>${esc(names[0])}</span>
      <b class="hud-goals" id="hud-goals">0 : 0</b>
      <span class="hud-team">${esc(names[1])}<i style="background:${esc(colors[1])}"></i></span>
      <span class="hud-clock" id="hud-clock">00:00</span>
    </div>
    <div class="hud-ticker" id="hud-ticker" hidden></div>
    <div class="hud-players" id="hud-players"></div>
    <canvas class="hud-radar" id="hud-radar" width="210" height="136"></canvas>
    <div class="hud-ctl" id="hud-ctl"></div>
    <div class="hud-ctl-panel" id="hud-ctl-panel"></div>
    <div class="hud-quicksub" id="hud-quicksub"></div>
    <div class="hud-interrupt" id="hud-interrupt" hidden></div>
    <div class="hud-cut" id="hud-cut"></div>`;
  el.hidden = false;
  radar = document.getElementById('hud-radar');
  radar.hidden = settings.radar === 'off';
  ctlhelp.mount();
  ticker = document.getElementById('hud-ticker');
}

/** Kameraschnitt (GF stellt bei Standards per Teleport auf): kurz schwarz, dann aufblenden */
export function cameraCut() {
  const c = document.getElementById('hud-cut');
  if (!c) return;
  c.classList.remove('on');
  void c.offsetWidth;
  c.classList.add('on');
}

export function unmount() {
  if (el) { el.hidden = true; el.innerHTML = ''; }
}

export function setRoster(roster) {
  teamOf = new Map();
  if (!roster) return;
  roster.teams.forEach((t, ti) => {
    for (const p of t.lineup) if (p) teamOf.set(p.idx, ti);
    for (const p of t.bench) teamOf.set(p.idx, ti);
  });
}

const SET_PIECES = { kick_off: 'Anstoß', throw_in: 'Einwurf', goal_kick: 'Abstoß', corner: 'Ecke', free_kick: 'Freistoß', indirect_free_kick: 'Indirekter Freistoß', penalty: 'Elfmeter' };

export function update(hud) {
  if (!el || !hud) return;
  document.getElementById('hud-goals').textContent = `${hud.score[0]} : ${hud.score[1]}`;
  const base = hud.half === 2 ? 45 : 0;
  const total = hud.minute - 1;
  let clock;
  const limit = base + 45;
  if (total >= limit) clock = `${limit}+${total - limit + 1}'`;
  else clock = `${String(total).padStart(2, '0')}:${String(hud.second).padStart(2, '0')}`;
  if (hud.phase === 3) clock = 'Halbzeit';
  if (hud.phase === 4) clock = 'Abpfiff';
  const ce = document.getElementById('hud-clock');
  ce.textContent = clock + (hud.added && total >= limit - 1 ? ` (+${hud.added})` : '');
  const pl = document.getElementById('hud-players');
  pl.innerHTML = hud.controllers.map((c) => {
    const st = Math.round(c.stamina * 100);
    const mx = Math.round(c.max_stamina * 100);
    const power = c.power > 0 ? `<div class="hud-power"><i style="width:${Math.round(c.power * 100)}%"></i></div>` : '';
    return `<div class="hud-player card" style="--slot:${SLOT_COLORS[c.slot % 4]}">
      <span class="hud-name"><b>${c.number || ''}</b> ${esc(c.name)}</span>
      <progress max="100" value="${st}" title="Ausdauer ${st} / ${mx}"></progress>${power}</div>`;
  }).join('');
  if (hud.set_piece && hud.phase === 0) showTicker(`${SET_PIECES[hud.set_piece] || hud.set_piece} ${names[hud.set_piece_team] || ''}`, 400);
}

let tickerTimer = 0;
export function showTicker(text, ms = 2500) {
  if (!ticker) return;
  ticker.textContent = text;
  ticker.hidden = false;
  clearTimeout(tickerTimer);
  tickerTimer = setTimeout(() => { ticker.hidden = true; }, ms);
}

/** Radar aus dem Snapshot (Float32Array, Layout wie sim/snapshot.rs) */
/** Teamfarbe, die auf dem grünen Radar sichtbar bleibt (sonst Weiß/Schwarz) */
function dotColor(t) {
  const c = colors[t] || '#fff';
  const m = /^#?([0-9a-f]{2})([0-9a-f]{2})([0-9a-f]{2})/i.exec(c);
  if (!m) return c;
  const [r, g, b] = [m[1], m[2], m[3]].map((h) => parseInt(h, 16));
  const greenish = g > r + 30 && g > b + 10;
  const dark = r + g + b < 120;
  if (greenish) return t === 0 ? '#ffffff' : '#ffd93b';
  if (dark) return t === 0 ? '#dddddd' : '#ffd93b';
  return c;
}

/** Radar ein-/ausblenden */
export function setRadar(on) { if (radar) radar.hidden = !on; }

export function drawRadar(snap, controllers = []) {
  if (!radar || radar.hidden || !snap || snap.length < 24) return;
  const g = radar.getContext('2d');
  const W = radar.width, H = radar.height;
  const sx = (x) => (x + 52.5) / 105 * (W - 8) + 4;
  const sy = (y) => (34 - y) / 68 * (H - 8) + 4;
  g.clearRect(0, 0, W, H);
  g.fillStyle = 'rgba(20,70,30,.75)';
  g.fillRect(0, 0, W, H);
  g.strokeStyle = 'rgba(255,255,255,.5)';
  g.lineWidth = 1;
  g.strokeRect(4, 4, W - 8, H - 8);
  g.beginPath(); g.moveTo(W / 2, 4); g.lineTo(W / 2, H - 4); g.stroke();
  g.beginPath(); g.arc(W / 2, H / 2, 9.15 / 68 * (H - 8), 0, Math.PI * 2); g.stroke();
  const active = new Map(controllers.map((c) => [c.active, c.slot]));
  const n = snap[23];
  for (let k = 0; k < n; k++) {
    const o = 24 + k * 12;
    const idx = snap[o];
    const t = teamOf.get(idx) ?? 0;
    const x = sx(snap[o + 1]), y = sy(snap[o + 2]);
    const me = active.has(idx);
    g.fillStyle = dotColor(t);
    g.beginPath();
    g.arc(x, y, me ? 4.6 : 3.3, 0, Math.PI * 2);
    g.fill();
    g.lineWidth = me ? 2 : 1;
    g.strokeStyle = me ? SLOT_COLORS[active.get(idx)] || '#fff' : 'rgba(0,0,0,.7)';
    g.stroke();
  }
  g.fillStyle = '#fff';
  g.beginPath(); g.arc(sx(snap[12]), sy(snap[13]), 2.2, 0, Math.PI * 2); g.fill();
}

/** Controller-Liste aus dem Snapshot lesen */
export function snapControllers(snap) {
  if (!snap || snap.length < 24) return [];
  let o = 24 + snap[23] * 12;
  const n = snap[o++] || 0;
  const out = [];
  for (let i = 0; i < n; i++, o += 4) out.push({ slot: snap[o], team: snap[o + 1], active: snap[o + 2] });
  return out;
}
