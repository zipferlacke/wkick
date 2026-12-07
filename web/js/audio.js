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
  unlockAndPlay();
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

// ------------------------------------------------------------------ Musik
// Eigene Dateien haben Vorrang: in web/audio/music.json eintragen.
// Fehlen sie, spielt eine kleine synthetische Musik.
let musicVol = Number(localStorage.getItem('wkick.music') ?? 0.5);
let musicBus = null;
let track = null; // { name, stop() }
let wanted = null;
const files = {};

function bus() {
  ensure();
  if (!musicBus) {
    musicBus = ctx.createGain();
    musicBus.gain.value = musicVol;
    musicBus.connect(master);
  }
  return musicBus;
}

export function setMusicVolume(v) {
  musicVol = v;
  localStorage.setItem('wkick.music', v);
  if (musicBus) musicBus.gain.setTargetAtTime(v, ctx.currentTime, 0.05);
}
export const getMusicVolume = () => musicVol;

// web/audio/music.json: { "menu": "datei.ogg", "intro": "datei.mp3" } – leer = eingebaute Musik
let manifest = null;
async function loadFile(name) {
  if (name in files) return files[name];
  files[name] = null;
  try {
    manifest ??= await fetch('audio/music.json').then((r) => (r.ok ? r.json() : {})).catch(() => ({}));
    const f = manifest[name];
    if (f) files[name] = await ctx.decodeAudioData(await (await fetch(`audio/${f}`)).arrayBuffer());
  } catch (e) { console.warn('Musik', name, e); }
  return files[name];
}

const midi = (n) => 440 * 2 ** ((n - 69) / 12);

/** ein weicher Synth-Ton */
function note(dest, t, n, len, { type = 'sawtooth', vol = 0.06, cutoff = 1400, attack = 0.02, release = 0.25, detune = 7 } = {}) {
  const g = ctx.createGain();
  const f = ctx.createBiquadFilter();
  f.type = 'lowpass'; f.frequency.value = cutoff; f.Q.value = 0.7;
  g.gain.setValueAtTime(0, t);
  g.gain.linearRampToValueAtTime(vol, t + attack);
  g.gain.setValueAtTime(vol, t + Math.max(attack, len - release));
  g.gain.linearRampToValueAtTime(0, t + len);
  f.connect(g).connect(dest);
  for (const d of detune ? [-detune, detune] : [0]) {
    const o = ctx.createOscillator();
    o.type = type; o.frequency.value = midi(n); o.detune.value = d;
    o.connect(f); o.start(t); o.stop(t + len + 0.05);
  }
}

function drum(dest, t, kind) {
  if (kind === 'kick') {
    const o = ctx.createOscillator(), g = ctx.createGain();
    o.frequency.setValueAtTime(120, t); o.frequency.exponentialRampToValueAtTime(40, t + 0.15);
    g.gain.setValueAtTime(0.35, t); g.gain.exponentialRampToValueAtTime(0.001, t + 0.2);
    o.connect(g).connect(dest); o.start(t); o.stop(t + 0.22);
  } else {
    const n = ctx.createBufferSource(), f = ctx.createBiquadFilter(), g = ctx.createGain();
    n.buffer = noiseBuffer(0.1); f.type = 'highpass'; f.frequency.value = kind === 'hat' ? 7000 : 1500;
    g.gain.setValueAtTime(kind === 'hat' ? 0.04 : 0.12, t); g.gain.exponentialRampToValueAtTime(0.001, t + (kind === 'hat' ? 0.05 : 0.15));
    n.connect(f).connect(g).connect(dest); n.start(t);
  }
}

