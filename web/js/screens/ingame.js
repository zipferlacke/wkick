// Pausenmenü, Auswechseln, Taktik im Spiel, Einstellungen im Spiel, Endergebnis.
import { legend, hint } from '../hints.js';
import { html, raw, register, show, rerender, back } from '../ui.js';
import { match, setPaused, stopMatch, sendCommand, myTeams } from '../game.js';
import { engine } from '../engine.js';
import { settings, saveSettings, matchSettings, rulesFrom } from '../state.js';
import { confirm, banner } from '../wuefl.js';
import { settingsForm, bindSettingsForm } from './setup.js';

const INJ = ['', 'angeschlagen', 'verletzt', 'schwer verletzt'];
const status = (p) => [p.injury ? INJ[p.injury] : '', p.yellow ? '🟨'.repeat(p.yellow) : '', p.red ? '🟥' : ''].filter(Boolean).join(' ');

function roster() {
  return match.roster || engine.roster();
}

register('stats', {
  access: 'any',
  render: () => {
    const h = match.hud;
    const r = roster();
    if (!h || !r) return '<p>Keine Daten</p>' + legend([['back', 'Zurück', 'data-back']]);
    const [a, b] = h.stats;
    const poss = Math.round((100 * a.possession_ticks) / Math.max(1, a.possession_ticks + b.possession_ticks));
    const rows = [
      ['Ballbesitz', `${poss} %`, `${100 - poss} %`],
      ['Schüsse', a.shots, b.shots],
      ['Aufs Tor', a.on_target, b.on_target],
      ['Pässe (angekommen)', `${a.passes} (${a.passes_ok})`, `${b.passes} (${b.passes_ok})`],
      ['Ecken', a.corners, b.corners],
      ['Fouls', a.fouls, b.fouls],
      ['Abseits', a.offsides, b.offsides],
      ['Gelb / Rot', `${a.yellow} / ${a.red}`, `${b.yellow} / ${b.red}`],
    ];
    const scorers = (t) => r.teams[t].lineup.concat(r.teams[t].bench, r.teams[t].subbed_off).filter((p) => p && p.goals).map((p) => `${p.name}${p.goals > 1 ? ' ×' + p.goals : ''}`).join(', ');
    return html`<div class="card stats">
      <h2>${r.teams[0].name} ${h.score[0]} : ${h.score[1]} ${r.teams[1].name}</h2>
      <p class="hint">${scorers(0) || '–'} | ${scorers(1) || '–'}</p>
      <table>${rows.map(([l, x, y]) => html`<tr><td>${x}</td><th>${l}</th><td>${y}</td></tr>`)}</table>
      </div>${raw(legend([['back', 'Zurück', 'data-back']]))}`;
  },
  mount(el) { el.querySelector('[data-back]')?.addEventListener('click', () => back()); },
});

register('result', {
  render: () => {
    const h = match.hud;
    const r = roster();
    const score = h ? `${h.score[0]} : ${h.score[1]}` : '';
    return html`<div class="card result">
      <h1>Abpfiff</h1>
      <h2>${r?.teams[0].name || ''} <b>${score}</b> ${r?.teams[1].name || ''}</h2>
      <nav class="menu-list">
        <button class="button" data-shape="full" data-stats><span class="msr">bar_chart</span> Statistik</button>
        <button class="button hightlight" data-shape="full" data-menu autofocus><span class="msr">home</span> Hauptmenü</button>
      </nav></div>`;
  },
  mount(el) {
    el.querySelector('[data-stats]').addEventListener('click', () => show('stats'));
    el.querySelector('[data-menu]').addEventListener('click', () => { stopMatch(); show('main', {}, { replace: true }); });
  },
  back() { return false; },
});

// settingsForm wird im Online-Bildschirm wiederverwendet
export { settingsForm, bindSettingsForm };
