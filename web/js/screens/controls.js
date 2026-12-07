// Steuerung je Gerät: Profil, eigene Belegung, Passhilfe, Ball-Modus.
// Wird im Hauptmenü (Einstellungen → Steuerung) und im Pausenmenü genutzt.
import { html, raw } from '../ui.js';
import { input, ACTIONS, ACTION_LABELS, PAD_PROFILES, deviceName } from '../input.js';
import { buttonGlyph, keyLabel, family } from '../hints.js';
import { settings, saveSettings } from '../state.js';
import { match } from '../game.js';
import { engine } from '../engine.js';

export const ASSIST = { manual: 'Manuell', semi: 'Halb', auto: 'Voll' };
export const HELP_PANEL = { on: 'unten links an', off: 'unten links aus' };
export const HELP_ABOVE = { actions: 'Über dem Spieler: Pass, Schuss …', all: 'Über dem Spieler: alle Tasten', off: 'Über dem Spieler: aus' };
/** Tastenhilfe-Einstellung eines Geräts */
export function helpCfg(device) {
  const c = settings.ctlHelpDev?.[device] || {};
  return { panel: c.panel || 'on', above: c.above || 'actions' };
}
export const BALL_MODE = { standard: 'Standard – LT halten = Finten & Tricks', hold: 'Ball-Taste – LT halten = am Ball, loslassen = Finten' };

const isPad = (id) => id?.startsWith('gp');
const devName = (id) => input.list().find((d) => d.id === id)?.name || deviceName(id || 'kb1');

export function actionLabel(a, device) {
  if (a === 'skill') return (settings.ballMode?.[device] || 'standard') === 'hold' ? 'Ball-Taste (halten = am Ball)' : 'Trick / Finten (halten)';
  return ACTION_LABELS[a];
}

function stepper(key, label, value, k) {
  return html`<button class="stepper" data-stepper data-ctl="${key}" data-key="${k}">
    <span class="msr">chevron_left</span><span class="st-body"><small>${label}</small><b>${value}</b></span><span class="msr">chevron_right</span></button>`;
}

/** HTML für die Steuerung eines Geräts; keyPrefix macht data-key eindeutig (z. B. Seite) */
export function controlsHtml(device, keyPrefix = 'c') {
  const pad = isPad(device);
  const prof = pad ? input.padProfile(device) : null;
  const map = pad ? input.padMap(device) : null;
  const editable = !pad || prof.profile === 'custom';
  const kb = device === 'kb2' ? 'kb2' : 'kb1';
  const rows = ACTIONS.map((a) => {
    const glyph = pad ? buttonGlyph(device, map[a]) : `<kbd class="glyph key">${keyLabel(input.bindings[kb][a])}</kbd>`;
    return editable
      ? html`<button class="ctl-row" data-bind-action="${a}" data-key="${keyPrefix}-b-${a}"><span>${actionLabel(a, device)}</span>${raw(glyph)}</button>`
      : html`<div class="ctl-row"><span>${actionLabel(a, device)}</span>${raw(glyph)}</div>`;
  });
  return html`<div class="controls" data-device="${device}">
    <h4><span class="msr">${pad ? 'sports_esports' : 'keyboard'}</span> ${devName(device)}</h4>
    ${pad ? raw(stepper('profile', 'Profil', PAD_PROFILES[prof.profile].name, `${keyPrefix}-profile`)) : ''}
    ${raw(stepper('assist', 'Passhilfe', ASSIST[settings.assist?.[device] || 'semi'], `${keyPrefix}-assist`))}
    ${raw(stepper('ballmode', 'Ball-Modus', BALL_MODE[settings.ballMode?.[device] || 'standard'], `${keyPrefix}-ballmode`))}
    ${raw(stepper('helppanel', 'Tastenhilfe', HELP_PANEL[helpCfg(device).panel], `${keyPrefix}-helppanel`))}
    ${raw(stepper('helpabove', 'Tastenhilfe am Spieler', HELP_ABOVE[helpCfg(device).above], `${keyPrefix}-helpabove`))}
    <div class="ctl-table">${rows}</div>
    <p class="hint">${editable ? 'Aktion wählen und dann die gewünschte Taste drücken.' : 'Für eigene Tasten Profil „Eigene Belegung“ wählen.'}
      Rechter Stick: Richtung für Pass/Schuss. Kurz tippen = schwach, lange halten = fest.</p>
  </div>`;
}

