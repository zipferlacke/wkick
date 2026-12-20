// Hauptmenü, Einstellungen (inkl. Tastenbelegung) und Datenverwaltung.
import * as training from '../training.js';
import { startMatch } from '../game.js';
import * as diag from '../diag.js';
import { legend, hint } from '../hints.js';
import { html, raw, register, show, rerender, back, actor, control } from '../ui.js';
import { startClassic } from './classic.js';
import { controlsHtml, bindControls } from './controls.js';
import { settingsForm, bindSettingsForm } from './setup.js';
import { matchSettings, saveMatchSettings } from '../state.js';
import { stdPad, input, ACTION_LABELS, DEVICE_NAMES } from '../input.js';
import { settings, saveSettings } from '../state.js';
import { engine, available } from '../engine.js';
import * as data from '../data.js';
import * as audio from '../audio.js';
import { splashEnabled, setSplashEnabled } from '../splash.js';
import * as commentary from '../commentary.js';
import { banner, confirm, esc } from '../wuefl.js';

// Angemeldete Geräte: Tastaturen sind immer da, Controller erscheinen nach dem ersten Tastendruck
function deviceBar() {
  const list = input.list();
  const pads = list.filter((d) => d.id.startsWith('gp'));
  const chip = (d) => html`<span class="pill ${d.id.startsWith('gp') ? 'on' : ''}"><span class="msr">${d.id.startsWith('gp') ? 'sports_esports' : 'keyboard'}</span> ${d.name}</span>`;
  return html`<b>${pads.length ? `${pads.length} Controller angemeldet` : 'Kein Controller angemeldet'}</b>
    <span class="chips">${list.map(chip)}</span>
    ${pads.length ? '' : raw('<small>Controller verbinden und eine Taste drücken, dann erscheint er hier.</small>')}`;
}
let deviceBarHooked = false;
function hookDeviceBar() {
  if (deviceBarHooked) return;
  deviceBarHooked = true;
  input.addEventListener('device', () => {
    // Liste ist erst nach dem Ereignis aktuell
    setTimeout(() => {
      const bar = document.querySelector('.menu-main .device-bar');
      if (bar) bar.innerHTML = deviceBar();
    }, 0);
  });
}

register('main', {
  render: () => html`
    <div class="menu-main">
      <h1 class="logo">W<span>Kick</span></h1>
      ${available ? '' : raw('<p class="card warn"><span class="msr">warning</span> 3D-Engine nicht gebaut – siehe README (scripts/build-web.sh). Menüs funktionieren trotzdem.</p>')}
      <div class="mode-tiles">
        <button class="mode-tile" data-mode="classic" data-key="m-classic" autofocus>
          <span class="msr">groups</span><b>Klassisch</b><small>Allein oder gemeinsam an einem Gerät – gegeneinander oder zusammen gegen den Computer</small></button>
        <button class="mode-tile" data-mode="online" data-key="m-online">
          <span class="msr">wifi</span><b>Online</b><small>Gegen jemanden an einem anderen Rechner</small></button>
        <button class="mode-tile soon" data-mode="solo" data-key="m-solo">
          <span class="msr">person</span><b>Solo</b><small>Karriere / Saison – kommt bald</small></button>
      </div>
      ${raw(training.menuHtml())}
      <nav class="menu-list small">
        <button class="button" data-shape="full" data-go="data" data-key="m-data"><span class="msr">database</span> Teams &amp; Daten</button>
        <button class="button" data-shape="full" data-go="editor" data-key="m-editor"><span class="msr">face</span> Spieler-Editor</button>
        <button class="button" data-shape="full" data-go="settings" data-key="m-settings"><span class="msr">settings</span> Einstellungen</button>
      </nav>
      <div class="device-bar" aria-live="polite">${raw(deviceBar())}</div>
      <p class="hint">Menü: Pfeiltasten / WASD / Stick, Bestätigen = Enter, J, A · Zurück = Esc, L, B. Wer hier bestätigt, ist der <b>erste Controller</b>.</p>
    </div>`,
  mount(el) {
    hookDeviceBar();
    el.addEventListener('click', (e) => {
      audio.unlock();
      const dev = actor.device && actor.device !== 'mouse' ? actor.device : input.lastKb || 'kb1';
      const m = e.target.closest('[data-mode]');
      if (m) {
        if (m.dataset.mode === 'classic') return startClassic(dev);
        if (m.dataset.mode === 'online') { control.lead = dev; return show('online'); }
        return banner('Der Solo-Modus kommt in einer späteren Version.', 'info');
      }
      const tr = e.target.closest('[data-training]');
      if (tr) { control.lead = dev; return training.startTraining(tr.dataset.training, dev, startMatch); }
      const b = e.target.closest('[data-go]');
      if (b) { control.lead = dev; show(b.dataset.go); }
    });
  },
});

