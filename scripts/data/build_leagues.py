#!/usr/bin/env python3
"""Echte Ligen als WKick-Datenpakete: Bundesliga, La Liga, Premier League, Saisons 2015/16–2024/25.

Quellen (alle frei auf GitHub, Projekt worldfootballR_data):
  - FBref-Saisonstatistik je Spieler und Liga: Einsätze, Minuten, Tore, Vorlagen, xG, Schüsse,
    Pässe, Schlüsselpässe, Zweikämpfe/Tacklings, Abfangen, Kopfballduelle, Fouls, Karten,
    Dribblings, Torwart-Paraden …
  - Transfermarkt-Kader je Saison (bis 2022/23): Rückennummer, Position, Größe, Fuß, Marktwert
  - Zuordnung FBref ↔ Transfermarkt
Optional: FIFA/EA-FC-Werte (Kaggle-CSV, z. B. „male_players.csv“ aus FIFA 15–FC 24) mit --fifa.

Werte eines Spielers in einer Saison:
  Stärke (ovr) = Marktwert (altersbereinigt, innerhalb der Liga/Saison) + Leistung (Spielanteil,
  Tabellenplatz der Mannschaft, Werte pro 90 Minuten in seiner Positionsgruppe). Mit FIFA-CSV
  wird FIFA mit 55 % gewichtet und die echte Statistik korrigiert (Torjäger, die FIFA unterschätzt,
  Stars, deren Leistung nachgelassen hat).
  Einzelwerte (Schuss, Pass, Zweikampf …) kommen aus den Statistiken, bezogen auf die Stärke.

Aufruf:  python3 scripts/data/build_leagues.py [--fifa male_players.csv]
Ergebnis: web/data/teams/real/*.json und web/data/index.local.json (nicht im Repo – echte Namen,
nur für den privaten Gebrauch).
"""
import argparse
import json
import math
import os
import re
import subprocess
import sys
import unicodedata
from collections import defaultdict

import numpy as np
import pandas as pd
import pyreadr

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from clubs import C as CLUBS  # noqa: E402

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), '..', '..'))
CACHE = os.path.join(os.path.dirname(os.path.abspath(__file__)), 'cache')
OUT = os.path.join(ROOT, 'web', 'data', 'teams', 'real')
REPO = 'https://github.com/JaseZiv/worldfootballR_data'
FB_TABLES = ['standard', 'shooting', 'passing', 'defense', 'misc', 'possession', 'keepers']
LEAGUES = {
    'Bundesliga': {'file': 'bundesliga', 'country': 'DE', 'games': 34, 'tm': 'Bundesliga'},
    'La Liga': {'file': 'laliga', 'country': 'ES', 'games': 38, 'tm': 'LaLiga'},
    'Premier League': {'file': 'premier-league', 'country': 'GB', 'games': 38, 'tm': 'Premier League'},
}
SEASONS = range(2016, 2026)  # Saisonende 2016 = 2015/16 … 2025 = 2024/25


def fetch(url, path):
    if os.path.exists(path) and os.path.getsize(path) > 1000:
        return path
    os.makedirs(os.path.dirname(path), exist_ok=True)
    print('  lade', url)
    subprocess.run(['curl', '-sSLf', '-o', path, url], check=True)
    return path


def load_sources():
    fb = {}
    for t in FB_TABLES:
        p = fetch(f'{REPO}/releases/download/fb_big5_advanced_season_stats/big5_player_{t}.rds', os.path.join(CACHE, f'fb_{t}.rds'))
        d = pyreadr.read_r(p)[None]
        d = d[d.Comp.isin(LEAGUES) & d.Season_End_Year.isin(SEASONS)]
        fb[t] = d
    tm = pyreadr.read_r(fetch(f'{REPO}/raw/master/data/tm_player_vals/big5_player_vals.rds', os.path.join(CACHE, 'tm_vals.rds')))[None]
    mp = pd.read_csv(encoding='latin-1', filepath_or_buffer=fetch(f'{REPO}/raw/master/raw-data/fbref-tm-player-mapping/output/fbref_to_tm_mapping.csv', os.path.join(CACHE, 'fb_tm_map.csv')))
    return fb, tm, mp


def norm(s):
    s = unicodedata.normalize('NFKD', str(s)).encode('ascii', 'ignore').decode().lower()
    return re.sub(r'[^a-z]+', ' ', s).strip()


