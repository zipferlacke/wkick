// Pausenmenü (gemeinsam – jeder Controller darf es bedienen) und Highlights.
import { html, raw, register, show, back, rerender, hideAll } from '../ui.js';
import { match, setPaused, stopMatch } from '../game.js';
import { engine } from '../engine.js';
import { confirm, banner } from '../wuefl.js';
import * as diag from '../diag.js';
import { legend } from '../hints.js';
import { input } from '../input.js';
import { openTeamView, setLiveOwners, openLiveSides } from './classic.js';
import * as replay from '../replay.js';
import { settings, saveSettings } from '../state.js';
import * as hud from '../hud.js';

register('pause', {
  access: 'any',
  render: () => {
    const h = match.hud;
    const r = match.roster;
    const n = replay.highlights.filter(replay.available).length;
    return html`<div class="pause card">
      <h2><span class="msr">pause_circle</span> Pause</h2>
      ${h && r ? raw(html`<p class="score-line">${r.teams[0].name} <b>${h.score[0]} : ${h.score[1]}</b> ${r.teams[1].name} · ${h.minute}. Minute</p>`) : ''}
      <div class="pause-grid">
        <button class="pause-tile big" data-act="team" data-key="p-team"><span class="msr">groups</span><b>Mannschaft</b><small>Aufstellung, Formation, Taktik, Wechsel</small></button>
        <div class="pause-side">
          <div class="pause-tiles">
            <button class="pause-tile" data-act="settings" data-key="p-settings"><span class="msr">tune</span><b>Einstellungen &amp; Steuerung</b></button>
            ${match.mode === 'local' ? raw(html`<button class="pause-tile" data-act="sides" data-key="p-sides"><span class="msr">sports_esports</span><b>Controller &amp; Computer</b><small>Spieler dazu / weg</small></button>`) : ''}
          </div>
          <nav class="pause-list">
            <button class="button" data-shape="full" data-act="highlights" data-key="p-hl" ${n ? '' : 'disabled'}><span class="msr">movie</span> Highlights ${n ? `(${n})` : '– noch keine'}</button>
            <button class="button" data-shape="full" data-act="stats" data-key="p-stats"><span class="msr">bar_chart</span> Statistik</button>
            <button class="button" data-shape="full" data-act="radar" data-key="p-radar"><span class="msr">radar</span> Radar ${settings.radar === 'off' ? 'einblenden' : 'ausblenden'}</button>
            ${diag.enabled() ? raw(html`<button class="button" data-shape="full" data-act="mark" data-key="p-mark"><span class="msr">flag</span> Moment markieren</button>
            <button class="button" data-shape="full" data-act="savelog" data-key="p-savelog"><span class="msr">save</span> Test-Protokoll speichern</button>`) : ''}
          </nav>
        </div>
        ${match.cfg?.training ? raw(html`<button class="button" data-shape="full" data-act="trainreset" data-key="p-trainreset" style="grid-column: 1 / -1"><span class="msr">restart_alt</span> Übung neu aufbauen</button>`) : ''}
        <div class="pause-bar">
          <button class="button hightlight resume" data-act="resume" data-key="p-resume" autofocus><span class="msr">play_arrow</span> Fortsetzen</button>
          <button class="button quit" data-act="quit" data-key="p-quit"><span class="msr">logout</span> Spiel beenden</button>
        </div>
      </div>
      ${raw(legend([['back', 'Fortsetzen', 'data-act="resume"'], ['nav', 'Bewegen'], ['confirm', 'Auswählen']]))}
    </div>`;
  },
  mount(el) {
    setLiveOwners();
    el.addEventListener('click', async (e) => {
      const b = e.target.closest('[data-act]');
      if (!b) return;
      switch (b.dataset.act) {
        case 'resume': setPaused(false); break;
        case 'team': openTeamView('overview'); break;
        case 'settings': openTeamView('settings'); break;
        case 'sides': openLiveSides(); break;
        case 'highlights': show('highlights'); break;
        case 'stats': show('stats'); break;
        case 'radar':
          settings.radar = settings.radar === 'off' ? 'on' : 'off';
          saveSettings();
          hud.setRadar(settings.radar !== 'off');
          rerender();
          break;
        case 'trainreset':
          engine.command({ t: 'training_reset' });
          setPaused(false);
          break;
        case 'mark':
          diag.mark('Pausenmenü');
          banner('Moment markiert – kurz vor der Pause', 'info', 1800);
          break;
        case 'savelog': {
          const p = await diag.save();
          if (p) banner(`Test-Protokoll: ${p}`, 'success', 6000);
          break;
        }
        case 'quit':
          if (await confirm('Spiel beenden?', 'Das laufende Spiel wird abgebrochen.', 'Beenden', 'Weiterspielen', 'warning')) {
            stopMatch();
            show('main', {}, { replace: true });
          }
          break;
        default:
      }
    });
  },
  back() { setPaused(false); return false; },
});

