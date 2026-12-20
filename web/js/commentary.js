// Kommentator: erzeugt aus den Spielereignissen deutsche Sätze (mit Abwechslung und Spielstand-Bezug),
// dazu Hintergrundwissen zu Vereinen und Spielern (facts.js) in ruhigen Phasen. Gesprochen wird mit
// Piper (Desktop-App, natürliche Stimme, ruckelfrei über WebAudio) oder der System-Sprachausgabe
// (Web Speech API). Untertitel zusätzlich im HUD.
import { settings, saveSettings } from './state.js';
import * as voice from './voice.js';
import * as facts from './facts.js';

let teams = ['Heim', 'Gast'];
let score = [0, 0];
let goals = new Map(); // Torschütze → Anzahl
let minute = 0;
let lastTalk = 0;
let speaking = null; // { prio }
let sub = null;
let fillerAt = 0;
let poss = [0, 0];
let weather = null;
let started = false;
let fx = { intro: [], idle: [], player: new Map() };
let used = new Set();
let after = []; // Sätze, die direkt nach dem laufenden kommen (Zusatzinfo zu einer Szene)
const utterances = new Set(); // Web Speech: Referenzen halten (sonst kommt onend manchmal nie)
voice.init();

const pick = (arr) => arr[Math.floor(Math.random() * arr.length)];
const now = () => performance.now() / 1000;
const zahl = (n) => ['null', 'eins', 'zwei', 'drei', 'vier', 'fünf', 'sechs', 'sieben', 'acht', 'neun', 'zehn'][n] ?? String(n);
const stand = () => `${score[0]} zu ${score[1]}`;
const famName = (n = '') => n.split(' ').slice(-1)[0];

export const enabled = () => settings.commentary !== 'off';

// ------------------------------------------------------------------ Stimme

/**
 * Zwei Kommentatoren: „lead“ beschreibt das Spiel (Pässe, Schüsse, Tore, Fouls), „co“ ist die
 * Expertin bzw. der Experte (Hintergrund, Saison, Anekdoten, Einordnung). Piper-Stimmen (deutsch):
 * thorsten (m, hohe Qualität), kerstin (w), karlsson (m), ramona (w).
 */
export const DUOS = {
  mf: { label: 'Mann & Frau', lead: 'de_DE-thorsten-high', co: 'de_DE-kerstin-medium' },
  mm: { label: 'Zwei Männer', lead: 'de_DE-thorsten-high', co: 'de_DE-karlsson-low' },
  ff: { label: 'Zwei Frauen', lead: 'de_DE-kerstin-medium', co: 'de_DE-ramona-low' },
};
export const duo = () => DUOS[settings.commentaryDuo] || DUOS.mf;
/** Stimmen, die für die gewählten Kommentatoren noch fehlen */
export function missingVoices(d = duo()) {
  const have = voice.piperVoices();
  return [d.lead, d.co].filter((v, i, a) => a.indexOf(v) === i && !have.includes(v));
}
/** Piper-Stimme für die Rolle (fehlt sie, eine vorhandene – zur Not dieselbe für beide) */
function piperFor(role) {
  const d = duo();
  const have = voice.piperVoices();
  const want = role === 'co' ? d.co : d.lead;
  if (have.includes(want)) return want;
  const other = have.find((v) => v !== (role === 'co' ? d.lead : d.co));
  return other || have[0] || null;
}
export const canInstall = () => voice.canInstall();
export async function installVoices(onProgress, voices = missingVoices()) {
  await voice.install(voices.length ? voices : [duo().lead, duo().co], onProgress);
}

function voices() {
  try { return speechSynthesis.getVoices().filter((v) => /^de/i.test(v.lang)); } catch { return []; }
}
export function voiceList() {
  const pv = voice.piperVoice();
  return [...(pv ? [`Piper: ${pv}`] : []), ...voices().map((v) => v.name)];
}
/** Piper benutzen? (automatisch, wenn die Desktop-App es gefunden hat) */
const usePiper = () => !!voice.piperVoice() && (!settings.commentaryVoice || settings.commentaryVoice.startsWith('Piper'));
export const piperHint = () => voice.piperHint();
export const piperVoices = () => voice.piperVoices();
/** wartet, bis klar ist, ob natürliche Stimmen da sind */
export const ready = () => voice.init();
export const speechAvailable = () => typeof speechSynthesis !== 'undefined' || !!voice.piperVoice();

