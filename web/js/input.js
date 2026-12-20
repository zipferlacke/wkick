// Eingabe: Tastatur (2 Belegungen), Gamepads (Gamepad-API), später Touch.
// Liefert pro Gerät einen "Pad"-Zustand fürs Spiel und Navigations-Ereignisse fürs Menü.

export const ACTIONS = ['pass', 'shoot', 'lob', 'through', 'sprint', 'switch', 'finesse', 'skill'];
export const ACTION_LABELS = {
  up: 'Hoch', down: 'Runter', left: 'Links', right: 'Rechts',
  pass: 'Pass / Druck machen', shoot: 'Schuss / Grätsche', lob: 'Hoher Ball / Druck machen', through: 'Langer Ball / Torwart raus',
  sprint: 'Sprint', switch: 'Spielerwechsel', finesse: 'Mitspieler presst', skill: 'Dribbeln (Ball eng)', pause: 'Pause',
};

const DEFAULT_KEYS = {
  kb1: { up: 'KeyW', down: 'KeyS', left: 'KeyA', right: 'KeyD', pass: 'KeyJ', shoot: 'KeyK', lob: 'KeyL', through: 'KeyI',
         sprint: 'ShiftLeft', switch: 'KeyQ', finesse: 'KeyE', skill: 'KeyF', pause: 'Escape' },
  // Laptop-tauglich (kein Ziffernblock nötig); Ziffernblock geht zusätzlich (NUMPAD_ALT)
  kb2: { up: 'ArrowUp', down: 'ArrowDown', left: 'ArrowLeft', right: 'ArrowRight', pass: 'Period', shoot: 'Slash', lob: 'Semicolon',
         through: 'Quote', sprint: 'ShiftRight', switch: 'Comma', finesse: 'BracketLeft', skill: 'Backslash', pause: 'Backspace' },
};
// zusätzliche Tasten für Tastatur 2, falls ein Ziffernblock vorhanden ist
const NUMPAD_ALT = { Numpad1: 'pass', Numpad2: 'shoot', Numpad3: 'lob', Numpad5: 'through', Numpad0: 'sprint', Numpad4: 'switch', Numpad6: 'finesse', Numpad8: 'skill' };
// Profile für Controller (Knopf-Nummern nach Standard-Gamepad-Layout:
// 0 unten (A/✕), 1 rechts (B/○), 2 links (X/□), 3 oben (Y/△), 4 LB, 5 RB, 6 LT, 7 RT)
export const PAD_PROFILES = {
  // wie FIFA: A Pass, B Schuss, X Flanke / hoher Ball, Y Steilpass, LB Wechsel, RB Finesse, LT Dribbeln, RT Sprint
  standard: { name: 'FIFA Standard', map: { pass: 0, shoot: 1, lob: 2, through: 3, switch: 4, finesse: 5, skill: 6, sprint: 7 } },
  alternativ: { name: 'Alternativ (Schuss auf X)', map: { pass: 0, lob: 1, shoot: 2, through: 3, switch: 4, sprint: 5, skill: 6, finesse: 7 } },
  nintendo: { name: 'Nintendo-Anordnung (A rechts)', map: { pass: 1, lob: 0, shoot: 3, through: 2, switch: 4, finesse: 5, skill: 6, sprint: 7 } },
  custom: { name: 'Eigene Belegung', map: null },
};
const PAUSE_BUTTON = 9;
/** Schnellwechsel: annehmen bzw. Vorschlag anfordern / ablehnen */
export const QUICK_BUTTON = 8; // View / Share / −
export const QUICK_DECLINE_BUTTON = 11; // rechter Stick drücken (R3)
export const QUICK_KEYS = { kb1: { accept: 'Digit1', decline: 'Digit2' }, kb2: { accept: 'Enter', decline: 'BracketRight' } };
const loadPads = () => { try { return JSON.parse(localStorage.getItem('wkick.pads') || '{}'); } catch { return {}; } };

export const DEVICE_NAMES = { kb1: 'Tastatur 1 (WASD)', kb2: 'Tastatur 2 (Pfeile)' };

/** Kurzer Anzeigename eines Geräts */
export function deviceName(id, raw = '') {
  if (DEVICE_NAMES[id]) return DEVICE_NAMES[id];
  const n = Number(id.slice(2)) + 1;
  const kind = /xbox|xinput/i.test(raw) ? 'Xbox' : /054c|playstation|dualsense|dualshock/i.test(raw) ? 'PlayStation' : /nintendo|057e/i.test(raw) ? 'Switch' : '';
  return `Controller ${n}${kind ? ' (' + kind + ')' : ''}`;
}