const cycle = (obj, cur, d) => { const k = Object.keys(obj); return k[(Math.max(0, k.indexOf(cur)) + d + k.length) % k.length]; };

/** im laufenden Spiel sofort übernehmen */
function applyLive(device) {
  if (!match.active) return;
  const a = match.assignments.find((x) => x.device === device);
  const slot = match.mode === 'local' ? a?.slot : match.mode === 'host' ? 0 : 1;
  if (slot == null) return;
  const assist = settings.assist?.[device] || 'semi';
  const hold = (settings.ballMode?.[device] || 'standard') === 'hold';
  const cmds = [{ t: 'set_assist', slot, assist }, { t: 'set_ball_mode', slot, hold }];
  for (const c of cmds) {
    if (match.mode === 'guest') match.session?.send({ t: 'command', cmd: c });
    else engine.command(c);
  }
}

export function bindControls(el, onChange) {
  el.querySelectorAll('.controls').forEach((box) => {
    const device = box.dataset.device;
    box.querySelectorAll('[data-ctl]').forEach((b) => {
      const go = (d) => {
        settings.assist ??= {};
        settings.ballMode ??= {};
        if (b.dataset.ctl === 'profile') {
          const cur = input.padProfile(device);
          const next = cycle(PAD_PROFILES, cur.profile, d);
          // eigene Belegung startet als Kopie des bisherigen Profils
          input.setPadProfile(device, { profile: next, custom: next === 'custom' && cur.profile !== 'custom' ? { ...input.padMap(device) } : cur.custom });
        } else if (b.dataset.ctl === 'assist') {
          settings.assist[device] = cycle(ASSIST, settings.assist[device] || 'semi', d);
          saveSettings(); applyLive(device);
        } else if (b.dataset.ctl === 'helppanel' || b.dataset.ctl === 'helpabove') {
          settings.ctlHelpDev ??= {};
          const c = { ...helpCfg(device) };
          if (b.dataset.ctl === 'helppanel') c.panel = cycle(HELP_PANEL, c.panel, d);
          else c.above = cycle(HELP_ABOVE, c.above, d);
          settings.ctlHelpDev[device] = c;
          saveSettings();
        } else {
          settings.ballMode[device] = cycle(BALL_MODE, settings.ballMode[device] || 'standard', d);
          saveSettings(); applyLive(device);
        }
        onChange();
      };
      b.addEventListener('step', (e) => go(e.detail));
      b.addEventListener('click', () => go(1));
    });
    box.querySelectorAll('[data-bind-action]').forEach((b) => b.addEventListener('click', async () => {
      const a = b.dataset.bindAction;
      b.querySelector('span').textContent = isPad(device) ? 'Knopf drücken …' : 'Taste drücken … (Esc = abbrechen)';
      if (isPad(device)) {
        const idx = await input.captureButton(device);
        const map = { ...input.padMap(device) };
        // Doppelbelegung vermeiden: die andere Aktion bekommt den alten Knopf
        const other = Object.keys(map).find((k) => k !== a && map[k] === idx);
        if (other) map[other] = map[a];
        map[a] = idx;
        input.setPadProfile(device, { profile: 'custom', custom: map });
      } else {
        const code = await input.captureKey();
        const b = input.bindings[device === 'kb2' ? 'kb2' : 'kb1'];
        if (code) {
          const other = Object.keys(b).find((k) => k !== a && b[k] === code);
          if (other) b[other] = b[a];
          b[a] = code;
          input.saveBindings();
        }
      }
      onChange();
    }));
  });
}

export { family };
