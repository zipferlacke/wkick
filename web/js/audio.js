// Geräusche komplett synthetisch (WebAudio): Pfiff, Schuss, Publikum, Regen.
let ctx = null;
let master = null;
let crowd = null;
let crowdGain = null;
let crowdFilter = null;
let rainGain = null;
let volume = Number(localStorage.getItem('wkick.volume') ?? 0.7);

function ensure() {
  if (ctx) return ctx;
  ctx = new (window.AudioContext || window.webkitAudioContext)();
  master = ctx.createGain();
  master.gain.value = volume;
  master.connect(ctx.destination);
  // Ton wird (wieder) erlaubt – z. B. nach der ersten Eingabe oder wenn das Fenster zurückkommt:
  // gewünschte Musik nachholen
  ctx.onstatechange = () => { if (ctx.state === 'running' && wanted && track?.name !== wanted) music(wanted); };
  // Wächter: Musik soll laufen, Ton ist aber angehalten (Fenster war im Hintergrund, Autoplay) → erneut versuchen
  setInterval(() => {
    if (!wanted) return;
    if (ctx.state !== 'running') ctx.resume().catch(() => {});
    else if (track?.name !== wanted) music(wanted);
  }, 2000);
  return ctx;
}

/** WebAudio-Kontext und Hauptregler (für die Kommentator-Stimme) */
export function context() {
  ensure();
  return { ctx, master };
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
/** Publikum (synthetisch, Rauschen) – Standard aus: klang als Dauerrauschen schlecht */
const crowdOn = () => localStorage.getItem('wkick.crowd') === 'on';
export const crowdEnabled = crowdOn;
export function setCrowd(on) {
  localStorage.setItem('wkick.crowd', on ? 'on' : 'off');
  if (!on) crowdStop();
}

export function crowdStart() {
  ensure();
  if (crowd) return;
  if (!crowdOn()) return;
  crowd = ctx.createBufferSource();
  crowd.buffer = noiseBuffer(4);
  crowd.loop = true;
  const f = ctx.createBiquadFilter();
  f.type = 'bandpass'; f.frequency.value = 700; f.Q.value = 0.5;
  crowdGain = ctx.createGain();
  crowdGain.gain.value = 0.05;
  crowdFilter = f;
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

/** Stimmung 0..1: leise Phasen dumpf und ruhig, Torgefahr laut und hell (aufgeregtes Publikum) */
export function crowdLevel(level, rain = 0) {
  if (!crowdGain) return;
  const t = ctx.currentTime;
  const l = Math.max(0, Math.min(1, level));
  crowdGain.gain.setTargetAtTime(0.025 + Math.pow(l, 1.3) * 0.3, t, 0.35);
  if (crowdFilter?.frequency) crowdFilter.frequency.setTargetAtTime(450 + l * 1500, t, 0.5);
  rainGain.gain.setTargetAtTime(rain * 0.08, t, 1.0);
}

export function cheer() {
  if (!crowdOn()) return;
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
  g.gain.setValueAtTime(0, ctx.currentTime);
  g.gain.linearRampToValueAtTime(1, ctx.currentTime + 1.5); // sanft einblenden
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

// ------------------------------------------------------------------ Erkennungsmelodie
// „WKick-Jingle“: A – D – E – A↑ über G → D (IV → I, Aufbruch), Hall, Glitzern am Schluss.
// Zeitpunkte (s) für die Animation:
export const JINGLE = { notes: [0, 0.16, 0.32, 0.58], hit: 0.58, resolve: 1.45, end: 3.4 };

function reverb(c, sec = 2.6) {
  const conv = c.createConvolver();
  const len = Math.floor(c.sampleRate * sec);
  const b = c.createBuffer(2, len, c.sampleRate);
  for (let ch = 0; ch < 2; ch++) {
    const d = b.getChannelData(ch);
    for (let i = 0; i < len; i++) d[i] = (Math.random() * 2 - 1) * (1 - i / len) ** 2.6;
  }
  conv.buffer = b;
  return conv;
}

/** Melodie in ein beliebiges Ziel spielen (auch OfflineAudioContext). t0 = Startzeit. */
export function renderJingle(c, out, t0) {
  const dry = c.createGain(); dry.gain.value = 0.8; dry.connect(out);
  const rv = reverb(c); const wet = c.createGain(); wet.gain.value = 0.45;
  rv.connect(wet).connect(out);
  const send = (node) => { node.connect(dry); node.connect(rv); };
  const hz = (n) => 440 * 2 ** ((n - 69) / 12);

  const tone = (t, n, len, { type = 'sawtooth', vol = 0.05, cutoff = 2000, attack = 0.02, release = 0.3, detune = 8, sweep = 0 } = {}) => {
    const g = c.createGain(), f = c.createBiquadFilter();
    f.type = 'lowpass'; f.frequency.setValueAtTime(cutoff, t); f.Q.value = 0.8;
    if (sweep) f.frequency.linearRampToValueAtTime(cutoff + sweep, t + len);
    g.gain.setValueAtTime(0, t);
    g.gain.linearRampToValueAtTime(vol, t + attack);
    g.gain.setValueAtTime(vol, t + Math.max(attack, len - release));
    g.gain.linearRampToValueAtTime(0, t + len);
    f.connect(g); send(g);
    for (const d of detune ? [-detune, 0, detune] : [0]) {
      const o = c.createOscillator(); o.type = type; o.frequency.value = hz(n); o.detune.value = d;
      o.connect(f); o.start(t); o.stop(t + len + 0.05);
    }
  };
  // Glocke: Sinus + Oberton, kurz angeschlagen
  const bell = (t, n, vol = 0.12, len = 1.2) => {
    for (const [mul, v] of [[1, 1], [2, 0.35], [3.01, 0.15]]) {
      const o = c.createOscillator(), g = c.createGain();
      o.frequency.value = hz(n) * mul;
      g.gain.setValueAtTime(0, t); g.gain.linearRampToValueAtTime(vol * v, t + 0.005);
      g.gain.exponentialRampToValueAtTime(0.0001, t + len / mul);
      o.connect(g); send(g); o.start(t); o.stop(t + len);
    }
  };
  const noise = (sec) => {
    const b = c.createBuffer(1, Math.floor(c.sampleRate * sec), c.sampleRate);
    const d = b.getChannelData(0); for (let i = 0; i < d.length; i++) d[i] = Math.random() * 2 - 1;
    const s = c.createBufferSource(); s.buffer = b; return s;
  };
  const boom = (t, vol = 0.7, f0 = 90) => {
    const o = c.createOscillator(), g = c.createGain();
    o.frequency.setValueAtTime(f0, t); o.frequency.exponentialRampToValueAtTime(32, t + 0.6);
    g.gain.setValueAtTime(vol, t); g.gain.exponentialRampToValueAtTime(0.001, t + 0.9);
    o.connect(g); send(g); o.start(t); o.stop(t + 1);
    const n = noise(0.4), f = c.createBiquadFilter(), ng = c.createGain();
    f.type = 'lowpass'; f.frequency.value = 900;
    ng.gain.setValueAtTime(0.25 * vol, t); ng.gain.exponentialRampToValueAtTime(0.001, t + 0.35);
    n.connect(f).connect(ng); send(ng); n.start(t);
  };

  // Anlauf: aufsteigendes Rauschen
  { const n = noise(0.7), f = c.createBiquadFilter(), g = c.createGain();
    f.type = 'bandpass'; f.Q.value = 1.2; f.frequency.setValueAtTime(300, t0 - 0.05); f.frequency.exponentialRampToValueAtTime(6000, t0 + 0.55);
    g.gain.setValueAtTime(0, t0 - 0.05); g.gain.linearRampToValueAtTime(0.12, t0 + 0.5); g.gain.linearRampToValueAtTime(0, t0 + 0.6);
    n.connect(f).connect(g); send(g); n.start(t0 - 0.05); }

  // Melodie A4 – D5 – E5 – A5
  const lead = { type: 'sawtooth', vol: 0.035, cutoff: 2600, attack: 0.01, release: 0.08, detune: 6 };
  const mel = [[69, 0.15], [74, 0.15], [76, 0.24]];
  JINGLE.notes.slice(0, 3).forEach((o, i) => { tone(t0 + o, mel[i][0], mel[i][1], lead); bell(t0 + o, mel[i][0] + 12, 0.07, 0.8); });
  const th = t0 + JINGLE.hit, tr = t0 + JINGLE.resolve, te = t0 + JINGLE.end;
  // Spitzenton A5 lange gehalten, öffnet sich
  tone(th, 81, te - th - 0.3, { ...lead, vol: 0.045, release: 1.2, cutoff: 1800, sweep: 2500 });
  bell(th, 93, 0.09, 2.2);
  boom(th, 0.8);
  // Akkorde: G (add9) → D
  const pad = { type: 'sawtooth', vol: 0.022, cutoff: 1400, attack: 0.08, release: 0.9, detune: 10, sweep: 900 };
  for (const n of [55, 59, 62, 69]) tone(th, n, tr - th + 0.15, pad);
  tone(th, 43, tr - th + 0.1, { type: 'triangle', vol: 0.16, cutoff: 600, detune: 0 });
  for (const n of [50, 54, 57, 62, 66]) tone(tr, n, te - tr, { ...pad, vol: 0.026, release: 1.4 });
  tone(tr, 38, te - tr, { type: 'triangle', vol: 0.2, cutoff: 500, detune: 0, release: 1.3 });
  boom(tr, 0.55, 70);
  // Glitzern: D6 F#6 A6 D7
  [86, 90, 93, 98].forEach((n, i) => bell(tr + 0.08 + i * 0.07, n, 0.05, 1.4));
  // Becken
  { const n = noise(2.2), f = c.createBiquadFilter(), g = c.createGain();
    f.type = 'highpass'; f.frequency.value = 5000;
    g.gain.setValueAtTime(0.08, th); g.gain.exponentialRampToValueAtTime(0.001, th + 2.1);
    n.connect(f).connect(g); send(g); n.start(th); }
}

/** Erkennungsmelodie abspielen (eigene Datei in music.json → "splash" hat Vorrang) */
export async function jingle() {
  ensure();
  if (ctx.state !== 'running') return false;
  const g = ctx.createGain();
  g.connect(bus());
  const buf = await loadFile('splash');
  if (buf) { const s = ctx.createBufferSource(); s.buffer = buf; s.connect(g); s.start(); }
  else renderJingle(ctx, g, ctx.currentTime + 0.12);
  return true;
}

/** Läuft der Ton schon (oder braucht der Browser erst eine Eingabe)? */
export async function canPlay() {
  ensure();
  if (ctx.state === 'suspended') { try { await Promise.race([ctx.resume(), new Promise((r) => setTimeout(r, 300))]); } catch { /* */ } }
  return ctx.state === 'running';
}

// ------------------------------------------------------------------ Publikum: Reaktionen
// Synthetisch: Raunen („Ooh“), Pfiffe/Buhrufe, Applaus, Gesänge (Chor mit Klatschen).

function crowdBus() {
  ensure();
  return master;
}

/** Chorstimmen auf einem Vokal (Formantfilter) – Grundlage für Ooh, Buh und Gesänge */
function chorus(t, notes, len, { vowel = 'o', vol = 0.06, attack = 0.25, release = 0.6, voices = 14 } = {}) {
  const F = { o: [450, 800], u: [320, 750], a: [750, 1150], e: [500, 1750] }[vowel];
  const g = ctx.createGain();
  g.gain.setValueAtTime(0, t);
  g.gain.linearRampToValueAtTime(vol, t + attack);
  g.gain.setValueAtTime(vol, t + Math.max(attack, len - release));
  g.gain.linearRampToValueAtTime(0, t + len);
  const f1 = ctx.createBiquadFilter(); f1.type = 'bandpass'; f1.frequency.value = F[0]; f1.Q.value = 4;
  const f2 = ctx.createBiquadFilter(); f2.type = 'bandpass'; f2.frequency.value = F[1]; f2.Q.value = 5;
  const mix = ctx.createGain(); mix.gain.value = 1;
  f1.connect(g); f2.connect(g); g.connect(crowdBus());
  for (let v = 0; v < voices; v++) {
    const o = ctx.createOscillator();
    o.type = 'sawtooth';
    const det = (Math.random() - 0.5) * 40;
    const jitter = Math.random() * 0.06;
    notes.forEach(([nt, at]) => o.frequency.setValueAtTime(440 * 2 ** ((nt - 69) / 12) * (v % 3 === 0 ? 0.5 : 1), t + at + jitter));
    o.detune.value = det;
    const vg = ctx.createGain(); vg.gain.value = 1 / voices;
    o.connect(vg); vg.connect(f1); vg.connect(f2);
    o.start(t); o.stop(t + len + 0.1);
  }
}

/** Raunen bei Chancen (stärker = lauter, steigend bei Schuss, fallend bei Parade/Pfosten) */
export function ooh(strength = 1, rising = false) {
  if (!crowdOn()) return;
  if (!crowdGain) return;
  const t = ctx.currentTime;
  const n = rising ? [[57, 0], [60, 0.5]] : [[60, 0], [55, 0.6]];
  chorus(t, n, 1.6, { vowel: 'o', vol: 0.05 * strength, attack: rising ? 0.6 : 0.15, release: 0.8, voices: 18 });
}

/** Pfiffe und Buhrufe (Foul der Gäste, Karte, Schiedsrichter) */
export function boo(strength = 1) {
  if (!crowdOn()) return;
  if (!crowdGain) return;
  const t = ctx.currentTime;
  chorus(t, [[48, 0], [46, 0.9]], 2.2, { vowel: 'u', vol: 0.05 * strength, attack: 0.3, release: 1, voices: 16 });
  // Trillerpfeifen
  for (let k = 0; k < 10 * strength; k++) {
    const o = ctx.createOscillator(), g = ctx.createGain();
    const st = t + Math.random() * 1.5;
    o.frequency.setValueAtTime(2600 + Math.random() * 900, st);
    o.frequency.linearRampToValueAtTime(2400 + Math.random() * 600, st + 0.4);
    g.gain.setValueAtTime(0, st); g.gain.linearRampToValueAtTime(0.008, st + 0.03); g.gain.linearRampToValueAtTime(0, st + 0.35 + Math.random() * 0.4);
    o.connect(g).connect(crowdBus()); o.start(st); o.stop(st + 1);
  }
}

/** Applaus: viele kurze Klatscher */
export function applause(sec = 3, strength = 1) {
  if (!crowdOn()) return;
  if (!crowdGain) return;
  const t = ctx.currentTime;
  const buf = noiseBuffer(0.03);
  const count = Math.floor(sec * 90 * strength);
  for (let k = 0; k < count; k++) {
    const st = t + Math.random() * sec * (Math.random() < 0.7 ? 0.6 : 1);
    const s = ctx.createBufferSource(), f = ctx.createBiquadFilter(), g = ctx.createGain();
    s.buffer = buf; f.type = 'bandpass'; f.frequency.value = 900 + Math.random() * 1800; f.Q.value = 1.2;
    g.gain.value = 0.02 + Math.random() * 0.03;
    s.connect(f).connect(g).connect(crowdBus()); s.start(st);
  }
}

/** Fangesang mit Klatschen (z. B. nach Toren oder zwischendurch) */
const CHANTS = [
  // „Oh-oh-oh-oh“-Gesang
  [[62, 0], [62, 0.45], [64, 0.9], [62, 1.35], [59, 1.8], [62, 2.7], [62, 3.15], [64, 3.6], [66, 4.05], [64, 4.5]],
  // „Na-na-na“ steigend
  [[57, 0], [59, 0.5], [61, 1.0], [62, 1.5], [62, 2.25], [61, 2.75], [59, 3.25], [57, 3.75]],
  // langsamer Hymnen-Gesang
  [[55, 0], [59, 0.9], [62, 1.8], [64, 2.7], [62, 3.6], [59, 4.5]],
];
let chanting = 0;
export function chant(strength = 1) {
  if (!crowdOn()) return;
  if (!crowdGain) return;
  const t = ctx.currentTime;
  if (t < chanting) return;
  const c = CHANTS[Math.floor(Math.random() * CHANTS.length)];
  const len = c[c.length - 1][1] + 1.2;
  chanting = t + len + 6;
  chorus(t, c, len, { vowel: Math.random() < 0.5 ? 'o' : 'a', vol: 0.035 * strength, attack: 0.4, release: 1, voices: 22 });
  // Klatschen im Takt
  const buf = noiseBuffer(0.05);
  for (let b = 0; b < len / 0.45; b++) {
    for (let k = 0; k < 6; k++) {
      const st = t + b * 0.45 + Math.random() * 0.03;
      const s = ctx.createBufferSource(), f = ctx.createBiquadFilter(), g = ctx.createGain();
      s.buffer = buf; f.type = 'bandpass'; f.frequency.value = 1200 + Math.random() * 800;
      g.gain.value = 0.02 * strength;
      s.connect(f).connect(g).connect(crowdBus()); s.start(st);
    }
  }
}
