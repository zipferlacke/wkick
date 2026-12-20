// Teamdaten: Pakete laden/importieren, Saison wählen, Aufstellung bauen.
// Format: siehe docs/datenformat.md

// Formationen (gleich wie in game/src/sim/tactics.rs): [Code, u (Tiefe), v (Breite)]
export const FORMATIONS = {
  '4-4-2': [['TW', .03, 0], ['LV', .2, -.78], ['IV', .17, -.27], ['IV', .17, .27], ['RV', .2, .78], ['LM', .46, -.76], ['ZM', .42, -.26], ['ZM', .42, .26], ['RM', .46, .76], ['ST', .72, -.2], ['ST', .72, .2]],
  '4-3-3': [['TW', .03, 0], ['LV', .2, -.78], ['IV', .17, -.27], ['IV', .17, .27], ['RV', .2, .78], ['ZDM', .36, 0], ['ZM', .45, -.42], ['ZM', .45, .42], ['LA', .7, -.75], ['ST', .75, 0], ['RA', .7, .75]],
  '4-2-3-1': [['TW', .03, 0], ['LV', .2, -.78], ['IV', .17, -.27], ['IV', .17, .27], ['RV', .2, .78], ['ZDM', .35, -.25], ['ZDM', .35, .25], ['LM', .58, -.72], ['ZOM', .58, 0], ['RM', .58, .72], ['ST', .76, 0]],
  '4-1-4-1': [['TW', .03, 0], ['LV', .2, -.78], ['IV', .17, -.27], ['IV', .17, .27], ['RV', .2, .78], ['ZDM', .33, 0], ['LM', .5, -.75], ['ZM', .47, -.26], ['ZM', .47, .26], ['RM', .5, .75], ['ST', .74, 0]],
  '4-5-1': [['TW', .03, 0], ['LV', .2, -.78], ['IV', .17, -.27], ['IV', .17, .27], ['RV', .2, .78], ['LM', .45, -.78], ['ZM', .4, -.35], ['ZOM', .45, 0], ['ZM', .4, .35], ['RM', .45, .78], ['ST', .72, 0]],
  '3-5-2': [['TW', .03, 0], ['IV', .17, -.5], ['IV', .16, 0], ['IV', .17, .5], ['LWB', .42, -.85], ['ZDM', .36, 0], ['ZM', .46, -.35], ['ZM', .46, .35], ['RWB', .42, .85], ['ST', .74, -.22], ['ST', .74, .22]],
  '3-4-3': [['TW', .03, 0], ['IV', .17, -.5], ['IV', .16, 0], ['IV', .17, .5], ['LM', .44, -.82], ['ZM', .4, -.25], ['ZM', .4, .25], ['RM', .44, .82], ['LA', .7, -.68], ['ST', .76, 0], ['RA', .7, .68]],
  '5-3-2': [['TW', .03, 0], ['LWB', .24, -.85], ['IV', .17, -.42], ['IV', .16, 0], ['IV', .17, .42], ['RWB', .24, .85], ['ZM', .42, -.45], ['ZDM', .4, 0], ['ZM', .42, .45], ['ST', .72, -.22], ['ST', .72, .22]],
  '5-4-1': [['TW', .03, 0], ['LWB', .24, -.85], ['IV', .17, -.42], ['IV', .16, 0], ['IV', .17, .42], ['RWB', .24, .85], ['LM', .44, -.7], ['ZM', .4, -.24], ['ZM', .4, .24], ['RM', .44, .7], ['ST', .7, 0]],
};

export const POSITIONS = ['TW', 'LV', 'IV', 'RV', 'LWB', 'RWB', 'ZDM', 'ZM', 'LM', 'RM', 'ZOM', 'LA', 'RA', 'ST'];

