// Hintergrundwissen für den Kommentator: Vereinsgeschichte (kleine feste Liste), Derbys und Fakten
// aus den Teamdaten (Saisonbilanz, Torschützen, Alter, Karten …). Liefert fertige deutsche Sätze.
import * as data from './data.js';

const pick = (arr) => arr[Math.floor(Math.random() * arr.length)];
const fam = (n = '') => n.split(' ').slice(-1)[0];
const yearOf = (s) => parseInt(String(s ?? '').match(/\d{4}/)?.[0] || '0', 10);
const komma = (x, d = 1) => x.toFixed(d).replace('.', ',');
const ORD = ['', 'ersten', 'zweiten', 'dritten', 'vierten', 'fünften', 'sechsten', 'siebten', 'achten', 'neunten', 'zehnten'];

// Vereine: gegründet, Stadion/Beiname, besondere Saisons (Saison → Satz)
const CLUBS = {
  'fc-bayern-munchen': { founded: 1900, lines: ['Der deutsche Rekordmeister spielt in der Allianz Arena.'] },
  'borussia-dortmund': { founded: 1909, lines: ['Die Südtribüne in Dortmund, die Gelbe Wand – eine der größten Stehplatztribünen Europas.'] },
  'fc-schalke': { founded: 1904, lines: ['Die Königsblauen aus Gelsenkirchen – die Knappen.'] },
  'bayer-leverkusen': { founded: 1904, lines: ['Die Werkself aus Leverkusen.'], seasons: { '2023/24': 'In dieser Saison blieb Leverkusen in der Bundesliga ungeschlagen und wurde zum ersten Mal Meister.' } },
  'borussia-monchengladbach': { founded: 1900, lines: ['Die Fohlen vom Niederrhein.'] },
  'eintracht-frankfurt': { founded: 1899, lines: ['Die Adler aus Frankfurt.'], seasons: { '2021/22': 'In dieser Saison gewann die Eintracht die Europa League.' } },
  'sv-werder-bremen': { founded: 1899, lines: ['Werder Bremen, zu Hause im Weserstadion.'] },
  'hamburger-sv': { founded: 1887, lines: ['Der HSV, lange der Bundesliga-Dino.'], seasons: { '2017/18': 'In dieser Saison stieg der HSV zum ersten Mal aus der Bundesliga ab.' } },
  'fc-koln': { founded: 1948, lines: ['Der Effzeh – mit Geißbock Hennes als Maskottchen.'] },
  'fc-union-berlin': { founded: 1966, lines: ['Eisern Union! Zu Hause an der Alten Försterei.'] },
  'vfb-stuttgart': { founded: 1893, lines: ['Der VfB aus Stuttgart.'] },
  'rb-leipzig': { founded: 2009, lines: ['RB Leipzig, einer der jüngsten Vereine der Liga.'] },
  'fc-st-pauli': { founded: 1910, lines: ['Der FC St. Pauli vom Millerntor.'] },
  'vfl-wolfsburg': { founded: 1945, lines: ['Die Wölfe aus Wolfsburg – Meister 2009.'] },
  'sc-freiburg': { founded: 1904, lines: ['Der Sportclub aus dem Breisgau.'] },
  'fc-heidenheim': { lines: ['Der FCH von der Ostalb.'], seasons: { '2023/24': 'Für Heidenheim ist das die allererste Bundesliga-Saison.' } },
  'hertha-bsc': { founded: 1892, lines: ['Die Alte Dame aus Berlin, zu Hause im Olympiastadion.'] },
  'vfl-bochum': { lines: ['Der VfL Bochum von der Castroper Straße.'] },
  'real-madrid': { founded: 1902, lines: ['Die Königlichen aus dem Santiago Bernabéu.', 'Real Madrid – Rekordsieger im Europapokal der Landesmeister und der Champions League.'] },
  'fc-barcelona': { founded: 1899, lines: ['Barça – mehr als ein Verein, sagen sie in Katalonien.'] },
  'atletico-madrid': { founded: 1903, lines: ['Die Rojiblancos von Atlético.'] },
  'athletic-club': { founded: 1898, lines: ['Athletic aus Bilbao setzt traditionell nur auf Spieler aus dem Baskenland.'] },
  'sevilla-fc': { founded: 1890, lines: ['Sevilla – der Rekordsieger der Europa League.'] },
  'valencia-cf': { founded: 1919, lines: ['Valencia, zu Hause im Mestalla.'] },
  'real-betis': { founded: 1907, lines: ['Real Betis aus Sevilla.'] },
  'villarreal-cf': { founded: 1923, lines: ['Das Gelbe U-Boot aus Villarreal.'] },
  'real-sociedad': { founded: 1909, lines: ['Real Sociedad aus San Sebastián.'] },
  'manchester-united': { founded: 1878, lines: ['Manchester United aus dem Old Trafford, dem Theater der Träume.'] },
  'manchester-city': { founded: 1880, lines: ['Manchester City, die Citizens.'] },
  'liverpool-fc': { founded: 1892, lines: ['An der Anfield Road singen sie: You\'ll never walk alone.'] },
  'arsenal-fc': { founded: 1886, lines: ['Die Gunners aus Nord-London.'] },
  'chelsea-fc': { founded: 1905, lines: ['Chelsea von der Stamford Bridge.'] },
  'tottenham-hotspur': { founded: 1882, lines: ['Die Spurs aus Nord-London.'] },
  'everton-fc': { founded: 1878, lines: ['Everton, die Toffees aus Liverpool.'] },
  'newcastle-united': { founded: 1892, lines: ['Newcastle, die Magpies aus dem St James\' Park.'] },
  'leicester-city': { founded: 1884, lines: ['Die Foxes aus Leicester.'], seasons: { '2015/16': 'Das ist die Saison des Märchens: Leicester wurde als krasser Außenseiter englischer Meister.' } },
  'west-ham-united': { founded: 1895, lines: ['Die Hammers aus dem Osten Londons.'] },
  'aston-villa': { founded: 1874, lines: ['Aston Villa aus Birmingham.'] },
};

