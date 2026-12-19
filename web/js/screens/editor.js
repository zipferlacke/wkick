// Spieler-Editor (wie bei PES): Aussehen je Spieler und Saison anpassen, mit 3D-Vorschau.
// Gespeichert wird im Browser; „Exportieren“ liefert den "people"-Block fürs Datenpaket.
import { html, raw, register, show, rerender, back } from '../ui.js';
import * as data from '../data.js';
import { engine } from '../engine.js';
import { crest } from '../art.js';
import { legend } from '../hints.js';
import { banner } from '../wuefl.js';

const ed = { teamIdx: 0, season: null, player: 0, from: null, yaw: 0, zoom: false, draft: {} };

// Auswahlwerte (null = „automatisch“, aus dem Namen abgeleitet)
const OPTS = {
  height: { label: 'Größe', unit: 'cm', range: [155, 205, 1] },
  weight: { label: 'Gewicht', unit: 'kg', range: [55, 105, 1] },
  face: { label: 'Gesichtstyp', list: [['european', 'europäisch'], ['latin', 'südeuropäisch / lateinamerikanisch'], ['arab', 'arabisch / nahöstlich'], ['african', 'afrikanisch'], ['asian', 'asiatisch']] },
  skin: { label: 'Hautton', list: [['1', 'sehr hell'], ['2', 'hell'], ['3', 'hell-mittel'], ['4', 'mittel'], ['5', 'oliv'], ['6', 'braun'], ['7', 'dunkel'], ['8', 'sehr dunkel']] },
  build: { label: 'Muskeln', range: [0, 1, 0.1], pct: true },
  hair_style: { label: 'Frisur', list: [['bald', 'Glatze'], ['buzz', 'Raspelkurz'], ['short', 'Kurz'], ['curly', 'Locken'], ['medium', 'Mittellang'], ['undercut', 'Undercut'], ['bob', 'Bob'], ['long', 'Lang'], ['ponytail', 'Zopf'], ['bun', 'Dutt'], ['dreads', 'Dreadlocks'], ['afro', 'Afro'], ['mohawk', 'Irokese']] },
  hair_color: { label: 'Haarfarbe', colors: [['#0d0a08', 'schwarz'], ['#24170e', 'dunkelbraun'], ['#5a3a20', 'braun'], ['#8a6238', 'hellbraun'], ['#c9a46a', 'blond'], ['#e8d8a8', 'platinblond'], ['#7a2f14', 'rot'], ['#8a8a8a', 'grau'], ['#f0f0f0', 'weiß'], ['#1d4fd8', 'blau gefärbt'], ['#d81d6a', 'pink gefärbt']] },
  beard: { label: 'Bart', list: [['none', 'kein'], ['stubble', 'Dreitagebart'], ['full', 'Vollbart'], ['mustache', 'Schnurrbart'], ['goatee', 'Kinnbart']] },
  beard_color: { label: 'Bartfarbe', colors: [['#0d0a08', 'schwarz'], ['#24170e', 'dunkelbraun'], ['#5a3a20', 'braun'], ['#c9a46a', 'blond'], ['#7a2f14', 'rot'], ['#8a8a8a', 'grau']] },
  freckles: { label: 'Sommersprossen', range: [0, 1, 0.25], pct: true },
  sleeves: { label: 'Ärmel', list: [['auto', 'nach Wetter'], ['short', 'kurz'], ['long', 'lang']] },
  boots: { label: 'Schuhe', colors: [['#0a0a0a', 'schwarz'], ['#f0f0ee', 'weiß'], ['#d8f020', 'neongelb'], ['#f05a1a', 'orange'], ['#1a5ae6', 'blau'], ['#e01a3c', 'rot'], ['#c8a040', 'gold']] },
};

function teams() { return data.allTeams(); }
function team() { return teams()[ed.teamIdx] || teams()[0]; }
function seasonObj() {
  const t = team();
  return t?.seasons.find((x) => x.season === ed.season) || t?.seasons[t.seasons.length - 1];
}
function player() { return seasonObj()?.players[ed.player]; }

// ------------------------------------------------------------------ Team- und Spielerauswahl