// Wie gut passt Spielerposition p auf Slot s (0 = perfekt, höher = schlechter, Infinity = gar nicht)
const COMPAT = {
  TW: { TW: 0 },
  IV: { IV: 0, ZDM: 1, LV: 1.5, RV: 1.5 },
  LV: { LV: 0, LWB: 0.3, LM: 1.2, IV: 1.5, RV: 1.8 },
  RV: { RV: 0, RWB: 0.3, RM: 1.2, IV: 1.5, LV: 1.8 },
  LWB: { LWB: 0, LV: 0.3, LM: 0.6, LA: 1.5 },
  RWB: { RWB: 0, RV: 0.3, RM: 0.6, RA: 1.5 },
  ZDM: { ZDM: 0, ZM: 0.5, IV: 1.2, ZOM: 1.8 },
  ZM: { ZM: 0, ZDM: 0.5, ZOM: 0.5, LM: 1.2, RM: 1.2 },
  ZOM: { ZOM: 0, ZM: 0.6, ST: 1.2, LA: 1.2, RA: 1.2 },
  LM: { LM: 0, LA: 0.4, LWB: 0.8, ZM: 1.2, RM: 1.5 },
  RM: { RM: 0, RA: 0.4, RWB: 0.8, ZM: 1.2, LM: 1.5 },
  LA: { LA: 0, LM: 0.4, ST: 1, RA: 1.2, ZOM: 1.2 },
  RA: { RA: 0, RM: 0.4, ST: 1, LA: 1.2, ZOM: 1.2 },
  ST: { ST: 0, ZOM: 1, LA: 1, RA: 1 },
};

export function playerOvr(p) {
  if (p.ovr) return p.ovr;
  const a = p.attr || {};
  if (p.pos === 'TW') return Math.round(((a.gk_diving ?? 50) + (a.gk_handling ?? 50) + (a.gk_positioning ?? 50) + (a.gk_reflexes ?? 50)) / 4);
  const keys = ['pace', 'passing', 'shooting', 'dribbling', 'tackling', 'strength', 'control', 'stamina'];
  return Math.round(keys.reduce((s, k) => s + (a[k] ?? 50), 0) / keys.length);
}

export function fit(p, slotCode) {
  const pen = [p.pos, ...(p.alt_pos || [])].map((pos, i) => (COMPAT[slotCode]?.[pos] ?? Infinity) + (i ? 0.2 : 0));
  return Math.min(...pen);
}

/** Beste 11 für eine Formation, Rest auf die Bank (max. 12) */
export function autoLineup(players, formation) {
  const slots = FORMATIONS[formation] || FORMATIONS['4-4-2'];
  const starting = new Array(slots.length).fill(null);
  const used = new Set();
  // seltene Positionen zuerst besetzen
  const order = slots.map((s, i) => i).sort((a, b) => (slots[a][0] === 'TW' ? -1 : 0) - (slots[b][0] === 'TW' ? -1 : 0));
  for (const si of order) {
    let best = -1, bestScore = -Infinity;
    players.forEach((p, pi) => {
      if (used.has(pi) || p.injured) return;
      const f = fit(p, slots[si][0]);
      if (f === Infinity && slots[si][0] === 'TW') return;
      const score = playerOvr(p) - (f === Infinity ? 40 : f * 8);
      if (score > bestScore) { bestScore = score; best = pi; }
    });
    if (best >= 0) { starting[si] = best; used.add(best); }
  }
  const rest = players.map((p, i) => i).filter((i) => !used.has(i)).sort((a, b) => playerOvr(players[b]) - playerOvr(players[a]));
  // mindestens ein Ersatztorwart auf die Bank
  const gk = rest.find((i) => players[i].pos === 'TW');
  const bench = (gk !== undefined ? [gk, ...rest.filter((i) => i !== gk)] : rest).slice(0, 12);
  return { starting, bench };
}

// ---------------------------------------------------------------- Pakete

const USER_KEY = 'wkick.packs';
let packs = [];

// Pakete nur einmal laden (Teamwahl rendert bei jedem Blättern neu – früher wurde dabei jedes
// Mal neu geladen und die Liste war kurz leer bzw. doppelt: Saison/Liga sprangen)
let loading = null;
export function loadPacks({ force = false } = {}) {
  if (force || !loading) loading = fetchPacks();
  return loading;
}

