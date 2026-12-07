// Kommentator: erzeugt aus den Spielereignissen deutsche Sätze (mit Abwechslung und Spielstand-Bezug)
// und spricht sie über die Sprachausgabe des Systems (Web Speech API). Untertitel zusätzlich im HUD.
import { settings, saveSettings } from './state.js';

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

const pick = (arr) => arr[Math.floor(Math.random() * arr.length)];
const now = () => performance.now() / 1000;
const zahl = (n) => ['null', 'eins', 'zwei', 'drei', 'vier', 'fünf', 'sechs', 'sieben', 'acht', 'neun', 'zehn'][n] ?? String(n);
const stand = () => `${score[0]} zu ${score[1]}`;
const famName = (n = '') => n.split(' ').slice(-1)[0];

export const enabled = () => settings.commentary !== 'off';

// ------------------------------------------------------------------ Stimme

function voices() {
  try { return speechSynthesis.getVoices().filter((v) => /^de/i.test(v.lang)); } catch { return []; }
}
export function voiceList() { return voices().map((v) => v.name); }
export const speechAvailable = () => typeof speechSynthesis !== 'undefined';

function voice() {
  const vs = voices();
  return vs.find((v) => v.name === settings.commentaryVoice)
    || vs.find((v) => /natural|neural|online|google|premium|enhanced/i.test(v.name))
    || vs[0] || null;
}

function say(text, prio = 1, mood = 'normal') {
  if (!enabled()) return;
  const t = now();
  // nicht dazwischenreden – außer Wichtigeres (Tor, Elfmeter)
  if (speaking && speaking.prio >= prio && t - speaking.t < 6) return;
  if (prio <= 1 && t - lastTalk < 3.5) return;
  lastTalk = t;
  subtitle(text);
  if (!speechAvailable() || settings.commentary === 'text') return;
  try {
    if (speaking) speechSynthesis.cancel();
    const u = new SpeechSynthesisUtterance(text);
    u.lang = 'de-DE';
    const v = voice();
    if (v) u.voice = v;
    u.volume = Number(settings.commentaryVolume ?? 0.9);
    u.rate = mood === 'goal' ? 1.22 : mood === 'hot' ? 1.15 : 1.05;
    u.pitch = mood === 'goal' ? 1.2 : mood === 'hot' ? 1.08 : 1.0;
    const me = { prio, t };
    speaking = me;
    u.onend = u.onerror = () => { if (speaking === me) speaking = null; };
    speechSynthesis.speak(u);
  } catch { /* keine Sprachausgabe */ }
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
  fillerAt = now() + 30;
  lastTalk = 0;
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
}

/** Pause: Sprechen anhalten */
export function pause(p) {
  try { if (p) speechSynthesis.pause(); else speechSynthesis.resume(); } catch { /* */ }
}

export function stop() {
  try { speechSynthesis.cancel(); } catch { /* */ }
  speaking = null;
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
  if (t > fillerAt && t - lastTalk > 10 && !speaking) {
    fillerAt = t + 25 + Math.random() * 25;
    filler(hud);
  }
}

function filler(hud) {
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
  if (lines.length) say(pick(lines), 0);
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
      else say(pick([`Foul von ${famName(e.player)}.`, `${famName(e.player)} kommt zu spät gegen ${famName(e.victim)}.`, `Da hat ${famName(e.player)} ${famName(e.victim)} gelegt.`]), 1);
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
  if (e.kind === 'shot' || e.kind === 'header_shot') {
    if (e.kind === 'header_shot') say(pick([`Kopfball ${who}!`, `${who} mit dem Kopf!`]), 2, 'hot');
    else if (e.goal_dist > 26) say(pick([`${who} versucht es aus der Distanz!`, `Fernschuss ${who}!`, `${who} zieht einfach mal ab!`]), 2, 'hot');
    else if (e.goal_dist < 11) say(pick([`${who} aus kurzer Distanz!`, `Jetzt ${who}!`, `${who}!`]), 2, 'hot');
    else say(pick([`${who} schießt!`, `Abschluss ${who}!`, `${who} versucht's!`]), 2, 'hot');
  } else if (e.kind === 'through') {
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
}

export function saveVoice(name) { settings.commentaryVoice = name; saveSettings(); }

/** Stimme testen (Einstellungen) */
export function test() {
  lastTalk = 0;
  speaking = null;
  const keep = settings.subtitles;
  say('Tooor! Was für ein Treffer! Es steht zwei zu eins!', 9, 'goal');
  settings.subtitles = keep;
}