// ------------------------------------------------------------------ Highlights

register('highlights', {
  access: 'any',
  render: () => {
    const list = replay.highlights.filter(replay.available).slice().reverse();
    return html`<div class="pause card">
      <h2><span class="msr">movie</span> Highlights</h2>
      <nav class="menu-list">${list.map((h, i) => html`
        <button class="button" data-shape="full" data-hl="${replay.highlights.indexOf(h)}" data-key="hl${i}" ${i === 0 ? 'autofocus' : ''}>
          <span class="msr">${h.icon}</span> ${h.minute}. ${h.label} – ${h.text}</button>`)}
        ${list.length ? '' : raw('<p class="hint">Noch keine Szenen.</p>')}
      </nav>
      ${raw(legend([['back', 'Zurück', 'data-back'], ['nav', 'Bewegen'], ['confirm', 'Abspielen']]))}
    </div>`;
  },
  mount(el) {
    el.querySelector('[data-back]')?.addEventListener('click', () => back());
    el.querySelectorAll('[data-hl]').forEach((b) => b.addEventListener('click', () => play(replay.highlights[Number(b.dataset.hl)])));
  },
});

/** Szene abspielen: Bestätigen = Pause/Weiter, links/rechts = spulen, oben = Zeitlupe, Zurück = Ende */
function play(h) {
  const frames = replay.clip(h);
  if (!frames.length) return;
  hideAll();
  const hud = document.getElementById('overlay');
  hud.innerHTML = `<div class="replay-bar"><span class="replay-tag"><span class="msr">replay</span> Wiederholung</span>
    <b>${h.minute}. ${h.label} – ${h.text.replace(/</g, '&lt;')}</b><i class="replay-prog"><i></i></i>
    ${legend([['back', 'Ende', 'data-replay-end'], ['confirm', 'Pause'], ['nav', 'Spulen / Zeitlupe']])}</div>`;
  hud.hidden = false;
  hud.classList.add('replay');
  engine.replayStart();
  let pos = 0, paused = false, slow = 1, last = performance.now(), acc = 0, running = true;
  const prog = hud.querySelector('.replay-prog i');
  const end = () => {
    if (!running) return;
    running = false;
    input.removeEventListener('nav', onNav);
    engine.replayStop();
    hud.classList.remove('replay');
    hud.innerHTML = '';
    show('pause', {}, {});
    show('highlights');
  };
  const onNav = (e) => {
    const d = e.detail.dir;
    if (d === 'back') end();
    else if (d === 'confirm') paused = !paused;
    else if (d === 'left') pos = Math.max(0, pos - replay.fps * 2);
    else if (d === 'right') pos = Math.min(frames.length - 1, pos + replay.fps * 2);
    else if (d === 'up' || d === 'down') slow = slow === 1 ? 0.35 : 1;
  };
  input.addEventListener('nav', onNav);
  hud.querySelector('[data-replay-end]')?.addEventListener('click', end);
  const tick = (now) => {
    if (!running) return;
    const dt = (now - last) / 1000;
    last = now;
    if (!paused) acc += dt * replay.fps * slow;
    while (acc >= 1) { acc -= 1; pos++; }
    if (pos >= frames.length) { end(); return; }
    engine.replayFrame(frames[pos]);
    prog.style.width = `${(pos / (frames.length - 1)) * 100}%`;
    requestAnimationFrame(tick);
  };
  requestAnimationFrame(tick);
}

export { rerender };
