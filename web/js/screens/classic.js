// Klassisch: gemeinsam an einem Gerät.
//  1. Seiten   – jedes Gerät schiebt sich nach Heim / Gast (oder bleibt in der Mitte)
//  2. Teams    – geteilt: Wappen + Name, Saison, Liga, Land; weiter, wenn beide bestätigt
//  3. Trikots  – geteilt: Bild + Name
//  4. Übersicht (wie Pausenmenü) – Aufstellung, Formation, Taktik, Einstellungen, Bereit, Beenden
// Die Übersicht ist auch das Pausenmenü im Spiel (live: Wechsel begrenzt).
import { legend, hint } from '../hints.js';
import { html, raw, register, show, rerender, back, control, actor, owns } from '../ui.js';
import { input, deviceName } from '../input.js';
import * as data from '../data.js';
import { crest, kitSvg, KIT_NAMES, countryName } from '../art.js';
import { selection, deviceSide, matchSettings, saveMatchSettings, rulesFrom, weatherFrom, settings, saveSettings, WEATHER_LABELS, TIME_LABELS } from '../state.js';
import { startMatch, match, setPaused, stopMatch, sendCommand } from '../game.js';
import { engine } from '../engine.js';
import { banner, confirm } from '../wuefl.js';
import { ballModeOf, controlsHtml, bindControls } from './controls.js';

const SIDE_NAMES = ['Heim', 'Gast'];
const flow = {
  humans: [false, false], // welche Seite hat Menschen
  confirmed: [false, false],
  cpuTouched: false,
  view: ['overview', 'overview'],
  entry: ['overview', 'overview'],
  done: [false, false],
  picked: [null, null],
  ready: [false, false],
  devs: [[], []], // Geräte je Seite
};

const devName = (id) => (id ? input.list().find((d) => d.id === id)?.name || deviceName(id) : 'Computer');

/** Reihenfolge der Spieler (1., 2., …) – der 1. ist der „erste Controller“, der die Menüs bestätigt */
const order = [];
function orderedDevices() {
  const list = input.list().map((d) => d.id);
  if (control.lead && !order.includes(control.lead)) order.unshift(control.lead);
  for (const d of list) if (!order.includes(d)) order.push(d);
  const lead = control.lead && list.includes(control.lead) ? [control.lead] : [];
  return [...lead, ...order.filter((d) => list.includes(d) && !lead.includes(d))];
}

function setupOwners() {
  const devs = orderedDevices();
  for (const s of [0, 1]) {
    const want = s === 0 ? -1 : 1;
    const mine = devs.filter((d) => deviceSide.get(d) === want);
    flow.humans[s] = mine.length > 0;
    flow.devs[s] = mine;
    // alle Geräte der Seite dürfen eingeben; die Computer-Seite bedient der erste Controller
    control.owners[s] = mine.length ? mine : [control.lead];
  }
}

/**
 * Team- und Trikotwahl: jede Seite bedienen nur ihre eigenen Geräte. Die Computer-Seite ist
 * gesperrt, bis die Menschen-Seite bestätigt hat – dann stellt sie der Mensch ein.
 */
function applyCpuLock() {
  for (const s of [0, 1]) {
    control.owners[s] = flow.humans[s] ? flow.devs[s] : flow.confirmed[1 - s] ? flow.devs[1 - s] : [];
  }
}
const cpuLocked = (s) => !flow.humans[s] && !flow.confirmed[1 - s];

/** Bestätigen umschalten; nimmt der Mensch zurück, wird auch die Computer-Seite wieder offen */
function toggleConfirm(s) {
  flow.confirmed[s] = !flow.confirmed[s];
  if (!flow.confirmed[s] && flow.humans[s] && !flow.humans[1 - s]) flow.confirmed[1 - s] = false;
  applyCpuLock();
}

/** Taste/Seite: wer darf Seite s bedienen? (Maus darf alles) */
const allowed = (s) => actor.device === 'mouse' || actor.device == null || owns(s, actor.device);
const ownerNames = (s) => control.owners[s].map(devName).join(' + ');

// ------------------------------------------------------------------ 1. Seiten

// Mitspieler kommen nur bewusst dazu: Tastaturen über „Spieler hinzufügen“,
// Controller zusätzlich mit Bestätigen (A / ✕). Versehentliche Pfeiltasten fügen niemanden hinzu.
const joined = new Set();
function visibleDevices() {
  return orderedDevices().filter((d) => d === control.lead || joined.has(d) || (deviceSide.get(d) ?? 0) !== 0);
}
const devIcon = (id) => (id.startsWith('kb') ? 'keyboard' : 'sports_esports');

function deviceRow(id, i, n) {
  const s = deviceSide.get(id) ?? 0;
  const lead = id === control.lead;
  return html`<div class="device-row" data-dev="${id}" data-key="dev-${id}" data-nav tabindex="0">
    <b class="dev-nr ${lead ? 'lead' : ''}" title="${lead ? 'Erster Controller – bestätigt die Menüs' : ''}">${i + 1}.</b>
    <span class="dev-track"><span class="dev pos${s}"><span class="msr">${devIcon(id)}</span> ${devName(id)}</span></span>
    <span class="dev-tools">
      <button class="icon-btn" tabindex="-1" data-move="-1" title="nach oben" ${i === 0 ? 'disabled' : ''}><span class="msr">arrow_upward</span></button>
      <button class="icon-btn" tabindex="-1" data-move="1" title="nach unten" ${i === n - 1 ? 'disabled' : ''}><span class="msr">arrow_downward</span></button>
      <button class="icon-btn" tabindex="-1" data-remove title="entfernen" ${lead ? 'disabled' : ''}><span class="msr">close</span></button>
    </span></div>`;
}

