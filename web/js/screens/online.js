// Online: offene Spiele finden (ohne Code), Spiel eröffnen (öffentlich oder mit
// eigenem Code), mit Code beitreten, danach gemeinsame Vorbereitung.
import { legend, hint } from '../hints.js';
import { html, raw, register, show, rerender, back } from '../ui.js';
import { lobby, lobbyUrl } from '../net/lobby.js';
import { Session } from '../net/session.js';
import { settings, saveSettings, matchSettings, rulesFrom, weatherFrom } from '../state.js';
import { banner, confirm } from '../wuefl.js';
import * as data from '../data.js';
import { teamCard, bindTeamCards, settingsForm, bindSettingsForm } from './setup.js';

let tab = 'list';
let games = [];
let listTimer = 0;
let session = null;

function myName() {
  return settings.playerName || 'Spieler';
}

register('online', {
  render: () => {
    if (!lobbyUrl()) {
      return html`<h2><span class="msr">wifi</span> Online spielen</h2>
        <div class="card"><p>Für Online-Spiele brauchst du einen Lobby-Server (die Datei <code>server/api.php</code> auf einem PHP-Webspace).</p>
        <label>Adresse von api.php <input type="text" data-url placeholder="https://deine-seite.de/wkick/api.php" autofocus></label>
        <button class="button hightlight" data-save-url>Speichern</button></div>
        ${raw(legend([['back', 'Zurück', 'data-back'], ['nav', 'Bewegen'], ['confirm', 'Auswählen']]))}`;
    }
    const tabs = html`<div class="tabs">
      <button class="button ${tab === 'list' ? 'active' : ''}" data-tab="list">Offene Spiele</button>
      <button class="button ${tab === 'host' ? 'active' : ''}" data-tab="host">Spiel eröffnen</button>
      <button class="button ${tab === 'code' ? 'active' : ''}" data-tab="code">Mit Code beitreten</button></div>`;
    let body;
    if (tab === 'list') {
      body = games.length
        ? html`<div class="game-list">${games.map((g) => html`<button class="button" data-shape="full" data-join="${g.lobby}" data-key="g${g.lobby}">
            <span class="msr">sports_soccer</span> <b>${g.name}</b> <small>wartet seit ${Math.max(0, Math.round(g.age))} s</small></button>`)}</div>`
        : html`<div class="card"><p>Gerade wartet niemand. Eröffne selbst ein Spiel – jeder kann dann ohne Code beitreten.</p></div>`;
    } else if (tab === 'host') {
      body = html`<div class="card form-grid">
        <label>Dein Name <input type="text" data-name value="${myName()}" maxlength="24"></label>
        <label class="toggle"><input type="checkbox" data-shape="toggle" data-public checked> In der Liste anzeigen (jeder kann beitreten)</label>
        <label>Eigener Code (optional, für private Spiele) <input type="text" data-code maxlength="12" placeholder="z. B. florian"></label>
        <button class="button hightlight" data-host><span class="msr">add_circle</span> Spiel eröffnen</button></div>`;
    } else {
      body = html`<div class="card form-grid">
        <label>Code <input type="text" data-joincode maxlength="12" autofocus></label>
        <button class="button hightlight" data-codejoin><span class="msr">login</span> Beitreten</button></div>`;
    }
    return html`<h2><span class="msr">wifi</span> Online spielen</h2>${raw(tabs)}${raw(body)}
      ${raw(legend([['back', 'Zurück', 'data-back'], ['nav', 'Bewegen'], ['confirm', 'Auswählen']]))}`;
  },
  mount(el) {
    el.querySelector('[data-save-url]')?.addEventListener('click', () => {
      settings.lobbyUrl = el.querySelector('[data-url]').value.trim();
      saveSettings();
      rerender();
    });
    el.querySelectorAll('[data-tab]').forEach((b) => b.addEventListener('click', () => { tab = b.dataset.tab; rerender(); }));
    el.querySelectorAll('[data-join]').forEach((b) => b.addEventListener('click', () => joinGame(b.dataset.join, '')));
    el.querySelector('[data-codejoin]')?.addEventListener('click', () => {
      const c = el.querySelector('[data-joincode]').value.trim();
      if (c) joinGame('', c);
    });
    el.querySelector('[data-host]')?.addEventListener('click', async () => {
      const name = el.querySelector('[data-name]').value.trim() || 'Spieler';
      settings.playerName = name;
      saveSettings();
      try {
        session = await Session.host(name, el.querySelector('[data-public]').checked, el.querySelector('[data-code]').value.trim());
        session.ms = { ...matchSettings };
        show('online-lobby');
      } catch (e) { banner(e.message, 'error', 6000); }
    });
    el.querySelector('[data-back]')?.addEventListener('click', () => back());
    if (lobbyUrl() && tab === 'list') {
      const refresh = async () => {
        try {
          const r = await lobby.list();
          const before = JSON.stringify(games.map((g) => g.lobby));
          games = r.games || [];
          if (JSON.stringify(games.map((g) => g.lobby)) !== before) rerender();
        } catch (e) { console.warn(e); }
      };
      refresh();
      listTimer = setInterval(refresh, 3000);
    }
  },
  unmount() { clearInterval(listTimer); },
});

