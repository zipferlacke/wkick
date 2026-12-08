// Mannschaftswahl (Verein/Nationalteam + Saison) und Aufstellung/Taktik-Editor.
// Der Editor wird vor dem Spiel und im Pausenmenü genutzt.
import { legend, hint } from '../hints.js';
import { html, raw, register, back, rerender } from '../ui.js';
import * as data from '../data.js';
import { TACTIC_LABELS } from '../state.js';

const filterState = { kind: 'all', q: '' };

/** params: { current: sel, onPick(sel) } */
register('teampick', {
  render: async (params) => {
    if (!data.allTeams().length) await data.loadPacks();
    const q = filterState.q.toLowerCase();
    const teams = data.allTeams()
      .filter((t) => filterState.kind === 'all' || (t.kind || 'club') === filterState.kind)
      .filter((t) => !q || t.name.toLowerCase().includes(q) || (t.country || '').toLowerCase().includes(q) || (t.league || '').toLowerCase().includes(q))
      .sort((a, b) => a.name.localeCompare(b.name, 'de'));
    const cur = params.current;
    return html`<h2><span class="msr">shield</span> Mannschaft wählen</h2>
      <div class="tabs">
        ${[['all', 'Alle'], ['club', 'Vereine'], ['national', 'Nationalteams']].map(([k, v]) => html`<button class="button ${filterState.kind === k ? 'active' : ''}" data-tab="${k}">${v}</button>`)}
        <input type="search" data-shape="square" placeholder="Suchen …" value="${filterState.q}" data-search>
      </div>
      <div class="team-grid">
        ${teams.length ? teams.map((t) => {
          const s = t.seasons[t.seasons.length - 1];
          const c = s.kits?.home?.shirt || '#888';
          return html`<button class="button team-btn ${cur?.teamId === t.id && cur?.pack === t.pack ? 'hightlight' : ''}" data-team="${t.id}" data-pack="${t.pack}" data-key="t-${t.pack}-${t.id}">
            <i class="swatch" style="background:${c}"></i><span><b>${t.name}</b><small>${t.country || ''} · ${t.seasons.length} Saison${t.seasons.length > 1 ? 's' : ''}</small></span></button>`;
        }) : raw('<p class="card">Keine Teams gefunden. Unter „Teams &amp; Daten“ kannst du Pakete importieren.</p>')}
      </div>
      ${raw(legend([['back', 'Zurück', 'data-back'], ['nav', 'Bewegen'], ['confirm', 'Auswählen']]))}`;
  },
  mount(el, params) {
    el.querySelectorAll('[data-tab]').forEach((b) => b.addEventListener('click', () => { filterState.kind = b.dataset.tab; rerender(); }));
    const s = el.querySelector('[data-search]');
    s.addEventListener('input', () => {
      filterState.q = s.value;
      clearTimeout(s._t);
      s._t = setTimeout(async () => { await rerender(); const n = document.querySelector('[data-search]'); n.focus(); n.setSelectionRange(n.value.length, n.value.length); }, 250);
    });
    el.querySelectorAll('[data-team]').forEach((b) => b.addEventListener('click', () => {
      const t = data.findTeam(b.dataset.team, b.dataset.pack);
      const season = data.nearestSeason(t, params.current?.season);
      params.onPick({ teamId: t.id, pack: t.pack, season, kit: 'home' });
      back();
    }));
    el.querySelector('[data-back]')?.addEventListener('click', () => back());
  },
});

// ------------------------------------------------------ Aufstellung & Taktik

let picked = null; // ausgewählter Slot / Bankspieler zum Tauschen

/**
 * params: {
 *   title, players[], formation, starting[11], bench[], tactics{},
 *   live: bool (im Spiel – Formation/Taktik sofort senden, Tausch als Befehl),
 *   onChange({formation, starting, bench, tactics}), extra: html (optional)
 * }
 */
