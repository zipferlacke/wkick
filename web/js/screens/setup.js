// Anstoß: Teams, Saison, Trikot, Aufstellung, Controller-Zuordnung, Spieleinstellungen.
import { html, raw, register, show, rerender, back } from '../ui.js';
import * as data from '../data.js';
import { input } from '../input.js';
import { selection, deviceSide, matchSettings, saveMatchSettings, rulesFrom, weatherFrom, settings, WEATHER_LABELS, TIME_LABELS } from '../state.js';
import { banner } from '../wuefl.js';

export function teamCard(side, sel, { editable = true } = {}) {
  const label = side === 0 ? 'Heim' : 'Gast';
  if (!sel) {
    return html`<div class="card team-card"><h3>${label}</h3>
      ${editable ? raw(html`<button class="button" data-shape="full" data-pick="${side}"><span class="msr">add</span> Mannschaft wählen</button>`) : raw('<p>wählt noch …</p>')}</div>`;
  }
  const t = data.findTeam(sel.teamId, sel.pack) || { name: sel.name, seasons: [{ season: sel.season }] };
  const s = data.seasonOf(sel);
  const kit = s?.kits?.[sel.kit || 'home'] || s?.kits?.home || { shirt: sel.shirt };
  return html`<div class="card team-card">
    <h3>${label}</h3>
    ${editable ? raw(html`<button class="button" data-shape="full" data-pick="${side}"><i class="swatch" style="background:${kit.shirt || '#888'}"></i> <b>${t?.name || sel.teamId}</b></button>`)
      : raw(html`<p><i class="swatch" style="background:${kit.shirt || '#888'}"></i> <b>${t?.name || sel.teamId}</b></p>`)}
    <label>Saison <select class="select" data-season="${side}" ${editable ? '' : 'disabled'}>
      ${(t?.seasons || []).map((x) => html`<option ${x.season === sel.season ? 'selected' : ''}>${x.season}</option>`)}</select></label>
    <label>Trikot <select class="select" data-kit="${side}" ${editable ? '' : 'disabled'}>
      ${Object.keys(s?.kits || { home: 1 }).filter((k) => k !== 'gk').map((k) => html`<option value="${k}" ${k === (sel.kit || 'home') ? 'selected' : ''}>${{ home: 'Heim', away: 'Auswärts', third: 'Ausweich' }[k] || k}</option>`)}</select></label>
    <p class="strength">${s ? raw(html`Stärke <b>${data.teamStrength(sel)}</b> · `) : ''}${sel.formation || s?.formation || '4-4-2'}</p>
    ${editable ? raw(html`<button class="button" data-shape="full" data-lineup="${side}"><span class="msr">strategy</span> Aufstellung &amp; Taktik</button>`) : ''}
  </div>`;
}

/** Klick-Handler für Teamkarten (lokal und online gleich) */
export function bindTeamCards(el, getSel, setSel) {
  el.querySelectorAll('[data-pick]').forEach((b) => b.addEventListener('click', () => {
    const side = Number(b.dataset.pick);
    show('teampick', { current: getSel(side), onPick: (sel) => setSel(side, sel) });
  }));
  el.querySelectorAll('[data-season]').forEach((s) => s.addEventListener('change', () => {
    const side = Number(s.dataset.season);
    setSel(side, { ...getSel(side), season: s.value, formation: undefined, starting: undefined, bench: undefined });
    rerender();
  }));
  el.querySelectorAll('[data-kit]').forEach((s) => s.addEventListener('change', () => {
    const side = Number(s.dataset.kit);
    setSel(side, { ...getSel(side), kit: s.value });
    rerender();
  }));
  el.querySelectorAll('[data-lineup]').forEach((b) => b.addEventListener('click', () => {
    const side = Number(b.dataset.lineup);
    const sel = getSel(side);
    const s = data.seasonOf(sel);
    const formation = sel.formation || s.formation || '4-4-2';
    const lu = sel.starting ? { starting: [...sel.starting], bench: [...sel.bench] } : data.autoLineup(s.players, formation);
    show('lineup', {
      title: 'Aufstellung & Taktik',
      players: s.players,
      formation,
      starting: lu.starting,
      bench: lu.bench,
      tactics: { ...(sel.tactics || s.tactics || {}) },
      onChange: (r) => setSel(side, { ...getSel(side), ...r }),
    });
  }));
}

export function settingsForm(ms, { editable = true } = {}) {
  const dis = editable ? '' : 'disabled';
  const sel = (key, opts) => html`<select class="select" data-ms="${key}" ${dis}>${Object.entries(opts).map(([k, v]) => html`<option value="${k}" ${String(ms[key]) === String(k) ? 'selected' : ''}>${v}</option>`)}</select>`;
  const tog = (key, label) => html`<label class="toggle"><input type="checkbox" data-shape="toggle" data-ms="${key}" ${ms[key] ? 'checked' : ''} ${dis}> ${label}</label>`;
  return html`<div class="card form-grid settings-form">
    <label>Halbzeitlänge ${raw(sel('half_minutes', { 2: '2 Min.', 3: '3 Min.', 4: '4 Min.', 5: '5 Min.', 6: '6 Min.', 8: '8 Min.', 10: '10 Min.', 15: '15 Min.', 20: '20 Min.', 45: '45 Min. (echt)' }))}</label>
    <label>Wechsel ${raw(sel('max_subs', { 0: 'keine', 3: '3', 5: '5', 7: '7', '-1': 'unbegrenzt' }))}</label>
    <label>Schwierigkeit (CPU) ${raw(sel('difficulty', { 0.15: 'Amateur', 0.4: 'Profi', 0.55: 'Weltklasse', 0.75: 'Legende', 0.95: 'Ultimativ' }))}</label>
    <label>Wetter ${raw(sel('weather', WEATHER_LABELS))}</label>
    <label>Stärke (Regen/Schnee/Nebel) <input type="range" min="0" max="1" step="0.1" value="${ms.intensity}" data-ms="intensity" ${dis}></label>
    <label>Tageszeit ${raw(sel('time', TIME_LABELS))}</label>
    <label>Wind ${raw(sel('wind_speed', { 0: 'windstill', 2: 'leicht', 5: 'mäßig', 9: 'stark', 14: 'Sturm' }))}</label>
    <label>Windrichtung ${raw(sel('wind_dir', { 0: '→', 45: '↗', 90: '↑', 135: '↖', 180: '←', 225: '↙', 270: '↓', 315: '↘' }))}</label>
    <label>Temperatur ${raw(sel('temperature', { '-8': '-8 °C', 2: '2 °C', 15: '15 °C', 24: '24 °C', 33: '33 °C (Hitze)' }))}</label>
    <div class="toggles">${raw(tog('offside', 'Abseits'))}${raw(tog('fouls', 'Fouls'))}${raw(tog('cards', 'Karten'))}${raw(tog('injuries', 'Verletzungen'))}</div>
  </div>`;
}

export function bindSettingsForm(el, ms, onChange) {
  el.querySelectorAll('[data-ms]').forEach((i) => i.addEventListener('change', () => {
    const v = i.type === 'checkbox' ? i.checked : i.type === 'range' ? Number(i.value) : i.value;
    const num = ['half_minutes', 'max_subs', 'difficulty', 'wind_speed', 'wind_dir', 'temperature'].includes(i.dataset.ms);
    onChange(i.dataset.ms, num ? Number(v) : v);
  }));
}