/**
 * Controller auf die Standard-Belegung bringen (W3C „standard“: 0 A, 1 B, 2 X, 3 Y, 4 LB, 5 RB,
 * 6 LT, 7 RT, 8 Back, 9 Start, 10/11 Sticks, 12–15 Steuerkreuz, 16 Guide; Achsen 0/1 links, 2/3 rechts).
 * Meldet der Browser keine Standard-Zuordnung (Desktop-App unter Linux: WebKitGTK reicht die rohen
 * Linux-Werte durch), gilt die übliche Linux-Reihenfolge eines Xbox-Controllers: Achsen 0/1 links,
 * 2 LT, 3/4 rechts, 5 RT, 6/7 Steuerkreuz; Knöpfe 0 A, 1 B, 2 X, 3 Y, 4 LB, 5 RB, 6 Back, 7 Start,
 * 8 Guide, 9/10 Sticks. Sonst lagen die Trigger auf der „rechten Stick“-Achse (Ruhe −1) und das
 * Menü blätterte ständig nach links bzw. reagierte nicht auf den Stick.
 */
const LINUX_BTN = { 0: 0, 1: 1, 2: 2, 3: 3, 4: 4, 5: 5, 6: 8, 7: 9, 8: 16, 9: 10, 10: 11 };
export function stdPad(gp) {
  const on = (b) => !!b && (b.pressed || b.value > 0.5);
  if (gp.mapping === 'standard' || gp.axes.length < 6) {
    return { std: true, buttons: gp.buttons.map(on), axes: [gp.axes[0] || 0, gp.axes[1] || 0, gp.axes[2] || 0, gp.axes[3] || 0] };
  }
  const buttons = new Array(17).fill(false);
  gp.buttons.forEach((b, i) => { if (on(b) && LINUX_BTN[i] != null) buttons[LINUX_BTN[i]] = true; });
  // Trigger als Achse (−1 Ruhe … 1 gedrückt; manche melden 0 bis zur ersten Bewegung)
  if ((gp.axes[2] ?? -1) > 0.3) buttons[6] = true;
  if ((gp.axes[5] ?? -1) > 0.3) buttons[7] = true;
  // Steuerkreuz als Achsen 6/7
  if (gp.axes.length >= 8) {
    if (gp.axes[6] < -0.5) buttons[14] = true;
    if (gp.axes[6] > 0.5) buttons[15] = true;
    if (gp.axes[7] < -0.5) buttons[12] = true;
    if (gp.axes[7] > 0.5) buttons[13] = true;
  }
  return { std: false, buttons, axes: [gp.axes[0] || 0, gp.axes[1] || 0, gp.axes[3] || 0, gp.axes[4] || 0] };
}

class Device {
  constructor(id) {
    this.id = id;
    this.mv = [0, 0];
    this.aim = [0, 0];
    this.held = 0;
    this.presses = new Array(ACTIONS.length).fill(0);
    this.lastActive = 0;
    this.pausePressed = false;
  }
  toArray() {
    return [this.mv[0], this.mv[1], this.held, ...this.presses, this.aim[0], this.aim[1]];
  }
}

export class Input extends EventTarget {
  constructor() {
    super();
    this.keys = new Set();
    this.devices = new Map([['kb1', new Device('kb1')], ['kb2', new Device('kb2')]]);
    this.bindings = structuredClone(DEFAULT_KEYS);
    this.mode = 'menu'; // 'menu' | 'game'
    this.navRepeat = new Map();
    this.capture = null; // für Tastenbelegung
    this.virtual = false; // true = geteilter Bildschirm mit eigenen Cursorn (kein Browser-Fokus)
    this.lastKb = 'kb1';
    this.lastDevice = 'kb1';
    this.padCfg = loadPads(); // Gamepad-Name → { profile, custom }
    this.padCapture = null;
    try {
      const saved = JSON.parse(localStorage.getItem('wkick.keys') || 'null');
      if (saved) for (const k of ['kb1', 'kb2']) Object.assign(this.bindings[k], saved[k] || {});
    } catch { /* ignorieren */ }

    addEventListener('keydown', (e) => this.onKey(e, true));
    addEventListener('keyup', (e) => this.onKey(e, false));
    addEventListener('blur', () => this.keys.clear());
    addEventListener('gamepadconnected', (e) => this.emit('device', { id: `gp${e.gamepad.index}`, name: e.gamepad.id, connected: true }));
    addEventListener('gamepaddisconnected', (e) => {
      this.devices.delete(`gp${e.gamepad.index}`);
      this.emit('device', { id: `gp${e.gamepad.index}`, connected: false });
    });
  }

