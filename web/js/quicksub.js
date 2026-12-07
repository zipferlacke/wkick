// Schnellwechsel: Bei Ecke, Einwurf, Abstoß, Freistoß oder Foul erscheinen für die eigenen Teams
// Wechselvorschläge (müde, verletzt, Gelb-Rot-Gefahr). Bestätigen mit View/Share/− am Controller,
// Tab (Tastatur 1) oder Enter (Tastatur 2). Verschwindet, sobald weitergespielt wird.
import { input, QUICK_BUTTON, QUICK_KEYS } from './input.js';
import { buttonGlyph, family } from './hints.js';
import { suggestSubs } from './screens/classic.js';
import { esc } from './wuefl.js';

let el = null;
let open = null; // { team: { list, until } }
let ctx = null;

/** ctx: { match, sendCommand, myTeams(), deviceTeam(device) } */
export function init(c) {
  ctx = c;
  el = document.getElementById('hud-quicksub');
  open = {};
  input.removeEventListener('quick', onQuick);
  input.addEventListener('quick', onQuick);
}

function glyphFor(device) {
  if (family(device) === 'kb') return `<kbd class="glyph key">${QUICK_KEYS[device] === 'Tab' ? 'Tab' : '↵'}</kbd>`;
  return buttonGlyph(device, QUICK_BUTTON);
}

function render() {
  if (!el) return;
  const teams = Object.keys(open).map(Number);
  el.innerHTML = teams.map((t) => {
    const o = open[t];
    const dev = ctx.match.assignments.find((a) => a.team === t)?.device || input.lastDevice;
    return `<div class="qs-card team${t}">
      <b><span class="msr">swap_horiz</span> Wechsel ${esc(o.short)}</b>
      ${o.list.map((s) => `<div class="qs-row"><span class="off">↓ ${esc(s.off.name)}</span><span class="on">↑ ${esc(s.on.name)}</span><small>${esc(s.reason)}</small></div>`).join('')}
      <div class="qs-key">${glyphFor(dev)} Bestätigen</div>
    </div>`;
  }).join('');
  el.hidden = !teams.length;
}

/** Spielunterbrechung erkannt → Vorschläge zeigen */
export function offer() {
  const r = ctx?.match.roster;
  if (!r) return;
  for (const t of ctx.myTeams()) {
    if (open[t]) continue;
    const T = r.teams[t];
    const left = r.rules.max_subs < 0 ? 99 : r.rules.max_subs - T.subs_used - T.pending.length;
    const list = suggestSubs(T, left);
    if (list.length) open[t] = { list, short: T.short || T.name };
  }
  render();
}

/** es wird weitergespielt → ausblenden */
export function close() {
  if (!open || !Object.keys(open).length) return;
  open = {};
  render();
}

function onQuick(e) {
  const dev = e.detail.device;
  const t = ctx.deviceTeam(dev);
  if (t == null || !open[t]) return;
  for (const s of open[t].list) ctx.sendCommand({ t: 'substitute', team: t, off: s.off.key, on: s.on.key });
  delete open[t];
  render();
}