async function fetchPacks() {
  const next = [];
  try {
    const idx = await (await fetch('data/index.json')).json();
    // eigene, nicht im Repo liegende Pakete (z. B. echte Ligen aus scripts/data/build_leagues.py)
    try {
      const r = await fetch('data/index.local.json');
      if (r.ok) idx.packs = [...(idx.packs || []), ...((await r.json()).packs || [])];
    } catch { /* keine lokalen Pakete */ }
    for (const f of idx.packs || []) {
      try {
        const p = await (await fetch(`data/${f}`)).json();
        p._builtin = true;
        p._file = f;
        p._base = f.includes('/') ? f.slice(0, f.lastIndexOf('/') + 1) : '';
        next.push(p);
      } catch (e) { console.warn('Paket fehlt', f, e); }
    }
  } catch (e) { console.warn('data/index.json fehlt', e); }
  for (const p of userPacks()) next.push(p);
  packs = next; // erst fertig geladen austauschen
  teamCache = null;
  return packs;
}

export function userPacks() {
  try { return JSON.parse(localStorage.getItem(USER_KEY) || '[]'); } catch { return []; }
}

function saveUserPacks(list) {
  localStorage.setItem(USER_KEY, JSON.stringify(list));
}

export function addPack(pack) {
  validatePack(pack);
  const list = userPacks().filter((p) => p.name !== pack.name);
  list.push(pack);
  saveUserPacks(list);
  return loadPacks({ force: true });
}

export function removePack(name) {
  saveUserPacks(userPacks().filter((p) => p.name !== name));
  return loadPacks({ force: true });
}

export function validatePack(p) {
  if (!p || !Array.isArray(p.teams)) throw new Error('Kein gültiges Paket: "teams" fehlt');
  if (!p.name) p.name = 'Import ' + new Date().toLocaleString('de-DE');
  for (const t of p.teams) {
    if (!t.id || !t.name) throw new Error('Team ohne id/name');
    if (!Array.isArray(t.seasons) || !t.seasons.length) throw new Error(`${t.name}: keine Saison`);
    for (const s of t.seasons) {
      if (!Array.isArray(s.players) || s.players.length < 11) throw new Error(`${t.name} ${s.season}: mindestens 11 Spieler nötig`);
      for (const pl of s.players) {
        if (!pl.name || !pl.pos) throw new Error(`${t.name} ${s.season}: Spieler ohne Name/Position`);
        if (!POSITIONS.includes(pl.pos)) throw new Error(`${t.name}: unbekannte Position "${pl.pos}" (erlaubt: ${POSITIONS.join(', ')})`);
      }
    }
  }
  return true;
}

