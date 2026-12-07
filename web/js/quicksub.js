// Schnellwechsel: Bei Ecke, Einwurf, Abstoß, Freistoß oder Foul schiebt sich für jedes eigene Team ein
// Wechselvorschlag herein – Heim von links, Gast von rechts, immer nur EINE Personalie.
// Annehmen: View/Share/− (Controller), 1 (Tastatur 1), Enter (Tastatur 2).
// Ablehnen: rechten Stick drücken (R3), 2 (Tastatur 1), + (Tastatur 2).
// Dieselbe Annehmen-Taste fordert ohne offenen Vorschlag selbst einen an.
import { input, QUICK_BUTTON, QUICK_DECLINE_BUTTON, QUICK_KEYS } from './input.js';
import { buttonGlyph, family, keyLabel } from './hints.js';
import { suggestSubs } from './screens/classic.js';
import * as data from './data.js';
import { esc } from './wuefl.js';

let el = null;
let ctx = null;
const cards = [null, null]; // je Team: { s, el, timer }
const declined = new Map(); // off-idx → Ausdauer beim Ablehnen

/** ctx: { match, sendCommand, myTeams(), deviceTeam(device) } */
export function init(c) {
  ctx = c;
  el = document.getElementById('hud-quicksub');
  if (el) el.innerHTML = '<div class="qs-side left"></div><div class="qs-side right"></div>';
  cards[0] = cards[1] = null;
  declined.clear();
  input.removeEventListener('quick', onQuick);
  input.addEventListener('quick', onQuick);
}

function keys(device) {
  if (family(device) === 'kb') {
    const q = QUICK_KEYS[device === 'kb2' ? 'kb2' : 'kb1'];
    return [`<kbd class="glyph key">${keyLabel(q.accept)}</kbd>`, `<kbd class="glyph key">${keyLabel(q.decline)}</kbd>`];
  }
  return [buttonGlyph(device, QUICK_BUTTON), buttonGlyph(device, QUICK_DECLINE_BUTTON)];
}

function teamRoster(t) {
  const r = ctx?.match.roster;
  if (!r) return null;
  const T = r.teams[t];
  const left = r.rules.max_subs < 0 ? 99 : r.rules.max_subs - T.subs_used - T.pending.length;
  return { T, left };
}

/** bester Vorschlag; manuell = auch ohne Not (der müdeste Feldspieler) */
function suggestion(t, manual) {
  const tr = teamRoster(t);
  if (!tr || tr.left <= 0) return null;
  const list = suggestSubs(tr.T, tr.left).filter((s) => manual || !declinedStill(tr.T, s.off.key));
  if (list.length) return list[0];
  if (!manual) return null;
  const T = tr.T;
  const used = new Set(T.pending.flat());
  const field = T.lineup.map((p, si) => ({ p, si })).filter(({ p, si }) => p && !p.red && !used.has(p.idx) && T.slots[si] !== 'TW');
  field.sort((a, b) => a.p.max_stamina - b.p.max_stamina);
  for (const { p, si } of field) {
    const code = T.slots[si];
    const cand = T.bench.filter((b) => !used.has(b.idx) && !b.red && b.pos !== 'TW')
      .map((b) => ({ b, sc: b.ovr - data.fit(b, code) * 8 })).sort((a, b) => b.sc - a.sc)[0];
    if (cand) return { off: { key: p.idx, name: p.name }, on: { key: cand.b.idx, name: cand.b.name }, reason: `am müdesten (Ausdauer ${Math.round(p.max_stamina * 100)} %)` };
  }
  return null;
}

function declinedStill(T, idx) {
  if (!declined.has(idx)) return false;
  const p = T.lineup.find((x) => x?.idx === idx);
  // erst wieder vorschlagen, wenn deutlich müder oder verletzt
  return !(p && (p.injury >= 2 || p.max_stamina < declined.get(idx) - 0.08));
}

function show(t, s, note) {
  const side = el?.querySelector(t === 0 ? '.qs-side.left' : '.qs-side.right');
  if (!side) return;
  hide(t, true);
  const dev = ctx.match.assignments.find((a) => a.team === t)?.device || input.lastDevice;
  const [acc, dec] = keys(dev);
  const name = teamRoster(t)?.T.short || teamRoster(t)?.T.name || '';
  const card = document.createElement('div');
  card.className = `qs-card team${t}`;
  card.innerHTML = s
    ? `<b><span class="msr">swap_horiz</span> Wechsel ${esc(name)}</b>
       <div class="qs-row"><span class="off">↓ ${esc(s.off.name)}</span><span class="on">↑ ${esc(s.on.name)}</span><small>${esc(s.reason)}</small></div>
       <div class="qs-key"><span>${acc} Annehmen</span><span>${dec} Ablehnen</span></div>`
    : `<b><span class="msr">swap_horiz</span> ${esc(name)}</b><div class="qs-row"><small>${esc(note || 'Kein Wechsel möglich')}</small></div>`;
  side.append(card);
  cards[t] = { s, el: card, timer: setTimeout(() => hide(t), s ? 12000 : 2500) };
}

function hide(t, instant = false) {
  const c = cards[t];
  if (!c) return;
  clearTimeout(c.timer);
  cards[t] = null;
  if (instant) { c.el.remove(); return; }
  c.el.classList.add('out');
  setTimeout(() => c.el.remove(), 300);
}

/** Spielunterbrechung erkannt → je eigenem Team einen Vorschlag zeigen (falls nötig) */
export function offer() {
  for (const t of ctx?.myTeams() || []) {
    if (cards[t]) continue;
    const s = suggestion(t, false);
    if (s) show(t, s);
  }
}

/** es wird weitergespielt → Vorschläge ausblenden */
export function close() {
  for (const t of [0, 1]) if (cards[t]?.s) hide(t);
}

function onQuick(e) {
  const { device, kind } = e.detail;
  const t = ctx.deviceTeam(device);
  if (t == null) return;
  const c = cards[t];
  if (kind === 'accept') {
    if (c?.s) {
      ctx.sendCommand({ t: 'substitute', team: t, off: c.s.off.key, on: c.s.on.key });
      hide(t);
    } else {
      // selbst einen Vorschlag anfordern
      const s = suggestion(t, true);
      show(t, s, 'Keine Wechsel mehr möglich');
    }
  } else if (kind === 'decline' && c) {
    if (c.s) {
      const p = teamRoster(t)?.T.lineup.find((x) => x?.idx === c.s.off.key);
      declined.set(c.s.off.key, p?.max_stamina ?? 1);
    }
    hide(t);
  }
}