async function joinGame(lobbyId, code) {
  try {
    session = await Session.join(lobbyId, code, myName());
    show('online-lobby');
  } catch (e) {
    banner(e.message, 'error', 6000);
  }
}

// ------------------------------------------------------------ Vorbereitung

let status = '';
let handlers = null;

register('online-lobby', {
  render: async () => {
    await data.loadPacks();
    const s = session;
    const me = s.side;
    const ms = s.ms || matchSettings;
    const sels = [null, null];
    sels[me] = s.mySel;
    sels[1 - me] = s.oppSel;
    const ready = (r) => (r ? '<span class="ok"><span class="msr">check_circle</span> bereit</span>' : '<span class="msr">hourglass_empty</span>');
    return html`<h2><span class="msr">wifi</span> Online-Spiel ${s.code ? raw(html`<small>Code: <b>${s.code}</b></small>`) : ''}</h2>
      <p class="card status"><span class="msr">${s.connected ? 'link' : 'sync'}</span> ${status}
        ${s.connected ? raw(html` · Gegner: <b>${s.oppName}</b>`) : ''}</p>
      <div class="setup">
        ${raw(teamCard(0, sels[0], { editable: me === 0 }))}
        <div class="card ready-box">
          <p>Heim ${raw(ready(me === 0 ? s.readyMe : s.readyOpp))}</p>
          <p>Gast ${raw(ready(me === 1 ? s.readyMe : s.readyOpp))}</p>
          <button class="button ${s.readyMe ? '' : 'hightlight'}" data-ready ${s.connected && s.mySel ? '' : 'disabled'}>
            <span class="msr">${s.readyMe ? 'close' : 'check'}</span> ${s.readyMe ? 'Doch nicht bereit' : 'Bereit'}</button>
          ${s.role === 'host' ? raw(html`<button class="button hightlight" data-kickoff ${s.readyMe && s.readyOpp ? '' : 'disabled'}><span class="msr">play_arrow</span> Anpfiff</button>`) : ''}
          <p class="hint">Alle Controller/Tastaturen an diesem Gerät steuern deinen Spieler.</p>
        </div>
        ${raw(teamCard(1, sels[1], { editable: me === 1 }))}
      </div>
      <details class="card" open><summary data-nav tabindex="0"><span class="msr">tune</span> Spieleinstellungen (Änderungen muss der Gegner bestätigen)</summary>${raw(settingsForm(ms, { editable: s.connected }))}</details>
      ${raw(legend([['back', 'Verlassen', 'data-leave'], ['nav', 'Bewegen'], ['confirm', 'Auswählen']]))}`;
  },
  mount(el) {
    const s = session;
    handlers = {
      change: () => rerender(),
      status: (e) => { status = { connected: 'Verbunden', connecting: 'Verbinde …', failed: 'Verbindung fehlgeschlagen' }[e.detail] || e.detail; rerender(); },
      closed: () => show('online', {}, { replace: true }),
    };
    for (const [k, f] of Object.entries(handlers)) s.addEventListener(k, f);
    bindTeamCards(el, (side) => (side === s.side ? s.mySel : s.oppSel), (side, sel) => { if (side === s.side) s.setSel(sel); });
    bindSettingsForm(el, s.ms || matchSettings, (k, v) => {
      const next = { ...(s.ms || matchSettings), [k]: v };
      s.proposeSettings(next);
      banner('Änderung an den Gegner geschickt …', 'info', 2500);
    });
    el.querySelector('[data-ready]').addEventListener('click', () => s.setReady(!s.readyMe));
    el.querySelector('[data-kickoff]')?.addEventListener('click', () => {
      try {
        const ms = s.ms || matchSettings;
        const home = data.buildSetup(s.mySel);
        const away = structuredClone(s.oppSetup);
        if (!away) throw new Error('Gegner hat noch kein Team gewählt.');
        if (s.oppAltKit && data.colorDist(home.kit.shirt, away.kit.shirt) < 110) away.kit = s.oppAltKit;
        s.start({ home, away, rules: rulesFrom(ms), weather: weatherFrom(ms), seed: Math.floor(Math.random() * 1e9), difficulty: Number(ms.difficulty) });
      } catch (e) {
        banner(e.message, 'error', 7000);
      }
    });
    el.querySelector('[data-leave]').addEventListener('click', async () => {
      if (await confirm('Lobby verlassen?', 'Die Verbindung wird getrennt.', 'Verlassen', 'Bleiben')) {
        s.close();
        session = null;
        show('online', {}, { replace: true });
      }
    });
  },
  unmount() {
    if (session && handlers) for (const [k, f] of Object.entries(handlers)) session.removeEventListener(k, f);
  },
  back() { el_leave(); return false; },
});

function el_leave() {
  document.querySelector('[data-leave]')?.click();
}