const DERBIES = [
  ['borussia-dortmund', 'fc-schalke', 'das Revierderby'],
  ['fc-bayern-munchen', 'borussia-dortmund', 'der deutsche Klassiker'],
  ['hamburger-sv', 'sv-werder-bremen', 'das Nordderby'],
  ['fc-koln', 'borussia-monchengladbach', 'das rheinische Derby'],
  ['hertha-bsc', 'fc-union-berlin', 'das Berliner Stadtderby'],
  ['real-madrid', 'fc-barcelona', 'der Clásico'],
  ['real-madrid', 'atletico-madrid', 'das Madrider Derby'],
  ['sevilla-fc', 'real-betis', 'das Derby von Sevilla'],
  ['fc-barcelona', 'rcd-espanyol', 'das Stadtderby von Barcelona'],
  ['athletic-club', 'real-sociedad', 'das baskische Derby'],
  ['manchester-united', 'manchester-city', 'das Manchester-Derby'],
  ['liverpool-fc', 'everton-fc', 'das Merseyside-Derby'],
  ['arsenal-fc', 'tottenham-hotspur', 'das Nord-London-Derby'],
  ['liverpool-fc', 'manchester-united', 'das Nordwest-Derby'],
];

/** Platz in der Liga nach Punkten pro Spiel (aus den Teamdaten derselben Saison) */
function leagueRank(teamId, season) {
  const t = data.findTeam(teamId);
  if (!t?.league) return null;
  const rows = [];
  for (const x of data.allTeams()) {
    if (x.league !== t.league || x.pack !== t.pack) continue;
    const s = x.seasons?.find((y) => y.season === season);
    if (s?.record?.ppg != null) rows.push([x.id, s.record.ppg]);
  }
  if (rows.length < 10) return null;
  rows.sort((a, b) => b[1] - a[1]);
  const i = rows.findIndex((r) => r[0] === teamId);
  return i < 0 ? null : { rank: i + 1, of: rows.length, ppg: rows[i][1] };
}

function teamOvr(side) {
  const st = (side.starting || []).map((i) => side.players[i]).filter(Boolean);
  if (!st.length) return 0;
  return st.reduce((a, p) => a + (p.ovr || data.playerOvr(p) || 0), 0) / st.length;
}

