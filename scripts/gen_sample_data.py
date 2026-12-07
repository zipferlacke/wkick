#!/usr/bin/env python3
"""Erzeugt fiktive Beispiel-Datenpakete (keine echten Vereine/Spieler).
Echte Mannschaften trägst du selbst über JSON/CSV ein (docs/datenformat.md)."""
import json, random, os

OUT = os.path.join(os.path.dirname(__file__), '..', 'web', 'data', 'teams')
random.seed(2026)

FIRST = {
    'de': ['Lukas','Jonas','Felix','Max','Leon','Tim','Niklas','Paul','Jan','Moritz','Julian','Erik','Fabian','Simon','Tobias','Kai','Florian','Marco','Dominik','Sebastian'],
    'es': ['Alejandro','Pablo','Diego','Javier','Sergio','Carlos','Iker','Mario','Raúl','Álvaro','Hugo','Adrián','Rubén','Iván','Marcos'],
    'en': ['Jack','Harry','Oliver','George','Charlie','James','Thomas','Callum','Ryan','Luke','Mason','Jamie','Owen','Lewis','Ben'],
    'fr': ['Lucas','Hugo','Théo','Antoine','Mathis','Louis','Kylian','Nathan','Raphaël','Yanis','Clément','Enzo','Baptiste','Maxime'],
    'it': ['Lorenzo','Matteo','Alessandro','Andrea','Federico','Davide','Riccardo','Marco','Simone','Nicolò','Gianluca','Tommaso'],
}
LAST = {
    'de': ['Brandt','Kessler','Vogt','Lindner','Hofmann','Krüger','Seidel','Walter','Brenner','Albrecht','Kern','Franke','Busch','Jansen','Thiel','Reuter','Engel','Graf','Sommer','Winter','Lorenz','Haas'],
    'es': ['Morales','Ortega','Navarro','Romero','Serrano','Molina','Delgado','Castro','Rubio','Iglesias','Vidal','Prieto','Santos','Herrera','Medina'],
    'en': ['Walker','Turner','Hughes','Clarke','Parker','Bennett','Cooper','Ward','Bailey','Fletcher','Holmes','Marsh','Barker','Pearce','Doyle'],
    'fr': ['Lefèvre','Moreau','Girard','Roux','Fontaine','Chevalier','Garnier','Faure','Mercier','Blanchard','Perrin','Lambert','Rousseau'],
    'it': ['Ferri','Conti','Galli','Martini','Rinaldi','Moretti','Barbieri','Fontana','Caruso','Mancini','Lombardi','Greco'],
}

SQUAD = ['TW','TW','TW','LV','LV','IV','IV','IV','IV','RV','RV','ZDM','ZDM','ZM','ZM','ZOM','LM','RM','ZM','LA','RA','ST','ST']