  emit(type, detail) { this.dispatchEvent(new CustomEvent(type, { detail })); }

  /** Profil eines Controllers (nach Gerätename gespeichert, damit es beim nächsten Mal wieder passt) */
  padProfile(id) {
    const name = this.devices.get(id)?.name || id;
    return this.padCfg[name] || { profile: 'standard', custom: { ...PAD_PROFILES.standard.map } };
  }
  setPadProfile(id, cfg) {
    const name = this.devices.get(id)?.name || id;
    this.padCfg[name] = { ...this.padProfile(id), ...cfg };
    localStorage.setItem('wkick.pads', JSON.stringify(this.padCfg));
    this.emit('bindings');
  }
  padMap(id) {
    const c = this.padProfile(id);
    return c.profile === 'custom' ? { ...PAD_PROFILES.standard.map, ...c.custom } : PAD_PROFILES[c.profile]?.map || PAD_PROFILES.standard.map;
  }
  /** Nächsten gedrückten Knopf eines Controllers abfangen (für eigene Belegung) */
  captureButton(id) {
    return new Promise((resolve) => { this.padCapture = { id, resolve, start: performance.now() }; });
  }

  saveBindings() { localStorage.setItem('wkick.keys', JSON.stringify(this.bindings)); this.emit('bindings'); }
  resetBindings() { this.bindings = structuredClone(DEFAULT_KEYS); this.saveBindings(); }

  /** Nächsten Tastendruck für eine Belegung abfangen */
  captureKey() {
    return new Promise((resolve) => { this.capture = resolve; });
  }

  typing() {
    const a = document.activeElement;
    return a && (a.tagName === 'TEXTAREA' || (a.tagName === 'INPUT' && !['checkbox', 'radio', 'range', 'button'].includes(a.type)));
  }

  onKey(e, down) {
    if (this.capture && down) {
      e.preventDefault();
      const c = this.capture; this.capture = null;
      c(e.code === 'Escape' ? null : e.code);
      return;
    }
    if (down) this.keys.add(e.code); else this.keys.delete(e.code);
    if (this.mode === 'game' && NUMPAD_ALT[e.code]) {
      e.preventDefault();
      const dev = this.devices.get('kb2');
      dev.lastActive = performance.now();
      if (down && !e.repeat) { const i = ACTIONS.indexOf(NUMPAD_ALT[e.code]); dev.presses[i] = (dev.presses[i] + 1) % 256; }
      return;
    }
    if (this.mode === 'game' && down && !e.repeat) {
      for (const [dev, q] of Object.entries(QUICK_KEYS)) {
        const kind = e.code === q.accept || (dev === 'kb2' && e.code === 'NumpadEnter') ? 'accept' : e.code === q.decline ? 'decline' : null;
        if (kind) { e.preventDefault(); this.emit('quick', { device: dev, kind }); return; }
      }
    }
    if (this.mode === 'game') {
      // im Spiel: Tasten nicht an den Browser weitergeben (Scrollen etc.)
      for (const id of ['kb1', 'kb2']) {
        const b = this.bindings[id];
        if (Object.values(b).includes(e.code)) {
          if (b.pause === e.code && down && !e.repeat) { e.preventDefault(); this.emit('pause', { device: id }); continue; }
          e.preventDefault();
          const dev = this.devices.get(id);
          dev.lastActive = performance.now();
          if (down && !e.repeat) {
            const i = ACTIONS.findIndex((a) => b[a] === e.code);
            if (i >= 0) dev.presses[i] = (dev.presses[i] + 1) % 256;
          }
        }
      }
      return;
    }
    // Menü-Navigation – jede Tastatur meldet sich als eigenes Gerät (kb1/kb2),
    // damit zwei Spieler gleichzeitig ihre Bildschirmhälfte bedienen können.
    if (!down) return;
    const typing = this.typing();
    let nav = null;
    let dev = null;
    for (const id of ['kb1', 'kb2']) {
      const b = this.bindings[id];
      const m = { [b.up]: 'up', [b.down]: 'down', [b.left]: 'left', [b.right]: 'right', [b.pass]: 'confirm', [b.lob]: 'back', [b.shoot]: 'x', [b.through]: 'y', [b.switch]: 'tabPrev', [b.finesse]: 'tabNext' };
      if (m[e.code]) { nav = m[e.code]; dev = id; break; }
    }
    if (!nav && NUMPAD_ALT[e.code]) {
      nav = { pass: 'confirm', lob: 'back', shoot: 'x', through: 'y', switch: 'tabPrev', finesse: 'tabNext' }[NUMPAD_ALT[e.code]] || null;
      if (nav) dev = 'kb2';
    }
    // Pfeile gehören zu Tastatur 2, Buchstaben nicht beim Tippen
    if (typing && dev && !e.code.startsWith('Arrow') && !e.code.startsWith('Numpad')) { nav = null; dev = null; }
    // allgemeine Tasten: gehören zur zuletzt benutzten Tastatur
    const generic = { Enter: 'confirm', NumpadEnter: 'confirm', Escape: 'back', Delete: 'x' };
    if (!typing) Object.assign(generic, { Space: 'confirm', Backspace: 'back' });
    if (!nav && generic[e.code]) { nav = generic[e.code]; dev = this.lastKb || 'kb1'; }
    if (typing && (nav === 'left' || nav === 'right')) nav = null; // Cursor im Textfeld
    if (e.repeat && !['up', 'down', 'left', 'right'].includes(nav)) return;
    if (!nav) return;
    const native = document.activeElement?.matches?.('button, a[href], summary, input[type=checkbox]') && !this.virtual;
    if (nav !== 'confirm' || (!typing && !native) || generic[e.code] === undefined) e.preventDefault();
    if (nav === 'confirm' && native && generic[e.code]) return; // Browser klickt selbst
    this.lastKb = dev;
    this.lastDevice = dev;
    this.devices.get(dev).lastActive = performance.now();
    this.emit('nav', { dir: nav, device: dev });
  }