register('classic-sides', {
  // jedes angemeldete Gerät darf hier navigieren (nicht nur Nr. 1) – sonst kam ein Controller als
  // Nr. 2 nie zu „Weiter“, zum Verschieben der Reihenfolge oder zum Entfernen
  access: 'any',
  render: () => {
    if (!deviceSide.has(control.lead)) deviceSide.set(control.lead, -1);
    const devs = visibleDevices();
    const kbFree = ['kb1', 'kb2'].filter((k) => !devs.includes(k));
    const padsFree = input.list().map((d) => d.id).filter((d) => d.startsWith('gp') && !devs.includes(d));
    return html`<h2><span class="msr">sports_esports</span> Wer spielt auf welcher Seite?</h2>
      <p class="hint">Jeder schiebt sein Gerät mit links / rechts auf eine Seite. Eine leere Seite spielt der Computer –
        <b>allein</b> einfach auf „Heim“ lassen und weiter. Zwei Geräte auf einer Seite spielen zusammen.
        Nr. 1 ist der <b>erste Controller</b> (${devName(control.lead)}) und bestätigt die Menüs.</p>
      <div class="sides card">
        <div class="sides-head"><span></span><span><span class="msr">home</span> Heim</span><span>–</span><span><span class="msr">flight</span> Gast</span><span></span></div>
        <div class="device-list">${devs.map((id, i) => raw(deviceRow(id, i, devs.length)))}</div>
      </div>
      <div class="sides-summary">${raw(summary())}</div>
      <details class="card add-device" data-key="add-dev" ${padsFree.length && !devs.some((d) => d.startsWith('gp')) ? 'open' : ''}>
        <summary data-nav data-key="add-sum"><span class="msr">add_circle</span> Spieler hinzufügen</summary>
        <div class="add-grid">
          <div>
            <h4><span class="msr">sports_esports</span> Controller</h4>
            ${padsFree.map((d) => raw(html`<button class="button" data-shape="full" data-join="${d}" data-key="join-${d}"><span class="msr">person_add</span> ${devName(d)}</button>`))}
            <p class="hint"><b>Am Controller Bestätigen drücken</b> (A / ✕) – schon ist er dabei.</p>
            <p class="hint">Neuer Controller? <b>USB:</b> einstecken. <b>Bluetooth:</b> zuerst in den System-Einstellungen koppeln
              (Xbox: Pair-Taste oben halten · PlayStation: PS + Share halten · Switch Pro: Sync-Taste).</p>
            <p class="waiting"><span class="msr">bluetooth_searching</span> Warte auf Controller …</p>
          </div>
          <div>
            <h4><span class="msr">keyboard</span> Zweiter Spieler an der Tastatur</h4>
            ${kbFree.map((k) => raw(html`<button class="button" data-shape="full" data-join="${k}" data-key="join-${k}"><span class="msr">person_add</span> ${devName(k)}</button>`))}
            ${kbFree.length ? raw('<p class="hint">Tastatur 2: Pfeile bewegen, Aktionen auf . - Ö Ä , Ü # (oder Ziffernblock).</p>') : raw('<p class="hint">Beide Tastatur-Spieler sind dabei.</p>')}
          </div>
        </div>
      </details>
      <div class="wk-row">
        <button class="button hightlight" data-next autofocus>Weiter <span class="glyph-slot" data-act="confirm" data-for="lead"></span></button>
      </div>
      ${raw(legend([['back', 'Zurück', 'data-back'], ['nav', 'Eigenes Gerät verschieben'], ['tabPrev', 'Reihenfolge ↑'], ['tabNext', 'Reihenfolge ↓'], ['x', 'Entfernen']]))}
      <p class="hint center">Jedes Gerät: hoch / runter wählt eine Zeile oder einen Knopf, links / rechts schiebt das eigene Gerät. Zeile gewählt: Reihenfolge mit LB / RB, Entfernen mit X. Mitspieler: Zurück = aussteigen.</p>`;
  },
  mount(el) {
    el.querySelector('.device-list').addEventListener('click', (e) => {
      const r = e.target.closest('[data-dev]');
      if (!r) return;
      const id = r.dataset.dev;
      const mv = e.target.closest('[data-move]');
      if (mv) return moveOrder(id, Number(mv.dataset.move));
      if (e.target.closest('[data-remove]')) return removeDevice(id);
      const tr = r.querySelector('.dev-track').getBoundingClientRect();
      if (e.clientX < tr.left || e.clientX > tr.right) return;
      const third = (e.clientX - tr.left) / tr.width;
      stepDevice(id, third < 1 / 3 ? -1 : third > 2 / 3 ? 1 : -(deviceSide.get(id) ?? 0));
    });
    el.querySelectorAll('[data-join]').forEach((b) => b.addEventListener('click', () => joinDevice(b.dataset.join)));
    // irgendein Knopf an einem noch nicht angemeldeten Controller meldet ihn an (falls „A“ anders belegt ist)
    this._pad = (e) => { const { device } = e.detail; if (device?.startsWith('gp') && !visibleDevices().includes(device)) joinDevice(device); };
    input.addEventListener('padbutton', this._pad);
    el.querySelector('[data-back]')?.addEventListener('click', () => back());
    el.querySelector('[data-next]').addEventListener('click', nextFromSides);
    const sig = () => visibleDevices().join() + '|' + input.list().length;
    this._n = sig();
    this._devTimer = setInterval(() => {
      const n = sig();
      if (n !== this._n) { this._n = n; rerender(); }
    }, 500);
  },
  unmount() { clearInterval(this._devTimer); input.removeEventListener('padbutton', this._pad); },
  onNav({ dir, device }) {
    if (!device || device === 'mouse') return false;
    const visible = visibleDevices().includes(device);
    // nicht dabei: nur ein Controller mit Bestätigen kommt dazu – alles andere wird ignoriert
    if (!visible) {
      if (dir === 'confirm' && device.startsWith('gp')) joinDevice(device);
      return true;
    }
    if (dir === 'left' || dir === 'right') { stepDevice(device, dir === 'left' ? -1 : 1); return true; }
    if (device !== control.lead && dir === 'back') { removeDevice(device); return true; } // Mitspieler steigt aus
    const row = document.activeElement?.closest?.('.screen--classic-sides [data-dev]');
    if (dir === 'tabPrev' || dir === 'tabNext') { if (row) moveOrder(row.dataset.dev, dir === 'tabPrev' ? -1 : 1); return true; }
    if (dir === 'x') { if (row) removeDevice(row.dataset.dev); return true; }
    if (dir === 'confirm') {
      const f = document.activeElement;
      if (f?.matches?.('[data-join], summary')) { f.click(); return true; }
      nextFromSides();
      return true;
    }
    if (dir === 'back') { back(); return true; }
    if (dir === 'up' || dir === 'down') return false; // Fokus: Zeilen, Hinzufügen, Weiter
    return true;
  },
});

function joinDevice(id) {
  joined.add(id);
  const k = order.indexOf(id);
  if (k >= 0) order.splice(k, 1);
  order.push(id); // neue Mitspieler hinten anstellen
  if (!deviceSide.has(id)) deviceSide.set(id, 0);
  rerender();
  banner(`${devName(id)} ist dabei – mit links / rechts eine Seite wählen.`, 'success', 2200);
}

function removeDevice(id) {
  if (id === control.lead) { banner('Nr. 1 kann nicht entfernt werden – erst einen anderen nach oben schieben.', 'warning'); return; }
  joined.delete(id);
  deviceSide.set(id, 0);
  const focusNext = document.activeElement?.closest?.('[data-dev]');
  rerender().then(() => { if (focusNext) document.querySelector('.screen--classic-sides .device-row')?.focus(); });
}

/** Reihenfolge ändern; wer oben steht, ist der erste Controller */
function moveOrder(id, d) {
  const vis = visibleDevices();
  const i = vis.indexOf(id), j = i + d;
  if (i < 0 || j < 0 || j >= vis.length) return;
  [vis[i], vis[j]] = [vis[j], vis[i]];
  const rest = order.filter((x) => !vis.includes(x));
  order.splice(0, order.length, ...vis, ...rest);
  if (vis[0] !== control.lead) {
    joined.add(control.lead);
    control.lead = vis[0];
  }
  rerender().then(() => document.querySelector(`.screen--classic-sides [data-dev="${CSS.escape(id)}"]`)?.focus());
}

function summary() {
  const on = (v) => orderedDevices().filter((d) => deviceSide.get(d) === v);
  const h = on(-1), g = on(1);
  if (!h.length && !g.length) return '<p class="warn">Mindestens ein Gerät muss auf einer Seite stehen.</p>';
  const txt = (arr) => (arr.length ? arr.map(devName).join(' + ') : 'Computer');
  const solo = h.length + g.length === 1 ? ' <span class="pill">allein gegen den Computer</span>' : '';
  return html`<p><b>Heim:</b> ${txt(h)} &nbsp; · &nbsp; <b>Gast:</b> ${txt(g)}${raw(solo)}</p>`;
}

/** Gerät verschieben – nur die betroffene Zeile ändern (kein Neuaufbau → kein Flackern) */
function stepDevice(id, d) {
  if (!id || id === 'mouse') return;
  const cur = deviceSide.get(id) ?? 0;
  const nxt = Math.max(-1, Math.min(1, cur + d));
  if (nxt === cur) return;
  deviceSide.set(id, nxt);
  const chip = document.querySelector(`.screen--classic-sides [data-dev="${CSS.escape(id)}"] .dev`);
  const sum = document.querySelector('.screen--classic-sides .sides-summary');
  if (!chip || !sum) { rerender(); return; }
  chip.classList.remove('pos-1', 'pos0', 'pos1');
  chip.classList.add(`pos${nxt}`);
  sum.innerHTML = summary();
}

function nextFromSides() {
  const any = orderedDevices().some((d) => (deviceSide.get(d) ?? 0) !== 0);
  if (!any) { banner('Mindestens ein Gerät muss auf einer Seite stehen.', 'warning'); return; }
  setupOwners();
  flow.confirmed = [false, false];
  flow.cpuTouched = false;
  // Startauswahl: letzte Auswahl behalten, sonst erstes Team; Computer-Seite: Vorschlag
  // erste Liga (echte Ligen zuerst), die beiden stärksten Teams der letzten Saison
  const c = data.countries()[0];
  const top = data.teamsIn(c, data.leagues(c)[0])
    .map((t) => ({ teamId: t.id, pack: t.pack, season: t.seasons[t.seasons.length - 1].season, kit: 'home' }))
    .sort((a, b) => data.teamStrength(b) - data.teamStrength(a));
  for (const s of [0, 1]) {
    if (!selection[s]) {
      const t = data.allTeams()[s];
      selection[s] = top[s] || (t && { teamId: t.id, pack: t.pack, season: t.seasons[t.seasons.length - 1].season, kit: 'home' });
    }
  }
  suggestCpu();
  flow.cpuTouched = true; // ab jetzt ändert sich die Computer-Seite nur noch, wenn man sie selbst ändert
  show('classic-teams');
}