/**
 * Fakten für ein Spiel. cfg = { home, away } (TeamSetups aus data.buildSetup)
 * → { intro: [Sätze für die ersten Minuten], idle: [Sätze für ruhige Phasen], player: Map(name → Infos) }
 */
export function build(cfg) {
  const sides = [cfg.home, cfg.away].filter(Boolean);
  const intro = [];
  const idle = [];
  const player = new Map();
  if (sides.length < 2) return { intro, idle, player };
  const [h, a] = sides;
  const T = (s) => s.name;

  // Derby, Zeitreise
  const d = DERBIES.find(([x, y]) => (x === h.id && y === a.id) || (x === a.id && y === h.id));
  if (h.id === a.id && h.season !== a.season) {
    intro.push(`Ein Duell der Epochen: ${T(h)} aus der Saison ${h.season} gegen ${T(a)} aus ${a.season}.`);
  } else if (d) {
    const D = d[2][0].toUpperCase() + d[2].slice(1);
    intro.push(pick([`Heute steht ${d[2]} an – da ist immer etwas mehr drin als in einem normalen Spiel.`, `${D}! Für die Fans das Spiel des Jahres.`]));
  }

  // Favorit nach Stärke
  const oh = teamOvr(h), oa = teamOvr(a);
  if (Math.abs(oh - oa) >= 3) {
    const [fav, und] = oh > oa ? [h, a] : [a, h];
    idle.push(pick([`Auf dem Papier ist ${T(fav)} klarer Favorit – aber Fußball wird auf dem Platz entschieden.`, `${T(und)} geht als Außenseiter in diese Partie.`]));
  } else {
    idle.push('Zwei Mannschaften auf Augenhöhe – das kann in beide Richtungen gehen.');
  }

  const same = h.id === a.id && h.season === a.season;
  for (const s of same ? [h] : sides) {
    const club = CLUBS[s.id];
    const t = data.findTeam(s.id);
    const r = leagueRank(s.id, s.season);
    if (r) {
      const ppg = komma(r.ppg, 2);
      if (r.rank === 1) idle.push(`${T(s)} holte in der Saison ${s.season} im Schnitt ${ppg} Punkte pro Spiel – die beste Ausbeute der Liga.`);
      else if (r.rank <= 4) idle.push(`${T(s)} spielte ${s.season} oben mit, mit ${ppg} Punkten pro Spiel.`);
      else if (r.rank <= 7) idle.push(`${T(s)} spielte ${s.season} in der oberen Tabellenhälfte mit.`);
      else if (r.rank > r.of - 3) idle.push(`Für ${T(s)} war ${s.season} eine schwere Saison, mit nur ${ppg} Punkten pro Spiel ganz unten in der Tabelle.`);
      else idle.push(`${T(s)} landete ${s.season} im Mittelfeld der Tabelle.`);
    }
    // Trend zur Vorsaison
    const ss = t?.seasons || [];
    const i = ss.findIndex((x) => x.season === s.season);
    if (i > 0 && ss[i].record?.ppg != null && ss[i - 1].record?.ppg != null) {
      const diff = ss[i].record.ppg - ss[i - 1].record.ppg;
      if (diff > 0.35) idle.push(`${T(s)} hat sich im Vergleich zur Vorsaison deutlich gesteigert.`);
      else if (diff < -0.35) idle.push(`${T(s)} lief es in der Vorsaison noch deutlich besser.`);
    }
    if (club) {
      if (club.seasons?.[s.season]) intro.push(club.seasons[s.season]);
      if (club.founded && Math.random() < 0.6) idle.push(`${T(s)} wurde ${club.founded} gegründet.`);
      for (const l of club.lines) idle.push(l);
    }
    // Spieler: Torschützen, Vorlagen, Alter, Karten, Größe
    const st = (s.starting || []).map((k) => s.players[k]).filter(Boolean);
    const scorer = [...st].sort((x, y) => (y.stats?.goals || 0) - (x.stats?.goals || 0))[0];
    if (scorer?.stats?.goals >= 8) {
      intro.push(pick([`Bei ${T(s)} muss man auf ${scorer.name} achten – ${scorer.stats.goals} Tore in dieser Saison.`, `${scorer.name} ist der Mann für die Tore bei ${T(s)}: ${scorer.stats.goals} Treffer in der Saison.`]));
    }
    const ass = [...st].sort((x, y) => (y.stats?.assists || 0) - (x.stats?.assists || 0))[0];
    if (ass && ass !== scorer && ass.stats?.assists >= 7) idle.push(`${ass.name} hat in dieser Saison schon ${ass.stats.assists} Tore vorbereitet.`);
    const ages = st.map((p) => p.age).filter((x) => x > 0);
    if (ages.length >= 8) {
      const avg = ages.reduce((x, y) => x + y, 0) / ages.length;
      if (avg < 25.3) idle.push(`Eine junge Startelf von ${T(s)}: im Schnitt ${komma(avg)} Jahre.`);
      if (avg > 29) idle.push(`${T(s)} setzt auf Erfahrung – die Startelf ist im Schnitt ${komma(avg)} Jahre alt.`);
    }
    const young = st.filter((p) => p.age && p.age <= 19).sort((x, y) => x.age - y.age)[0];
    if (young) idle.push(`${young.name} ist erst ${young.age} Jahre alt – ein großes Talent.`);
    const old = st.filter((p) => p.age >= 35).sort((x, y) => y.age - x.age)[0];
    if (old) idle.push(`Mit ${old.age} Jahren ist ${old.name} der Routinier bei ${T(s)}.`);
    if (s.formation) idle.push(`${T(s)} spielt heute im ${s.formation.replace(/-/g, ' ')}.`);
    const press = s.tactics?.pressing;
    if (press >= 0.68) idle.push(`${T(s)} presst hoch und früh – der Gegner hat kaum Zeit am Ball.`);
  }
  for (const s of sides) for (const p of s.players) if (!player.has(p.name)) player.set(p.name, { ...p, team: s === h ? 0 : 1 });
  const uniq = (l) => [...new Set(l)];
  return { intro: uniq(intro), idle: shuffle(uniq(idle)), player };
}

