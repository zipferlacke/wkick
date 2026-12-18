// Kommentator-Stimme: Piper (Desktop-App, eigener Prozess, Wiedergabe über WebAudio – ruckelt nicht,
// auch wenn das Spiel die CPU auslastet) oder die System-Sprachausgabe (Web Speech) als Ersatz.
import * as audio from './audio.js';

const tauri = () => window.__TAURI_INTERNALS__?.invoke;
let piper = null; // { voice } wenn verfügbar
let checked = false;
let current = null; // { src, gain, prio, done }
let serial = 0;

/** einmal nachsehen, ob die Desktop-App Piper gefunden hat */
export async function init() {
  if (checked) return piper;
  checked = true;
  const inv = tauri();
  if (!inv) return null;
  try {
    const i = await inv('tts_info');
    piper = i?.available ? { voice: i.voice, hint: '' } : { voice: null, hint: i?.hint || '' };
  } catch { piper = null; }
  return piper;
}
export const piperVoice = () => piper?.voice || null;
export const piperHint = () => piper?.hint || '';

/** Satz mit Piper sprechen. Liefert false, wenn Piper nicht geht (dann Web Speech nehmen). */
export async function speakPiper(text, { prio = 1, rate = 1, volume = 0.9, stale = 3, onStart, onEnd } = {}) {
  const inv = tauri();
  if (!inv || !piper?.voice) return false;
  const my = ++serial;
  const asked = performance.now() / 1000;
  let buf;
  try {
    const r = await inv('tts_say', { text });
    buf = r instanceof ArrayBuffer ? r : new Uint8Array(r).buffer;
  } catch (e) {
    console.warn('Piper:', e);
    return false;
  }
  // inzwischen schon ein neuerer/wichtigerer Satz, oder zu spät für eine Nebenbemerkung
  if (my !== serial) { onEnd?.(); return true; }
  if (performance.now() / 1000 - asked > stale && prio <= 1) { onEnd?.(); return true; }
  const { ctx, master } = audio.context();
  let data;
  try { data = await ctx.decodeAudioData(buf); } catch { return false; }
  stopNow();
  const src = ctx.createBufferSource();
  src.buffer = data;
  src.playbackRate.value = rate;
  const gain = ctx.createGain();
  gain.gain.value = volume;
  src.connect(gain).connect(master);
  const me = { src, gain, prio };
  current = me;
  src.onended = () => { if (current === me) current = null; onEnd?.(); };
  src.start();
  onStart?.();
  return true;
}

export const busy = () => !!current;

/** laufenden Satz kurz ausblenden (statt hart abzuschneiden) */
export function stopNow() {
  if (!current) return;
  const { ctx } = audio.context();
  const c = current;
  current = null;
  try {
    c.gain.gain.setTargetAtTime(0, ctx.currentTime, 0.04);
    c.src.stop(ctx.currentTime + 0.15);
  } catch { /* */ }
}

/** neuen Auftrag vormerken – ältere, noch nicht fertig erzeugte Sätze verfallen */
export function invalidate() { serial++; }

export function pause(p) {
  if (p) { invalidate(); stopNow(); }
}