function suggestCpu() {
  for (const s of [0, 1]) {
    if (!flow.humans[s] && flow.humans[1 - s] && !flow.cpuTouched) {
      const sug = data.suggestOpponent(selection[1 - s]);
      if (sug) selection[s] = sug;
    }
  }
}

// ------------------------------------------------------------------- 2. Teams

function cycle(arr, cur, d) {
  if (!arr.length) return cur;
  const i = Math.max(0, arr.indexOf(cur));
  return arr[(i + d + arr.length) % arr.length];
}

/**
 * Auswahl ändern: Land → Liga → Saison → Team. Oben stehen nur Teams, die in der gewählten Saison
 * in dieser Liga gespielt haben. Wechselt Saison, Liga oder Land und das Team war dort nicht dabei,
 * kommt das erste Team der Liga. Nur die eigene Seite ändert sich.
 */
function changeTeam(s, field, d) {
  const sel = selection[s];
  const t = data.findTeam(sel.teamId, sel.pack);
  let country = t ? data.teamCountry(t) : data.countries()[0];
  let league = t ? data.teamLeague(t) : data.leagues(country)[0];
  let season = sel.season;
  if (field === 'country') {
    country = cycle(data.countries(), country, d);
    league = data.leagues(country)[0];
  } else if (field === 'league') {
    league = cycle(data.leagues(country), league, d);
  }
  const seasons = data.seasonsIn(country, league);
  if (field === 'season') season = cycle(seasons, season, d);
  // Saison gibt es in der neuen Liga nicht → letzte Saison der Liga
  if (!seasons.includes(season)) season = seasons[seasons.length - 1];
  const list = data.teamsIn(country, league, season);
  const cur = list.find((x) => x.id === t?.id && x.pack === t?.pack);
  let team = cur || list[0];
  if (field === 'team') team = cycle(list, cur, d);
  if (!team) return;
  const same = team.id === sel.teamId && team.pack === sel.pack && season === sel.season;
  if (!same) selection[s] = { teamId: team.id, pack: team.pack, season, kit: 'home' };
  rerender();
}

function teamPanel(s) {
  const sel = selection[s];
  const t = data.findTeam(sel?.teamId, sel?.pack);
  const season = data.seasonOf(sel);
  const ok = flow.confirmed[s];
  const locked = cpuLocked(s);
  const off = ok || locked ? 'disabled' : '';
  const who = flow.humans[s] ? ownerNames(s) : 'Computer';
  const stepper = (field, label, value) => html`
    <button class="stepper" data-stepper data-direct data-field="${field}" data-key="s${s}-${field}" ${off}>
      <span class="msr">chevron_left</span><span class="st-body"><small>${label}</small><b>${value}</b></span><span class="msr">chevron_right</span></button>`;
  return html`<div class="side-panel card ${ok ? 'confirmed' : ''}" data-side="${s}">
    <h3>${SIDE_NAMES[s]} <small>· ${who}${!flow.humans[s] ? (locked ? ' – änderbar, wenn deine Seite bestätigt ist' : ' (Vorschlag – änderbar)') : ''}</small></h3>
    <button class="team-hero" data-stepper data-direct data-field="team" data-key="s${s}-team" ${off} autofocus>
      <span class="msr arrow">chevron_left</span>
      <span class="hero-body">${raw(t ? crest(t, season, 128) : '')}<b>${t?.name || '–'}</b></span>
      <span class="msr arrow">chevron_right</span></button>
    ${raw(stepper('season', 'Saison', sel?.season || '–'))}
    ${raw(stepper('league', 'Liga', t ? data.teamLeague(t) : '–'))}
    ${raw(stepper('country', 'Land', t ? (t.kind === 'national' ? 'International' : countryName(data.teamCountry(t))) : '–'))}
    <p class="strength">Stärke <b>${sel ? data.teamStrength(sel) : '–'}</b> · ${season?.formation || ''}</p>
    <button class="button ${ok ? '' : 'hightlight'}" data-shape="full" data-confirm data-key="s${s}-ok" ${locked ? 'disabled' : ''}>
      <span class="msr">${ok ? 'undo' : 'check'}</span> ${ok ? 'Bestätigt – ändern' : 'Bestätigen'}</button>
    ${raw(legend([...(ok || owns(s, control.lead) ? [['back', ok ? 'Ändern' : 'Zurück']] : []), ['nav', 'Blättern'], ['confirm', 'Auswählen']], String(s)))}
  </div>`;
}

function bindSteppers(el, fn) {
  el.querySelectorAll('[data-stepper]').forEach((b) => {
    const s = Number(b.closest('[data-side]').dataset.side);
    b.addEventListener('step', (e) => { if (!b.disabled) fn(s, b.dataset.field, e.detail); });
    b.addEventListener('click', (e) => {
      if (b.disabled || !allowed(s)) return;
      // Maus: linke Hälfte = zurück, rechte = vor; Controller-Bestätigen = vor
      const r = b.getBoundingClientRect();
      const d = actor.device === 'mouse' && e.clientX && e.clientX < r.left + r.width / 2 ? -1 : 1;
      fn(s, b.dataset.field, d);
    });
  });
}

register('classic-teams', {
  split: true,
  render: async () => {
    await data.loadPacks();
    applyCpuLock();
    return html`<h2><span class="msr">shield</span> Mannschaften wählen</h2>
      <div class="split">${raw(teamPanel(0))}<div class="vs">VS</div>${raw(teamPanel(1))}</div>`;
  },
  mount(el) {
    bindSteppers(el, (s, field, d) => { if (!flow.confirmed[s]) changeTeam(s, field, d); });
    el.querySelectorAll('[data-confirm]').forEach((b) => b.addEventListener('click', () => {
      const s = Number(b.closest('[data-side]').dataset.side);
      if (!allowed(s) || cpuLocked(s)) return;
      toggleConfirm(s);
      if (flow.confirmed[0] && flow.confirmed[1]) {
        flow.confirmed = [false, false];
        applyCpuLock();
        // Trikot gegen Farbgleichheit vorbelegen
        const h = data.buildSetup(selection[0]);
        const a = data.buildSetup(selection[1], h.kit);
        const sa = data.seasonOf(selection[1]);
        selection[1].kit = Object.entries(sa?.kits || {}).find(([, k]) => k === a.kit)?.[0] || 'home';
        show('classic-kits');
      } else rerender();
    }));
    el.querySelector('[data-back]')?.addEventListener('click', () => back());
  },
  sideBack(s) {
    if (flow.confirmed[s]) { toggleConfirm(s); rerender(); return true; }
    return false;
  },
});

// ------------------------------------------------------------------ 3. Trikots

function kitPanel(s) {
  const sel = selection[s];
  const t = data.findTeam(sel.teamId, sel.pack);
  const season = data.seasonOf(sel);
  const other = data.seasonOf(selection[1 - s])?.kits?.[selection[1 - s].kit || 'home'];
  const ok = flow.confirmed[s];
  const locked = cpuLocked(s);
  const kits = Object.entries(season?.kits || {}).filter(([k]) => k !== 'gk');
  const clash = other && data.colorDist(season.kits[sel.kit || 'home']?.shirt || '#888', other.shirt) < 110;
  return html`<div class="side-panel card ${ok ? 'confirmed' : ''}" data-side="${s}">
    <h3>${SIDE_NAMES[s]} <small>· ${t?.name}${locked ? ' – änderbar, wenn deine Seite bestätigt ist' : ''}</small></h3>
    <div class="kit-tiles">
      ${kits.map(([k, kit]) => html`<button class="kit-tile ${k === (sel.kit || 'home') ? 'selected' : ''}" data-kit="${k}" data-key="s${s}-kit-${k}" ${ok || locked ? 'disabled' : ''}>
        ${raw(kitSvg(kit, 110, '10'))}<b>${KIT_NAMES[k] || k}</b></button>`)}
    </div>
    ${season?.kits?.gk ? raw(html`<p class="hint gk-line">${raw(kitSvg(season.kits.gk, 26))} Torwart</p>`) : ''}
    ${clash ? raw('<p class="warn"><span class="msr">warning</span> Sehr ähnliche Farbe wie der Gegner</p>') : ''}
    <button class="button ${ok ? '' : 'hightlight'}" data-shape="full" data-confirm data-key="s${s}-ok" ${locked ? 'disabled' : ''}>
      <span class="msr">${ok ? 'undo' : 'check'}</span> ${ok ? 'Bestätigt – ändern' : 'Bestätigen'}</button>
    ${raw(legend([...(ok || owns(s, control.lead) ? [['back', ok ? 'Ändern' : 'Zurück']] : []), ['nav', 'Bewegen'], ['confirm', 'Auswählen']], String(s)))}
  </div>`;
}

