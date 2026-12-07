// Ladebildschirme und Mini-Intro.
//  - Start der App: Fortschrittsbalken + genaue Schritte (Download, Übersetzen, Daten …)
//  - Spielstart: kurzes Intro (Wappen, "gegen", Wetter), danach Ladebildschirm mit
//    den echten Schritten aus der Engine, bis die Szene flüssig läuft.
import { esc } from './wuefl.js';
import { input } from './input.js';
import { crest } from './art.js';
import * as data from './data.js';

const TIPS = [
  'Halte die Schusstaste länger für mehr Kraft – zu viel und der Ball fliegt drüber.',
  'Drückst du zu früh, wird der Ball in der Luft genommen: Volley oder verunglückt.',
  'Auf nassem Rasen rutscht der Ball flach weiter, in Pfützen bleibt er liegen.',
  'Bei Schnee springt der Ball kaum – flache Pässe werden langsam.',
  'Sprinten legt den Ball weiter vor. Gegner können dazwischen gehen.',
  'Grätsche von hinten = fast immer Foul. Erst den Ball spielen!',
  'Müde Spieler werden langsamer und ungenauer. Rechtzeitig wechseln.',
  'Effet-Taste + Schuss = Schlenzer. Wind lenkt hohe Bälle ab.',
  'Mit der Trick-Taste und Stick zurück ziehst du den Ball mit der Sohle zurück.',
];

const overlay = () => document.getElementById('overlay');

function loaderHtml(title) {
  return `<div class="loader">
    <div class="loader-ball" aria-hidden="true"></div>
    <h2>${esc(title)}</h2>
    <div class="loader-bar"><i></i></div>
    <ol class="loader-steps"></ol>
    <p class="loader-tip"></p>
  </div>`;
}

/** Ladebildschirm steuern */
class Loader {
  constructor(el, title) {
    this.el = el;
    el.innerHTML = loaderHtml(title);
    el.hidden = false;
    this.bar = el.querySelector('.loader-bar i');
    this.list = el.querySelector('.loader-steps');
    this.tip = el.querySelector('.loader-tip');
    this.active = null;
    let t = Math.floor(Math.random() * TIPS.length);
    const showTip = () => { this.tip.textContent = 'Tipp: ' + TIPS[t++ % TIPS.length]; };
    showTip();
    this.tipTimer = setInterval(showTip, 4500);
  }
  /** neuen Schritt beginnen (vorherigen als erledigt markieren) */
  step(text, progress = null) {
    if (this.active && this.active.dataset.text === text) {
      if (progress != null) this.progress(progress);
      return;
    }
    // gleicher Schritt mit neuen Zahlen (z. B. MB): Zeile aktualisieren
    const base = text.split(':')[0];
    if (this.active && this.active.dataset.base === base) {
      this.active.dataset.text = text;
      this.active.querySelector('span').textContent = text;
    } else {
      this.done();
      const li = document.createElement('li');
      li.className = 'active';
      li.dataset.text = text;
      li.dataset.base = base;
      li.innerHTML = `<b class="msr">progress_activity</b><span>${esc(text)}</span>`;
      this.list.append(li);
      this.active = li;
      // nur die letzten Schritte zeigen
      while (this.list.children.length > 7) this.list.firstElementChild.remove();
    }
    if (progress != null) this.progress(progress);
  }
  done() {
    if (!this.active) return;
    this.active.className = 'done';
    this.active.querySelector('b').textContent = 'check_circle';
    this.active = null;
  }
  progress(p) { this.bar.style.width = `${Math.round(Math.max(0, Math.min(1, p)) * 100)}%`; }
  close() {
    this.done();
    clearInterval(this.tipTimer);
    this.el.classList.add('fade');
    return new Promise((r) => setTimeout(() => { this.el.hidden = true; this.el.classList.remove('fade'); this.el.innerHTML = ''; r(); }, 350));
  }
}

/** Ladebildschirm beim Start der App */
export function bootLoader() {
  return new Loader(overlay(), 'WKick wird geladen');
}

const WEATHER = { clear: 'sonnig', cloudy: 'bewölkt', rain: 'Regen', snow: 'Schnee', fog: 'Nebel' };
const TIME = { day: 'Tag', evening: 'Abend', night: 'Flutlicht' };

/** Mini-Intro: ca. 4 s, mit Bestätigen/Zurück/Klick überspringbar */
export function intro(cfg) {
  const el = overlay();
  const team = (s) => data.findTeam(s.id) || { name: s.name, short: s.short, kind: 'club' };
  const season = (s) => team(s).seasons?.find((x) => x.season === s.season) || { kits: { home: s.kit } };
  const w = cfg.weather || {};
  el.innerHTML = `<div class="intro">
    <div class="intro-team intro-l">${crest(team(cfg.home), season(cfg.home), 150)}<h2>${esc(cfg.home.name)}</h2><small>${esc(cfg.home.season || '')}</small></div>
    <div class="intro-vs">gegen</div>
    <div class="intro-team intro-r">${crest(team(cfg.away), season(cfg.away), 150)}<h2>${esc(cfg.away.name)}</h2><small>${esc(cfg.away.season || '')}</small></div>
    <p class="intro-info">${esc(WEATHER[w.kind] || '')} · ${esc(w.temperature ?? '')} °C · ${esc(TIME[w.time] || '')} · ${cfg.rules?.half_minutes ?? 5} Min. pro Halbzeit</p>
    <p class="intro-skip">Weiter mit Bestätigen</p>
  </div>`;
  el.hidden = false;
  return new Promise((resolve) => {
    let done = false;
    const finish = () => {
      if (done) return;
      done = true;
      input.removeEventListener('nav', onNav);
      el.removeEventListener('click', finish);
      el.querySelector('.intro')?.classList.add('out');
      setTimeout(resolve, 300);
    };
    const onNav = (e) => { if (['confirm', 'back'].includes(e.detail.dir)) finish(); };
    input.addEventListener('nav', onNav);
    el.addEventListener('click', finish);
    setTimeout(finish, 4200);
  });
}

/**
 * Ladebildschirm vor dem Anpfiff. Zeigt JS-Schritte und die Meldungen der Engine,
 * bis die Szene bereit ist. extraWait: optionales Promise (z. B. Gegner online).
 */
export async function matchLoader(engine, cfg, extraWait = null) {
  const L = new Loader(overlay(), 'Anpfiff wird vorbereitet');
  L.step(`Heim: ${cfg.home.name} ${cfg.home.season} – ${cfg.home.formation}, ${cfg.home.players.length} Spieler im Kader`, 0.05);
  L.step(`Gast: ${cfg.away.name} ${cfg.away.season} – ${cfg.away.formation}, ${cfg.away.players.length} Spieler im Kader`, 0.1);
  const start = performance.now();
  let n = 0;
  await new Promise((resolve) => {
    const tick = () => {
      for (const line of engine.loadLog()) {
        n++;
        L.step(line, Math.min(0.92, 0.12 + n * 0.08));
      }
      const t = performance.now() - start;
      if (engine.sceneReady() && t > 600) return resolve();
      if (t > 25000) { L.step('Grafik braucht lange – starte trotzdem'); return resolve(); }
      setTimeout(tick, 80);
    };
    tick();
  });
  if (extraWait) {
    L.step('Warte, bis der Gegner fertig geladen hat …', 0.95);
    await Promise.race([extraWait, new Promise((r) => setTimeout(r, 20000))]);
  }
  L.step('Schiedsrichter pfeift gleich an', 1);
  await new Promise((r) => setTimeout(r, 450));
  await L.close();
}