# ------------------------------------------------------------------ Positionen
TM_POS = {
    'Goalkeeper': 'TW', 'Centre-Back': 'IV', 'Left-Back': 'LV', 'Right-Back': 'RV', 'Defender': 'IV',
    'Defensive Midfield': 'ZDM', 'Central Midfield': 'ZM', 'Attacking Midfield': 'ZOM', 'Left Midfield': 'LM',
    'Right Midfield': 'RM', 'Midfield': 'ZM', 'Left Winger': 'LA', 'Right Winger': 'RA', 'Second Striker': 'ST',
    'Centre-Forward': 'ST', 'Attack': 'ST', 'Forward': 'ST',
}
GROUP = {'TW': 'GK', 'IV': 'DF', 'LV': 'FB', 'RV': 'FB', 'LWB': 'FB', 'RWB': 'FB', 'ZDM': 'DM', 'ZM': 'CM', 'ZOM': 'AM',
         'LM': 'WI', 'RM': 'WI', 'LA': 'WI', 'RA': 'WI', 'ST': 'FW'}


def pos_from_fb(fbpos):
    p = str(fbpos).split(',')[0]
    return {'GK': 'TW', 'DF': 'IV', 'MF': 'ZM', 'FW': 'ST'}.get(p, 'ZM')


# ------------------------------------------------------------------ Hilfen
def pct(series):
    """Rang 0..1 (NaN bleibt NaN)"""
    return series.rank(pct=True, method='average')


def clip(x, lo=20, hi=97):
    return int(round(min(hi, max(lo, x))))


