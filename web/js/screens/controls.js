// Steuerung je Gerät: Profil, eigene Belegung, Passhilfe (Ball-Modus gibt es mit der GF-Steuerung nicht mehr).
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
export const BALL_MODE = {
  leave: 'LT halten = Ball liegen lassen / Finten, sonst automatisch dribbeln',
  standard: 'LT halten = Tricks & Finten (enge Ballführung)',
  hold: 'LT halten = am Ball, loslassen = liegen lassen / Finten',
};
/** Ball-Modus eines Geräts (Vorgabe: liegen lassen) */
export const ballModeOf = (device) => settings.ballMode?.[device] || 'leave';

const isPad = (id) => id?.startsWith('gp');
const devName = (id) => input.list().find((d) => d.id === id)?.name || deviceName(id || 'kb1');

export function actionLabel(a, device) {
  return ACTION_LABELS[a];
}

function stepper(key, label, value, k) {
  return html`<button class="stepper" data-stepper data-ctl="${key}" data-key="${k}">
    <span class="msr">chevron_left</span><span class="st-body"><small>${label}</small><b>${value}</b></span><span class="msr">chevron_right</span></button>`;
}

const SHORT = { pass: 'Pass', shoot: 'Schuss', lob: 'Flanke / hoch', through: 'Steilpass', sprint: 'Sprint', switch: 'Wechseln', finesse: 'Mitspieler presst', skill: 'Dribbeln / Trick' };

/** Controller-Bild mit der Belegung (Standard-Knöpfe: 0–3 A B X Y, 4/5 LB RB, 6/7 LT RT) */
function padDiagram(device, map) {
  const fam = family(device);
  const face = { xbox: ['A', 'B', 'X', 'Y'], ps: ['✕', '○', '□', '△'], switch: ['B', 'A', 'Y', 'X'] }[fam] || ['A', 'B', 'X', 'Y'];
  const sh = { xbox: ['LB', 'RB', 'LT', 'RT'], ps: ['L1', 'R1', 'L2', 'R2'], switch: ['L', 'R', 'ZL', 'ZR'] }[fam] || ['LB', 'RB', 'LT', 'RT'];
  const of = (i) => SHORT[Object.keys(map).find((a) => map[a] === i)] || '';
  const col = ['#2fbf4f', '#e04848', '#3b7fe0', '#e8b923'];
  // Knopf-Positionen (A unten, B rechts, X links, Y oben) und Beschriftung rechts daneben
  const fb = [[372, 152], [400, 124], [344, 124], [372, 96]];
  const lab = [[440, 196], [440, 140], [440, 84], [440, 40]];
  const esc = (t) => String(t).replace(/&/g, '&amp;').replace(/</g, '&lt;');
  let s = `<svg class="pad-diagram" viewBox="0 0 640 280" role="img" aria-label="Controller-Belegung">
    <path d="M150 70 Q230 50 320 62 Q410 50 490 70 Q560 90 575 190 Q585 260 530 262 Q490 264 460 215 Q430 180 320 182 Q210 180 180 215 Q150 264 110 262 Q55 260 65 190 Q80 90 150 70 Z" fill="#232a33" stroke="#4a5563" stroke-width="3"/>
    <circle cx="200" cy="120" r="26" fill="#151a20" stroke="#5d6a7a" stroke-width="3"/><circle cx="200" cy="120" r="12" fill="#3a4450"/>
    <circle cx="410" cy="190" r="22" fill="#151a20" stroke="#5d6a7a" stroke-width="3"/><circle cx="410" cy="190" r="10" fill="#3a4450"/>
    <path d="M250 175 h16 v-16 h16 v16 h16 v16 h-16 v16 h-16 v-16 h-16 z" fill="#3a4450"/>
    <text x="60" y="120" class="pd-lab" text-anchor="end">Laufen</text><line x1="64" y1="116" x2="172" y2="118" class="pd-line"/>
    <text x="410" y="252" class="pd-lab" text-anchor="middle">Ziel Pass/Schuss</text>`;
  fb.forEach(([x, y], i) => {
    s += `<circle cx="${x}" cy="${y}" r="15" fill="${col[i]}"/><text x="${x}" y="${y + 5}" class="pd-btn" text-anchor="middle">${esc(face[i])}</text>
      <line x1="${x + 15}" y1="${y}" x2="${lab[i][0] - 6}" y2="${lab[i][1] - 4}" class="pd-line"/>
      <text x="${lab[i][0]}" y="${lab[i][1]}" class="pd-lab">${esc(of(i))}</text>`;
  });
  // Schultertasten oben
  [[175, 4], [465, 5]].forEach(([x, i], k) => {
    s += `<rect x="${x - 40}" y="40" width="80" height="18" rx="9" fill="#3a4450"/><text x="${x}" y="54" class="pd-btn small" text-anchor="middle">${esc(sh[k])}</text>
      <text x="${x}" y="30" class="pd-lab" text-anchor="middle">${esc(of(i))}</text>`;
  });
  [[120, 6], [520, 7]].forEach(([x, i], k) => {
    s += `<text x="${x}" y="14" class="pd-lab" text-anchor="middle">${esc(sh[k + 2])}: ${esc(of(i))}</text>`;
  });
  return s + '</svg>';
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
    ${raw(stepper('helppanel', 'Tastenhilfe', HELP_PANEL[helpCfg(device).panel], `${keyPrefix}-helppanel`))}
    ${raw(stepper('helpabove', 'Tastenhilfe am Spieler', HELP_ABOVE[helpCfg(device).above], `${keyPrefix}-helpabove`))}
    ${pad ? raw(padDiagram(device, map)) : ''}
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
  const mode = ballModeOf(device);
  const cmds = [{ t: 'set_assist', slot, assist }, { t: 'set_ball_mode', slot, hold: mode === 'hold', mode }];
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
          settings.ballMode[device] = cycle(BALL_MODE, ballModeOf(device), d);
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
