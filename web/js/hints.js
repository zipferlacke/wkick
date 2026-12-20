// Tastenhinweise: zeigt für jede Aktion (Bestätigen, Zurück, Reiter …) das Symbol
// des Geräts, das gerade bedient – Xbox (A B X Y), PlayStation (✕ ○ □ △),
// Switch (B A Y X) oder die belegte Taste der Tastatur. Ändert sich die
// Tastenbelegung, ändern sich die Hinweise automatisch mit.
import { input } from './input.js';

// Menü-Aktion → Gamepad-Knopf (Standard-Mapping) bzw. Tastatur-Belegung
const PAD = { confirm: 0, back: 1, x: 2, y: 3, tabPrev: 4, tabNext: 5, pause: 9 };
const KEY = { confirm: 'pass', back: 'lob', x: 'shoot', y: 'through', tabPrev: 'switch', tabNext: 'finesse', pause: 'pause' };

const FACES = {
  xbox: [['A', 'g-green'], ['B', 'g-red'], ['X', 'g-blue'], ['Y', 'g-yellow']],
  ps: [['✕', 'g-ps-blue'], ['○', 'g-red'], ['□', 'g-pink'], ['△', 'g-green']],
  switch: [['B', 'g-dark'], ['A', 'g-dark'], ['Y', 'g-dark'], ['X', 'g-dark']],
};
const SHOULDER = { xbox: ['LB', 'RB', '☰'], ps: ['L1', 'R1', 'OPTIONS'], switch: ['L', 'R', '+'] };

export function family(device) {
  if (!device || device.startsWith('kb') || device === 'mouse') return 'kb';
  const name = input.devices.get(device)?.name || '';
  if (/054c|playstation|dualsense|dualshock|sony/i.test(name)) return 'ps';
  if (/057e|nintendo|switch|joy-con/i.test(name)) return 'switch';
  return 'xbox';
}

/** Anzeigename einer Taste (KeyJ → J, ArrowUp → ↑ …) */
export function keyLabel(code = '') {
  const map = { ArrowUp: '↑', ArrowDown: '↓', ArrowLeft: '←', ArrowRight: '→', Escape: 'Esc', Backspace: '⌫', Enter: '↵', Space: 'Leertaste',
    ShiftLeft: 'Shift', ShiftRight: 'Shift ⇧', ControlLeft: 'Strg', ControlRight: 'Strg ⇧', AltLeft: 'Alt', Tab: 'Tab', NumpadAdd: 'Num +', NumpadEnter: 'Num ↵',
    // deutsche Tastatur (physische Codes)
    Period: '.', Comma: ',', Slash: '-', Semicolon: 'Ö', Quote: 'Ä', BracketLeft: 'Ü', BracketRight: '+', Backslash: '#',
    Minus: 'ß', Equal: '´', Backquote: '^', IntlBackslash: '<' };
  if (map[code]) return map[code];
  return code.replace(/^Key/, '').replace(/^Digit/, '').replace(/^Numpad/, 'Num ');
}

/** HTML für das Symbol einer Aktion auf einem Gerät */
export function glyphHtml(action, device) {
  const fam = family(device);
  if (action === 'nav') {
    if (fam === 'kb') {
      const b = input.bindings[device === 'kb2' ? 'kb2' : 'kb1'];
      return `<kbd class="glyph key">${[b.up, b.left, b.down, b.right].map(keyLabel).join('')}</kbd>`;
    }
    // linker Stick oder Steuerkreuz (vorher nur „L“ – unklar)
    return '<span class="glyph pill stick-pad"><span class="msr">joystick</span> / <span class="msr">gamepad</span></span>';
  }
  if (fam === 'kb') {
    const b = input.bindings[device === 'kb2' ? 'kb2' : 'kb1'];
    return `<kbd class="glyph key">${keyLabel(b[KEY[action]])}</kbd>`;
  }
  const i = PAD[action];
  if (i <= 3) {
    const [txt, cls] = FACES[fam][i];
    return `<span class="glyph face ${cls}">${txt}</span>`;
  }
  const s = SHOULDER[fam][i === 4 ? 0 : i === 5 ? 1 : 2];
  return `<span class="glyph pill">${s}</span>`;
}