register('classic-kits', {
  split: true,
  render: () => (applyCpuLock(), html`<h2><span class="msr">checkroom</span> Trikots wählen</h2>
    <div class="split">${raw(kitPanel(0))}<div class="vs">VS</div>${raw(kitPanel(1))}</div>`),
  mount(el) {
    el.querySelectorAll('[data-kit]').forEach((b) => b.addEventListener('click', () => {
      const s = Number(b.closest('[data-side]').dataset.side);
      if (!allowed(s) || flow.confirmed[s]) return;
      selection[s] = { ...selection[s], kit: b.dataset.kit };
      rerender();
    }));
    el.querySelectorAll('[data-confirm]').forEach((b) => b.addEventListener('click', () => {
      const s = Number(b.closest('[data-side]').dataset.side);
      if (!allowed(s) || cpuLocked(s)) return;
      toggleConfirm(s);
      if (flow.confirmed[0] && flow.confirmed[1]) {
        flow.confirmed = [false, false];
        flow.view = ['overview', 'overview'];
        flow.entry = ['overview', 'overview'];
        flow.picked = [null, null];
        flow.ready = [!flow.humans[0], !flow.humans[1]];
        for (const s2 of [0, 1]) ensureLineup(s2);
        setupOwners();
        show('hub', { live: false });
      } else rerender();
    }));
    el.querySelector('[data-back]')?.addEventListener('click', () => back());
  },
  sideBack(s) {
    if (flow.confirmed[s]) { toggleConfirm(s); rerender(); return true; }
    return false;
  },
});

// -------------------------------------------------- 4. Übersicht / Pausenmenü

function ensureLineup(s) {
  const sel = selection[s];
  const season = data.seasonOf(sel);
  if (!sel.formation) sel.formation = season.formation || '4-4-2';
  if (!sel.starting) Object.assign(sel, data.autoLineup(season.players, sel.formation));
  if (!sel.tactics) sel.tactics = { ...(season.tactics || {}) };
}

/**
 * Einheitliches Team-Modell für die Übersicht – vor dem Spiel aus der Auswahl,
 * im Spiel aus dem Kader der Engine (Wechsel dann als Befehle).
 */
function model(s, live) {
  if (!live) {
    const sel = selection[s];
    const season = data.seasonOf(sel);
    const t = data.findTeam(sel.teamId, sel.pack);
    const P = season.players;
    const pl = (i) => ({ key: i, name: P[i].name, number: P[i].number, pos: P[i].pos, ovr: data.playerOvr(P[i]), status: '' });
    return {
      team: t, season, name: t.name, seasonName: sel.season, kit: season.kits?.[sel.kit || 'home'],
      formation: sel.formation, tactics: { ...sel.tactics },
      slots: data.FORMATIONS[sel.formation].map(([code], si) => ({ code, p: sel.starting[si] != null ? pl(sel.starting[si]) : null })),
      bench: sel.bench.map(pl), subsLeft: Infinity, subsInfo: 'Vor dem Spiel: beliebig tauschen',
      setFormation(f) { sel.formation = f; Object.assign(sel, data.autoLineup(P, f)); },
      setTactics(tac) { sel.tactics = tac; },
      swapSlots(a, b) { [sel.starting[a], sel.starting[b]] = [sel.starting[b], sel.starting[a]]; },
      swapBench(slot, key) { const out = sel.starting[slot]; sel.starting[slot] = key; sel.bench = sel.bench.map((x) => (x === key ? out : x)); },
    };
  }
  const r = match.roster;
  const T = r.teams[s];
  const INJ = ['', 'angeschlagen', 'verletzt', 'muss raus'];
  const pl = (p) => p && ({ key: p.idx, name: p.name, number: p.number, pos: p.pos, ovr: p.ovr,
    fit: Math.min(p.stamina, p.max_stamina), maxFit: p.max_stamina, yellow: p.yellow, red: p.red, injury: p.injury,
    status: INJ[p.injury] || '', pending: T.pending.some((x) => x[0] === p.idx || x[1] === p.idx) });
  const max = r.rules.max_subs;
  const left = max < 0 ? Infinity : Math.max(0, max - T.subs_used - T.pending.length);
  const sel = selection[s];
  const t = sel ? data.findTeam(sel.teamId, sel.pack) : { name: T.name, short: T.short };
  return {
    team: t || { name: T.name, short: T.short }, season: sel ? data.seasonOf(sel) : null, name: T.name, seasonName: sel?.season || '', kit: T.kit,
    formation: T.formation, tactics: { ...T.tactics },
    slots: T.slots.map((code, si) => ({ code, p: pl(T.lineup[si]) })),
    bench: T.bench.map(pl), subsLeft: left,
    suggestions: suggestSubs(T, left),
    subsInfo: `Wechsel: ${T.subs_used}${T.pending.length ? ` (+${T.pending.length} vorgemerkt)` : ''} von ${max < 0 ? '∞' : max}`,
    setFormation(f) { sendCommand({ t: 'set_formation', team: s, formation: f }); },
    setTactics(tac) { sendCommand({ t: 'set_tactics', team: s, tactics: tac }); },
    swapSlots(a, b) { sendCommand({ t: 'swap_slots', team: s, a, b }); },
    swapBench(slot, key) {
      const off = T.lineup[slot];
      if (!off) return;
      if (left <= 0) { banner('Keine Wechsel mehr übrig', 'warning'); return; }
      sendCommand({ t: 'substitute', team: s, off: off.idx, on: key });
      banner(`Wechsel vorgemerkt: ${T.bench.find((b) => b.idx === key)?.name} für ${off.name} (bei der nächsten Unterbrechung)`, 'info', 3500);
    },
  };
}

/** Karten- und Verletzungssymbole */
function badges(p) {
  if (!p) return '';
  let h = '';
  if (p.injury) h += `<span class="msr inj inj${p.injury}" title="${['', 'angeschlagen', 'verletzt', 'muss raus'][p.injury]}">${p.injury === 1 ? 'healing' : 'personal_injury'}</span>`;
  if (p.red) h += '<i class="pcard red" title="Rote Karte"></i>';
  else for (let i = 0; i < (p.yellow || 0); i++) h += '<i class="pcard yellow" title="Gelbe Karte"></i>';
  return h;
}

/** Ausdauer-Balken (nur im Spiel) */
function stamBar(p, withText = false) {
  if (!p || p.fit == null) return '';
  const v = Math.round(p.fit * 100);
  const cls = v >= 70 ? 'hi' : v >= 50 ? 'mid' : 'lo';
  return `<span class="stam ${cls}" title="Ausdauer ${v} %"><i style="width:${v}%"></i></span>${withText ? `<small class="stam-txt ${cls}">${v} %</small>` : ''}`;
}