def build(fifa_path=None):
    fb, tm, mp = load_sources()
    st = fb['standard'].copy()
    st = st[st.Min_Playing.fillna(0) > 0]
    key = ['Season_End_Year', 'Squad', 'Url']

    def add(t, cols, prefix):
        nonlocal st
        d = fb[t][key + cols].copy()
        d = d.groupby(key, as_index=False).sum(numeric_only=True, min_count=1)
        d.columns = key + [prefix + c for c in cols]
        st = st.merge(d, on=key, how='left')

    add('shooting', ['Sh_Standard', 'SoT_Standard', 'FK_Standard'], 's_')
    add('misc', ['Fls', 'Fld', 'Int', 'TklW', 'Won_Aerial', 'Lost_Aerial', 'Crs', 'Off', 'Recov'], 'm_')
    add('passing', ['Cmp_Total', 'Att_Total', 'Cmp_Long', 'Att_Long', 'KP', 'PPA', 'PrgP', 'xAG'], 'p_')
    add('defense', ['Tkl_Tackles', 'TklW_Tackles', 'Tkl_Challenges', 'Att_Challenges', 'Blocks_Blocks', 'Clr', 'Err'], 'd_')
    add('possession', ['Touches_Touches', 'Att_Take', 'Succ_Take', 'PrgC_Carries', 'PrgDist_Carries', 'Mis_Carries', 'Dis_Carries'], 'o_')
    add('keepers', ['SoTA', 'Saves', 'GA', 'W', 'D', 'L', 'CS', 'PKatt_Penalty', 'PKsv_Penalty'], 'k_')

    # Mannschaftsstärke: Punkte pro Spiel aus den Torwart-Bilanzen (Siege/Remis/Niederlagen)
    k = fb['keepers'].groupby(['Season_End_Year', 'Comp', 'Squad'])[['W', 'D', 'L']].sum()
    k['ppg'] = (3 * k.W + k.D) / (k.W + k.D + k.L).clip(lower=1)
    ppg = k['ppg'].to_dict()
    gf = fb['standard'].groupby(['Season_End_Year', 'Comp', 'Squad'])['Gls'].sum().to_dict()

    # Transfermarkt: Zuordnung über die FBref-Adresse
    url_tm = dict(zip(mp.UrlFBref, mp.UrlTmarkt))
    tmpos_map = dict(zip(mp.UrlFBref, mp.TmPos))
    tm = tm[tm.comp_name.isin([v['tm'] for v in LEAGUES.values()]) | tm.player_url.isin(set(url_tm.values()))]
    tm_by = {}
    for r in tm.itertuples():
        tm_by[(r.player_url, int(r.season_start_year))] = r
    tm_seasons = defaultdict(list)
    for (u, y) in tm_by:
        tm_seasons[u].append(y)

    def tm_row(url, season_end):
        u = url_tm.get(url)
        if not u:
            return None, None
        y = season_end - 1
        if (u, y) in tm_by:
            return tm_by[(u, y)], 0
        ys = sorted(tm_seasons.get(u, []), key=lambda x: (abs(x - y), -x))
        return (tm_by[(u, ys[0])], y - ys[0]) if ys else (None, None)

    # Rückennummern: Transfermarkt hat sie erst ab 2019 vollständig → gleiche Nummer beim selben
    # Verein aus der nächstgelegenen Saison übernehmen
    nums = defaultdict(list)  # tm-url → [(Saison, TM-Verein, Nummer)]
    for r in tm.itertuples():
        if str(r.player_num).isdigit():
            nums[r.player_url].append((int(r.season_start_year), r.squad, int(r.player_num)))
    club_votes = defaultdict(lambda: defaultdict(int))  # FBref-Verein → TM-Verein
    for r in st.itertuples(index=False):
        u = url_tm.get(r.Url)
        t = tm_by.get((u, int(r.Season_End_Year) - 1)) if u else None
        if t is not None:
            club_votes[r.Squad][t.squad] += 1
    tm_club = {k: max(v, key=v.get) for k, v in club_votes.items()}

    def shirt(url, squad, season_end):
        u = url_tm.get(url)
        c = tm_club.get(squad)
        cand = [(abs(y - (season_end - 1)), n) for (y, sq, n) in nums.get(u, []) if sq == c]
        return min(cand)[1] if cand else None

    # FIFA (optional)
    fifa = load_fifa(fifa_path) if fifa_path else None

    rows = []
    for r in st.itertuples(index=False):
        d = r._asdict()
        t, dy = tm_row(d['Url'], int(d['Season_End_Year']))
        d['tm'] = t
        d['tm_dy'] = dy
        tp = None
        if t is not None and isinstance(t.player_position, str):
            tp = TM_POS.get(t.player_position)
        if not tp:
            tp = TM_POS.get(str(tmpos_map.get(d['Url'], '')))
        d['wpos'] = tp or pos_from_fb(d['Pos'])
        if str(d['Pos']).startswith('GK'):
            d['wpos'] = 'TW'
        d['group'] = GROUP[d['wpos']]
        d['shirt'] = shirt(d['Url'], d['Squad'], int(d['Season_End_Year']))
        rows.append(d)
    df = pd.DataFrame(rows)
    df['games'] = df.Comp.map(lambda c: LEAGUES[c]['games'])
    df['share'] = (df.Min_Playing / (df.games * 90)).clip(0, 1)
    df['ppg'] = [ppg.get((y, c, s), 1.3) for y, c, s in zip(df.Season_End_Year, df.Comp, df.Squad)]
    df['team_gf'] = [gf.get((y, c, s), 45) for y, c, s in zip(df.Season_End_Year, df.Comp, df.Squad)]
    n90 = (df.Min_Playing / 90).clip(lower=0.5)

    def per90(col):
        return df[col].astype(float) / n90

    # ---------------------------------------------------------------- Rohwerte pro 90
    df['r_goals'] = (df.Gls - df.PK.fillna(0)) / n90
    df['r_xg'] = df.npxG_Expected.astype(float) / n90
    df['r_shots'] = per90('s_Sh_Standard')
    df['r_sot'] = df.s_SoT_Standard / df.s_Sh_Standard.clip(lower=1)
    df['r_ast'] = df.Ast / n90
    df['r_xag'] = df.xAG_Expected.astype(float) / n90
    df['r_kp'] = per90('p_KP')
    df['r_cmp'] = df.p_Cmp_Total / df.p_Att_Total.clip(lower=1)
    df['r_long'] = df.p_Cmp_Long / df.p_Att_Long.clip(lower=1)
    df['r_prgp'] = per90('p_PrgP')
    df['r_take'] = per90('o_Succ_Take')
    df['r_take_pct'] = df.o_Succ_Take / df.o_Att_Take.clip(lower=1)
    df['r_prgc'] = per90('o_PrgC_Carries')
    df['r_carrydist'] = per90('o_PrgDist_Carries')
    df['r_miscontrol'] = (df.o_Mis_Carries + df.o_Dis_Carries) / df.o_Touches_Touches.clip(lower=1)
    df['r_tkl'] = per90('m_TklW')
    df['r_int'] = per90('m_Int')
    df['r_duel_pct'] = df.d_Tkl_Challenges / df.d_Att_Challenges.clip(lower=1)
    df['r_blocks'] = per90('d_Blocks_Blocks')
    df['r_clr'] = per90('d_Clr')
    df['r_aer'] = per90('m_Won_Aerial')
    df['r_aer_pct'] = df.m_Won_Aerial / (df.m_Won_Aerial + df.m_Lost_Aerial).clip(lower=1)
    df['r_fouls'] = per90('m_Fls')
    df['r_cards'] = (df.CrdY + 3 * df.CrdR) / n90
    df['r_fouled'] = per90('m_Fld')
    df['r_crs'] = per90('m_Crs')
    df['r_recov'] = per90('m_Recov')
    df['r_save'] = df.k_Saves / df.k_SoTA.clip(lower=1)
    df['r_ga'] = df.k_GA / n90
    df['r_cs'] = df.k_CS / (df.k_W + df.k_D + df.k_L).clip(lower=1)
    df['r_fk'] = df.s_FK_Standard
    # Statistiken mit wenig Minuten sind unsicher → Gewicht
    df['rel'] = (df.Min_Playing / 900).clip(0, 1)

    # Spieler-Profil über Saisons (für Saisons ohne erweiterte Statistik und für Wenigspieler)
    stat_cols = [c for c in df.columns if c.startswith('r_')]
    prof = df[df.Min_Playing >= 450].groupby('Url')[stat_cols].median()

    def fill_profile(col):
        m = df[col].isna() | (df.rel < 0.5)
        if not m.any():
            return
        pv = df.loc[m, 'Url'].map(prof[col]) if col in prof else None
        if pv is not None:
            w = df.loc[m, 'rel']
            cur = df.loc[m, col]
            df.loc[m, col] = np.where(cur.isna(), pv, np.where(pv.isna(), cur, cur * w + pv * (1 - w)))

    for c in stat_cols:
        fill_profile(c)

    # Rang innerhalb Liga+Saison+Positionsgruppe
    grp = [df.Season_End_Year, df.Comp, df.group]
    for c in stat_cols:
        df['q' + c[1:]] = df.groupby(['Season_End_Year', 'Comp', 'group'])[c].rank(pct=True)
    # Fehlende Werte: Mitte
    for c in [c for c in df.columns if c.startswith('q_')]:
        df[c] = df[c].fillna(0.5)
    df['q_misctl'] = 1 - df['q_miscontrol']

    # ---------------------------------------------------------------- Stärke
    age = df.Age.astype(str).str.extract(r'^(\d+)')[0].astype(float)
    born = pd.to_numeric(df.Born, errors='coerce')
    age = age.fillna(df.Season_End_Year - born).fillna(26)
    df['age'] = age
    mv = []
    for t, dy, a in zip(df.tm, df.tm_dy, df.age):
        v = getattr(t, 'player_market_value_euro', None) if t is not None else None
        if v is None or not (v == v) or v <= 0:
            mv.append(np.nan)
            continue
        lv = math.log10(v)
        # junge Spieler: Wert enthält Zukunft, ältere sind besser, als der Wert sagt
        lv -= 0.06 * max(0, 24 - a) - 0.05 * max(0, a - 29)
        # Wert aus anderer Saison: Entwicklung nach Alter schätzen
        if dy:
            lv += dy * (0.06 if a < 24 else (-0.07 if a > 30 else 0.0))
        mv.append(lv)
    df['lmv'] = mv
    # Marktwert-Stärke relativ zur Liga-Saison (alle drei Ligen gemeinsam skaliert, damit
    # Premier-League-Preise nicht zu hohen Werten führen: z innerhalb der Liga, Ligaabstand fest)
    league_bonus = {'Premier League': 1.0, 'La Liga': 0.5, 'Bundesliga': 0.0}
    df['z_mv'] = df.groupby(['Season_End_Year', 'Comp'])['lmv'].transform(lambda s: (s - s.mean()) / (s.std() or 1))
    # Leistung: Spielanteil, Team, Wirkung pro 90 nach Positionsgruppe
    impact = {
        'FW': 0.45 * df.q_goals + 0.25 * df.q_xg + 0.15 * df.q_ast + 0.15 * df.q_take,
        'WI': 0.3 * df.q_goals + 0.2 * df.q_ast + 0.2 * df.q_xag + 0.2 * df.q_take + 0.1 * df.q_prgc,
        'AM': 0.25 * df.q_goals + 0.25 * df.q_xag + 0.25 * df.q_kp + 0.15 * df.q_prgp + 0.1 * df.q_take,
        'CM': 0.25 * df.q_prgp + 0.2 * df.q_cmp + 0.2 * df.q_kp + 0.2 * df.q_tkl + 0.15 * df.q_int,
        'DM': 0.25 * df.q_tkl + 0.25 * df.q_int + 0.2 * df.q_cmp + 0.15 * df.q_prgp + 0.15 * df.q_recov,
        'FB': 0.2 * df.q_tkl + 0.2 * df.q_int + 0.2 * df.q_crs + 0.2 * df.q_prgc + 0.2 * df.q_xag,
        'DF': 0.25 * df.q_aer_pct + 0.2 * df.q_int + 0.2 * df.q_clr + 0.15 * df.q_tkl + 0.2 * df.q_cmp,
        'GK': 0.5 * df.q_save + 0.3 * df.q_cs + 0.2 * (1 - df.q_ga),
    }
    df['impact'] = 0.5
    for g, s in impact.items():
        m = df.group == g
        df.loc[m, 'impact'] = s[m]
    df['team_q'] = df.groupby(['Season_End_Year', 'Comp'])['ppg'].rank(pct=True)
    # Pressing: Balleroberungen (Tacklings + Abfangen) pro Spiel, Rang in der Liga
    tp = (df.m_TklW.fillna(0) + df.m_Int.fillna(0) + df.m_Recov.fillna(0) * 0.3).groupby([df.Season_End_Year, df.Comp, df.Squad]).transform('sum')
    df['team_press'] = tp.groupby([df.Season_End_Year, df.Comp]).rank(pct=True)
    perf = 0.45 * np.sqrt(df.share) + 0.3 * df.team_q + 0.25 * (df.impact * df.rel + 0.5 * (1 - df.rel))
    df['ovr_perf'] = 55 + 36 * perf + df.Comp.map(league_bonus)
    df['ovr_mv'] = 74 + 7.5 * df.z_mv + df.Comp.map(league_bonus)
    df['ovr'] = np.where(df.ovr_mv.isna(), df.ovr_perf, 0.65 * df.ovr_mv + 0.35 * df.ovr_perf)
    # Vorjahre glätten: Spieler mit wenig Minuten erben einen Teil der Stärke aus anderen Saisons
    by_player = df.groupby('Url')
    mean_ovr = by_player.apply(lambda g: np.average(g.ovr, weights=g.Min_Playing.clip(lower=90)), include_groups=False)
    w = df.rel.clip(0.3, 1)
    df['ovr'] = df.ovr * w + df.Url.map(mean_ovr) * (1 - w)

    # FIFA einmischen
    if fifa is not None:
        df = blend_fifa(df, fifa)

    # Spitze strecken (Weltklasse 90+), Breite stauchen
    df['ovr'] = 73 + (df.ovr - 75) * 1.1
    df['ovr'] = np.where(df.ovr > 82, 82 + (df.ovr - 82) * 1.15, df.ovr)
    df['ovr'] = df.ovr.clip(48, 95)
    return df


