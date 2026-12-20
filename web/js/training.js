// Training: Übungen auf der Startseite (unter den drei Modi) und die Anzeige im Spiel.
// Die Übungen selbst laufen in der Engine (game/src/sim/training.rs).
import * as data from './data.js';
import { input, PAD_PROFILES } from './input.js';
import { keyLabel, family } from './hints.js';
import { settings, selection, deviceSide, matchSettings, weatherFrom } from './state.js';

export const DRILLS = [
  { id: 'basics', icon: 'school', title: 'Grundlagen', text: 'Schritt für Schritt: Laufen, Sprint, Pass, Steilpass, Flanke, Schuss, Trick, Tor' },
  { id: 'wall', icon: 'sports_soccer', title: 'Torwand', text: 'Kein Torwart, eine Wand im Tor – nur die vier Ecken sind frei. Wie viele triffst du?' },
  { id: 'two_vs_three', icon: 'diversity_3', title: '2 gegen 3', text: 'Zu zweit gegen drei Verteidiger und den Torwart – mit Mitspieler oder zweitem Controller' },
];

/** Aufgaben der Grundlagen: Text + Aktion für das Tastensymbol */
const STEPS = {
  move: { text: 'Lauf mit dem Ball los', act: 'move', hint: 'Richtung halten' },
  sprint: { text: 'Sprinte 10 Meter', act: 'sprint', hint: 'gedrückt halten und laufen' },
  pass: { text: 'Spiel einen Pass zum Mitspieler', act: 'pass', hint: 'in seine Richtung zielen' },
  through: { text: 'Spiel einen langen Ball in den Lauf', act: 'through', hint: 'Mitspieler läuft in die Tiefe' },
  lob: { text: 'Schlag eine Flanke / einen hohen Ball', act: 'lob', hint: 'am besten von außen' },
  shot: { text: 'Schieß aufs Tor', act: 'shoot', hint: 'länger halten = fester' },
  trick: { text: 'Mach einen Trick', act: 'skill', hint: 'halten + Stick, z. B. Übersteiger' },
  goal: { text: 'Und jetzt: Tor!', act: 'shoot', hint: 'zeig, was du gelernt hast' },
};

const FACE = { xbox: ['A', 'B', 'X', 'Y'], ps: ['✕', '○', '□', '△'], switch: ['B', 'A', 'Y', 'X'] };
const FACE_CLS = ['g-green', 'g-red', 'g-blue', 'g-yellow'];
const OTHER = { xbox: ['LB', 'RB', 'LT', 'RT'], ps: ['L1', 'R1', 'L2', 'R2'], switch: ['L', 'R', 'ZL', 'ZR'] };

/** Tastensymbol einer Spielaktion (pass, shoot, lob, through, sprint, skill …) für ein Gerät */
export function actionGlyph(action, device = input.lastDevice || 'kb1') {
  if (action === 'move') {
    if (family(device) === 'kb') {
      const b = input.bindings[device === 'kb2' ? 'kb2' : 'kb1'];
      return `<kbd class="glyph key">${[b.up, b.left, b.down, b.right].map(keyLabel).join('')}</kbd>`;
    }
    return '<span class="glyph pill">linker Stick</span>';
  }
  const fam = family(device);
  if (fam === 'kb') {
    const b = input.bindings[device === 'kb2' ? 'kb2' : 'kb1'];
    return `<kbd class="glyph key">${keyLabel(b[action])}</kbd>`;
  }
  const map = input.padMap?.(device) || PAD_PROFILES.standard.map;
  const i = map[action];
  if (i != null && i <= 3) return `<span class="glyph face ${FACE_CLS[i]}">${FACE[fam]?.[i] ?? i}</span>`;
  if (i != null && i >= 4 && i <= 7) return `<span class="glyph pill">${OTHER[fam]?.[i - 4] ?? i}</span>`;
  return `<span class="glyph pill">${i ?? '?'}</span>`;
}