/** Wechselvorschläge: Verletzte, Müde, Gelb-Rot-Gefährdete → bester passender Bankspieler */
export function suggestSubs(T, left) {
  if (left <= 0) return [];
  const minute = match.hud?.minute || 0;
  const usedOn = new Set(T.pending.map((x) => x[1]));
  const usedOff = new Set(T.pending.map((x) => x[0]));
  const needs = [];
  T.lineup.forEach((p, si) => {
    if (!p || usedOff.has(p.idx) || p.red) return;
    const fit = Math.round(Math.min(p.stamina, p.max_stamina) * 100);
    let score = 0, reason = '';
    if (p.injury === 3) { score = 10; reason = 'schwer verletzt – muss raus'; }
    else if (p.injury === 2) { score = 6; reason = 'verletzt, spielt geschwächt'; }
    else if (p.max_stamina < 0.62) { score = 3 + (0.62 - p.max_stamina) * 10; reason = `müde (Ausdauer ${fit} %)`; }
    else if (p.yellow === 1 && minute > 60 && ['IV', 'LV', 'RV', 'ZDM', 'LWB', 'RWB'].includes(T.slots[si])) { score = 1.5; reason = 'Gelb – Gefahr Gelb-Rot'; }
    if (score) needs.push({ p, si, score, reason });
  });
  needs.sort((a, b) => b.score - a.score);
  const out = [];
  for (const n of needs.slice(0, Math.min(3, left))) {
    const code = T.slots[n.si];
    const cand = T.bench.filter((b) => !usedOn.has(b.idx) && !b.red && (code === 'TW') === (b.pos === 'TW'))
      .map((b) => ({ b, sc: b.ovr - data.fit(b, code) * 8 }))
      .sort((a, b) => b.sc - a.sc)[0];
    if (!cand) continue;
    usedOn.add(cand.b.idx);
    out.push({ off: { key: n.p.idx, name: n.p.name }, on: { key: cand.b.idx, name: cand.b.name }, reason: n.reason });
  }
  return out;
}

function pitchHtml(m, s, { big = false } = {}) {
  const coords = data.FORMATIONS[m.formation] || data.FORMATIONS['4-4-2'];
  return html`<div class="pitch ${big ? 'big' : 'mini'}">${m.slots.map(({ code, p }, si) => {
    const [, u, v] = coords[si] || [code, 0.5, 0];
    const f = p && data.fit(p, code);
    const cls = !p ? 'bad' : f === 0 ? 'ok' : f < 1 ? 'meh' : 'bad';
    const picked = flow.picked[s] === `s${si}`;
    const inner = html`<b>${code}${raw(badges(p))}</b><span>${p ? `${p.number || ''} ${p.name.split(' ').slice(-1)[0]}` : '—'}</span>${raw(stamBar(p))}`;
    return big
      ? html`<button class="slot ${cls} ${picked ? 'picked' : ''} ${p?.pending ? 'pending' : ''}" style="left:${(v + 1) * 45 + 5}%;bottom:${u * 100 + 3}%"
          data-slot="${si}" data-key="s${s}-slot${si}">${raw(inner)}</button>`
      : html`<span class="slot ${cls}" style="left:${(v + 1) * 45 + 5}%;bottom:${u * 100 + 3}%">${raw(inner)}</span>`;
  })}</div>`;
}

const LEVELS = {
  mentality: ['Offensivdrang', ['sehr defensiv', 'defensiv', 'ausgewogen', 'offensiv', 'sehr offensiv']],
  width: ['Breite', ['sehr eng', 'eng', 'normal', 'breit', 'sehr breit']],
  tempo: ['Tempo', ['sehr ruhig', 'ruhig', 'normal', 'schnell', 'sehr schnell']],
  passing_length: ['Passspiel', ['sehr kurz', 'kurz', 'gemischt', 'lang', 'sehr lang']],
  pressing: ['Pressing', ['abwartend', 'zurückhaltend', 'normal', 'hoch', 'sehr aggressiv']],
  line_height: ['Abwehrlinie', ['sehr tief', 'tief', 'normal', 'hoch', 'sehr hoch']],
};
const SET_PIECES = {
  corner_attackers: ['Eigene Ecke: Spieler im Strafraum', [2, 3, 4, 5, 6, 7], 5],
  corner_forward: ['Gegner-Ecke: vorne bleiben (Konter)', [0, 1, 2, 3], 1],
  wall_size: ['Mauer bei Gegner-Freistoß', [0, 2, 3, 4, 5, 6], 0],
};

function stepperRow(s, key, label, value) {
  return html`<button class="stepper" data-stepper data-tac="${key}" data-key="s${s}-${key}">
    <span class="msr">chevron_left</span><span class="st-body"><small>${label}</small><b>${value}</b></span><span class="msr">chevron_right</span></button>`;
}

function tacticsHtml(m, s) {
  const t = m.tactics;
  const lvl = (k) => { const i = Math.round((t[k] ?? 0.5) * 4); return LEVELS[k][1][i]; };
  const row = (k) => stepperRow(s, k, LEVELS[k][0], lvl(k));
  const sp = (k) => { const [label, vals, def] = SET_PIECES[k]; const v = t[k] ?? def; return stepperRow(s, k, label, k === 'wall_size' && !v ? 'automatisch' : v); };
  return html`<div class="tac-group"><h4><span class="msr">sports_soccer</span> Mit Ball</h4>${raw(row('mentality'))}${raw(row('width'))}${raw(row('tempo'))}${raw(row('passing_length'))}</div>
    <div class="tac-group"><h4><span class="msr">shield</span> Gegen den Ball</h4>${raw(row('pressing'))}${raw(row('line_height'))}</div>
    <div class="tac-group"><h4><span class="msr">flag</span> Standards</h4>${raw(sp('corner_attackers'))}${raw(sp('corner_forward'))}${raw(sp('wall_size'))}</div>`;
}

function formationTiles(m, s) {
  return html`<div class="formation-tiles">${Object.entries(data.FORMATIONS).map(([f, slots]) => html`
    <button class="formation-tile ${f === m.formation ? 'selected' : ''}" data-formation="${f}" data-key="s${s}-f-${f}">
      <span class="ft-pitch">${slots.map(([code, u, v]) => html`<i class="chip" style="left:${(v + 1) * 42 + 8}%;bottom:${u * 88 + 4}%">${code}</i>`)}</span>
      <b>${f}</b></button>`)}</div>`;
}

const SETTINGS_ROWS = (live) => (live
  ? [['max_subs', 'Wechsel erlaubt', { 0: 'keine', 3: '3', 5: '5', 7: '7', '-1': 'unbegrenzt' }], ['camera', 'Kamera', { broadcast: 'TV-Kamera', tele: 'Tele (nah)', wide: 'Weitwinkel', behind: 'Hinter dem Spieler', drone: 'Von oben' }]]
  : [
    ['half_minutes', 'Halbzeitlänge', { 2: '2 Min.', 3: '3 Min.', 4: '4 Min.', 5: '5 Min.', 6: '6 Min.', 8: '8 Min.', 10: '10 Min.', 15: '15 Min.', 20: '20 Min.', 45: '45 Min. (echt)' }],
    ['max_subs', 'Wechsel erlaubt', { 0: 'keine', 3: '3', 5: '5', 7: '7', '-1': 'unbegrenzt' }],
    ['difficulty', 'Computer-Stärke', { 0.15: 'Amateur', 0.4: 'Profi', 0.55: 'Weltklasse', 0.75: 'Legende', 0.95: 'Ultimativ' }],
    ['weather', 'Wetter', WEATHER_LABELS],
    ['intensity', 'Regen/Schnee/Nebel', { 0.2: 'leicht', 0.5: 'mittel', 0.8: 'stark', 1: 'extrem' }],
    ['time', 'Tageszeit', TIME_LABELS],
    ['wind_speed', 'Wind', { 0: 'windstill', 2: 'leicht', 5: 'mäßig', 9: 'stark', 14: 'Sturm' }],
    ['temperature', 'Temperatur', { '-8': '-8 °C', 2: '2 °C', 15: '15 °C', 24: '24 °C', 33: '33 °C (Hitze)' }],
    ['offside', 'Abseits', { true: 'an', false: 'aus' }],
    ['fouls', 'Fouls', { true: 'an', false: 'aus' }],
    ['cards', 'Karten', { true: 'an', false: 'aus' }],
    ['injuries', 'Verletzungen', { true: 'an', false: 'aus' }],
  ]);

function settingsValue(key, live) {
  if (key === 'camera') return settings.camera;
  if (live && key === 'max_subs') return match.roster?.rules.max_subs ?? matchSettings.max_subs;
  return matchSettings[key];
}