register('lineup', {
  render: (p) => {
    const slots = data.FORMATIONS[p.formation] || data.FORMATIONS['4-4-2'];
    const t = { mentality: 0.5, pressing: 0.5, line_height: 0.5, width: 0.5, tempo: 0.5, passing_length: 0.5, ...p.tactics };
    const pl = (i) => p.players[i];
    const pitch = slots.map(([code, u, v], si) => {
      const i = p.starting[si];
      const player = i != null ? pl(i) : null;
      const fit = player ? data.fit(player, code) : Infinity;
      const cls = fit === 0 ? 'ok' : fit < 1 ? 'meh' : 'bad';
      // u: 0 = eigenes Tor (unten) … 1, v: -1 links … 1 rechts
      return html`<button class="slot ${cls} ${picked === 's' + si ? 'picked' : ''}" style="left:${(v + 1) * 45 + 5}%;bottom:${u * 100 + 2}%"
        data-slot="${si}" data-key="s${si}" title="${code}"><b>${code}</b><span>${player ? (player.number ? player.number + ' ' : '') + player.name.split(' ').slice(-1)[0] : '—'}</span>
        ${player?.status ? raw(`<small>${player.status}</small>`) : ''}</button>`;
    });
    const bench = (p.bench || []).map((i) => {
      const x = pl(i);
      return html`<button class="button bench-btn ${picked === 'b' + i ? 'picked' : ''}" data-bench="${i}" data-key="b${i}">
        <b>${x.number || ''}</b> ${x.name} <small>${x.pos} · ${data.playerOvr(x)}${x.status ? ' · ' + x.status : ''}</small></button>`;
    });
    return html`<h2><span class="msr">strategy</span> ${p.title || 'Aufstellung & Taktik'}</h2>
      ${raw(p.extra || '')}
      <div class="lineup">
        <div class="card">
          <label>Formation <select class="select" data-formation>${Object.keys(data.FORMATIONS).map((f) => html`<option ${f === p.formation ? 'selected' : ''}>${f}</option>`)}</select></label>
          ${p.live ? '' : raw('<button class="button" data-auto><span class="msr">auto_fix_high</span> Beste Elf</button>')}
          <div class="pitch">${pitch}</div>
          <p class="hint">Spieler antippen, dann zweiten Spieler/Bankspieler antippen = tauschen.${p.live ? ' Wechsel laufen über „Auswechseln“.' : ''}</p>
        </div>
        <div class="card">
          <h3>Taktik</h3>
          ${Object.entries(TACTIC_LABELS).map(([k, [label, lo, hi]]) => html`
            <label class="slider">${label} <small>${lo}</small><input type="range" min="0" max="1" step="0.05" value="${t[k]}" data-tactic="${k}"><small>${hi}</small></label>`)}
          ${p.live ? '' : raw(html`<h3>Bank</h3><div class="bench">${bench}</div>`)}
        </div>
      </div>
      ${raw(legend([['confirm', 'Tauschen'], ['back', 'Fertig', 'data-back']]))}`;
  },
  mount(el, p) {
    const emit = () => p.onChange?.({ formation: p.formation, starting: p.starting, bench: p.bench, tactics: p.tactics });
    el.querySelector('[data-formation]').addEventListener('change', (e) => {
      p.formation = e.target.value;
      if (!p.live) Object.assign(p, data.autoLineup(p.players, p.formation));
      emit();
      p.onFormation?.(p.formation);
      rerender();
    });
    el.querySelector('[data-auto]')?.addEventListener('click', () => { Object.assign(p, data.autoLineup(p.players, p.formation)); emit(); rerender(); });
    el.querySelectorAll('[data-tactic]').forEach((r) => r.addEventListener('change', () => {
      p.tactics = { ...p.tactics, [r.dataset.tactic]: Number(r.value) };
      emit();
      p.onTactics?.(p.tactics);
    }));
    const doSwap = (a, b) => {
      // a, b: 's<slot>' | 'b<playerIndex>'
      if (a[0] === 's' && b[0] === 's') {
        const x = Number(a.slice(1)), y = Number(b.slice(1));
        if (p.live) p.onSwapSlots?.(x, y);
        [p.starting[x], p.starting[y]] = [p.starting[y], p.starting[x]];
      } else if (!p.live) {
        const s = a[0] === 's' ? a : b;
        const bn = a[0] === 'b' ? a : b;
        if (s[0] !== 's' || bn[0] !== 'b') return;
        const si = Number(s.slice(1)), pi = Number(bn.slice(1));
        const out = p.starting[si];
        p.starting[si] = pi;
        p.bench = p.bench.map((x) => (x === pi ? out : x));
      }
      emit();
    };
    const pick = (key) => {
      if (picked && picked !== key) { doSwap(picked, key); picked = null; } else picked = picked === key ? null : key;
      rerender();
    };
    el.querySelectorAll('[data-slot]').forEach((b) => b.addEventListener('click', () => pick('s' + b.dataset.slot)));
    el.querySelectorAll('[data-bench]').forEach((b) => b.addEventListener('click', () => pick('b' + b.dataset.bench)));
    el.querySelector('[data-back]')?.addEventListener('click', () => { picked = null; back(); });
  },
  unmount() {},
});
