// Einstiegspunkt: Ladebildschirm, Engine laden, Daten laden, Hauptmenü zeigen.
import { init, engine } from './engine.js';
import { settings, saveSettings } from './state.js';
import * as ui from './ui.js';
import * as data from './data.js';
import { banner, confirm } from './wuefl.js';
import * as commentary from './commentary.js';
import { input } from './input.js';
import { bootLoader } from './loading.js';
import * as audio from './audio.js';
import { splash } from './splash.js';
import * as diag from './diag.js';
import './screens/main.js';
import './screens/team.js';
import './screens/setup.js';
import './screens/classic.js';
import './screens/ingame.js';
import './screens/online.js';
import './screens/pause.js';
import './screens/editor.js';

async function boot() {
  const intro = splash(); // läuft parallel zum Laden
  const L = bootLoader();
  L.step('Oberfläche laden (wuefl-libs, Schriften)', 0.01);
  const fontOk = document.fonts.load('24px "WKick Symbols"', 'home').then((f) => f.length > 0).catch(() => false);
  const cssOk = [...document.styleSheets].some((s) => (s.href || '').includes('wuefl-libs'));
  await init('#game', (text, p) => L.step(text, p));
  L.step(cssOk ? 'wuefl-libs geladen' : 'wuefl-libs nicht erreichbar – nutze eingebaute Stile', 0.87);
  const packs = await data.loadPacks();
  for (const p of packs) {
    const seasons = p.teams.reduce((n, t) => n + t.seasons.length, 0);
    L.step(`Datenpaket „${p.name}“: ${p.teams.length} Teams, ${seasons} Saisons`, 0.9);
  }
  if (!packs.length) L.step('Keine Datenpakete gefunden (web/data/index.json)', 0.9);
  if (!(await fontOk)) document.body.classList.add('no-icons');
  L.step('Icons bereit', 0.94);
  input.poll();
  const pads = input.list().filter((d) => d.id.startsWith('gp'));
  L.step(pads.length ? `Controller gefunden: ${pads.map((d) => d.name).join(', ')}` : 'Kein Controller verbunden – Tastatur bereit (Controller kann jederzeit angesteckt werden)', 0.97);
  L.step('Fertig', 1);
  await new Promise((r) => setTimeout(r, 350));
  engine.setRenderScale(Number(settings.renderScale ?? 1));
  diag.apply();
  await intro;
  await L.close();
  ui.show('main');
  offerVoices();
  // Musik: sofort versuchen (Tauri erlaubt das meist), sonst bei der ersten Eingabe
  audio.music('menu');
  audio.unlockAndPlay();
  const go = () => audio.unlockAndPlay();
  for (const ev of ['keydown', 'pointerdown', 'touchstart']) window.addEventListener(ev, go, { capture: true });
  input.addEventListener('nav', go);
  input.addEventListener('padbutton', go);
  input.addEventListener('device', (e) => {
    if (e.detail.connected) banner(`Controller verbunden: ${e.detail.name}`, 'success', 2500);
  });
}

/** Desktop-App ohne natürliche Stimmen: einmal anbieten, sie einzurichten (läuft im Hintergrund) */
async function offerVoices() {
  await commentary.ready();
  if (!commentary.canInstall() || settings.commentary === 'off' || settings.ttsAsked) return;
  if (!commentary.missingVoices().length) return;
  await new Promise((r) => setTimeout(r, 1500));
  settings.ttsAsked = true;
  saveSettings();
  const ok = await confirm('Kommentator-Stimmen einrichten?',
    'Die App lädt einmalig die natürliche Sprachausgabe Piper und zwei deutsche Stimmen (Frau und Mann, etwa 250 MB). Ohne sie spricht die Systemstimme – die klingt oft englisch und abgehackt. Später geht das auch unter Einstellungen → Kommentatoren.',
    'Einrichten', 'Später');
  if (!ok) return;
  banner('Stimmen werden im Hintergrund eingerichtet …', 'info', 4000);
  let shown = 0;
  try {
    await commentary.installVoices((s) => {
      const p = Math.floor((s.progress || 0) * 4);
      if (p > shown && p < 4) { shown = p; banner(`Stimmen einrichten: ${Math.round(s.progress * 100)} % – ${s.step}`, 'info', 3000); }
    });
    banner('Natürliche Kommentator-Stimmen sind bereit', 'success', 4000);
  } catch (e) {
    banner('Stimmen einrichten fehlgeschlagen: ' + e.message, 'error', 9000);
  }
}

boot().catch((e) => {
  console.error(e);
  document.getElementById('overlay').innerHTML = `<p class="loader">Fehler beim Start: ${String(e.message).replace(/</g, '&lt;')}</p>`;
});
