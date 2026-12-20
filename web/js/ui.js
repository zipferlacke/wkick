// Bildschirm-Verwaltung und Navigation mit Controller / Tastatur.
//
// Zwei Arten von Bildschirmen:
//  - normal: ein Cursor (Browser-Fokus). Bedienen darf nur der "erste Controller"
//    (control.lead) – bzw. jeder, solange noch keiner festgelegt ist.
//  - geteilt (split: true): jede Hälfte [data-side="0|1"] hat einen eigenen Cursor.
//    Bedienen darf nur der Besitzer dieser Seite (control.owners[side]).
//    Bereiche mit [data-side="lead"] bedient der erste Controller.
import { input } from './input.js';
import { esc } from './wuefl.js';
import { paintGlyphs, setResolver } from './hints.js';

export const root = () => document.getElementById('ui');

/** Kleiner HTML-Helfer: html`...` mit automatischem Escaping von Werten */
export function html(strings, ...vals) {
  return strings.reduce((out, s, i) => {
    let v = i < vals.length ? vals[i] : '';
    if (Array.isArray(v)) v = v.map((x) => (x && typeof x === 'object' && '__raw' in x ? x.__raw : x)).join('');
    else if (v && typeof v === 'object' && '__raw' in v) v = v.__raw;
    else v = esc(v);
    return out + s + v;
  }, '');
}
export const raw = (s) => ({ __raw: s });

/** Wer darf was bedienen */
export const control = {
  lead: null,          // Geräte-ID des ersten Controllers
  owners: [[], []],     // Geräte, die eine Seite bedienen dürfen (Heim, Gast)
};

// Tastenhinweise: welches Gerät bedient welche Seite
/** zuletzt benutztes Gerät aus einer Liste */
export function recentOf(list) {
  let best = null, t = -1;
  for (const id of list) {
    const d = input.devices.get(id);
    const la = d?.lastActive ?? 0;
    if (id === input.lastDevice) return id;
    if (la > t) { t = la; best = id; }
  }
  return best;
}
setResolver((side) => {
  if (side === '0' || side === '1') return recentOf(control.owners[Number(side)]) || control.lead || input.lastDevice;
  return control.lead || input.lastDevice;
});
const repaint = () => paintGlyphs(root() || document);
input.addEventListener('bindings', repaint);
input.addEventListener('device', repaint);

/** Welches Gerät hat die letzte Aktion ausgelöst (für Klick-Handler) */
export let actor = { device: null, side: null };

const screens = {};
const stack = [];
const cursors = new Map(); // Gerät → data-key (nur geteilte Bildschirme)

/**
 * offener Dialog, der die Eingabe übernimmt. Nicht der Banner-Bereich von wuefl-libs: der ist ein
 * dauerhaft offenes <dialog id="notification_wrapper"> – sonst galt nach der ersten Meldung immer
 * „Dialog offen“, und nur noch der erste Controller durfte steuern (Controller-Sticks taten nichts).
 */
export function openDialog() {
  return [...document.querySelectorAll('dialog[open]')].find((d) => d.id !== 'notification_wrapper' && !d.hasAttribute('popover')) || null;
}

export function register(name, def) { screens[name] = def; }
export function current() { return stack[stack.length - 1]; }
const def = () => screens[current()?.name] || {};

/** Bildschirm anzeigen. def = { render(params), mount(el, params), back(), unmount(), split, onNav(detail) } */
export async function show(name, params = {}, { replace = false } = {}) {
  const prev = current();
  window.__wkickDiag?.('screen', { from: prev?.name, to: name });
  if (prev && screens[prev.name].unmount) screens[prev.name].unmount(prev.el);
  if (replace) stack.pop();
  const el = document.createElement('section');
  el.className = `screen screen--${name}${screens[name]?.split ? ' is-split' : ''}`;
  stack.push({ name, params, el });
  cursors.clear();
  await renderScreen();
}

export async function rerender() {
  const c = current();
  if (!c) return;
  const focused = document.activeElement?.dataset?.key;
  if (screens[c.name].unmount) screens[c.name].unmount(c.el);
  await renderScreen();
  if (focused && !def().split) c.el.querySelector(`[data-key="${CSS.escape(focused)}"]`)?.focus();
}