/** CSV: team;season;name;number;pos;ovr[;kind;short;shirt;shorts;socks] – erste Zeile = Kopf */
export function parseCSV(text, packName) {
  const lines = text.split(/\r?\n/).filter((l) => l.trim());
  const sep = lines[0].includes(';') ? ';' : ',';
  const head = lines[0].split(sep).map((h) => h.trim().toLowerCase());
  const col = (row, name) => { const i = head.indexOf(name); return i >= 0 ? (row[i] || '').trim() : ''; };
  const teams = new Map();
  for (const l of lines.slice(1)) {
    const r = l.split(sep);
    const tname = col(r, 'team');
    if (!tname) continue;
    const id = tname.toLowerCase().replace(/[^a-z0-9]+/g, '-');
    if (!teams.has(id)) {
      teams.set(id, { id, name: tname, short: col(r, 'short') || tname.slice(0, 3).toUpperCase(), kind: col(r, 'kind') || 'club', country: col(r, 'country'), seasons: [] });
    }
    const t = teams.get(id);
    const season = col(r, 'season') || 'Standard';
    let s = t.seasons.find((x) => x.season === season);
    if (!s) {
      const shirt = col(r, 'shirt') || '#cc0000';
      s = { season, formation: col(r, 'formation') || '4-4-2', kits: {
        home: { shirt, shorts: col(r, 'shorts') || '#ffffff', socks: col(r, 'socks') || shirt },
        away: { shirt: '#ffffff', shorts: shirt, socks: '#ffffff' },
        gk: { shirt: '#222222', shorts: '#222222', socks: '#222222' } }, players: [] };
      t.seasons.push(s);
    }
    const p = { name: col(r, 'name'), number: Number(col(r, 'number')) || s.players.length + 1, pos: col(r, 'pos').toUpperCase(), ovr: Number(col(r, 'ovr')) || 65 };
    const attrNames = ['pace', 'accel', 'stamina', 'strength', 'agility', 'passing', 'vision', 'shooting', 'curve', 'dribbling', 'control', 'tackling', 'marking', 'heading', 'aggression', 'injury_prone', 'weak_foot', 'gk_diving', 'gk_handling', 'gk_positioning', 'gk_reflexes'];
    const attr = {};
    for (const a of attrNames) { const v = col(r, a); if (v !== '') attr[a] = Number(v); }
    if (Object.keys(attr).length) p.attr = attr;
    if (col(r, 'foot')) p.foot = col(r, 'foot');
    if (col(r, 'height')) p.height = Number(col(r, 'height'));
    s.players.push(p);
  }
  const pack = { format: 'wkick-pack/1', name: packName || 'CSV-Import', teams: [...teams.values()] };
  validatePack(pack);
  return pack;
}

/** Alle Teams aus allen Paketen (flach) */
let teamCache = null;
export function allTeams() {
  if (!teamCache) {
    teamCache = [];
    for (const p of packs) for (const t of p.teams) teamCache.push({ ...t, pack: p.name, packBase: p._base || '' });
  }
  return teamCache;
}

// ------------------------------------------------ Auswahl nach Land / Liga

/** Land eines Teams (Nationalteams: "International") */
export const teamCountry = (t) => (t.kind === 'national' ? 'INT' : (t.country || '??').toUpperCase());
export const teamLeague = (t) => (t.kind === 'national' ? 'Nationalteams' : t.league || 'Ohne Liga');

// Beispiel-Ligen (fiktive Teams) nach hinten, echte Ligen zuerst
const isSample = (league) => /^Beispiel/i.test(league);
const realFirst = (t) => (allTeams().some((x) => teamCountry(x) === t && !isSample(teamLeague(x))) ? 0 : 1);

export function countries() {
  return [...new Set(allTeams().map(teamCountry))].sort((a, b) => (a === 'INT') - (b === 'INT') || realFirst(a) - realFirst(b) || a.localeCompare(b));
}
export function leagues(country) {
  return [...new Set(allTeams().filter((t) => teamCountry(t) === country).map(teamLeague))].sort((a, b) => isSample(a) - isSample(b) || a.localeCompare(b, 'de'));
}
/** Teams einer Liga – mit `season` nur die, die in dieser Saison dabei waren */
export function teamsIn(country, league, season = null) {
  return allTeams()
    .filter((t) => teamCountry(t) === country && teamLeague(t) === league && (season == null || t.seasons.some((s) => s.season === season)))
    .sort((a, b) => a.name.localeCompare(b.name, 'de'));
}
/** alle Saisons einer Liga (älteste zuerst) */
export function seasonsIn(country, league) {
  const all = new Set();
  for (const t of teamsIn(country, league)) for (const s of t.seasons) all.add(s.season);
  return [...all].sort((a, b) => yearOf(a) - yearOf(b) || String(a).localeCompare(String(b)));
}