/** Wer bedient diesen Hinweis? 'lead' | '0' | '1' */
let resolve = () => input.lastDevice || 'kb1';
export function setResolver(fn) { resolve = fn; }

/**
 * Hinweis-Knopf, z. B. hint('back', 'Zurück', { attrs: 'data-back' }).
 * Er ist nicht mit dem Cursor erreichbar (nur Maus/Touch), der Controller nutzt die Taste.
 */
export function hint(action, label, { side = 'lead', attrs = '', button = true } = {}) {
  const g = `<span class="glyph-slot" data-act="${action}" data-for="${side}"></span>`;
  return button
    ? `<button type="button" class="hint-btn" tabindex="-1" ${attrs}>${g}<span>${label}</span></button>`
    : `<span class="hint-btn static">${g}<span>${label}</span></span>`;
}

/** Knopf mit Tastensymbol darin, z. B. keyButton('back', 'Zurück', { attrs: 'data-back' }) */
export function keyButton(action, label, { side = 'lead', attrs = '', cls = '' } = {}) {
  return `<button type="button" class="button keybtn ${cls}" tabindex="-1" ${attrs || (action === 'back' ? 'data-keyback' : '')}>` +
    `<span>${label}</span><span class="glyph-slot" data-act="${action}" data-for="${side}"></span></button>`;
}

/**
 * Hinweisleiste: Aktionen mit eigenem Knopf (Zurück …) werden als Knopf mit
 * Tastensymbol gezeigt; nur was keinen Knopf hat (Bewegen, Blättern, Auswählen)
 * steht als Hinweis unten. Reiter-Tasten stehen an der Reiterleiste selbst.
 */
export function legend(items, side = 'lead') {
  const buttons = items.filter(([a]) => a === 'back').map(([a, l, attrs]) => keyButton(a, l, { side, attrs }));
  const hints = items.filter(([a]) => a !== 'back').map(([a, l]) => hint(a, l, { side, button: false }));
  return `<div class="legend" data-side-legend="${side}">` +
    (buttons.length ? `<div class="legend-btns">${buttons.join('')}</div>` : '') +
    (hints.length ? `<div class="legend-hints">${hints.join('')}</div>` : '') + '</div>';
}

/** Alle Symbole auf der Seite passend zum bedienenden Gerät zeichnen */
export function paintGlyphs(root = document) {
  root.querySelectorAll('.glyph-slot').forEach((el) => {
    const dev = resolve(el.dataset.for);
    const html = glyphHtml(el.dataset.act, dev);
    if (el.innerHTML !== html) el.innerHTML = html;
  });
}

/** Symbol für einen beliebigen Controller-Knopf (Nummer nach Standard-Layout) */
export function buttonGlyph(device, idx) {
  const fam = family(device);
  if (fam === 'kb') return '';
  if (idx <= 3) { const [t, c] = FACES[fam][idx]; return `<span class="glyph face ${c}">${t}</span>`; }
  const names = {
    xbox: { 4: 'LB', 5: 'RB', 6: 'LT', 7: 'RT', 8: 'View', 9: '☰', 10: 'L3', 11: 'R3', 12: '↑', 13: '↓', 14: '←', 15: '→' },
    ps: { 4: 'L1', 5: 'R1', 6: 'L2', 7: 'R2', 8: 'SHARE', 9: 'OPTIONS', 10: 'L3', 11: 'R3', 12: '↑', 13: '↓', 14: '←', 15: '→' },
    switch: { 4: 'L', 5: 'R', 6: 'ZL', 7: 'ZR', 8: '−', 9: '+', 10: 'L3', 11: 'R3', 12: '↑', 13: '↓', 14: '←', 15: '→' },
  };
  return `<span class="glyph pill">${names[fam][idx] || '#' + idx}</span>`;
}
