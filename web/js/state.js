// Gemeinsamer Zustand + gespeicherte Einstellungen.
const load = (k, d) => { try { return { ...d, ...JSON.parse(localStorage.getItem(k) || '{}') }; } catch { return d; } };

export const settings = load('wkick.settings', {
  camera: 'broadcast',
  quality: 2,
  lobbyUrl: '',
  playerName: '',
  assist: {}, // Gerät → 'manual' | 'semi' | 'auto'
  ballMode: {}, // Gerät → 'standard' | 'hold'
});
export function saveSettings() { localStorage.setItem('wkick.settings', JSON.stringify(settings)); }

export const matchSettings = load('wkick.match', {
  half_minutes: 5,
  max_subs: 5,
  offside: true,
  fouls: true,
  cards: true,
  injuries: true,
  difficulty: 0.4,
  weather: 'clear',
  intensity: 0.5,
  wind_speed: 2,
  wind_dir: 0,
  temperature: 15,
  time: 'day',
});
export function saveMatchSettings() { localStorage.setItem('wkick.match', JSON.stringify(matchSettings)); }

/** Auswahl der beiden Mannschaften (Heim = 0, Gast = 1) */
export const selection = [null, null];

/** Geräte-Zuordnung lokal: Gerät → -1 (links/Heim), 0 (Mitte/zuschauen), 1 (rechts/Gast) */
export const deviceSide = new Map([['kb1', -1]]);

export function rulesFrom(ms) {
  return { max_subs: Number(ms.max_subs), offside: !!ms.offside, fouls: !!ms.fouls, cards: !!ms.cards, injuries: !!ms.injuries, half_minutes: Number(ms.half_minutes) };
}

export function weatherFrom(ms) {
  return { kind: ms.weather, intensity: Number(ms.intensity), wind_speed: Number(ms.wind_speed), wind_dir: Number(ms.wind_dir), temperature: Number(ms.temperature), time: ms.time };
}

export const TACTIC_LABELS = {
  mentality: ['Mentalität', 'defensiv', 'offensiv'],
  pressing: ['Pressing', 'abwartend', 'aggressiv'],
  line_height: ['Abwehrlinie', 'tief', 'hoch'],
  width: ['Breite', 'eng', 'breit'],
  tempo: ['Tempo', 'langsam', 'schnell'],
  passing_length: ['Passspiel', 'kurz', 'lang'],
};

export const WEATHER_LABELS = { clear: 'Sonnig', cloudy: 'Bewölkt', rain: 'Regen', snow: 'Schnee', fog: 'Nebel' };
export const TIME_LABELS = { day: 'Tag', evening: 'Abend', night: 'Nacht (Flutlicht)' };