function settingsHtml(s, live) {
  return SETTINGS_ROWS(live).map(([k, label, opts]) => {
    const v = String(settingsValue(k, live));
    return raw(html`<button class="stepper" data-stepper data-set="${k}" data-key="s${s}-set-${k}">
      <span class="msr">chevron_left</span><span class="st-body"><small>${label}</small><b>${opts[v] ?? v}</b></span><span class="msr">chevron_right</span></button>`);
  });
}

function changeSetting(key, d, live) {
  const row = SETTINGS_ROWS(live).find((r) => r[0] === key);
  const keys = Object.keys(row[2]);
  const cur = String(settingsValue(key, live));
  const next = keys[(Math.max(0, keys.indexOf(cur)) + d + keys.length) % keys.length];
  if (key === 'camera') { settings.camera = next; saveSettings(); engine.setCamera(next); rerender(); return; }
  const val = next === 'true' ? true : next === 'false' ? false : isNaN(Number(next)) ? next : Number(next);
  if (live) {
    const rules = { ...match.roster.rules, [key]: val };
    if (match.mode === 'local') { engine.command({ t: 'set_rules', rules }); match.roster = engine.roster(); }
    else { match.session?.proposeRules(rules); banner('Vorschlag an den Gegner geschickt …', 'info'); }
  } else {
    matchSettings[key] = val;
    saveMatchSettings();
  }
  rerender();
}

function hubPanel(s, live) {
  const m = model(s, live);
  const view = flow.view[s];
  const who = flow.humans[s] || live ? ownerNames(s) : 'Computer';
  const head = html`<div class="hub-head">${raw(crest(m.team, m.season, 54))}<div><b>${m.name}</b><small>${m.seasonName} · ${who}</small></div>
    ${m.kit ? raw(kitSvg(m.kit, 34)) : ''}</div>`;
  let body;
  if (view === 'lineup') {
    body = html`<p class="hint">${m.subsInfo}. Spieler wählen, dann zweiten Spieler wählen = tauschen.</p>
      ${raw(pitchHtml(m, s, { big: true }))}
      <h4>Ersatzbank</h4>
      <div class="bench">${m.bench.map((p) => html`<button class="bench-btn ${flow.picked[s] === `b${p.key}` ? 'picked' : ''} ${p.pending ? 'pending' : ''}" data-bench="${p.key}" data-key="s${s}-b${p.key}">
        <b>${p.number || ''}</b> ${p.name} ${raw(badges(p))} <small>${p.pos} · ${p.ovr}</small>${raw(stamBar(p, true))}</button>`)}</div>
      ${raw(legend([['back', flow.entry[s] === flow.view[s] ? (flow.done[s] ? 'Fertig – warte auf Gegner' : 'Fertig') : 'Übersicht', flow.entry[s] === flow.view[s] ? 'data-done' : `data-view="${flow.entry[s]}"`], ['nav', 'Bewegen'], ['confirm', 'Auswählen']], String(s)))}`;
  } else if (view === 'formation') {
    body = html`${raw(formationTiles(m, s))}
      ${raw(legend([['back', flow.entry[s] === flow.view[s] ? (flow.done[s] ? 'Fertig – warte auf Gegner' : 'Fertig') : 'Übersicht', flow.entry[s] === flow.view[s] ? 'data-done' : `data-view="${flow.entry[s]}"`], ['nav', 'Bewegen'], ['confirm', 'Auswählen']], String(s)))}`;
  } else if (view === 'tactics') {
    body = html`${raw(tacticsHtml(m, s))}
      ${raw(legend([['back', flow.entry[s] === flow.view[s] ? (flow.done[s] ? 'Fertig – warte auf Gegner' : 'Fertig') : 'Übersicht', flow.entry[s] === flow.view[s] ? 'data-done' : `data-view="${flow.entry[s]}"`], ['nav', 'Bewegen'], ['confirm', 'Auswählen']], String(s)))}`;
  } else if (view === 'settings') {
    const devs = control.owners[s].length ? control.owners[s] : [control.lead || 'kb1'];
    body = html`<p class="hint">${live && match.mode !== 'local' ? 'Regeländerungen muss dein Gegner bestätigen.' : 'Spielregeln gelten für beide Mannschaften.'}</p>
      <div class="settings-list">${settingsHtml(s, live)}</div>
      ${live && match.mode === 'local' ? raw(html`<button class="button" data-shape="full" data-livesides data-key="s${s}-livesides"><span class="msr">sports_esports</span> Controller &amp; Computer – Spieler dazu / weg, Computer-Stärke</button>`) : ''}
      <h4><span class="msr">sports_esports</span> Steuerung ${devs.length > 1 ? '(jedes Gerät einzeln)' : ''}</h4>
      ${devs.map((d) => raw(controlsHtml(d, 's' + s + d)))}
      ${raw(legend([['back', flow.entry[s] === flow.view[s] ? (flow.done[s] ? 'Fertig – warte auf Gegner' : 'Fertig') : 'Übersicht', flow.entry[s] === flow.view[s] ? 'data-done' : `data-view="${flow.entry[s]}"`], ['nav', 'Bewegen'], ['confirm', 'Auswählen']], String(s)))}`;
  } else {
    const ready = flow.ready[s];
    body = html`<button class="lineup-card" data-view="lineup" data-key="s${s}-lineup" autofocus>${raw(pitchHtml(m, s))}<span class="hint">Aufstellung öffnen</span></button>
      <div class="hub-tiles">
        <button class="hub-tile" data-view="formation" data-key="s${s}-formation"><span class="msr">grid_view</span><b>Formation</b><small>${m.formation}</small></button>
        <button class="hub-tile" data-view="tactics" data-key="s${s}-tactics"><span class="msr">strategy</span><b>Taktik</b><small>${LEVELS.mentality[1][Math.round((m.tactics.mentality ?? 0.5) * 4)]}</small></button>
        <button class="hub-tile" data-view="settings" data-key="s${s}-settings"><span class="msr">tune</span><b>Einstellungen</b><small>${live ? m.subsInfo : `${matchSettings.half_minutes} Min. · ${WEATHER_LABELS[matchSettings.weather]}`}</small></button>
      </div>
      ${live && m.suggestions.length ? raw(html`<div class="suggest"><h4><span class="msr">tips_and_updates</span> Wechselvorschläge</h4>
        ${m.suggestions.map((g) => html`<button class="suggest-btn" data-sugg="${g.off.key}:${g.on.key}" data-key="s${s}-sg${g.off.key}">
          <span class="msr">swap_horiz</span><span class="sg-text"><span><b>${g.on.name}</b> für <b>${g.off.name}</b></span><small>${g.reason}</small></span></button>`)}</div>`) : ''}
      <div class="panel-foot">
      ${live
        ? ''
        : raw(html`<div class="foot-btns"><button class="button ${ready ? '' : 'hightlight'}" data-shape="full" data-ready data-key="s${s}-ready"><span class="msr">${ready ? 'undo' : 'check'}</span> ${ready ? 'Bereit – warte auf Gegner' : 'Bereit'}</button>
          <button class="button" data-shape="full" data-quit data-key="s${s}-quit"><span class="msr">logout</span> Beenden</button></div>`)}
      ${raw(legend(live ? [['back', flow.done[s] ? 'Fertig – warte auf Gegner' : 'Fertig', 'data-done'], ['nav', 'Bewegen'], ['confirm', 'Auswählen']] : [['nav', 'Bewegen'], ['confirm', 'Auswählen']], String(s)))}
      </div>`;
  }
  return html`<div class="side-panel hub card ${!live && flow.ready[s] ? 'confirmed' : ''}" data-side="${s}">
    <h3>${SIDE_NAMES[s]}${live && match.hud ? raw(html` <small>· ${match.hud.score[0]} : ${match.hud.score[1]} · ${match.hud.minute}.</small>`) : ''}</h3>${raw(head)}${raw(body)}</div>`;
}

/** im Spiel: Seiten, die hier bearbeitet werden dürfen */
function liveSides() {
  if (match.mode !== 'local') return [match.myTeam];
  const t = [...new Set(match.assignments.map((a) => a.team))].sort();
  return t.length ? t : [0];
}