function voice_() {
  const vs = voices();
  return vs.find((v) => v.name === settings.commentaryVoice)
    || vs.find((v) => /natural|neural|online|google|premium|enhanced/i.test(v.name))
    || vs[0] || null;
}

function say(text, prio = 1, mood = 'normal', role = 'lead') {
  if (!enabled() || !text) return false;
  const t = now();
  // nicht dazwischenreden – außer Wichtigeres (Tor, Elfmeter)
  if (speaking && speaking.prio >= prio && t - speaking.t < 8) return false;
  if (prio <= 1 && t - lastTalk < 3.5) return false;
  lastTalk = t;
  if (prio >= 2) after = after.filter((x) => x.prio >= 2);
  const me = { prio, t, text };
  const done = () => { if (speaking === me) { speaking = null; lastTalk = now(); } };
  speaking = me;
  if (settings.commentary === 'text' || (!speechAvailable())) {
    subtitle(text);
    setTimeout(done, 1200 + text.length * 55);
    return true;
  }
  const rate = mood === 'goal' ? 1.12 : mood === 'hot' ? 1.06 : 1.0;
  const volume = Number(settings.commentaryVolume ?? 0.9);
  if (usePiper()) {
    voice.invalidate();
    voice.speakPiper(text, { prio, rate, volume, voice: piperFor(role), onStart: () => subtitle(text), onEnd: done }).then((ok) => {
      if (!ok && speaking === me) webSpeech(text, mood, me, done, role);
    });
    return true;
  }
  webSpeech(text, mood, me, done, role);
  return true;
}

function webSpeech(text, mood, me, done, role = 'lead') {
  subtitle(text);
  if (typeof speechSynthesis === 'undefined') { setTimeout(done, 1200 + text.length * 55); return; }
  try {
    // nur abbrechen, wenn wirklich noch etwas läuft (cancel lässt manche Stimmen stottern)
    if (speechSynthesis.speaking || speechSynthesis.pending) speechSynthesis.cancel();
    const u = new SpeechSynthesisUtterance(text);
    u.lang = 'de-DE';
    const v = voice_();
    const vs = voices();
    // zweite Stimme für die Expertin/den Experten, sonst dieselbe etwas anders gestimmt
    const co = role === 'co' ? vs.find((x) => x !== v) : null;
    if (co) u.voice = co;
    else if (v) u.voice = v;
    u.volume = Number(settings.commentaryVolume ?? 0.9);
    u.rate = mood === 'goal' ? 1.18 : mood === 'hot' ? 1.1 : 1.0;
    u.pitch = (mood === 'goal' ? 1.15 : mood === 'hot' ? 1.05 : 1.0) * (role === 'co' && !co ? (settings.commentaryDuo === 'mm' ? 0.85 : 1.25) : 1);
    utterances.add(u);
    u.onend = u.onerror = () => { utterances.delete(u); done(); };
    speechSynthesis.speak(u);
  } catch { done(); }
}

/** Zusatzsatz direkt nach dem laufenden (z. B. Saisontore nach einem Schuss) */
function follow(text, prio = 1, role = 'co') {
  if (text) after.push({ text, prio, t: now(), role });
}

function subtitle(text) {
  if (settings.subtitles === 'off') return;
  let el = document.getElementById('hud-commentary');
  if (!el) {
    const hud = document.getElementById('hud');
    if (!hud) return;
    el = document.createElement('div');
    el.id = 'hud-commentary';
    el.className = 'hud-commentary';
    hud.append(el);
  }
  el.textContent = text;
  el.classList.add('on');
  clearTimeout(sub);
  sub = setTimeout(() => el.classList.remove('on'), 2600 + text.length * 45);
}

// ------------------------------------------------------------------ Spielverlauf

export function start(cfg) {
  teams = [cfg.home?.name || 'Heim', cfg.away?.name || 'Gast'];
  score = [0, 0];
  goals = new Map();
  minute = 0;
  poss = [0, 0];
  weather = cfg.weather;
  started = false;
  fillerAt = now() + 22;
  lastTalk = 0;
  after = [];
  used = new Set();
  try { fx = facts.build(cfg); } catch (e) { console.warn('Kommentar-Fakten:', e); fx = { intro: [], idle: [], player: new Map() }; }
}

/** Begrüßung zum Anpfiff */
export function intro() {
  if (started) return;
  started = true;
  const w = weather && WEATHER[weather.kind] ? ' ' + pick(WEATHER[weather.kind]) : '';
  say(pick([
    `Herzlich willkommen! ${teams[0]} gegen ${teams[1]}.${w} Der Ball rollt!`,
    `Anpfiff! ${teams[0]} empfängt ${teams[1]}.${w}`,
    `Los geht's: ${teams[0]} gegen ${teams[1]}.${w}`,
  ]), 3);
  // danach ein, zwei Sätze zum Spiel (Derby, Saison, Torjäger)
  for (const l of fx.intro.slice(0, 2)) follow(l, 1);
}