export function menuHtml() {
  return `<section class="training-menu">
    <h2><span class="msr">flag</span> Training</h2>
    <div class="training-row">
      ${DRILLS.map((d, i) => `<button class="training-tile ${i === 0 ? 'first' : ''}" data-training="${d.id}" data-key="t-${d.id}">
        <span class="msr">${d.icon}</span><b>${d.title}</b><small>${d.text}</small></button>`).join('')}
    </div>
  </section>`;
}

/** Übung starten: alle angemeldeten Geräte spielen auf der eigenen Seite */
export async function startTraining(kind, device, startMatch) {
  await data.loadPacks();
  const pick = (s) => selection[s] || (() => { const t = data.allTeams()[s] || data.allTeams()[0]; return { teamId: t.id, pack: t.pack, season: t.seasons[t.seasons.length - 1].season, kit: 'home' }; })();
  const home = data.buildSetup(pick(0));
  const away = data.buildSetup(pick(1), home.kit);
  const devs = [device, ...[...deviceSide].filter(([d, s]) => s !== 0 && d !== device).map(([d]) => d)];
  // zwei Spieler nur bei „2 gegen 3“
  const use = kind === 'two_vs_three' ? devs.slice(0, 2) : [device];
  const assignments = use.map((d, slot) => ({ device: d, slot, team: 0 }));
  const cfg = {
    home, away,
    rules: { max_subs: 0, offside: false, fouls: kind === 'two_vs_three', cards: false, injuries: false, half_minutes: 45 },
    weather: { ...weatherFrom(matchSettings), kind: 'clear', intensity: 0 },
    seed: Math.floor(Math.random() * 1e9),
    difficulty: Number(matchSettings.difficulty),
    controllers: assignments.map((a) => ({ slot: a.slot, team: 0, assist: settings.assist?.[a.device] || 'semi' })),
    training: kind,
  };
  return startMatch(cfg, { mode: 'local', assignments });
}

// ------------------------------------------------------------ Anzeige im Spiel

let el = null;
let lastStep = -1;
export function hud(h) {
  const tr = h?.training;
  if (!tr) { el?.remove(); el = null; lastStep = -1; return; }
  if (!el || !el.isConnected) {
    el = document.createElement('div');
    el.className = 'training-hud';
    (document.getElementById('hud') || document.body).append(el);
  }
  const dev = input.lastDevice || 'kb1';
  let body;
  if (tr.kind === 'basics') {
    const st = STEPS[tr.step] || STEPS.goal;
    body = tr.done
      ? '<b class="done"><span class="msr">emoji_events</span> Geschafft – alle Grundlagen erledigt!</b><small>Weiter so – oder im Pausenmenü beenden und eine andere Übung wählen.</small>'
      : `<small>Aufgabe ${tr.step_index + 1} / ${tr.steps}</small><b>${st.text}: ${actionGlyph(st.act, dev)}</b><small>${st.hint}</small>
         ${tr.progress > 0 ? `<i class="bar"><i style="width:${Math.round(tr.progress * 100)}%"></i></i>` : ''}`;
    if (tr.step_index !== lastStep && lastStep >= 0) el.classList.add('flash');
    lastStep = tr.step_index;
    setTimeout(() => el?.classList.remove('flash'), 600);
  } else if (tr.kind === 'wall') {
    body = `<small>Torwand – nur die vier Ecken sind frei</small><b>${tr.hits} Treffer · ${tr.attempts} Schüsse</b><small>Schuss ${actionGlyph('shoot', dev)} · halten = fester, Stick = Ecke</small>`;
  } else {
    body = `<small>2 gegen 3</small><b>${tr.hits} Tore</b><small>Pass ${actionGlyph('pass', dev)} · Schuss ${actionGlyph('shoot', dev)} · Steilpass ${actionGlyph('through', dev)}</small>`;
  }
  if (el.dataset.body !== body) { el.innerHTML = body; el.dataset.body = body; }
}