async function renderScreen() {
  const c = current();
  const d = screens[c.name];
  const r = root();
  const html = await d.render(c.params);
  if (current() !== c) return;
  // gleicher Bildschirm: Element bleibt im DOM → keine Einblend-Animation, kein Flackern
  const fresh = c.el.parentNode !== r;
  if (fresh) r.replaceChildren();
  c.el.innerHTML = html;
  // Reiterleisten: Tastensymbole für vorher/nächster Reiter an die Enden
  c.el.querySelectorAll('.tabs').forEach((t) => {
    if (t.querySelector('.tab-glyph')) return;
    t.insertAdjacentHTML('afterbegin', '<span class="glyph-slot tab-glyph" data-act="tabPrev" data-for="lead"></span>');
    const last = [...t.querySelectorAll('[data-tab]')].pop();
    last?.insertAdjacentHTML('afterend', '<span class="glyph-slot tab-glyph" data-act="tabNext" data-for="lead"></span>');
  });
  if (fresh) r.append(c.el);
  r.hidden = false;
  if (d.mount) await d.mount(c.el, c.params);
  input.virtual = !!d.split;
  paintGlyphs(c.el);
  if (d.split) {
    document.activeElement?.blur?.();
    paintCursors();
  } else if (!c.el.contains(document.activeElement)) focusFirst(c.el);
}

export async function back() {
  const c = current();
  if (!c) return;
  if (screens[c.name].back && (await screens[c.name].back(c.el)) === false) return;
  if (stack.length <= 1) return;
  if (screens[c.name].unmount) screens[c.name].unmount(c.el);
  stack.pop();
  cursors.clear();
  await renderScreen();
}

export function hideAll() {
  const c = current();
  if (c && screens[c.name].unmount) screens[c.name].unmount(c.el);
  stack.length = 0;
  cursors.clear();
  input.virtual = false;
  root().replaceChildren();
  root().hidden = true;
}

export function focusables(el) {
  return [...el.querySelectorAll('[data-nav], button, input, select, textarea, a[href]')].filter(
    (e) => !e.disabled && e.offsetParent !== null && e.getAttribute('tabindex') !== '-1' && e.type !== 'hidden',
  );
}

export function focusFirst(el) {
  const auto = el.querySelector('[autofocus]');
  (auto || focusables(el)[0])?.focus();
}

// ------------------------------------------------------------- Berechtigung

/** Seiten, die ein Gerät auf einem geteilten Bildschirm bedienen darf */
export function sidesOf(device) {
  const s = [];
  if (control.owners[0].includes(device)) s.push('0');
  if (control.owners[1].includes(device)) s.push('1');
  if (control.lead === device || control.lead == null) s.push('lead');
  return s;
}

/** darf das Gerät Seite s bedienen? */
export const owns = (s, device) => control.owners[s]?.includes(device);

function mayUse(device) {
  // Bildschirme mit access: 'any' (z. B. Pausenmenü) darf jedes zugeordnete Gerät bedienen
  if (def().access === 'any') return true;
  return control.lead == null || device === control.lead || device === 'mouse';
}

// ------------------------------------------------------- geteilte Cursor

function scopeEls(device) {
  const c = current();
  if (!c) return [];
  const sides = sidesOf(device);
  return focusables(c.el).filter((e) => {
    const s = e.closest('[data-side]')?.dataset.side;
    return s != null && sides.includes(s);
  });
}

function cursorEl(device) {
  const els = scopeEls(device);
  const key = cursors.get(device);
  let el = key ? els.find((e) => e.dataset.key === key) : null;
  if (!el) {
    // erste Position: Element mit autofocus in der eigenen Hälfte, sonst das erste
    el = els.find((e) => e.hasAttribute('autofocus')) || els[0] || null;
    if (el) cursors.set(device, keyOf(el));
  }
  return el;
}

function keyOf(el) {
  if (!el.dataset.key) {
    const all = focusables(current().el);
    el.dataset.key = 'auto' + all.indexOf(el);
  }
  return el.dataset.key;
}

/** Cursor-Markierungen neu zeichnen */
export function paintCursors() {
  const c = current();
  if (!c || !def().split) return;
  c.el.querySelectorAll('.vcur').forEach((e) => e.classList.remove('vcur', 'vcur-0', 'vcur-1', 'vcur-lead'));
  const devs = new Set([control.lead, ...control.owners[0], ...control.owners[1]].filter(Boolean));
  for (const d of devs) {
    const el = cursorEl(d);
    if (!el) continue;
    const s = owns(0, d) ? '0' : owns(1, d) ? '1' : 'lead';
    el.classList.add('vcur', `vcur-${s}`);
  }
}

function moveVirtual(device, dir) {
  const a = cursorEl(device);
  if (!a) return;
  if (valueStep(a, dir)) return;
  const best = nearest(a, scopeEls(device), dir);
  if (best) {
    cursors.set(device, keyOf(best));
    best.scrollIntoView({ block: 'nearest', inline: 'nearest' });
    paintCursors();
  }
}

// ------------------------------------------------------------- Navigation