register('hub', {
  split: true,
  render: ({ live }) => {
    if (live) {
      match.roster = match.mode === 'guest' ? match.roster : engine.roster();
      if (!match.roster) return '<p class="card">Kein Kader verfügbar.</p>';
      setLiveOwners();
    }
    const sides = live ? liveSides() : [0, 1];
    return html`<h2><span class="msr">${live ? 'pause_circle' : 'stadium'}</span> ${live ? 'Pause' : 'Vor dem Anpfiff'}</h2>
      <div class="split ${sides.length === 1 ? 'single' : ''}">${sides.map((s, i) => raw((i ? '<div class="vs">VS</div>' : '') + hubPanel(s, live)))}</div>
      ${live ? '' : raw('<p class="hint center">Das Spiel startet, wenn beide Seiten „Bereit“ gedrückt haben.</p>')}`;
  },
  mount(el, { live }) {
    const sideOf = (b) => Number(b.closest('[data-side]').dataset.side);
    const guard = (b) => { const s = sideOf(b); return allowed(s) ? s : null; };
    el.querySelectorAll('[data-view]').forEach((b) => b.addEventListener('click', () => {
      const s = guard(b); if (s == null) return;
      flow.view[s] = b.dataset.view; flow.picked[s] = null; rerender();
    }));
    el.querySelectorAll('[data-formation]').forEach((b) => b.addEventListener('click', () => {
      const s = guard(b); if (s == null) return;
      model(s, live).setFormation(b.dataset.formation);
      later(live);
    }));
    el.querySelectorAll('[data-stepper][data-tac]').forEach((b) => {
      const go = (d) => {
        const s = guard(b); if (s == null) return;
        const m = model(s, live);
        const k = b.dataset.tac;
        const t = { ...m.tactics };
        if (LEVELS[k]) t[k] = Math.max(0, Math.min(1, Math.round(((t[k] ?? 0.5) + d * 0.25) * 4) / 4));
        else { const [, vals, def] = SET_PIECES[k]; const i = vals.indexOf(t[k] ?? def); t[k] = vals[(i + d + vals.length) % vals.length]; }
        m.setTactics(t);
        later(live);
      };
      b.addEventListener('step', (e) => go(e.detail));
      b.addEventListener('click', (e) => { const r = b.getBoundingClientRect(); go(actor.device === 'mouse' && e.clientX < r.left + r.width / 2 ? -1 : 1); });
    });
    el.querySelectorAll('[data-stepper][data-set]').forEach((b) => {
      const go = (d) => { const s = guard(b); if (s == null) return; changeSetting(b.dataset.set, d, live); };
      b.addEventListener('step', (e) => go(e.detail));
      b.addEventListener('click', (e) => { const r = b.getBoundingClientRect(); go(actor.device === 'mouse' && e.clientX < r.left + r.width / 2 ? -1 : 1); });
    });
    const pick = (s, key) => {
      const m = model(s, live);
      const prev = flow.picked[s];
      if (!prev || prev === key) { flow.picked[s] = prev === key ? null : key; rerender(); return; }
      flow.picked[s] = null;
      const [a, b] = [prev, key];
      if (a[0] === 's' && b[0] === 's') m.swapSlots(Number(a.slice(1)), Number(b.slice(1)));
      else if (a[0] !== b[0]) {
        const slot = Number((a[0] === 's' ? a : b).slice(1));
        const bench = Number((a[0] === 'b' ? a : b).slice(1));
        m.swapBench(slot, bench);
      } else { flow.picked[s] = key; }
      later(live);
    };
    el.querySelectorAll('[data-slot]').forEach((b) => b.addEventListener('click', () => { const s = guard(b); if (s != null) pick(s, 's' + b.dataset.slot); }));
    el.querySelectorAll('[data-bench]').forEach((b) => b.addEventListener('click', () => { const s = guard(b); if (s != null) pick(s, 'b' + b.dataset.bench); }));
    el.querySelectorAll('[data-ready]').forEach((b) => b.addEventListener('click', () => {
      const s = guard(b); if (s == null) return;
      flow.ready[s] = !flow.ready[s];
      if (flow.ready[0] && flow.ready[1]) kickoff();
      else rerender();
    }));
    el.querySelectorAll('[data-sugg]').forEach((b) => b.addEventListener('click', () => {
      const s = guard(b); if (s == null) return;
      const [off, on] = b.dataset.sugg.split(':').map(Number);
      const m = model(s, live);
      const slot = m.slots.findIndex((x) => x.p?.key === off);
      if (slot >= 0) m.swapBench(slot, on);
      later(live);
    }));
    el.querySelectorAll('[data-done]').forEach((b) => b.addEventListener('click', () => { const s = guard(b); if (s != null) toggleDone(s); }));
    el.querySelectorAll('[data-quit]').forEach((b) => b.addEventListener('click', async () => {
      if (guard(b) == null) return;
      if (live) {
        if (await confirm('Spiel beenden?', 'Das laufende Spiel wird abgebrochen.', 'Beenden', 'Weiterspielen', 'warning')) { stopMatch(); show('main', {}, { replace: true }); }
      } else if (await confirm('Zurück zum Hauptmenü?', 'Die Spielvorbereitung wird verworfen.', 'Beenden', 'Abbrechen')) {
        show('main', {}, { replace: true });
      }
    }));
    el.querySelectorAll('[data-livesides]').forEach((b) => b.addEventListener('click', () => { if (guard(b) != null) openLiveSides(); }));
    bindControls(el, () => rerender());
    // im Spiel: Kader regelmäßig auffrischen (Ausdauer, vorgemerkte Wechsel)
    if (live) this._t = setInterval(() => { if (match.mode !== 'guest') match.roster = engine.roster(); }, 1000);
  },
  unmount() { clearInterval(this._t); },
  sideBack(s) {
    if (flow.view[s] !== flow.entry[s]) { flow.view[s] = flow.entry[s]; flow.picked[s] = null; rerender(); return true; }
    if (match.active && match.paused) { toggleDone(s); return true; }
    if (flow.view[s] !== 'overview') { flow.view[s] = 'overview'; flow.picked[s] = null; rerender(); return true; }
    return true; // Zurück im Vorbereitungs-Menü nur über „Beenden“
  },
});

/** Pause: Seite ist fertig. Zurück ins Pausenmenü, wenn alle Seiten fertig sind (online sofort). */
function toggleDone(s) {
  flow.done[s] = !flow.done[s];
  const need = liveSides();
  if (need.every((x) => flow.done[x])) { back(); return; }
  rerender();
}

/** im Spiel: alle Geräte, die einer Mannschaft zugeordnet sind, dürfen sie bedienen */
export function setLiveOwners() {
  for (const s of [0, 1]) {
    if (match.mode === 'local') control.owners[s] = match.assignments.filter((x) => x.team === s).map((x) => x.device);
    else control.owners[s] = s === match.myTeam ? input.list().map((d) => d.id) : [];
  }
}

// ------------------------------------------- im Spiel: Controller neu zuordnen

const DIFFICULTY = { 0.15: 'Amateur', 0.4: 'Profi', 0.55: 'Weltklasse', 0.75: 'Legende', 0.95: 'Ultimativ' };
const liveCtl = { side: new Map(), difficulty: 0.4 };

/** Pausenmenü → „Controller & Computer“: Geräte auf Heim / – / Gast schieben, Computer-Stärke */
export function openLiveSides() {
  liveCtl.side = new Map();
  for (const d of input.list().map((x) => x.id)) liveCtl.side.set(d, 0);
  for (const a of match.assignments) liveCtl.side.set(a.device, a.team === 0 ? -1 : 1);
  liveCtl.difficulty = Number(match.cfg?.difficulty ?? matchSettings.difficulty);
  show('live-sides');
}

function liveRow(id) {
  const s = liveCtl.side.get(id) ?? 0;
  return html`<div class="device-row" data-dev="${id}" data-key="ldev-${id}" data-nav tabindex="0">
    <b class="dev-nr"><span class="msr">${devIcon(id)}</span></b>
    <span class="dev-track"><span class="dev pos${s}"><span class="msr">${devIcon(id)}</span> ${devName(id)}</span></span>
    <span class="dev-tools"></span></div>`;
}

function liveSummary() {
  const on = (v) => [...liveCtl.side].filter(([, x]) => x === v).map(([d]) => devName(d));
  const txt = (a) => (a.length ? a.join(' + ') : `Computer (${DIFFICULTY[liveCtl.difficulty] || liveCtl.difficulty})`);
  return html`<p><b>Heim:</b> ${txt(on(-1))} &nbsp; · &nbsp; <b>Gast:</b> ${txt(on(1))}</p>`;
}