# ------------------------------------------------------------------ FIFA
FIFA_ATTR = {
    'pace': 'pace', 'shooting': 'shooting', 'passing': 'passing', 'dribbling': 'dribbling', 'tackling': 'defending',
    'strength': 'power_strength', 'stamina': 'power_stamina', 'heading': 'attacking_heading_accuracy',
    'aggression': 'mentality_aggression', 'accel': 'movement_acceleration', 'control': 'skill_ball_control',
    'vision': 'mentality_vision', 'curve': 'skill_curve', 'marking': 'defending_marking_awareness',
    'agility': 'movement_agility', 'gk_diving': 'goalkeeping_diving', 'gk_handling': 'goalkeeping_handling',
    'gk_positioning': 'goalkeeping_positioning', 'gk_reflexes': 'goalkeeping_reflexes', 'weak_foot': 'weak_foot',
}


def load_fifa(path):
    print('  FIFA-Werte aus', path)
    use = None
    head = pd.read_csv(path, nrows=1)
    cols = set(head.columns)
    want = ['fifa_version', 'fifa_update', 'short_name', 'long_name', 'dob', 'overall', 'league_name', 'club_name'] + list(FIFA_ATTR.values())
    use = [c for c in want if c in cols]
    if 'defending_marking_awareness' not in cols and 'defending_marking' in cols:
        use.append('defending_marking')
    f = pd.read_csv(path, usecols=use, low_memory=False)
    if 'defending_marking' in f and 'defending_marking_awareness' not in f:
        f['defending_marking_awareness'] = f['defending_marking']
    if 'fifa_update' in f:
        # je Version die letzte Aktualisierung (Werte zum Saisonende)
        f = f.sort_values('fifa_update').groupby(['fifa_version', 'long_name', 'dob'], as_index=False).last()
    f['season_end'] = 2000 + f.fifa_version.astype(int)
    f['nkey'] = f.long_name.map(norm)
    f['skey'] = f.short_name.map(norm)
    f['born'] = pd.to_datetime(f.dob, errors='coerce').dt.year
    return f


