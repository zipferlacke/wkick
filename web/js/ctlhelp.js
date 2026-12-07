// Tastenhilfe am Spieler: zeigt neben jedem gesteuerten Spieler die Tasten so, wie sie auf dem Gerät liegen –
// Tastatur als echte Tastenanordnung (WASD-Pyramide usw.), Controller als Knopf-Raute mit Schultertasten.
// Beschriftung passt sich an: mit Ball (Pass, Schuss …) / gegen den Ball (Grätsche, Tackling …).
import { input, ACTIONS } from './input.js';
import { family, keyLabel, buttonGlyph } from './hints.js';
import { helpCfg } from './screens/controls.js';

const LABEL = {
  att: { pass: 'Pass', shoot: 'Schuss', lob: 'Flanke', through: 'Steil', sprint: 'Sprint', switch: 'Wechsel', finesse: 'Effet', skill: 'Trick' },
  sp: { pass: 'Pass/Wurf', shoot: 'Schuss', lob: 'Flanke', through: 'Steil', sprint: '–', switch: 'Rufen', finesse: 'Effet', skill: 'Ansicht' },
  def: { pass: 'Wechsel', shoot: 'Grätsche', lob: 'Tackling', through: 'Torwart raus', sprint: 'Sprint', switch: 'Wechsel', finesse: 'Pressing', skill: 'Trick' },
};
const ICON = { pass: 'sports_soccer', shoot: 'sports_score', lob: 'call_made', through: 'trending_up', sprint: 'speed', switch: 'swap_horiz', finesse: 'rotate_right', skill: 'auto_awesome', up: 'arrow_upward', down: 'arrow_downward', left: 'arrow_back', right: 'arrow_forward' };

// Physische Lage der Tasten (deutsche Tastatur, in Tastenbreiten): [Spalte, Reihe, Breite]
const KEYPOS = {
  Escape: [0, 0], Digit1: [1, 0], Digit2: [2, 0], Digit3: [3, 0], Digit4: [4, 0], Digit5: [5, 0], Digit6: [6, 0], Digit7: [7, 0], Digit8: [8, 0], Digit9: [9, 0], Digit0: [10, 0], Minus: [11, 0], Equal: [12, 0], Backspace: [13.5, 0, 2],
  Tab: [0.25, 1, 1.5], KeyQ: [1.5, 1], KeyW: [2.5, 1], KeyE: [3.5, 1], KeyR: [4.5, 1], KeyT: [5.5, 1], KeyY: [6.5, 1], KeyU: [7.5, 1], KeyI: [8.5, 1], KeyO: [9.5, 1], KeyP: [10.5, 1], BracketLeft: [11.5, 1], BracketRight: [12.5, 1],
  CapsLock: [0.4, 2, 1.75], KeyA: [1.75, 2], KeyS: [2.75, 2], KeyD: [3.75, 2], KeyF: [4.75, 2], KeyG: [5.75, 2], KeyH: [6.75, 2], KeyJ: [7.75, 2], KeyK: [8.75, 2], KeyL: [9.75, 2], Semicolon: [10.75, 2], Quote: [11.75, 2], Backslash: [12.75, 2], Enter: [13.9, 1.5, 1.3],
  ShiftLeft: [0.15, 3, 1.25], IntlBackslash: [1.25, 3], KeyZ: [2.25, 3], KeyX: [3.25, 3], KeyC: [4.25, 3], KeyV: [5.25, 3], KeyB: [6.25, 3], KeyN: [7.25, 3], KeyM: [8.25, 3], Comma: [9.25, 3], Period: [10.25, 3], Slash: [11.25, 3], ShiftRight: [12.6, 3, 2.2],
  ControlLeft: [0.25, 4, 1.5], AltLeft: [2, 4], Space: [5.6, 4, 5.5], AltRight: [9.3, 4], ControlRight: [12.8, 4, 1.5],
  ArrowUp: [15.2, 3], ArrowLeft: [14.2, 4], ArrowDown: [15.2, 4], ArrowRight: [16.2, 4],
  Numpad7: [17.6, 1], Numpad8: [18.6, 1], Numpad9: [19.6, 1], Numpad4: [17.6, 2], Numpad5: [18.6, 2], Numpad6: [19.6, 2], Numpad1: [17.6, 3], Numpad2: [18.6, 3], Numpad3: [19.6, 3], Numpad0: [17.6, 4, 2], NumpadDecimal: [19.6, 4],
};

let root = null;
let panel = null;
const boxes = new Map(); // slot → { el, key } (über dem Spieler)
const cards = new Map(); // slot → { el, key } (unten links)

export function mount() {
  root = document.getElementById('hud-ctl');
  panel = document.getElementById('hud-ctl-panel');
  boxes.clear();
  cards.clear();
}

/** kleine Tastenleiste über dem Spieler: nur Aktionen (oder alle) */
function chipsHtml(dev, mode, all) {
  const acts = all ? ['pass', 'shoot', 'lob', 'through', 'sprint', 'switch', 'finesse', 'skill'] : ['pass', 'shoot', 'lob', 'through'];
  const pad = family(dev) !== 'kb';
  const b = input.bindings[dev === 'kb2' ? 'kb2' : 'kb1'];
  const map = pad ? input.padMap(dev) : null;
  return acts.map((a) => {
    const g = pad ? buttonGlyph(dev, map[a]) : `<kbd class="glyph key">${keyLabel(b[a])}</kbd>`;
    return `<span class="ck-chip">${g}<small>${LABEL[mode][a]}</small></span>`;
  }).join('');
}