function liveApply() {
  // Plätze behalten (gleiches Gerät, gleiche Seite = gleicher Platz), neue Geräte bekommen freie
  const used = new Set();
  const next = [];
  for (const [device, side] of liveCtl.side) {
    if (!side) continue;
    const team = side === -1 ? 0 : 1;
    const old = match.assignments.find((a) => a.device === device && a.team === team);
    if (old) { used.add(old.slot); next.push({ device, slot: old.slot, team }); }
  }
  let free = 0;
  for (const [device, side] of liveCtl.side) {
    if (!side || next.some((a) => a.device === device)) continue;
    while (used.has(free)) free++;
    used.add(free);
    next.push({ device, slot: free++, team: side === -1 ? 0 : 1 });
  }
  const controllers = next.map((a) => ({ slot: a.slot, team: a.team, assist: settings.assist?.[a.device] || 'semi', hold_ball: ballModeOf(a.device) === 'hold', ball_mode: ballModeOf(a.device) }));
  engine.command({ t: 'set_controllers', controllers });
  engine.command({ t: 'set_difficulty', value: liveCtl.difficulty });
  match.assignments = next;
  if (match.cfg) { match.cfg.controllers = controllers; match.cfg.difficulty = liveCtl.difficulty; }
  matchSettings.difficulty = liveCtl.difficulty;
  saveMatchSettings();
  for (const [d, side] of liveCtl.side) deviceSide.set(d, side);
  setLiveOwners();
  window.__wkickDiag?.('controllers', { assignments: next.map((a) => ({ device: a.device, slot: a.slot, team: a.team })), difficulty: liveCtl.difficulty });
  banner(next.length ? 'Controller übernommen' : 'Beide Mannschaften spielt jetzt der Computer', 'success', 2200);
  back();
}

register('live-sides', {
  access: 'any',
  render: () => {
    const devs = [...liveCtl.side.keys()].filter((d) => input.list().some((x) => x.id === d));
    for (const d of input.list().map((x) => x.id)) if (!liveCtl.side.has(d)) liveCtl.side.set(d, 0), devs.push(d);
    return html`<h2><span class="msr">sports_esports</span> Controller &amp; Computer</h2>
      <p class="hint">Jeder schiebt sein Gerät mit links / rechts auf eine Seite. Eine Seite ohne Gerät spielt der Computer –
        alle in die Mitte = Computer gegen Computer. Neuer Controller: einstecken bzw. koppeln, er erscheint hier.</p>
      <div class="sides card">
        <div class="sides-head"><span></span><span><span class="msr">home</span> Heim</span><span>–</span><span><span class="msr">flight</span> Gast</span><span></span></div>
        <div class="device-list">${devs.map((id) => raw(liveRow(id)))}</div>
      </div>
      <div class="sides-summary">${raw(liveSummary())}</div>
      <div class="settings-list card">
        <button class="stepper" data-stepper data-diff data-key="live-diff">
          <span class="msr">chevron_left</span><span class="st-body"><small>Computer-Stärke (Angriff und Abwehr)</small><b>${DIFFICULTY[liveCtl.difficulty] || liveCtl.difficulty}</b></span><span class="msr">chevron_right</span></button>
      </div>
      <div class="wk-row">
        <button class="button hightlight" data-apply autofocus><span class="msr">check</span> Übernehmen</button>
        <button class="button" data-back><span class="msr">close</span> Abbrechen</button>
      </div>
      ${raw(legend([['back', 'Abbrechen', 'data-back'], ['nav', 'Eigenes Gerät verschieben'], ['confirm', 'Auswählen']]))}`;
  },
  mount(el) {
    el.querySelector('.device-list').addEventListener('click', (e) => {
      const r = e.target.closest('[data-dev]');
      if (!r) return;
      const tr = r.querySelector('.dev-track').getBoundingClientRect();
      const third = (e.clientX - tr.left) / tr.width;
      const id = r.dataset.dev;
      const cur = liveCtl.side.get(id) ?? 0;
      liveCtl.side.set(id, third < 1 / 3 ? -1 : third > 2 / 3 ? 1 : 0);
      if (cur !== liveCtl.side.get(id)) rerender();
    });
    const diff = el.querySelector('[data-diff]');
    const stepDiff = (d) => {
      const keys = Object.keys(DIFFICULTY).map(Number);
      const i = Math.max(0, keys.indexOf(liveCtl.difficulty));
      liveCtl.difficulty = keys[Math.max(0, Math.min(keys.length - 1, i + d))];
      rerender();
    };
    diff.addEventListener('step', (e) => stepDiff(e.detail));
    diff.addEventListener('click', (e) => { const r = diff.getBoundingClientRect(); stepDiff(actor.device === 'mouse' && e.clientX < r.left + r.width / 2 ? -1 : 1); });
    el.querySelector('[data-apply]').addEventListener('click', liveApply);
    el.querySelectorAll('[data-back]').forEach((b) => b.addEventListener('click', () => back()));
    const sig = () => input.list().map((d) => d.id).join();
    this._n = sig();
    this._devTimer = setInterval(() => { const n = sig(); if (n !== this._n) { this._n = n; rerender(); } }, 500);
  },
  unmount() { clearInterval(this._devTimer); },
  onNav({ dir, device }) {
    if (!device || device === 'mouse') return false;
    // links/rechts schiebt das eigene Gerät – außer der Cursor steht auf der Computer-Stärke
    if ((dir === 'left' || dir === 'right') && !document.activeElement?.matches?.('[data-diff]')) {
      const cur = liveCtl.side.get(device) ?? 0;
      const n = Math.max(-1, Math.min(1, cur + (dir === 'left' ? -1 : 1)));
      if (n !== cur) { liveCtl.side.set(device, n); rerender(); }
      return true;
    }
    return false;
  },
});

/** Pausenmenü → geteilte Ansicht öffnen ('overview' = Mannschaft, 'settings' = Einstellungen) */
export function openTeamView(start) {
  flow.view = [start, start];
  flow.entry = [start, start];
  flow.picked = [null, null];
  flow.done = [false, false];
  show('hub', { live: true });
}


/** im Spiel kommen Änderungen über die Engine zurück → kurz warten */
function later(live) {
  if (live) setTimeout(() => { if (match.mode !== 'guest') match.roster = engine.roster(); rerender(); }, 120);
  else rerender();
}

function kickoff() {
  try {
    const home = data.buildSetup(selection[0]);
    const away = data.buildSetup(selection[1]);
    // Trikots wie gewählt (buildSetup tauscht sonst bei Farbgleichheit)
    for (const [s, t] of [[0, home], [1, away]]) {
      const k = data.seasonOf(selection[s])?.kits?.[selection[s].kit || 'home'];
      if (k) t.kit = k;
    }
    const assignments = [];
    let slot = 0;
    for (const device of orderedDevices()) {
      const side = deviceSide.get(device) ?? 0;
      if (side === 0) continue;
      assignments.push({ device, slot: slot++, team: side === -1 ? 0 : 1 });
    }
    const cfg = {
      home, away,
      rules: rulesFrom(matchSettings),
      weather: weatherFrom(matchSettings),
      seed: Math.floor(Math.random() * 1e9),
      difficulty: Number(matchSettings.difficulty),
      controllers: assignments.map((a) => ({ slot: a.slot, team: a.team, assist: settings.assist?.[a.device] || 'semi', hold_ball: ballModeOf(a.device) === 'hold', ball_mode: ballModeOf(a.device) })),
    };
    flow.ready = [false, false];
    startMatch(cfg, { mode: 'local', assignments });
  } catch (e) {
    banner(e.message, 'error', 6000);
  }
}

/** vom Hauptmenü: Klassisch starten */
export function startClassic(leadDevice) {
  control.lead = leadDevice;
  { const k = order.indexOf(leadDevice); if (k >= 0) order.splice(k, 1); order.unshift(leadDevice); }
  control.owners = [[], []];
  if (![...deviceSide.values()].some((v) => v !== 0)) deviceSide.set(leadDevice, -1);
  show('classic-sides');
}