/** Pause: Sprechen anhalten */
export function pause(p) {
  voice.pause(p);
  if (p && speaking) speaking = null;
  try { if (p) speechSynthesis.pause(); else speechSynthesis.resume(); } catch { /* */ }
}

export function stop() {
  try { speechSynthesis.cancel(); } catch { /* */ }
  voice.invalidate();
  voice.stopNow();
  speaking = null;
  after = [];
  document.getElementById('hud-commentary')?.remove();
}

const WEATHER = {
  rain: ['Es regnet – der Ball wird auf dem nassen Rasen schnell.', 'Regen über dem Stadion, das wird rutschig heute.'],
  snow: ['Schnee! Ein echtes Winterspiel heute.', 'Die Flocken fallen – der Ball springt anders heute.'],
  fog: ['Nebel liegt über dem Platz, man sieht nicht bis zur anderen Seite.'],
  clear: ['Bestes Fußballwetter heute.', 'Strahlender Himmel über dem Stadion.'],
  cloudy: ['Ein bewölkter Tag, aber trocken.'],
};

/** jedes Bild mit dem HUD-Zustand: Spielzeit, Ballbesitz, Füllsätze bei Ruhe */
export function tick(hud) {
  if (!hud || !enabled()) return;
  minute = hud.minute;
  if (hud.possession != null) poss[hud.possession] += 1;
  const t = now();
  // Zusatzsatz zur letzten Szene: kurz nach dem laufenden Satz, sonst verfällt er
  after = after.filter((x) => t - x.t < 9);
  if (after.length && !speaking && t - lastTalk > 0.5) {
    const x = after.shift();
    lastTalk = 0;
    say(x.text, x.prio, 'normal', x.role || 'co');
    return;
  }
  if (t > fillerAt && t - lastTalk > 8 && !speaking) {
    fillerAt = t + 16 + Math.random() * 20;
    filler(hud);
  }
}

function filler(hud) {
  // meist Hintergrundwissen (Vereine, Saison, Spieler), sonst Spielverlauf
  if (fx.idle.length && Math.random() < 0.65) {
    say(fx.idle.shift(), 0, 'normal', 'co');
    return;
  }
  const total = poss[0] + poss[1];
  const lines = [];
  if (total > 600) {
    const p0 = Math.round((poss[0] / total) * 100);
    const lead = p0 >= 50 ? 0 : 1;
    const pct = lead === 0 ? p0 : 100 - p0;
    if (pct >= 58) lines.push(`${teams[lead]} hat mehr vom Spiel – ${pct} Prozent Ballbesitz.`, `${teams[lead]} kontrolliert die Partie.`);
    else lines.push('Ein ausgeglichenes Spiel bisher.', 'Keine Mannschaft kann sich wirklich absetzen.');
  }
  const half = hud.half === 2;
  if (half && hud.minute >= 80) lines.push(score[0] === score[1] ? 'Die Schlussphase läuft – wer setzt den entscheidenden Treffer?' : `Noch wenige Minuten. Kann ${teams[score[0] < score[1] ? 0 : 1]} noch zurückschlagen?`);
  if (hud.minute < 10) lines.push('Die Anfangsphase – beide Teams tasten sich noch ab.');
  if (weather && WEATHER[weather.kind]) lines.push(pick(WEATHER[weather.kind]));
  if (score[0] !== score[1]) lines.push(`Es steht ${stand()}.`);
  if (lines.length) say(pick(lines), 0, 'normal', Math.random() < 0.5 ? 'co' : 'lead');
}

const SET = {
  corner: (t) => pick([`Ecke für ${t}.`, `${t} bekommt einen Eckstoß.`, 'Eckball.']),
  free_kick: (t) => pick([`Freistoß für ${t}.`, 'Freistoß.']),
  penalty: (t) => pick([`Elfmeter für ${t}! Wer tritt an?`, 'Der Unparteiische zeigt auf den Punkt!']),
  goal_kick: () => pick(['Abstoß.', 'Der Ball ist im Aus – Abstoß.']),
  throw_in: () => '',
};