function kbHtml(dev, mode, compact) {
  const b = input.bindings[dev === 'kb2' ? 'kb2' : 'kb1'];
  const keys = [];
  for (const a of ['up', 'down', 'left', 'right', ...ACTIONS]) {
    const code = b[a];
    const p = KEYPOS[code];
    if (p) keys.push({ a, code, x: p[0], y: p[1], w: p[2] || 1 });
  }
  // nach Händen aufteilen: dort trennen, wo zwischen den Tasten eine Lücke von ≥ 2 Tasten ist
  const sorted = [...keys].sort((p, q) => p.x - q.x);
  const groups = [];
  for (const k of sorted) {
    const g = groups[groups.length - 1];
    if (g && k.x - Math.max(...g.map((q) => q.x + q.w)) < 1.6) g.push(k); else groups.push([k]);
  }
  const block = (list) => {
    if (!list.length) return '';
    const x0 = Math.min(...list.map((k) => k.x)), y0 = Math.min(...list.map((k) => k.y));
    const x1 = Math.max(...list.map((k) => k.x + k.w)), y1 = Math.max(...list.map((k) => k.y + 1));
    const u = compact ? 1.55 : 1.95; // rem je Taste
    return `<div class="ck-block" style="width:${(x1 - x0) * u}rem;height:${(y1 - y0) * u}rem">${list.map((k) => `
      <span class="ck-key ${k.a}" style="left:${(k.x - x0) * u}rem;top:${(k.y - y0) * u}rem;width:${k.w * u - 0.15}rem;height:${u - 0.15}rem">
        <b>${keyLabel(k.code)}</b>${compact ? '' : `<small>${['up', 'down', 'left', 'right'].includes(k.a) ? `<span class="msr">${ICON[k.a]}</span>` : LABEL[mode][k.a]}</small>`}</span>`).join('')}</div>`;
  };
  return `<div class="ck-kb">${groups.map(block).join('')}</div>`;
}

function padHtml(dev, mode, compact) {
  const map = input.padMap(dev);
  const byBtn = {};
  for (const [a, i] of Object.entries(map)) byBtn[i] = a;
  const lab = (i) => (byBtn[i] ? (compact ? '' : `<small>${LABEL[mode][byBtn[i]]}</small>`) : '');
  const face = (i, cls) => `<span class="ck-face ${cls}">${buttonGlyph(dev, i)}${lab(i)}</span>`;
  const sh = (i) => (byBtn[i] ? `<span class="ck-sh">${buttonGlyph(dev, i)}${lab(i)}</span>` : '');
  return `<div class="ck-pad">
    <div class="ck-shoulders">${sh(6)}${sh(4)}<i></i>${sh(5)}${sh(7)}</div>
    <div class="ck-diamond">${face(3, 'top')}${face(2, 'left')}${face(1, 'right')}${face(0, 'bottom')}</div>
    ${compact ? '' : '<div class="ck-sticks"><span><span class="glyph stick">L</span> Laufen</span><span><span class="glyph stick">R</span> Zielen</span></div>'}
  </div>`;
}

/** jedes Bild: list = engine.ctlScreen() (je 5 Werte), assigns = [{ slot, device }], possession = Team am Ball */
export function draw(list, assigns, possession, spTeam = null) {
  if (!root || !list) return;
  const seen = new Set();
  for (let i = 0; i + 4 < list.length; i += 5) {
    const slot = list[i], team = list[i + 1], x = list[i + 2], y = list[i + 3], vis = list[i + 4];
    const a = assigns.find((s) => s.slot === slot);
    if (!a || !a.device) continue;
    seen.add(slot);
    const cfg = helpCfg(a.device);
    const mode = spTeam === team ? 'sp' : possession == null || possession === team ? 'att' : 'def';
    const ver = `${a.device}|${mode}|${family(a.device)}|${JSON.stringify(input.bindings)}|${JSON.stringify(input.padMap(a.device))}`;
    // unten links: volle Belegung
    let c = cards.get(slot);
    if (!c) {
      c = { el: document.createElement('div'), key: '' };
      c.el.className = `ck-card slot${slot}`;
      panel?.append(c.el);
      cards.set(slot, c);
    }
    if (c.key !== ver) {
      c.key = ver;
      c.el.innerHTML = family(a.device) === 'kb' ? kbHtml(a.device, mode, false) : padHtml(a.device, mode, false);
    }
    c.el.hidden = cfg.panel === 'off';
    // über dem Spieler: kleine Aktionsleiste
    let bx = boxes.get(slot);
    if (!bx) {
      bx = { el: document.createElement('div'), key: '' };
      bx.el.className = `ck-above slot${slot}`;
      root.append(bx.el);
      boxes.set(slot, bx);
    }
    const k2 = ver + cfg.above;
    if (bx.key !== k2) {
      bx.key = k2;
      bx.el.innerHTML = chipsHtml(a.device, mode, cfg.above === 'all');
    }
    bx.el.hidden = !vis || cfg.above === 'off';
    if (!bx.el.hidden) {
      const w = bx.el.offsetWidth, h = bx.el.offsetHeight;
      const px = Math.max(4, Math.min(innerWidth - w - 4, x * innerWidth - w / 2));
      const py = Math.max(4, y * innerHeight - h - 6);
      bx.el.style.transform = `translate(${Math.round(px)}px, ${Math.round(py)}px)`;
    }
  }
  for (const [slot, bx] of boxes) if (!seen.has(slot)) bx.el.hidden = true;
  for (const [slot, c] of cards) if (!seen.has(slot)) c.el.hidden = true;
}