/** Menü: ruhiger Loop, 100 BPM, Am – F – C – G */
function synthMenu(dest) {
  const beat = 0.6;
  const chords = [[57, 60, 64], [53, 57, 60], [48, 52, 55], [55, 59, 62]];
  let next = ctx.currentTime + 0.1, bar = 0, alive = true;
  const sched = () => {
    if (!alive) return;
    while (next < ctx.currentTime + 0.5) {
      const c = chords[bar % 4];
      for (const n of c) note(dest, next, n, beat * 4, { vol: 0.025, cutoff: 900, attack: 0.4, release: 0.8 });
      note(dest, next, c[0] - 12, beat * 4, { type: 'triangle', vol: 0.08, cutoff: 500, detune: 0 });
      for (let i = 0; i < 8; i++) {
        const arp = [c[0], c[1], c[2], c[1] + 12, c[2], c[1], c[0] + 12, c[2]][i];
        note(dest, next + i * beat / 2, arp + 12, beat * 0.45, { type: 'square', vol: 0.012, cutoff: 2200, attack: 0.005, release: 0.2, detune: 0 });
        if (bar >= 2) drum(dest, next + i * beat / 2, 'hat');
      }
      if (bar >= 4) for (let i = 0; i < 4; i++) drum(dest, next + i * beat, i % 2 ? 'snare' : 'kick');
      next += beat * 4;
      bar++;
    }
  };
  sched();
  const id = setInterval(sched, 120);
  return () => { alive = false; clearInterval(id); };
}

/** Intro: Publikum schwillt an + Bläser-Fanfare (C – F – G – C), ca. 4 s */
function synthIntro(dest) {
  const t = ctx.currentTime + 0.05;
  const n = ctx.createBufferSource(), f = ctx.createBiquadFilter(), g = ctx.createGain();
  n.buffer = noiseBuffer(5); f.type = 'bandpass'; f.frequency.value = 800; f.Q.value = 0.4;
  g.gain.setValueAtTime(0.0, t); g.gain.linearRampToValueAtTime(0.25, t + 2.5); g.gain.linearRampToValueAtTime(0.0, t + 5);
  n.connect(f).connect(g).connect(dest); n.start(t);
  const brass = { type: 'sawtooth', vol: 0.05, cutoff: 1800, attack: 0.04, release: 0.15, detune: 9 };
  const seq = [[0, 0.35, [60, 64, 67]], [0.4, 0.35, [60, 64, 67]], [0.8, 0.6, [65, 69, 72]], [1.5, 0.6, [67, 71, 74]], [2.2, 1.8, [72, 76, 79, 84]]];
  for (const [o, len, ch] of seq) {
    for (const k of ch) note(dest, t + o, k, len, brass);
    note(dest, t + o, ch[0] - 24, len, { type: 'triangle', vol: 0.12, cutoff: 400, detune: 0 });
    drum(dest, t + o, 'kick');
  }
  for (let i = 0; i < 12; i++) drum(dest, t + 2.2 + i * 0.07, 'snare');
  return () => {};
}

function fadeOut(g, sec = 0.6) {
  const t = ctx.currentTime;
  g.gain.cancelScheduledValues(t);
  g.gain.setValueAtTime(g.gain.value, t);
  g.gain.linearRampToValueAtTime(0, t + sec);
}

/** Musik wechseln: 'menu', 'intro' oder null (aus). Startet automatisch, sobald Ton erlaubt ist. */
export async function music(name) {
  wanted = name;
  if (!ctx || ctx.state !== 'running') return; // wird nach unlock() nachgeholt
  if (track?.name === name) return;
  if (track) {
    const old = track; track = null;
    fadeOut(old.gain, 0.8);
    setTimeout(() => { old.stop(); old.gain.disconnect(); }, 900);
  }
  if (!name) return;
  const g = ctx.createGain();
  g.connect(bus());
  const me = { name, gain: g, stop: () => {} };
  track = me;
  const buf = await loadFile(name);
  if (track !== me) return;
  if (buf) {
    const s = ctx.createBufferSource();
    s.buffer = buf; s.loop = name === 'menu'; s.connect(g); s.start();
    me.stop = () => { try { s.stop(); } catch { /* */ } };
  } else {
    me.stop = name === 'menu' ? synthMenu(g) : synthIntro(g);
  }
}

/** Ton freischalten (Browser erlauben Ton erst nach einer Eingabe) und gewünschte Musik starten */
export async function unlockAndPlay() {
  ensure();
  if (ctx.state === 'suspended') { try { await ctx.resume(); } catch { /* */ } }
  if (ctx.state === 'running' && wanted && track?.name !== wanted) music(wanted);
}