def blend_fifa(df, f):
    idx_long = {(r.season_end, r.nkey): r for r in f.itertuples()}
    idx_last = defaultdict(list)
    for r in f.itertuples():
        # Nachname aus langem und kurzem Namen („Mohamed Salah Hamed Ghaly“ / „M. Salah“)
        for nm in {r.nkey.split(' ')[-1] if r.nkey else '', r.skey.split(' ')[-1] if r.skey else ''}:
            idx_last[(r.season_end, nm, r.born)].append(r)
    hits = []
    for d in df.itertuples():
        y = int(d.Season_End_Year)
        n = norm(d.Player)
        r = idx_long.get((y, n))
        if r is None:
            born = pd.to_numeric(d.Born, errors='coerce')
            c = idx_last.get((y, n.split(' ')[-1] if n else '', born))
            if not c and n:
                # FBref nennt manche nur mit Vornamen/Künstlernamen („Rodri“, „Vinicius Júnior“)
                c = idx_last.get((y, n.split(' ')[0], born))
            c = list({id(x): x for x in c}.values()) if c else c
            r = c[0] if c and len(c) == 1 else None
        hits.append(r)
    df = df.copy()
    df['fifa'] = hits
    fo = np.array([getattr(r, 'overall', np.nan) if r is not None else np.nan for r in hits], dtype=float)
    print(f'  FIFA-Treffer: {np.isfinite(fo).sum()} von {len(df)}')
    df['ovr'] = np.where(np.isfinite(fo), 0.55 * fo + 0.45 * df.ovr, df.ovr)
    return df


