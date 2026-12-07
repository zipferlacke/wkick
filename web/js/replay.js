// Aufzeichnung für Wiederholungen: speichert die Spielzustände (30 pro Sekunde)
// der letzten Minuten und merkt sich Szenen (Tor, Pfosten, Parade, Elfmeter, Karte).
const FPS = 30;
const MAX = FPS * 180; // 3 Minuten Echtzeit

const buf = new Array(MAX);
let count = 0; // insgesamt aufgezeichnete Bilder
export const highlights = [];

export function reset() {
  count = 0;
  highlights.length = 0;
}

/** jedes Bild mit Zustand aufrufen (wird intern auf 30/s ausgedünnt) */
let toggle = false;
export function record(snap) {
  if (!snap || snap.length < 24) return;
  toggle = !toggle;
  if (!toggle) return;
  buf[count % MAX] = Float32Array.from(snap);
  count++;
}

const KINDS = {
  goal: ['sports_soccer', 'Tor'],
  post: ['vertical_align_top', 'Pfosten'],
  bar: ['vertical_align_top', 'Latte'],
  save: ['back_hand', 'Parade'],
  penalty: ['flag', 'Elfmeter'],
  card: ['style', 'Karte'],
  chance: ['bolt', 'Torchance'],
};

/** Ereignis aus der Engine → evtl. Highlight merken */
export function onEvent(e, minute) {
  let kind = null, text = '';
  if (e.t === 'goal') { kind = 'goal'; text = `${e.scorer}${e.own_goal ? ' (Eigentor)' : ''}`; }
  else if (e.t === 'post' || e.t === 'bar') { kind = e.t; text = 'Aluminium!'; }
  else if (e.t === 'save') { kind = 'save'; text = e.keeper; }
  else if (e.t === 'foul' && e.penalty) { kind = 'penalty'; text = `Foul von ${e.player}`; }
  else if (e.t === 'card' && e.color !== 'yellow') { kind = 'card'; text = `${e.color === 'red' ? 'Rot' : 'Gelb-Rot'}: ${e.player}`; }
  if (!kind) return;
  // dieselbe Szene nicht doppelt (z. B. Pfosten + Tor)
  const last = highlights[highlights.length - 1];
  if (last && count - last.frame < FPS * 3) {
    if (kind === 'goal') { last.kind = 'goal'; last.text = text; last.icon = KINDS.goal[0]; last.label = KINDS.goal[1]; }
    return;
  }
  highlights.push({ frame: count, kind, text, minute, icon: KINDS[kind][0], label: KINDS[kind][1] });
}

/** Bilder einer Szene: 6 s davor bis 3 s danach (soweit noch gespeichert) */
export function clip(h) {
  const from = Math.max(count - MAX + 1, h.frame - FPS * 6, 0);
  const to = Math.min(count - 1, h.frame + FPS * 3);
  const out = [];
  for (let i = from; i <= to; i++) out.push(buf[i % MAX]);
  return out;
}

/** noch im Speicher? */
export const available = (h) => h.frame > count - MAX + FPS * 2;
export const fps = FPS;