// -------------------------------------------------------------- Einstellungen

let settingsTab = 'general';
register('settings', {
  render: () => {
    const tabs = html`<div class="tabs">
      <button class="button ${settingsTab === 'general' ? 'active' : ''}" data-tab="general">Allgemein</button>
      <button class="button ${settingsTab === 'rules' ? 'active' : ''}" data-tab="rules">Spielregeln</button>
      <button class="button ${settingsTab === 'pad' ? 'active' : ''}" data-tab="pad">Steuerung</button></div>`;
    let body = '';
    if (settingsTab === 'general') {
      const cams = { broadcast: 'TV-Kamera', tele: 'Tele (nah)', wide: 'Weitwinkel', behind: 'Hinter dem Spieler', drone: 'Von oben' };
      body = html`<div class="card form-grid">
        <label>Kamera <select data-set="camera" class="select">${Object.entries(cams).map(([k, v]) => html`<option value="${k}" ${settings.camera === k ? 'selected' : ''}>${v}</option>`)}</select></label>
        <label>Grafikqualität <select data-set="quality" class="select">${['Niedrig', 'Mittel', 'Hoch'].map((v, i) => html`<option value="${i}" ${Number(settings.quality) === i ? 'selected' : ''}>${v}</option>`)}</select></label>
        <label>Auflösung (weniger = schneller) <select data-set="renderScale" class="select">${[[1, '100 %'], [0.85, '85 %'], [0.75, '75 %'], [0.6, '60 %'], [0.5, '50 %']].map(([v, l]) => html`<option value="${v}" ${Number(settings.renderScale ?? 1) === v ? 'selected' : ''}>${l}</option>`)}</select></label>
        <label>Stick „nach vorne“ <select data-set="stickMode" class="select">${[['attack', 'immer Richtung gegnerisches Tor'], ['camera', 'in Blickrichtung der Kamera (Bildschirm)']].map(([v, l]) => html`<option value="${v}" ${(settings.stickMode || 'attack') === v ? 'selected' : ''}>${l}</option>`)}</select></label>
        <label>Radar (Spielfeld unten rechts) <select data-set="radar" class="select">${[['on', 'einblenden'], ['off', 'ausblenden']].map(([v, l]) => html`<option value="${v}" ${(settings.radar || 'on') === v ? 'selected' : ''}>${l}</option>`)}</select></label>
        <label>Kommentator <select data-set="commentary" class="select">${[['voice', 'Sprache + Untertitel'], ['text', 'Nur Untertitel'], ['off', 'Aus']].map(([v, l]) => html`<option value="${v}" ${(settings.commentary || 'voice') === v ? 'selected' : ''}>${l}</option>`)}</select></label>
        <label>Kommentatoren <select data-set="commentaryDuo" class="select">${Object.entries(commentary.DUOS).map(([k, d]) => html`<option value="${k}" ${(settings.commentaryDuo || 'mf') === k ? 'selected' : ''}>${d.label}${k === 'mf' ? ' (Standard)' : ''}</option>`)}</select></label>
        <div class="tts-setup" data-tts></div>
        <label data-sysvoice>Systemstimme (ohne natürliche Stimmen) <select data-voice class="select"><option value="">automatisch</option></select></label>
        <small class="hint" data-voice-hint></small>
        <label>Lautstärke Kommentar <input type="range" min="0" max="1" step="0.05" value="${settings.commentaryVolume ?? 0.9}" data-set="commentaryVolume"></label>
        <button class="button" data-say data-key="say"><span class="msr">record_voice_over</span> Stimme testen</button>
        <label>Lautstärke <input type="range" min="0" max="1" step="0.05" value="${audio.getVolume()}" data-volume></label>
        <label>Musik <input type="range" min="0" max="1" step="0.05" value="${audio.getMusicVolume()}" data-music></label>
        <label class="check"><input type="checkbox" data-crowd ${audio.crowdEnabled() ? 'checked' : ''}> Publikum (Rauschen, Raunen, Gesänge – noch synthetisch)</label>
        <label class="check"><input type="checkbox" data-splash ${splashEnabled() ? 'checked' : ''}> Start-Intro mit Erkennungsmelodie</label>
        <button class="button" data-jingle data-key="jingle"><span class="msr">music_note</span> Melodie anhören</button>
        <label>Test-Protokoll (für die Fehlersuche) <select data-diag class="select">${[['off', 'aus'], ['on', 'an – jede Sitzung mitschreiben']].map(([v, l]) => html`<option value="${v}" ${(settings.diagLog || 'off') === v ? 'selected' : ''}>${l}</option>`)}</select></label>
        <small class="hint" data-diag-hint>${diag.enabled() ? (diag.path() ? `Datei: ${diag.path()}` : 'läuft – im Pausenmenü „Moment markieren“ (oder F8) und „Protokoll speichern“') : 'Schreibt Ruckler, Sprünge, Steuerungswechsel, Fehler und Ereignisse mit. Im Spiel: F8 markiert einen Moment.'}</small>
        <label>Spielername (online) <input type="text" data-set="playerName" value="${settings.playerName}" maxlength="24" placeholder="z. B. Florian"></label>
        <label>Lobby-Server (URL zu api.php) <input type="text" data-set="lobbyUrl" value="${settings.lobbyUrl}" placeholder="https://example.de/wkick/api.php"></label>
      </div>`;
    } else if (settingsTab === 'rules') {
      body = html`<p class="hint">Standardwerte für neue Spiele (Anzahl Wechsel, Halbzeitlänge, Wetter …). Im Pausenmenü lassen sich die Wechsel auch während des Spiels ändern.</p>${raw(settingsForm(matchSettings))}`;
    } else {
      body = html`<p class="hint">Für jede Tastatur und jeden Controller: Profil (Belegung), eigene Tasten, Passhilfe und Ball-Modus.
        Dasselbe geht im Spiel im Pausenmenü unter „Einstellungen“.</p>
        <div class="controls-grid">${input.list().map((d) => raw(html`<div class="card">${raw(controlsHtml(d.id, 'm-' + d.id))}</div>`))}</div>
        <div class="card pad-test"><h4><span class="msr">sports_esports</span> Controller-Test</h4>
          <p class="hint">Zeigt, was der Controller wirklich meldet. Drück ein paar Knöpfe – Bestätigen sollte Knopf 0 sein (A / ✕).
            Erscheint hier nichts, kommen die Eingaben nicht im Spiel an.</p>
          <pre class="pad-raw" data-padraw>kein Controller erkannt – einen Knopf drücken</pre></div>
        <button class="button" data-reset-keys><span class="msr">restart_alt</span> Tastatur-Belegung zurücksetzen</button>`;
    }
    return html`<h2><span class="msr">settings</span> Einstellungen</h2>${raw(tabs)}${raw(body)}
      ${raw(legend([['back', 'Zurück', 'data-back'], ['nav', 'Bewegen'], ['confirm', 'Auswählen']]))}`;
  },
  mount(el) {
    el.querySelectorAll('[data-tab]').forEach((b) => b.addEventListener('click', () => { settingsTab = b.dataset.tab; rerender(); }));
    el.querySelectorAll('[data-set]').forEach((i) => i.addEventListener('change', () => {
      settings[i.dataset.set] = i.value;
      saveSettings();
      engine.setCamera(settings.camera);
      engine.setQuality(Number(settings.quality));
      engine.setRenderScale(Number(settings.renderScale ?? 1));
      engine.setStickMode(settings.stickMode || 'attack');
    }));
    el.querySelector('[data-volume]')?.addEventListener('input', (e) => audio.setVolume(Number(e.target.value)));
    el.querySelector('[data-music]')?.addEventListener('input', (e) => audio.setMusicVolume(Number(e.target.value)));
    el.querySelector('[data-crowd]')?.addEventListener('change', (e) => audio.setCrowd(e.target.checked));
    el.querySelector('[data-splash]')?.addEventListener('change', (e) => setSplashEnabled(e.target.checked));
    el.querySelector('[data-diag]')?.addEventListener('change', (e) => { settings.diagLog = e.target.value; saveSettings(); diag.apply(); rerender(); });
    // natürliche Stimmen (Piper) – die Desktop-App richtet sie selbst ein
    const tts = el.querySelector('[data-tts]');
    const fillTts = () => {
      if (!tts) return;
      if (!commentary.canInstall()) { tts.innerHTML = ''; return; }
      const miss = commentary.missingVoices();
      const d = commentary.duo();
      tts.innerHTML = miss.length
        ? `<p class="hint">Für die Kommentatoren fehlen noch natürliche Stimmen (${miss.join(', ')}). Ohne sie klingt die Systemstimme oft englisch und abgehackt.</p>
           <button class="button hightlight" data-tts-install data-key="tts-inst"><span class="msr">download</span> Natürliche Stimmen einrichten (einmalig, ~${50 + miss.length * 70} MB)</button>
           <progress class="tts-prog" max="1" value="0" hidden></progress><small class="hint" data-tts-step></small>`
        : `<p class="hint"><span class="msr">check_circle</span> Natürliche Stimmen eingerichtet: ${d.lead.split('-')[1]} und ${d.co.split('-')[1]}.</p>`;
      tts.querySelector('[data-tts-install]')?.addEventListener('click', async (e) => {
        const b = e.currentTarget;
        b.disabled = true;
        const prog = tts.querySelector('.tts-prog');
        const step = tts.querySelector('[data-tts-step]');
        prog.hidden = false;
        try {
          await commentary.installVoices((s) => { prog.value = s.progress || 0; step.textContent = s.step || ''; });
          banner('Natürliche Stimmen sind eingerichtet', 'success');
          fillTts();
          fillVoices();
        } catch (err) {
          b.disabled = false;
          step.textContent = 'Fehler: ' + err.message;
          banner('Stimmen einrichten fehlgeschlagen: ' + err.message, 'error', 8000);
        }
      });
    };
    commentary.ready().then(fillTts);
    el.querySelector('[data-set="commentaryDuo"]')?.addEventListener('change', () => setTimeout(fillTts, 0));
    const vs = el.querySelector('[data-voice]');
    const fillVoices = () => {
      if (!vs) return;
      const names = commentary.voiceList();
      vs.innerHTML = '<option value="">automatisch</option>' + names.map((n) => `<option ${settings.commentaryVoice === n ? 'selected' : ''}>${n.replace(/</g, '&lt;')}</option>`).join('');
      if (!commentary.speechAvailable()) vs.innerHTML = '<option>Sprachausgabe nicht verfügbar</option>';
      else if (!names.length) vs.innerHTML = '<option value="">keine deutsche Stimme installiert</option>';
      // Desktop-App ohne Piper: Hinweis auf die natürliche Stimme
      const hint = el.querySelector('[data-voice-hint]');
      if (hint) hint.textContent = '';
      const sys = el.querySelector('[data-sysvoice]');
      if (sys) sys.hidden = commentary.piperVoices().length > 0;
    };
    fillVoices();
    try { speechSynthesis.addEventListener('voiceschanged', fillVoices, { once: true }); } catch { /* */ }
    vs?.addEventListener('change', () => commentary.saveVoice(vs.value));
    el.querySelector('[data-say]')?.addEventListener('click', () => commentary.test());
    el.querySelector('[data-jingle]')?.addEventListener('click', async () => { await audio.canPlay(); audio.jingle(); });
    if (settingsTab === 'rules') bindSettingsForm(el, matchSettings, (k, v) => { matchSettings[k] = v; saveMatchSettings(); });
    bindControls(el, () => rerender());
    el.querySelector('[data-reset-keys]')?.addEventListener('click', () => { input.resetBindings(); rerender(); });
    const raw0 = el.querySelector('[data-padraw]');
    if (raw0) {
      const last = [];
      const onBtn = (e) => { last.unshift(`${e.detail.device}: Knopf ${e.detail.button}`); last.length = Math.min(last.length, 6); };
      input.addEventListener('padbutton', onBtn);
      const t = setInterval(() => {
        if (!raw0.isConnected) { clearInterval(t); input.removeEventListener('padbutton', onBtn); return; }
        const pads = [...(navigator.getGamepads?.() || [])].filter(Boolean);
        raw0.textContent = pads.length
          ? pads.map((g) => `#${g.index} ${g.id}\n  Zuordnung: ${g.mapping || '(keine – nicht standard)'} · ${g.buttons.length} Knöpfe · ${g.axes.length} Achsen\n  gedrückt (roh): ${g.buttons.map((b, i) => (b.pressed || b.value > 0.5 ? i : null)).filter((x) => x != null).join(', ') || '–'}\n  Achsen (roh): ${g.axes.map((a) => a.toFixed(2)).join(' ')}\n  im Spiel: ${(() => { const sp = stdPad(g); const n = ['A', 'B', 'X', 'Y', 'LB', 'RB', 'LT', 'RT', 'Back', 'Start', 'L-Stick', 'R-Stick', '↑', '↓', '←', '→', 'Guide']; return (sp.buttons.map((b, i) => (b ? n[i] || i : null)).filter(Boolean).join(', ') || '–') + ` · Stick links ${sp.axes[0].toFixed(1)}/${sp.axes[1].toFixed(1)} rechts ${sp.axes[2].toFixed(1)}/${sp.axes[3].toFixed(1)}`; })()}`).join('\n\n')
            + (last.length ? `\n\nzuletzt: ${last.join(' · ')}` : '')
          : 'kein Controller erkannt – einen Knopf drücken';
      }, 100);
    }
    el.querySelector('[data-back]')?.addEventListener('click', () => back());
  },
});