# ------------------------------------------------------------------ Einzelwerte
POS_BASE = {
    # Abstand zur Stärke je Positionsgruppe
    #        Tempo Schuss Pass Dribbl Zweik Kraft Kopf Ausd
    'FW': (2, 6, -6, 0, -40, 0, 0, -4),
    'WI': (6, -2, -3, 3, -35, -10, -18, 0),
    'AM': (0, -2, 3, 3, -30, -12, -20, -2),
    'CM': (-6, -10, 3, -3, -8, -6, -12, 4),
    'DM': (-8, -16, 0, -8, 0, 0, -6, 4),
    'FB': (2, -25, -6, -6, -4, -6, -10, 4),
    'DF': (-10, -32, -10, -18, 3, 4, 3, -4),
    'GK': (-30, -55, -25, -40, -55, -10, -40, -30),
}


def attributes(d):
    """Einzelwerte: Positions-Grundwert + Anteil der Stärke + Abweichung laut Statistik.
    Körperliche Werte hängen nur schwach an der Stärke (ein Weltklasse-Stürmer ist nicht
    automatisch der Schnellste)."""
    o = d['ovr'] - 70
    g = d['group']
    b = POS_BASE[g]
    q = lambda k: d['q_' + k] - 0.5  # noqa: E731
    age = d['age']
    h = d['height']
    agef = -max(0, age - 29) * 1.8 + max(0, 23 - age) * 0.5
    tech = lambda base, k=0.75: 70 + base + k * o  # noqa: E731
    phys = lambda base, k=0.35: 68 + base + k * o  # noqa: E731
    a = {}
    a['pace'] = phys(b[0] + 4) + (0.35 * q('take') + 0.35 * q('prgc') + 0.3 * q('carrydist')) * 26 + agef - max(0, h - 186) * 0.7 + max(0, 178 - h) * 0.3
    a['accel'] = a['pace'] + 0.5 * q('take') * 10 - max(0, h - 184) * 0.5 + max(0, 178 - h) * 0.4 + 1
    a['agility'] = phys(b[3]) + (0.5 * q('take') + 0.5 * q('take_pct')) * 16 - (h - 180) * 0.6 + agef * 0.5
    a['shooting'] = tech(b[1]) + (0.4 * q('goals') + 0.3 * q('xg') + 0.15 * q('sot') + 0.15 * q('shots')) * 30
    a['passing'] = tech(b[2]) + (0.35 * q('cmp') + 0.25 * q('prgp') + 0.2 * q('kp') + 0.2 * q('long')) * 26
    a['vision'] = tech(b[2]) + (0.4 * q('kp') + 0.35 * q('xag') + 0.25 * q('prgp')) * 28
    a['dribbling'] = tech(b[3], 0.6) + (0.5 * q('take') + 0.3 * q('take_pct') + 0.2 * q('prgc')) * 28
    a['control'] = tech(b[3] * 0.5 + 2, 0.7) + (0.5 * q('misctl') + 0.3 * q('cmp') + 0.2 * q('take_pct')) * 20
    a['curve'] = tech(b[2] - 5, 0.6) + (0.5 * q('crs') + 0.3 * q('kp') + 0.2 * (0.5 if d['fk'] > 0 else -0.1)) * 24
    a['tackling'] = tech(b[4], 0.6) + (0.4 * q('tkl') + 0.3 * q('duel_pct') + 0.3 * q('int')) * 28
    a['marking'] = tech(b[4], 0.6) + (0.4 * q('int') + 0.3 * q('blocks') + 0.3 * q('duel_pct')) * 26
    a['heading'] = phys(b[6], 0.4) + (0.5 * q('aer_pct') + 0.5 * q('aer')) * 26 + (h - 182) * 0.9
    a['strength'] = phys(b[5]) + q('aer_pct') * 16 + (h - 182) * 0.9 + q('fouled') * 6
    a['stamina'] = phys(b[7]) + (d['share'] - 0.5) * 18 + q('recov') * 10 + agef * 0.6
    a['aggression'] = 55 + (0.6 * q('fouls') + 0.4 * q('cards')) * 50 + (8 if g in ('DF', 'DM') else 0)
    a['injury_prone'] = 35 + (1 - d['share']) * 15 * (1 if d['ovr'] > 75 else 0.3)
    if g == 'GK':
        gk = d['ovr'] + (0.5 * q('save') + 0.3 * q('cs') + 0.1) * 10
        a['gk_diving'] = gk + q('save') * 6
        a['gk_reflexes'] = gk + q('save') * 8 + 1
        a['gk_handling'] = gk - 1
        a['gk_positioning'] = gk + q('cs') * 6
        a['heading'] = 15
        a['passing'] = tech(-25, 0.4) + q('long') * 20
    else:
        for k in ('gk_diving', 'gk_handling', 'gk_positioning', 'gk_reflexes'):
            a[k] = 12
    out = {k: clip(v, 10 if k.startswith('gk_') or g == 'GK' else 25, 97) for k, v in a.items()}
    out['weak_foot'] = 3
    out['injury_prone'] = clip(a['injury_prone'], 10, 80)
    out['aggression'] = clip(a['aggression'], 20, 95)
    return out