/** Ereignisse aus der Engine */
export function onEvent(e) {
  if (!enabled()) return;
  switch (e.t) {
    case 'kick': kick(e); break;
    case 'interruption':
      if (e.kind === 'pyro') say(pick(['Da fliegt eine Fackel auf den Platz! Das Spiel ist unterbrochen.', 'Pyrotechnik auf dem Rasen – der Schiedsrichter unterbricht.']), 3, 'hot');
      break;
    case 'resume': if (e.skipped) say(pick(['Weiter geht\'s.', 'Das Spiel läuft wieder.']), 1); break;
    case 'message':
      if (/Flitzer/.test(e.text)) say(pick(['Moment – da ist ein Flitzer auf dem Platz! Die Ordner nehmen die Verfolgung auf.', 'Ein Flitzer! Das Spiel ist unterbrochen.', 'Da läuft einer quer über den Rasen – ein Flitzer!']), 3, 'hot');
      else if (/Pyro/.test(e.text)) say(pick(['Bengalos im Fanblock – das wird teuer für den Verein.', 'Pyrotechnik in der Kurve, rauchig wird\'s.', 'Da brennen die Fackeln im Block.']), 2);
      else if (/Choreo/.test(e.text)) say(pick(['Was für eine Choreografie in der Kurve!', 'Die Fans haben eine Choreo vorbereitet – beeindruckend!']), 2);
      break;
    case 'post': case 'bar':
      say(pick([e.t === 'post' ? 'An den Pfosten!' : 'An die Latte!', 'Aluminium! Da fehlte nicht viel!', 'Das Gestänge rettet!']), 3, 'hot');
      break;
    case 'save':
      say(e.caught ? pick([`${famName(e.keeper)} hält sicher.`, `Kein Problem für ${famName(e.keeper)}.`, `${famName(e.keeper)} fängt den Ball.`])
        : pick([`Glänzende Parade von ${famName(e.keeper)}!`, `${famName(e.keeper)} ist zur Stelle!`, 'Was für eine Parade!']), 2, 'hot');
      break;
    case 'goal': goal(e); break;
    case 'foul':
      if (e.penalty) say(pick([`Elfmeter! ${famName(e.player)} bringt ${famName(e.victim)} zu Fall.`, 'Foul im Strafraum – Strafstoß!']), 3, 'hot');
      else if (e.advantage) say(pick(['Der Schiedsrichter lässt Vorteil laufen.', 'Vorteil – weiter geht\'s.']), 1);
      else {
        say(pick([`Foul von ${famName(e.player)}.`, `${famName(e.player)} kommt zu spät gegen ${famName(e.victim)}.`, `Da hat ${famName(e.player)} ${famName(e.victim)} gelegt.`]), 1);
        follow(facts.about(fx, e.player, 'foul', used), 0);
      }
      break;
    case 'card':
      if (e.color === 'yellow') say(pick([`Gelb für ${famName(e.player)}.`, `Die Gelbe Karte für ${famName(e.player)} – das war nötig.`]), 2);
      else say(pick([`Rot! ${famName(e.player)} muss vom Platz!`, `Platzverweis für ${famName(e.player)}! ${teams[e.team]} nur noch zu zehnt.`]), 3, 'hot');
      break;
    case 'injury':
      if (e.severity !== 'knock') say(pick([`${famName(e.player)} bleibt liegen – das sieht nicht gut aus.`, `Sorgen um ${famName(e.player)}.`]), 2);
      break;
    case 'offside': say(pick([`Abseits – ${famName(e.player)} war zu früh gestartet.`, 'Die Fahne geht hoch: Abseits.']), 1); break;
    case 'set_piece': { const f = SET[e.kind]; const s = f && f(teams[e.team]); if (s) say(s, e.kind === 'penalty' ? 3 : 1); break; }
    case 'sub': say(`Wechsel bei ${teams[e.team]}: ${famName(e.on)} kommt für ${famName(e.off)}.`, 1); break;
    case 'slip': say(pick([`${famName(e.player)} rutscht weg!`, 'Da ist einer ausgerutscht.']), 1); break;
    case 'added_time': say(`Es gibt ${zahl(e.minutes)} ${e.minutes === 1 ? 'Minute' : 'Minuten'} Nachspielzeit.`, 2); break;
    case 'half_time':
      say(score[0] === score[1] ? `Halbzeit. Es steht ${stand()}.` : `Halbzeit! ${teams[score[0] > score[1] ? 0 : 1]} führt mit ${stand()}.`, 3);
      break;
    case 'second_half': say(pick(['Weiter geht\'s mit der zweiten Halbzeit.', 'Die zweite Hälfte läuft.']), 2); break;
    case 'full_time': {
      const [a, b] = e.score || score;
      say(a === b ? `Abpfiff! Unentschieden, ${a} zu ${b}.` : `Abpfiff! ${teams[a > b ? 0 : 1]} gewinnt ${Math.max(a, b)} zu ${Math.min(a, b)}.`, 4);
      break;
    }
    default:
  }
}