register('editor', {
  render: () => {
    const t = team();
    if (!t) return html`<h2>Spieler-Editor</h2><p class="hint">Keine Teams geladen.</p>`;
    const s = seasonObj();
    ed.season = s.season;
    const step = (field, label, value) => html`<button class="stepper" data-stepper data-field="${field}" data-key="e-${field}">
      <span class="msr">chevron_left</span><span class="st-body"><small>${label}</small><b>${value}</b></span><span class="msr">chevron_right</span></button>`;
    return html`<h2><span class="msr">face</span> Spieler-Editor</h2>
      <div class="editor-pick card">
        <button class="team-hero" data-stepper data-field="team" data-key="e-team" autofocus>
          <span class="msr arrow">chevron_left</span>
          <span class="hero-body">${raw(crest(t, s, 96))}<b>${t.name}</b></span>
          <span class="msr arrow">chevron_right</span></button>
        ${raw(step('season', 'Saison', s.season))}
        <div class="editor-players">${s.players.map((p, i) => html`
          <button class="button" data-pl="${i}" data-key="e-p${i}">
            <b class="num">${p.number ?? ''}</b> ${p.name} <small>${p.pos}</small>
            ${data.looksOf(t.pack, data.personId(p)).length ? raw('<span class="msr edited" title="Aussehen angepasst">brush</span>') : ''}</button>`)}
        </div>
        <div class="wk-row">
          <button class="button" data-export data-key="e-export"><span class="msr">download</span> Eigene Änderungen exportieren</button>
        </div>
      </div>
      ${raw(legend([['back', 'Zurück', 'data-back'], ['nav', 'Blättern'], ['confirm', 'Bearbeiten']]))}`;
  },
  mount(el) {
    el.querySelector('[data-back]')?.addEventListener('click', () => back());
    el.querySelectorAll('[data-stepper]').forEach((b) => {
      const go = (d) => {
        const n = teams().length;
        if (b.dataset.field === 'team') { ed.teamIdx = (ed.teamIdx + d + n) % n; ed.season = null; }
        else {
          const ss = team().seasons.map((x) => x.season);
          const i = ss.indexOf(ed.season);
          ed.season = ss[(i + d + ss.length) % ss.length];
        }
        rerender();
      };
      b.addEventListener('step', (e) => go(e.detail));
      b.addEventListener('click', (e) => {
        const r = b.getBoundingClientRect();
        go(e.clientX && e.clientX < r.left + r.width / 2 ? -1 : 1);
      });
    });
    el.querySelectorAll('[data-pl]').forEach((b) => b.addEventListener('click', () => {
      ed.player = Number(b.dataset.pl);
      ed.from = null;
      show('editor-player');
    }));
    el.querySelector('[data-export]')?.addEventListener('click', () => {
      const t = team();
      const json = JSON.stringify(data.exportLooks(t.pack), null, 2);
      const a = document.createElement('a');
      a.href = URL.createObjectURL(new Blob([json], { type: 'application/json' }));
      a.download = `aussehen-${t.pack.replace(/[^a-z0-9]+/gi, '-').toLowerCase()}.json`;
      a.click();
      banner('Exportiert – den "people"-Block ins Datenpaket übernehmen (siehe docs/datenformat.md).', 'success');
    });
  },
});

// ------------------------------------------------------------------ Aussehen bearbeiten

function current() {
  const t = team(), p = player();
  return { t, p, pid: data.personId(p), entries: data.looksOf(t.pack, data.personId(p)) };
}

function shownLook() {
  const { t, p } = current();
  return { ...data.lookFor(t.pack, { ...p, look: undefined }, ed.from ?? ed.season), ...ed.draft };
}

function showPreview() {
  const { t, p } = current();
  const s = seasonObj();
  const look = shownLook();
  engine.preview({ player: { name: p.name, pos: p.pos, height: p.height, look }, kit: s.kits?.home || { shirt: '#cc0000', shorts: '#ffffff', socks: '#cc0000' } });
  engine.previewView(ed.yaw, ed.zoom);
}

/** wählbare „ab Saison“-Werte: vorhandene Einträge + alle Saisons des Teams */
function fromChoices() {
  const { entries } = current();
  const ys = team().seasons.map((x) => String(x.season).slice(0, 4));
  return [...new Set([...entries.map((e) => String(e.from)), ...ys, String(ed.from)])].sort();
}

function valueText(k, v) {
  const o = OPTS[k];
  if (v === undefined || v === null || v === '') return 'automatisch';
  if (o.list) return o.list.find((x) => x[0] === v)?.[1] || v;
  if (o.colors) return raw(`<i class="swatch" style="background:${v}"></i> ${o.colors.find((x) => x[0] === v)?.[1] || v}`);
  if (o.pct) return `${Math.round(v * 100)} %`;
  return `${v} ${o.unit || ''}`;
}

function stepValue(k, cur, d) {
  const o = OPTS[k];
  const vals = o.list ? o.list.map((x) => x[0]) : o.colors ? o.colors.map((x) => x[0]) : null;
  if (vals) {
    const all = [null, ...vals];
    const i = Math.max(0, all.indexOf(cur ?? null));
    return all[(i + d + all.length) % all.length];
  }
  const [a, b, st] = o.range;
  if (cur === undefined || cur === null) return d > 0 ? (k === 'height' ? 182 : k === 'weight' ? 77 : a) : null;
  const n = Math.round((Number(cur) + d * st) * 100) / 100;
  if (n < a || n > b) return null;
  return n;
}

