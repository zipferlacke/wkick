// Geräusche komplett synthetisch (WebAudio): Pfiff, Schuss, Publikum, Regen.
let ctx = null;
let master = null;
let crowd = null;
let crowdGain = null;
let rainGain = null;
let volume = Number(localStorage.getItem('wkick.volume') ?? 0.7);

function ensure() {
  if (ctx) return ctx;
  ctx = new (window.AudioContext || window.webkitAudioContext)();
  master = ctx.createGain();
  master.gain.value = volume;
  master.connect(ctx.destination);
  return ctx;
}

export function setVolume(v) {
  volume = v;
  localStorage.setItem('wkick.volume', v);
  if (master) master.gain.value = v;
}
export const getVolume = () => volume;

/** Muss nach einer Nutzeraktion aufgerufen werden (Autoplay-Regeln) */
export function unlock() {
  ensure();
  if (ctx.state === 'suspended') ctx.resume();
}

function noiseBuffer(sec = 2) {
  const b = ctx.createBuffer(1, ctx.sampleRate * sec, ctx.sampleRate);
  const d = b.getChannelData(0);
  for (let i = 0; i < d.length; i++) d[i] = Math.random() * 2 - 1;
  return b;
}

export function whistle(kind = 'short') {
  if (!ctx) return;
  const pattern = { short: [0.25], long: [0.25, 0.25, 0.9], end: [0.3, 0.3, 1.2] }[kind] || [0.25];
  let t = ctx.currentTime;
  for (const len of pattern) {
    const o = ctx.createOscillator();
    const lfo = ctx.createOscillator();
    const lg = ctx.createGain();
    const g = ctx.createGain();
    o.frequency.value = 3100;
    lfo.frequency.value = 38;
    lg.gain.value = 140;
    lfo.connect(lg).connect(o.frequency);
    g.gain.setValueAtTime(0, t);
    g.gain.linearRampToValueAtTime(0.18, t + 0.02);
    g.gain.setValueAtTime(0.18, t + len - 0.04);
    g.gain.linearRampToValueAtTime(0, t + len);
    o.connect(g).connect(master);
    o.start(t); lfo.start(t); o.stop(t + len); lfo.stop(t + len);
    t += len + 0.12;
  }
}

export function kick(power = 0.5) {
  if (!ctx) return;
  const t = ctx.currentTime;
  const o = ctx.createOscillator();
  const g = ctx.createGain();
  o.type = 'sine';
  o.frequency.setValueAtTime(140 + power * 60, t);
  o.frequency.exponentialRampToValueAtTime(45, t + 0.12);
  g.gain.setValueAtTime(0.25 + power * 0.4, t);
  g.gain.exponentialRampToValueAtTime(0.001, t + 0.15);
  o.connect(g).connect(master);
  o.start(t); o.stop(t + 0.16);
  const n = ctx.createBufferSource();
  n.buffer = noiseBuffer(0.05);
  const f = ctx.createBiquadFilter();
  f.type = 'bandpass'; f.frequency.value = 1800;
  const ng = ctx.createGain();
  ng.gain.value = 0.15 * power;
  n.connect(f).connect(ng).connect(master);
  n.start(t);
}

export function thud(v = 0.3, freq = 400) {
  if (!ctx) return;
  const t = ctx.currentTime;
  const n = ctx.createBufferSource();
  n.buffer = noiseBuffer(0.12);
  const f = ctx.createBiquadFilter();
  f.type = 'lowpass'; f.frequency.value = freq;
  const g = ctx.createGain();
  g.gain.setValueAtTime(v, t);
  g.gain.exponentialRampToValueAtTime(0.001, t + 0.12);
  n.connect(f).connect(g).connect(master);
  n.start(t);
}

export function post() {
  if (!ctx) return;
  const t = ctx.currentTime;
  for (const fr of [620, 1240, 1870]) {
    const o = ctx.createOscillator();
    const g = ctx.createGain();
    o.frequency.value = fr;
    g.gain.setValueAtTime(0.12, t);
    g.gain.exponentialRampToValueAtTime(0.001, t + 0.6);
    o.connect(g).connect(master);
    o.start(t); o.stop(t + 0.6);
  }
}

/** Dauerhaftes Publikumsrauschen; level 0..1 */
export function crowdStart() {
  ensure();
  if (crowd) return;
  crowd = ctx.createBufferSource();
  crowd.buffer = noiseBuffer(4);
  crowd.loop = true;
  const f = ctx.createBiquadFilter();
  f.type = 'bandpass'; f.frequency.value = 700; f.Q.value = 0.5;
  crowdGain = ctx.createGain();
  crowdGain.gain.value = 0.05;
  crowd.connect(f).connect(crowdGain).connect(master);
  crowd.start();
  const rain = ctx.createBufferSource();
  rain.buffer = noiseBuffer(3);
  rain.loop = true;
  const rf = ctx.createBiquadFilter();
  rf.type = 'highpass'; rf.frequency.value = 3000;
  rainGain = ctx.createGain();
  rainGain.gain.value = 0;
  rain.connect(rf).connect(rainGain).connect(master);
  rain.start();
}

export function crowdLevel(level, rain = 0) {
  if (!crowdGain) return;
  const t = ctx.currentTime;
  crowdGain.gain.setTargetAtTime(0.04 + level * 0.22, t, 0.4);
  rainGain.gain.setTargetAtTime(rain * 0.08, t, 1.0);
}

export function cheer() {
  if (!crowdGain) return;
  const t = ctx.currentTime;
  crowdGain.gain.cancelScheduledValues(t);
  crowdGain.gain.setValueAtTime(0.5, t);
  crowdGain.gain.setTargetAtTime(0.1, t + 2.5, 1.2);
}

export function crowdStop() {
  try { crowd?.stop(); } catch { /* */ }
  crowd = null;
}
