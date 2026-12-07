// Start-Bildschirm: animiertes Logo + Erkennungsmelodie. Überspringbar mit jeder Taste.
// Erlaubt der Browser noch keinen Ton, erscheint zuerst „Taste drücken“.
import * as audio from './audio.js';
import { input } from './input.js';

const LS = 'wkick.splash';
export const splashEnabled = () => localStorage.getItem(LS) !== 'off';
export const setSplashEnabled = (on) => localStorage.setItem(LS, on ? 'on' : 'off');

export function splash() {
  if (!splashEnabled()) return Promise.resolve();
  const el = document.createElement('div');
  el.className = 'splash';
  el.innerHTML = `
    <div class="splash-stage">
      <div class="splash-lines"><i></i><i></i><i></i></div>
      <div class="splash-ball"></div>
      <h1 class="splash-logo"><span class="l l0">W</span><span class="l l1">K</span><span class="l l2">i</span><span class="l l3">c</span><span class="l l4">k</span></h1>
      <p class="splash-tag">Fußball. Auf deine Art.</p>
    </div>
    <p class="splash-press" hidden>Drücke eine Taste</p>`;
  document.body.append(el);
  const J = audio.JINGLE;
  el.style.setProperty('--t-n0', `${J.notes[0]}s`);
  el.style.setProperty('--t-n1', `${J.notes[1]}s`);
  el.style.setProperty('--t-n2', `${J.notes[2]}s`);
  el.style.setProperty('--t-hit', `${J.hit}s`);
  el.style.setProperty('--t-res', `${J.resolve}s`);

  return new Promise((resolve) => {
    let done = false, started = false;
    const finish = () => {
      if (done) return;
      done = true;
      cleanup();
      el.classList.add('out');
      setTimeout(() => { el.remove(); resolve(); }, 450);
    };
    const play = async () => {
      if (started) return;
      started = true;
      el.querySelector('.splash-press').hidden = true;
      await audio.jingle();
      el.classList.add('go');
      setTimeout(finish, (J.end + 0.4) * 1000);
    };
    // erste Eingabe: Ton freischalten und starten; jede weitere: überspringen
    const onInput = async (e) => {
      if (e?.type === 'keydown' && e.repeat) return;
      if (!started) { await audio.canPlay(); play(); } else finish();
    };
    const keys = (e) => onInput(e);
    const nav = (e) => { if (['confirm', 'back'].includes(e.detail.dir)) onInput(e); };
    window.addEventListener('keydown', keys, true);
    window.addEventListener('pointerdown', keys, true);
    input.addEventListener('nav', nav);
    function cleanup() {
      window.removeEventListener('keydown', keys, true);
      window.removeEventListener('pointerdown', keys, true);
      input.removeEventListener('nav', nav);
    }
    audio.canPlay().then((ok) => {
      if (ok) play();
      else if (!started) el.querySelector('.splash-press').hidden = false;
    });
  });
}