/** Regler, Auswahllisten und [data-stepper]: links/rechts ändert den Wert */
function valueStep(a, dir) {
  if (dir !== 'left' && dir !== 'right') return false;
  if (!a.matches('input[type=range], select, [data-stepper]')) return false;
  const d = dir === 'right' ? 1 : -1;
  if (a.tagName === 'SELECT') {
    const n = a.options.length;
    a.selectedIndex = Math.max(0, Math.min(n - 1, a.selectedIndex + d));
  } else if (a.type === 'range') {
    const step = Number(a.step || 1);
    a.value = Math.max(Number(a.min), Math.min(Number(a.max), Number(a.value) + d * step));
  } else {
    a.dispatchEvent(new CustomEvent('step', { detail: d, bubbles: true }));
    return true;
  }
  a.dispatchEvent(new Event('input', { bubbles: true }));
  a.dispatchEvent(new Event('change', { bubbles: true }));
  return true;
}

function nearest(a, els, dir) {
  const r = a.getBoundingClientRect();
  const cx = r.left + r.width / 2, cy = r.top + r.height / 2;
  let best = null, bestScore = Infinity;
  for (const e of els) {
    if (e === a) continue;
    const q = e.getBoundingClientRect();
    const ex = q.left + q.width / 2, ey = q.top + q.height / 2;
    const dx = ex - cx, dy = ey - cy;
    const ok = { up: dy < -4, down: dy > 4, left: dx < -4, right: dx > 4 }[dir];
    if (!ok) continue;
    const main = dir === 'up' || dir === 'down' ? Math.abs(dy) : Math.abs(dx);
    const cross = dir === 'up' || dir === 'down' ? Math.abs(dx) : Math.abs(dy);
    const score = main + cross * 2.5;
    if (score < bestScore) { bestScore = score; best = e; }
  }
  return best;
}

function moveFocus(dir) {
  const scope = openDialog() || current()?.el;
  if (!scope) return;
  const els = focusables(scope);
  const a = document.activeElement;
  if (!els.includes(a)) { els[0]?.focus(); return; }
  if (valueStep(a, dir)) return;
  const best = nearest(a, els, dir);
  if (best) { best.focus(); best.scrollIntoView({ block: 'nearest', inline: 'nearest' }); }
}

function clickAs(el, device) {
  if (!el) return;
  actor = { device, side: el.closest('[data-side]')?.dataset.side ?? null };
  if (el.matches('select, input[type=range]')) return; // werden mit links/rechts geändert
  el.click();
  actor = { device: null, side: null };
}

// Zurück-Knöpfe ohne eigene Funktion: wie die Zurück-Taste der jeweiligen Seite
document.addEventListener('click', async (e) => {
  const b = e.target.closest?.('[data-keyback]');
  if (!b) return;
  const side = b.closest('[data-side]')?.dataset.side;
  const d = def();
  if (side === '0' || side === '1') { if (d.sideBack && (await d.sideBack(Number(side))) === true) return; }
  back();
});

// Mausklicks: Seite merken
document.addEventListener('click', (e) => {
  if (actor.device) return;
  const s = e.target.closest?.('[data-side]')?.dataset.side ?? null;
  actor = { device: 'mouse', side: s };
  setTimeout(() => { actor = { device: null, side: null }; }, 0);
}, true);

input.addEventListener('nav', async (e) => {
  if (input.mode !== 'menu') return;
  queueMicrotask(repaint);
  const { dir, device } = e.detail;
  const d = def();
  const dlg = openDialog();

  // Dialoge: bedient der erste Controller (oder jeder, wenn keiner festgelegt)
  if (dlg) {
    if (!mayUse(device)) return;
    if (['up', 'down', 'left', 'right'].includes(dir)) return moveFocus(dir);
    if (dir === 'confirm') return document.activeElement?.click();
    if (dir === 'back') return dlg.querySelector('[data-action=cancel], button[value=cancel], .cancel')?.click() || dlg.close();
    return;
  }
  if (d.onNav && (await d.onNav(e.detail)) === true) return;

  if (d.split) {
    const sides = sidesOf(device);
    if (!sides.length) return;
    if (['up', 'down', 'left', 'right'].includes(dir)) return moveVirtual(device, dir);
    if (dir === 'confirm') return clickAs(cursorEl(device), device);
    if (dir === 'back') {
      const side = sides.find((s) => s !== 'lead');
      if (d.sideBack && side != null && (await d.sideBack(Number(side), device)) === true) return;
      if (device === control.lead) back();
      return;
    }
    return;
  }

  if (!mayUse(device)) return;
  if (['up', 'down', 'left', 'right'].includes(dir)) return moveFocus(dir);
  if (dir === 'confirm') {
    const a = document.activeElement;
    if (a && a !== document.body) clickAs(a, device);
    return;
  }
  if (dir === 'back') return back();
  if (dir === 'tabPrev' || dir === 'tabNext') {
    const tabs = [...(current()?.el.querySelectorAll('[data-tab]') || [])];
    if (!tabs.length) return;
    const i = tabs.findIndex((t) => t.classList.contains('active'));
    tabs[(i + (dir === 'tabNext' ? 1 : -1) + tabs.length) % tabs.length].click();
  }
});