// ---------------------------------------------------------- Datenverwaltung

register('data', {
  render: async () => {
    const packs = await data.loadPacks();
    return html`<h2><span class="msr">groups</span> Teams &amp; Daten</h2>
      <div class="card">
        <p>Mannschaften kommen aus <b>Datenpaketen</b> (JSON oder CSV). Jede Mannschaft kann mehrere Saisons haben – z. B. Bayern 2014 und Bayern 2024.
        Das Format ist in <code>docs/datenformat.md</code> beschrieben.</p>
        <div class="wk-row">
          <label class="button" data-nav tabindex="0"><span class="msr">upload_file</span> Paket importieren (.json/.csv)
            <input type="file" accept=".json,.csv,application/json,text/csv" hidden data-import></label>
          <button class="button" data-template><span class="msr">download</span> CSV-Vorlage</button>
        </div>
      </div>
      <div class="pack-list">
        ${packs.map((p) => html`<div class="card pack">
          <div><b>${p.name}</b> <small>${p._builtin ? '(mitgeliefert)' : '(importiert)'}</small><br>
          <small>${p.teams.length} Teams · ${p.teams.reduce((n, t) => n + t.seasons.length, 0)} Saisons</small></div>
          ${p._builtin ? '' : raw(html`<button class="button" data-shape="round" data-del="${p.name}" title="Löschen"><span class="msr">delete</span></button>`)}
        </div>`)}
      </div>
      ${raw(legend([['back', 'Zurück', 'data-back'], ['nav', 'Bewegen'], ['confirm', 'Auswählen']]))}`;
  },
  mount(el) {
    el.querySelector('[data-import]').addEventListener('change', async (e) => {
      const f = e.target.files[0];
      if (!f) return;
      try {
        const text = await f.text();
        const pack = f.name.toLowerCase().endsWith('.csv') ? data.parseCSV(text, f.name.replace(/\.csv$/i, '')) : JSON.parse(text);
        await data.addPack(pack);
        banner(`Paket „${pack.name}“ importiert (${pack.teams.length} Teams)`, 'success');
        rerender();
      } catch (err) {
        banner('Import fehlgeschlagen: ' + err.message, 'error', 7000);
      }
    });
    el.querySelector('[data-nav][tabindex]').addEventListener('click', (e) => { if (e.target === e.currentTarget) e.currentTarget.querySelector('input').click(); });
    el.querySelector('[data-template]').addEventListener('click', () => {
      const csv = 'team;season;kind;short;shirt;shorts;socks;formation;name;number;pos;ovr;pace;shooting;passing\n' +
        'FC Beispiel;2014;club;FCB;#c8102e;#ffffff;#c8102e;4-2-3-1;Max Muster;1;TW;84;;;\n' +
        'FC Beispiel;2014;club;FCB;#c8102e;#ffffff;#c8102e;4-2-3-1;Erik Beispiel;9;ST;86;88;89;75\n';
      const a = document.createElement('a');
      a.href = URL.createObjectURL(new Blob([csv], { type: 'text/csv' }));
      a.download = 'wkick-vorlage.csv';
      a.click();
    });
    el.querySelectorAll('[data-del]').forEach((b) => b.addEventListener('click', async () => {
      if (await confirm('Paket löschen?', `„${esc(b.dataset.del)}“ wird entfernt.`, 'Löschen', 'Abbrechen', 'warning')) {
        await data.removePack(b.dataset.del);
        rerender();
      }
    }));
    el.querySelector('[data-back]')?.addEventListener('click', () => back());
  },
});