/** Computer-Vorschlag: Gegner mit ähnlicher Stärke (nicht dasselbe Team) */
export function suggestOpponent(sel) {
  const target = sel ? teamStrength(sel) : 78;
  const kind = sel ? findTeam(sel.teamId, sel.pack)?.kind || 'club' : 'club';
  const cands = [];
  for (const t of allTeams()) {
    if ((t.kind || 'club') !== kind) continue;
    for (const s of t.seasons) {
      if (sel && t.id === sel.teamId && s.season === sel.season) continue;
      const x = { teamId: t.id, pack: t.pack, season: s.season, kit: 'home' };
      // gleiche Saison bevorzugen – sonst springt die Jahreszahl beim Teamwechsel
      const dy = sel ? Math.abs(yearOf(s.season) - yearOf(sel.season)) : 0;
      // gleiche Liga bevorzugen (Bundesliga gegen Bundesliga)
      const st = sel && findTeam(sel.teamId, sel.pack);
      const dl = st && teamLeague(st) !== teamLeague(t) ? 12 : 0;
      const d = Math.abs(teamStrength(x) - target) + dy * 8 + dl;
      cands.push([d + Math.random() * 3, x]);
    }
  }
  cands.sort((a, b) => a[0] - b[0]);
  return cands[0]?.[1] || null;
}

/** Saison eines Teams, die am besten zur bisher gewählten passt (gleich, sonst nächstes Jahr) */
export function nearestSeason(t, season) {
  const list = t.seasons;
  if (!season) return list[list.length - 1].season;
  const same = list.find((x) => x.season === season);
  if (same) return same.season;
  const y = yearOf(season);
  let best = list[list.length - 1];
  for (const x of list) {
    const d = Math.abs(yearOf(x.season) - y), b = Math.abs(yearOf(best.season) - y);
    if (d < b || (d === b && yearOf(x.season) > yearOf(best.season))) best = x;
  }
  return best.season;
}

export function findTeam(id, pack) {
  return allTeams().find((t) => t.id === id && (!pack || t.pack === pack));
}

export function colorDist(a, b) {
  const h = (c) => {
    c = c.replace('#', '');
    if (c.length === 3) c = c.split('').map((x) => x + x).join('');
    return [0, 2, 4].map((i) => parseInt(c.slice(i, i + 2), 16) || 0);
  };
  const [x, y] = [h(a), h(b)];
  return Math.hypot(x[0] - y[0], x[1] - y[1], x[2] - y[2]);
}

/**
 * Auswahl (Team, Saison, Formation, Aufstellung, Taktik) → TeamSetup für die Engine.
 * sel = { teamId, pack, season, formation, starting, bench, tactics, kit }
 */
export function buildSetup(sel, opponentKit) {
  const t = findTeam(sel.teamId, sel.pack);
  if (!t) throw new Error('Team nicht gefunden: ' + sel.teamId);
  const s = t.seasons.find((x) => x.season === sel.season) || t.seasons[t.seasons.length - 1];
  const formation = sel.formation || s.formation || '4-4-2';
  const lu = sel.starting ? { starting: sel.starting, bench: sel.bench || [] } : autoLineup(s.players, formation);
  let kit = s.kits?.[sel.kit || 'home'] || s.kits?.home;
  if (opponentKit && kit && colorDist(kit.shirt, opponentKit.shirt) < 110 && s.kits?.away) kit = s.kits.away;
  return {
    id: t.id,
    name: t.name,
    short: t.short || t.name.slice(0, 3).toUpperCase(),
    season: s.season,
    kit: kit || { shirt: '#cc0000', shorts: '#ffffff', socks: '#cc0000' },
    gk_kit: s.kits?.gk || { shirt: '#222222', shorts: '#222222', socks: '#222222' },
    players: s.players.map((p) => ({ ...p, look: lookFor(t.pack, p, s.season) })),
    starting: lu.starting.map((x) => x ?? 0),
    bench: lu.bench,
    formation,
    tactics: sel.tactics || s.tactics || {},
  };
}

// ------------------------------------------------ Aussehen je Saison (Spieler-Editor)
// Datenpaket: "people": { "<id>": { "name": "…", "looks": [ { "from": "2014", …Felder }, { "from": "2017", "hair_color": "#…" } ] } }
// Spieler einer Saison verweisen mit "id" darauf (ohne id: Name als Schlüssel).
// Spätere Einträge überschreiben nur ihre Felder. Eigene Änderungen liegen im Browser (localStorage).
export const LOOK_FIELDS = ['height', 'weight', 'face', 'skin', 'build', 'hair_style', 'hair_color', 'beard', 'beard_color', 'freckles', 'sleeves', 'boots'];
const LOOKS_KEY = 'wkick.looks';
const yearOf = (s) => parseInt(String(s ?? '').match(/\d{4}/)?.[0] || '0', 10);
export const personId = (p) => p.id || String(p.name || '').toLowerCase().normalize('NFD').replace(/[\u0300-\u036f]/g, '').replace(/[^a-z0-9]+/g, '-');