def fifa_attrs(r, a):
    """FIFA-Einzelwerte (55 %) mit den Statistik-Werten (45 %) mischen"""
    for k, c in FIFA_ATTR.items():
        v = getattr(r, c, None)
        if v is None or not (v == v):
            continue
        a[k] = int(v) if k == 'weak_foot' else clip(0.55 * float(v) + 0.45 * a[k], 10, 97)
    return a


# ------------------------------------------------------------------ Pakete
def formation_of(pl):
    top = sorted(pl, key=lambda p: -p['_min'])[:11]
    cnt = defaultdict(int)
    for p in top:
        cnt[p['pos']] += 1
    fullbacks = sum(1 for p in pl if p['pos'] in ('LV', 'RV', 'LWB', 'RWB') and p['_min'] > 1400)
    if cnt['IV'] >= 3 and fullbacks < 2:
        return '3-4-3' if cnt['LA'] + cnt['RA'] >= 2 else '3-5-2'
    if cnt['ST'] >= 2:
        return '4-4-2'
    if cnt['LA'] + cnt['RA'] >= 2:
        return '4-3-3'
    return '4-2-3-1'


TYPICAL = {'IV': [4, 5, 15, 23, 3], 'LV': [3, 21], 'RV': [2, 22], 'ZDM': [6, 16], 'ZM': [8, 14, 18], 'ZOM': [10, 20],
           'LM': [11, 17], 'RM': [7, 17], 'LA': [11, 17], 'RA': [7, 19], 'ST': [9, 19, 27]}