function shuffle(a) {
  for (let i = a.length - 1; i > 0; i--) {
    const j = Math.floor(Math.random() * (i + 1));
    [a[i], a[j]] = [a[j], a[i]];
  }
  return a;
}

/** Bemerkung zu einem Spieler in einer Szene (einmal je Spieler und Art) – oder null */
export function about(f, name, what, used) {
  const p = f.player.get(name);
  if (!p) return null;
  const key = name + ':' + what;
  if (used.has(key)) return null;
  const g = p.stats?.goals || 0;
  let s = null;
  if (what === 'shot' && g >= 10) s = pick([`${g} Saisontore hat ${fam(name)} schon.`, `Der weiß, wo das Tor steht – ${g} Treffer in dieser Saison.`]);
  else if (what === 'goal') {
    if (p.age && p.age <= 20) s = `Und das mit gerade einmal ${p.age} Jahren!`;
    else if (g >= 15) s = `Für ${fam(name)} ist das schon gewohnt – ${g} Tore hatte er in der Saison.`;
    else if (g === 0 && p.stats?.games >= 10) s = `Und das ist ganz besonders: In der ganzen Saison hatte ${fam(name)} noch kein Tor erzielt!`;
    else if (['IV', 'LV', 'RV', 'ZDM'].includes(p.pos)) s = `Ein Tor vom ${p.pos === 'ZDM' ? 'Sechser' : 'Verteidiger'} – das sieht man nicht alle Tage.`;
  } else if (what === 'header' && p.height >= 190) s = `Mit ${komma(p.height / 100, 2)} Metern ist ${fam(name)} in der Luft kaum zu verteidigen.`;
  else if (what === 'foul' && (p.stats?.yellow || 0) >= 7) s = `${fam(name)} ist kein Kind von Traurigkeit – ${p.stats.yellow} Gelbe Karten in der Saison.`;
  else if (what === 'pass' && (p.stats?.assists || 0) >= 8) s = `${fam(name)} – ${p.stats.assists} Vorlagen in dieser Saison, ein echter Spielmacher.`;
  if (s) used.add(key);
  return s;
}

export { ORD, yearOf };