  /** Einmal pro Frame aufrufen: Gamepads abfragen, Tastatur in Pads umrechnen. */
  poll() {
    const now = performance.now();
    for (const id of ['kb1', 'kb2']) {
      const d = this.devices.get(id);
      const b = this.bindings[id];
      const k = (c) => this.keys.has(c);
      let x = (k(b.right) ? 1 : 0) - (k(b.left) ? 1 : 0);
      let y = (k(b.up) ? 1 : 0) - (k(b.down) ? 1 : 0);
      if (x && y) { x *= Math.SQRT1_2; y *= Math.SQRT1_2; }
      d.mv = [x, y];
      d.held = 0;
      ACTIONS.forEach((a, i) => { if (k(b[a])) d.held |= 1 << i; });
      if (id === 'kb2') for (const [code, a] of Object.entries(NUMPAD_ALT)) if (k(code)) d.held |= 1 << ACTIONS.indexOf(a);
    }
    const pads = navigator.getGamepads ? navigator.getGamepads() : [];
    for (const gp of pads) {
      if (!gp) continue;
      const id = `gp${gp.index}`;
      let d = this.devices.get(id);
      if (!d) { d = new Device(id); d.name = gp.id; this.devices.set(id, d); this.emit('device', { id, name: gp.id, connected: true, listed: true }); }
      const sp = stdPad(gp);
      const btn = (i) => !!sp.buttons[i];
      // eigene Belegung: Knopf abfangen
      if (this.padCapture && this.padCapture.id === id) {
        const idx = sp.buttons.findIndex(Boolean);
        // erst alle Knöpfe loslassen (der Bestätigen-Knopf ist evtl. noch gedrückt)
        if (idx < 0) this.padCapture.armed = true;
        else if (this.padCapture.armed) { const c = this.padCapture; this.padCapture = null; c.resolve(idx); this.navRepeat.clear(); }
      }
      if (this.padCapture?.id === id) continue;
      // jeder neu gedrückte Knopf (roh, ohne Belegung): zum Anmelden und für den Controller-Test
      let raw = 0;
      gp.buttons.forEach((b, i) => { if (i < 31 && b && (b.pressed || b.value > 0.5)) raw |= 1 << i; });
      const fresh = raw & ~(d.raw || 0);
      d.raw = raw;
      if (fresh) for (let i = 0; i < 31; i++) if (fresh & (1 << i)) this.emit('padbutton', { device: id, button: i, mapping: gp.mapping, mode: this.mode });
      let x = sp.axes[0], y = -sp.axes[1];
      // rechter Stick: Zielrichtung für Pass/Schuss
      let ax = sp.axes[2], ay = -sp.axes[3];
      if (Math.hypot(ax, ay) < 0.25) { ax = 0; ay = 0; }
      d.aim = [ax, ay];
      const mag = Math.hypot(x, y);
      if (mag < 0.18) { x = 0; y = 0; } else { const s = Math.min(1, (mag - 0.18) / 0.72) / mag; x *= s; y *= s; }
      if (btn(14)) x = -1; if (btn(15)) x = 1; if (btn(12)) y = 1; if (btn(13)) y = -1;
      d.mv = [x, y];
      const prevHeld = d.held;
      d.held = 0;
      const map = this.padMap(id);
      ACTIONS.forEach((a, i) => {
        if (btn(map[a])) {
          d.held |= 1 << i;
          if (!(prevHeld & (1 << i))) d.presses[i] = (d.presses[i] + 1) % 256;
        }
      });
      const pause = btn(PAUSE_BUTTON);
      if (pause && !d.pausePressed && this.mode === 'game') this.emit('pause', { device: id });
      d.pausePressed = pause;
      // Schnellwechsel bestätigen: View / Share / − (Knopf 8)
      const quick = btn(QUICK_BUTTON);
      if (quick && !d.quickPressed && this.mode === 'game') this.emit('quick', { device: id, kind: 'accept' });
      d.quickPressed = quick;
      const dec = btn(QUICK_DECLINE_BUTTON);
      if (dec && !d.declinePressed && this.mode === 'game') this.emit('quick', { device: id, kind: 'decline' });
      d.declinePressed = dec;
      if (d.held || mag > 0.3) d.lastActive = now;
      if (this.mode === 'menu') this.gamepadNav(sp, id, x, y, btn, now);
    }
  }