def label(y):
    return f'{y - 1}/{str(y)[2:]}'


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('--fifa', help='Kaggle-CSV mit FIFA/EA-FC-Werten (male_players.csv)')
    args = ap.parse_args()
    df = build(args.fifa)
    os.makedirs(OUT, exist_ok=True)
    files = []
    for comp, meta in LEAGUES.items():
        teams = {}
        for (y, squad), g in df[df.Comp == comp].groupby(['Season_End_Year', 'Squad']):
            cl = CLUBS.get(squad)
            if not cl:
                print('  Verein fehlt in clubs.py:', squad)
                continue
            tid = re.sub(r'[^a-z0-9]+', '-', norm(cl['name'])).strip('-')
            g = g.sort_values('Min_Playing', ascending=False)
            # Kader: alle mit Einsatz, höchstens 26, mindestens 2 Torhüter
            gk = g[g.group == 'GK'].head(3)
            field = g[g.group != 'GK'].head(26 - len(gk))
            squad_rows = pd.concat([gk, field])
            used_numbers = set()
            players = []
            for d in squad_rows.to_dict('records'):
                t = d['tm']
                h = pd.to_numeric(getattr(t, 'player_height_mtrs', None) if t is not None else None, errors='coerce')
                if isinstance(h, str) or h is None:
                    h = None
                h = int(round(h * 100)) if h and h == h and h > 1.4 else {'GK': 190, 'DF': 187, 'FB': 178, 'DM': 182, 'CM': 179, 'AM': 177, 'WI': 176, 'FW': 183}[d['group']]
                d['height'] = h
                d['fk'] = d.get('r_fk') or 0
                foot = getattr(t, 'player_foot', None) if t is not None else None
                foot = {'left': 'L', 'right': 'R', 'both': 'B'}.get(str(foot).lower(), 'R')
                num = d.get('shirt')
                num = int(num) if num == num and num is not None else None
                if num is None or num in used_numbers or not (1 <= num <= 99):
                    pref = TYPICAL.get(d['wpos'], []) + list(range(2, 100))
                    if d['group'] == 'GK':
                        pref = [1, 12, 13, 25, 30, 31, 33, 35, 40]
                    num = next(n for n in pref if n not in used_numbers)
                used_numbers.add(num)
                attr = attributes(d)
                if d.get('fifa') is not None and isinstance(d.get('fifa'), tuple):
                    attr = fifa_attrs(d['fifa'], attr)
                if foot == 'B':
                    attr['weak_foot'] = 5
                p = {'name': d['Player'], 'number': num, 'pos': d['wpos'], 'ovr': clip(d['ovr'], 45, 95), 'foot': 'R' if foot == 'B' else foot,
                     'height': h, 'age': int(d['age']), 'attr': attr,
                     'stats': {'games': int(d['MP_Playing']), 'minutes': int(d['Min_Playing']), 'goals': int(d['Gls']), 'assists': int(d['Ast']),
                               'yellow': int(d['CrdY']), 'red': int(d['CrdR'])}}
                if d['m_Fls'] == d['m_Fls']:
                    p['stats']['fouls'] = int(d['m_Fls'])
                if d['m_Won_Aerial'] == d['m_Won_Aerial']:
                    p['stats']['aerials_won'] = int(d['m_Won_Aerial'])
                if d.get('m_TklW') == d.get('m_TklW') and d.get('m_TklW') is not None:
                    p['stats']['tackles_won'] = int(d['m_TklW'])
                p['_min'] = d['Min_Playing']
                players.append(p)
            ppg = float(g.ppg.iloc[0])
            gf = float(g.team_gf.iloc[0]) / meta['games']
            tq = float(g.team_q.iloc[0])
            prs = float(g.team_press.iloc[0])
            formation = formation_of(players)
            for p in players:
                p.pop('_min')
            kits = {}
            for kname in ('home', 'away'):
                k = cl[kname]
                kit = {'shirt': k[0], 'shorts': k[1], 'socks': k[2]}
                if len(k) > 3:
                    kit['pattern'] = k[3]
                    kit['pattern_color'] = k[4]
                kits[kname] = kit
            kits['gk'] = {'shirt': '#2b2b2b' if cl['home'][0] != '#111111' else '#1a7f3c', 'shorts': '#222222', 'socks': '#222222'}
            season = {
                'season': label(int(y)), 'formation': formation,
                'tactics': {'mentality': round(min(0.85, max(0.25, 0.3 + gf * 0.18)), 2), 'pressing': round(0.35 + 0.4 * prs, 2),
                            'tempo': round(0.4 + tq * 0.3, 2)},
                'kits': kits, 'record': {'ppg': round(ppg, 2)}, 'players': players,
            }
            t = teams.setdefault(tid, {'id': tid, 'name': cl['name'], 'short': cl['short'], 'kind': 'club', 'country': meta['country'], 'league': comp, 'seasons': []})
            t['seasons'].append(season)
        pack = {'format': 'wkick-pack/1', 'name': f'{comp} 2015/16–2024/25', 'source': 'FBref/Transfermarkt (worldfootballR_data)', 'teams': sorted(teams.values(), key=lambda t: t['name'])}
        for t in pack['teams']:
            t['seasons'].sort(key=lambda s: s['season'])
        fn = os.path.join(OUT, meta['file'] + '.json')
        with open(fn, 'w') as fh:
            json.dump(pack, fh, ensure_ascii=False, separators=(',', ':'))
        files.append('teams/real/' + meta['file'] + '.json')
        n_ps = sum(len(s['players']) for t in pack['teams'] for s in t['seasons'])
        print(f'{comp}: {len(pack["teams"])} Vereine, {sum(len(t["seasons"]) for t in pack["teams"])} Saisons, {n_ps} Spieler-Saisons, {os.path.getsize(fn) / 1e6:.1f} MB')
    with open(os.path.join(ROOT, 'web', 'data', 'index.local.json'), 'w') as fh:
        json.dump({'packs': files}, fh, indent=1)


if __name__ == '__main__':
    main()