register('editor-player', {
  render: () => {
    const { t, p, entries } = current();
    if (ed.from === null) {
      // Eintrag, der für die gewählte Saison gilt (oder neuer für diese Saison)
      const y = parseInt(ed.season, 10);
      const valid = entries.filter((e) => parseInt(e.from, 10) <= y);
      ed.from = valid.length ? valid[valid.length - 1].from : String(ed.season).slice(0, 4);
    }
    const look = shownLook();
    const entry = entries.find((e) => String(e.from) === String(ed.from));
    const row = (k) => html`<button class="stepper ${ed.draft[k] !== undefined || entry?.[k] !== undefined ? 'set' : ''}" data-stepper data-look="${k}" data-key="ep-${k}">
      <span class="msr">chevron_left</span><span class="st-body"><small>${OPTS[k].label}</small><b>${valueText(k, look[k])}</b></span><span class="msr">chevron_right</span></button>`;
    return html`<div class="editor">
      <div class="editor-panel card">
        <h3>${raw(crest(t, seasonObj(), 40))} ${p.name} <small>${p.pos} · ${t.name}</small></h3>
        <button class="stepper" data-stepper data-entry data-key="ep-entry" autofocus>
          <span class="msr">chevron_left</span><span class="st-body"><small>Aussehen ab Saison</small><b>${ed.from}${entry ? '' : ' (neu)'}</b></span><span class="msr">chevron_right</span></button>
        <p class="hint">Gespeicherte Einträge: ${entries.length ? entries.map((e) => html`<span class="pill ${String(e.from) === String(ed.from) ? 'on' : ''}">${e.from}</span>`) : 'keine (alles automatisch)'}.
          Spätere Einträge ändern nur, was dort gesetzt ist – z. B. gefärbte Haare ab 2019.</p>
        <div class="tac-group"><h4><span class="msr">accessibility_new</span> Körper</h4>${['height', 'weight', 'build', 'face', 'skin', 'freckles'].map((k) => raw(row(k)))}</div>
        <div class="tac-group"><h4><span class="msr">face</span> Kopf</h4>${['hair_style', 'hair_color', 'beard', 'beard_color'].map((k) => raw(row(k)))}</div>
        <div class="tac-group"><h4><span class="msr">checkroom</span> Ausrüstung</h4>${['sleeves', 'boots'].map((k) => raw(row(k)))}</div>
        <div class="wk-row">
          <button class="button hightlight" data-save data-key="ep-save"><span class="msr">save</span> Speichern</button>
          ${entry && entry._src === 'own' ? raw('<button class="button" data-delentry data-key="ep-del"><span class="msr">delete</span> Eintrag löschen</button>') : ''}
        </div>
        ${raw(legend([['back', 'Zurück', 'data-back'], ['nav', 'Ändern'], ['tabPrev', 'Drehen'], ['tabNext', 'Drehen'], ['y', ed.zoom ? 'Ganzkörper' : 'Gesicht']]))}
      </div>
    </div>`;
  },
  mount(el) {
    showPreview();
    el.querySelector('[data-back]')?.addEventListener('click', () => back());
    el.querySelectorAll('[data-look]').forEach((b) => {
      const go = (d) => {
        const k = b.dataset.look;
        ed.draft[k] = stepValue(k, shownLook()[k], d);
        rerender().then(showPreview);
      };
      b.addEventListener('step', (e) => go(e.detail));
      b.addEventListener('click', (e) => { const r = b.getBoundingClientRect(); go(e.clientX && e.clientX < r.left + r.width / 2 ? -1 : 1); });
    });
    const entryBtn = el.querySelector('[data-entry]');
    const goEntry = (d) => {
      const list = fromChoices();
      const i = list.indexOf(String(ed.from));
      ed.from = list[(i + d + list.length) % list.length];
      ed.draft = {};
      rerender().then(showPreview);
    };
    entryBtn?.addEventListener('step', (e) => goEntry(e.detail));
    entryBtn?.addEventListener('click', () => goEntry(1));
    el.querySelector('[data-save]')?.addEventListener('click', () => {
      const { t, pid } = current();
      data.saveLook(t.pack, pid, ed.from, ed.draft);
      ed.draft = {};
      banner('Aussehen gespeichert.', 'success', 1500);
      rerender().then(showPreview);
    });
    el.querySelector('[data-delentry]')?.addEventListener('click', () => {
      const { t, pid } = current();
      data.deleteLook(t.pack, pid, ed.from);
      ed.from = null;
      ed.draft = {};
      rerender().then(showPreview);
    });
  },
  onNav({ dir }) {
    if (dir === 'tabPrev' || dir === 'tabNext') { ed.yaw += dir === 'tabPrev' ? -0.6 : 0.6; engine.previewView(ed.yaw, ed.zoom); return true; }
    if (dir === 'y') { ed.zoom = !ed.zoom; engine.previewView(ed.yaw, ed.zoom); rerender(); return true; }
    return false;
  },
  unmount() { engine.preview(null); },
  back() {
    if (Object.keys(ed.draft).length) ed.draft = {};
    engine.preview(null);
    return true;
  },
});