function overrides() {
  try { return JSON.parse(localStorage.getItem(LOOKS_KEY) || '{}'); } catch { return {}; }
}
function saveOverrides(o) { localStorage.setItem(LOOKS_KEY, JSON.stringify(o)); }

/** alle Aussehens-Einträge eines Spielers, zeitlich sortiert (Paket + eigene Änderungen) */
export function looksOf(packName, pid) {
  const pk = packs.find((p) => p.name === packName);
  const base = pk?.people?.[pid]?.looks || [];
  const own = overrides()[packName]?.[pid] || [];
  const byFrom = new Map();
  for (const e of base) byFrom.set(String(e.from), { ...e, _src: 'pack' });
  for (const e of own) byFrom.set(String(e.from), { ...(byFrom.get(String(e.from)) || {}), ...e, _src: 'own' });
  return [...byFrom.values()].sort((a, b) => yearOf(a.from) - yearOf(b.from));
}

/** Aussehen für eine Saison: alle Einträge bis zur Saison übereinander (ohne passenden: der früheste) */
export function lookFor(packName, player, season) {
  const list = looksOf(packName, personId(player));
  const y = yearOf(season);
  let use = list.filter((e) => yearOf(e.from) <= y);
  if (!use.length && list.length) use = [list[0]];
  const look = {};
  for (const e of use) for (const k of LOOK_FIELDS) if (e[k] !== undefined && e[k] !== null && e[k] !== '') look[k] = e[k];
  return Object.assign(look, player.look || {});
}

/** eigenen Eintrag speichern (Felder mit null werden entfernt) */
export function saveLook(packName, pid, from, fields) {
  const o = overrides();
  o[packName] ??= {};
  const list = (o[packName][pid] ??= []);
  let e = list.find((x) => String(x.from) === String(from));
  if (!e) { e = { from: String(from) }; list.push(e); }
  for (const [k, v] of Object.entries(fields)) {
    if (v === null || v === undefined || v === '') delete e[k]; else e[k] = v;
  }
  list.sort((a, b) => yearOf(a.from) - yearOf(b.from));
  saveOverrides(o);
}
export function deleteLook(packName, pid, from) {
  const o = overrides();
  const list = o[packName]?.[pid];
  if (!list) return;
  o[packName][pid] = list.filter((x) => String(x.from) !== String(from));
  saveOverrides(o);
}
/** eigene Änderungen eines Pakets als "people"-Block (zum Einfügen ins Datenpaket) */
export function exportLooks(packName) {
  const o = overrides()[packName] || {};
  const out = {};
  for (const [pid, list] of Object.entries(o)) {
    const pk = packs.find((p) => p.name === packName);
    const name = pk?.people?.[pid]?.name || pid;
    out[pid] = { name, looks: looksOf(packName, pid).map(({ _src, ...e }) => e) };
  }
  return { people: out };
}
export const hasOwnLooks = () => Object.keys(overrides()).length > 0;

export function seasonOf(sel) {
  const t = findTeam(sel.teamId, sel.pack);
  return t && (t.seasons.find((x) => x.season === sel.season) || t.seasons[t.seasons.length - 1]);
}

export function teamStrength(sel) {
  const s = seasonOf(sel);
  if (!s) return 0;
  const lu = autoLineup(s.players, sel.formation || s.formation || '4-4-2');
  const v = lu.starting.filter((i) => i != null).map((i) => playerOvr(s.players[i]));
  return Math.round(v.reduce((a, b) => a + b, 0) / Math.max(1, v.length));
}