function kick(e) {
  const who = famName(e.player);
  if (e.kind === 'shot' || e.kind === 'header_shot' || e.kind === 'volley') {
    if (e.kind === 'header_shot') {
      say(pick([`Kopfball ${who}!`, `${who} mit dem Kopf!`]), 2, 'hot');
      follow(facts.about(fx, e.player, 'header', used));
      return;
    }
    if (e.kind === 'volley') say(pick([`${who} nimmt ihn direkt!`, `Volley ${who}!`, `Direktabnahme ${who}!`]), 2, 'hot');
    else if (e.goal_dist > 26) say(pick([`${who} versucht es aus der Distanz!`, `Fernschuss ${who}!`, `${who} zieht einfach mal ab!`]), 2, 'hot');
    else if (e.goal_dist < 11) say(pick([`${who} aus kurzer Distanz!`, `Jetzt ${who}!`, `${who}!`]), 2, 'hot');
    else say(pick([`${who} schießt!`, `Abschluss ${who}!`, `${who} versucht's!`]), 2, 'hot');
    if (Math.random() < 0.5) follow(facts.about(fx, e.player, 'shot', used));
  } else if (e.kind === 'through') {
    if (Math.random() < 0.3) follow(facts.about(fx, e.player, 'pass', used), 0);
    if (Math.random() < 0.45) say(pick([`Steilpass von ${who}!`, `${who} schickt ${e.receiver ? famName(e.receiver) : 'den Mitspieler'} in die Tiefe!`]), 1);
  } else if (e.kind === 'lob') {
    if (e.goal_dist < 40 && Math.random() < 0.6) say(pick([`Flanke von ${who}…`, `${who} bringt den Ball in den Strafraum.`]), 1);
  } else if (e.kind === 'pass') {
    if (Math.random() < 0.08 && e.receiver) say(pick([`${who} auf ${famName(e.receiver)}.`, `${who} spielt zu ${famName(e.receiver)}.`]), 0);
  } else if (e.kind === 'clear') {
    if (Math.random() < 0.25) say(pick(['Geklärt!', `${who} schlägt den Ball weg.`]), 0);
  }
}

function goal(e) {
  score[e.team] += 1;
  const who = e.scorer;
  const n = (goals.get(who) || 0) + 1;
  goals.set(who, n);
  const t = teams[e.team];
  const [a, b] = score;
  let ctx = '';
  if (a === b) ctx = pick([' Der Ausgleich!', ' Alles wieder offen!']);
  else if ((e.team === 0 ? a - b : b - a) === 1 && (e.team === 0 ? a : b) >= 1) ctx = pick([` ${t} führt!`, ' Die Führung!']);
  if (e.own_goal) {
    say(pick([`Oh nein – ein Eigentor! ${stand()}.`, `Eigentor von ${famName(who)}! Bitter! ${stand()}.`]), 4, 'goal');
    return;
  }
  const extra = n === 2 ? ` Doppelpack für ${famName(who)}!` : n === 3 ? ` Hattrick! ${famName(who)} trifft zum dritten Mal!` : '';
  say(`${pick(['Tooor!', 'Tor! Tor! Tor!', 'Und da ist das Tor!', 'Drin ist er!'])} ${who} trifft für ${t}! ${stand()}.${ctx}${extra}`, 4, 'goal');
  if (!extra) follow(facts.about(fx, who, 'goal', used), 2);
}

export function saveVoice(name) { settings.commentaryVoice = name; saveSettings(); }

/** Stimme testen (Einstellungen) */
export async function test() {
  await voice.init();
  lastTalk = 0;
  speaking = null;
  const keep = settings.subtitles;
  say('Tooor! Was für ein Treffer! Es steht zwei zu eins!', 9, 'goal');
  settings.subtitles = keep;
  // danach die zweite Stimme
  const t0 = now();
  const wait = setInterval(() => {
    if (!speaking || now() - t0 > 12) {
      clearInterval(wait);
      lastTalk = 0;
      speaking = null;
      say('Und das war wirklich herausgespielt – schöner kann man das kaum machen.', 9, 'normal', 'co');
    }
  }, 200);
}