  gamepadNav(sp, id, x, y, btn, now) {
    // rechter Stick blättert ebenfalls
    if (Math.abs(x) < 0.3 && Math.abs(y) < 0.3) {
      const rx = sp.axes[2], ry = -sp.axes[3];
      if (Math.hypot(rx, ry) > 0.6) { x = rx; y = ry; }
    }
    const dirs = { up: y > 0.6, down: y < -0.6, left: x < -0.6, right: x > 0.6, confirm: btn(0), back: btn(1), x: btn(2), y: btn(3), tabPrev: btn(4), tabNext: btn(5) };
    for (const [dir, on] of Object.entries(dirs)) {
      const key = id + dir;
      const st = this.navRepeat.get(key);
      if (on) {
        const repeatable = ['up', 'down', 'left', 'right'].includes(dir);
        if (!st) { this.navRepeat.set(key, now + 380); this.lastDevice = id; this.emit('nav', { dir, device: id }); }
        else if (repeatable && now > st) { this.navRepeat.set(key, now + 110); this.lastDevice = id; this.emit('nav', { dir, device: id }); }
      } else if (st) this.navRepeat.delete(key);
    }
  }

  /** Geräte, die es gibt (Tastaturen immer, Gamepads wenn verbunden) */
  list() {
    return [...this.devices.values()].map((d) => ({ id: d.id, name: deviceName(d.id, d.name), lastActive: d.lastActive }));
  }

  pad(id) {
    const d = this.devices.get(id);
    return d ? d.toArray() : null;
  }

  /** Mehrere Geräte zu einem Pad zusammenführen (Online: alle lokalen Geräte steuern denselben Spieler) */
  merged(ids) {
    const out = [0, 0, 0, ...new Array(ACTIONS.length).fill(0), 0, 0];
    for (const id of ids) {
      const a = this.pad(id);
      if (!a) continue;
      if (Math.hypot(a[0], a[1]) > Math.hypot(out[0], out[1])) { out[0] = a[0]; out[1] = a[1]; }
      out[2] |= a[2];
      for (let i = 0; i < ACTIONS.length; i++) out[3 + i] = (out[3 + i] + a[3 + i]) % 256;
      const ai = 3 + ACTIONS.length;
      if (Math.hypot(a[ai], a[ai + 1]) > Math.hypot(out[ai], out[ai + 1])) { out[ai] = a[ai]; out[ai + 1] = a[ai + 1]; }
    }
    return out;
  }
}

export const input = new Input();