def attrs(ovr, pos):
    """ausführliche Werte (Teil der Spieler bekommt nur 'ovr' – beides ist erlaubt)"""
    gk = pos == 'TW'
    def v(d): return max(25, min(99, ovr + d + random.randint(-5, 5)))
    a = {
        'pace': v(6 if pos in ('LA','RA','LM','RM','LWB','RWB') else -25 if gk else -8 if pos=='IV' else 0),
        'stamina': v(4 if pos in ('ZM','ZDM','LM','RM') else -15 if gk else -2),
        'strength': v(5 if pos in ('IV','ST') else -4),
        'passing': v(5 if pos in ('ZM','ZDM','ZOM') else -25 if gk else -6),
        'shooting': v(6 if pos in ('ST','LA','RA') else 0 if pos=='ZOM' else -30 if gk or pos in ('IV',) else -12),
        'dribbling': v(6 if pos in ('LA','RA','ZOM') else -12 if pos in ('IV','LV','RV') else -35 if gk else -2),
        'tackling': v(5 if pos in ('IV','LV','RV','ZDM') else -40 if gk else -15 if pos in ('ZM','ZOM','LM','RM') else -35),
        'heading': v(4 if pos in ('IV','ST') else -15),
        'aggression': v(0 if pos in ('IV','ZDM') else -15),
        'injury_prone': random.randint(15, 70),
        'weak_foot': random.randint(2, 5),
    }
    a['accel'] = max(25, min(99, a['pace'] + random.randint(-6, 6)))
    a['control'] = max(25, min(99, a['dribbling'] + random.randint(-3, 8)))
    a['vision'] = max(25, min(99, a['passing'] + random.randint(-8, 4)))
    a['curve'] = max(25, min(99, (a['passing'] + a['shooting']) // 2 + random.randint(-8, 8)))
    a['marking'] = max(25, min(99, a['tackling'] + random.randint(-5, 5)))
    a['agility'] = max(25, min(99, (a['pace'] + a['dribbling']) // 2))
    for k in ('gk_diving','gk_handling','gk_positioning','gk_reflexes'):
        a[k] = v(1) if gk else random.randint(10, 20)
    return a

def name(lang, used):
    while True:
        n = f"{random.choice(FIRST[lang])} {random.choice(LAST[lang])}"
        if n not in used:
            used.add(n)
            return n

def squad(lang, base_ovr, carry=None, age_shift=0):
    used = set()
    players = []
    nums = list(range(1, 40))
    random.shuffle(nums)
    for i, pos in enumerate(SQUAD):
        if carry and i < len(carry) and random.random() < 0.4:
            p = dict(carry[i])
            p['ovr'] = max(45, min(94, p.get('ovr', base_ovr) + random.randint(-6, 4)))
            p['attr'] = attrs(p['ovr'], pos)
            used.add(p['name'])
        else:
            starter = i in (0,3,5,6,9,11,13,15,16,17,21) or (pos=='ST' and i==22)
            ovr = base_ovr + (random.randint(-2, 5) if starter else random.randint(-10, -2))
            ovr = max(45, min(94, ovr))
            p = {'name': name(lang, used), 'number': 0, 'pos': pos, 'ovr': ovr,
                 'foot': random.choice(['R','R','R','L']), 'height': random.randint(170, 196) if pos != 'TW' else random.randint(184, 200)}
            if random.random() < 0.7:
                p['attr'] = attrs(ovr, pos)
        p['number'] = 1 if i == 0 else (nums.pop() if p.get('number', 0) in (0, 1) else p['number'])
        players.append(p)
    # Nummern eindeutig
    seen = set()
    for p in players:
        while p['number'] in seen:
            p['number'] += 1
        seen.add(p['number'])
    return players

CLUBS = [
    ('fc-musterstadt', 'FC Musterstadt', 'FCM', 'DE', 'de', ('#c8102e','#ffffff','#c8102e', None), ('#ffffff','#c8102e','#ffffff'), 82),
    ('sv-gruenwald', 'SV Grünwald 04', 'SVG', 'DE', 'de', ('#0a7a3c','#ffffff','#0a7a3c', 'stripes:#ffffff'), ('#111111','#111111','#0a7a3c'), 76),
    ('atletico-sierra', 'Atlético Sierra', 'ATS', 'ES', 'es', ('#d81e2c','#1b2a6b','#d81e2c', 'stripes:#ffffff'), ('#1b2a6b','#1b2a6b','#1b2a6b'), 80),
    ('real-montaluz', 'Real Montaluz', 'RMO', 'ES', 'es', ('#ffffff','#ffffff','#ffffff', None), ('#5b2c83','#5b2c83','#5b2c83'), 85),
    ('northbridge-utd', 'Northbridge United', 'NBU', 'GB', 'en', ('#d71920','#ffffff','#111111', None), ('#1c3f94','#1c3f94','#1c3f94'), 83),
    ('olympique-vallee', 'Olympique Vallée', 'OLV', 'FR', 'fr', ('#26a7df','#ffffff','#26a7df', 'half:#ffffff'), ('#f7a600','#111111','#f7a600'), 78),
    ('ac-collina', 'AC Collina', 'ACC', 'IT', 'it', ('#111111','#ffffff','#111111', 'stripes:#c00000'), ('#ffffff','#ffffff','#ffffff'), 81),
]
NATIONS = [
    ('nordland', 'Nordland', 'NOR', 'de', ('#ffffff','#111111','#ffffff', None), ('#2a2a2a','#2a2a2a','#2a2a2a'), 84),
    ('suedmark', 'Südmark', 'SÜD', 'es', ('#f2c500','#0b3d91','#f2c500', None), ('#0b3d91','#0b3d91','#0b3d91'), 82),
    ('ostavia', 'Ostavia', 'OST', 'it', ('#1f4fbf','#ffffff','#1f4fbf', None), ('#ffffff','#1f4fbf','#ffffff'), 83),
    ('westerra', 'Westerra', 'WES', 'fr', ('#1d2f6f','#ffffff','#d71920', 'hoops:#ffffff'), ('#ffffff','#1d2f6f','#ffffff'), 80),
]
FORMATIONS = ['4-4-2','4-3-3','4-2-3-1','4-1-4-1','3-5-2','4-4-2']

def kit(t):
    k = {'shirt': t[0], 'shorts': t[1], 'socks': t[2]}
    if len(t) > 3 and t[3]:
        pat, col = t[3].split(':')
        k['pattern'] = pat; k['pattern_color'] = col
    return k

def team(id_, name_, short, country, lang, home, away, base, seasons, kind, league):
    out = {'id': id_, 'name': name_, 'short': short, 'kind': kind, 'country': country, 'league': league, 'seasons': []}
    prev = None
    for i, (season, delta) in enumerate(seasons):
        players = squad(lang, base + delta, prev)
        prev = players
        out['seasons'].append({
            'season': season,
            'formation': random.choice(FORMATIONS),
            'tactics': {'mentality': round(random.uniform(0.35, 0.7), 2), 'pressing': round(random.uniform(0.3, 0.8), 2), 'tempo': round(random.uniform(0.4, 0.75), 2)},
            'kits': {'home': kit(home), 'away': kit(away), 'gk': {'shirt': random.choice(['#2e2e2e','#f5d000','#21a34a','#7b2cbf']), 'shorts': '#222222', 'socks': '#222222'}},
            'players': players,
        })
    return out

os.makedirs(OUT, exist_ok=True)
clubs = [team(i, n, s, c, l, h, a, b, [('2014', random.randint(-3, 3)), ('2019', random.randint(-3, 3)), ('2024', 0)], 'club', 'Beispielliga')
         for (i, n, s, c, l, h, a, b) in CLUBS]
nations = [team(i, n, s, '', l, h, a, b, [('1990', random.randint(-4, 2)), ('2006', random.randint(-3, 3)), ('2022', 0)], 'national', 'Nationalteams')
           for (i, n, s, l, h, a, b) in NATIONS]
for fname, name_, teams in [('beispiel-vereine.json', 'Beispiel-Vereine (fiktiv)', clubs), ('beispiel-nationen.json', 'Beispiel-Nationalteams (fiktiv)', nations)]:
    with open(os.path.join(OUT, fname), 'w', encoding='utf-8') as f:
        json.dump({'format': 'wkick-pack/1', 'name': name_, 'teams': teams}, f, ensure_ascii=False, indent=1)
with open(os.path.join(OUT, '..', 'index.json'), 'w') as f:
    json.dump({'packs': ['teams/beispiel-vereine.json', 'teams/beispiel-nationen.json']}, f, indent=1)
print('ok', len(clubs), 'Vereine,', len(nations), 'Nationalteams')
