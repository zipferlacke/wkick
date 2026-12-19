# Frisuren aus Haarsträhnen-Flächen („Hair Cards“) für die MakeHuman-Figur
# (wird von build_player_mh.py ausgeführt, braucht V, NRM, M, bodyF, eyeY, eyeZ, morphs, b(), HEAD …).
#
# So machen es fast alle Spiele: statt eines glatten Helms viele schmale Flächen, auf denen eine
# Textur mit einzelnen Haaren liegt (Rest durchsichtig). Jede Strähne wächst von einem Punkt der
# Kopfhaut aus in eine Richtung, die die Frisur vorgibt, und biegt sich unter der Schwerkraft;
# eine Kugel um den Kopf verhindert, dass sie in den Kopf wächst.
#
# Für die Bewegung im Spiel hängt jede Strähne an einem von vier Haar-Knochen (hinten, links, rechts,
# oben) – je weiter zur Spitze, desto stärker. Das Spiel lässt diese Knochen wie Federn nachschwingen
# (Sprint: Haare wehen nach hinten, Grätsche: fallen zur Seite, Kopfball: wippen).
#
# Ergebnis: HAIR_PARTS (wie parts in build_players.py, zusätzlich 'hair_t' und 'hair_bone' je Vertex),
#           TEX['hair_strands'], TEX['hair_cap'], TEX['stubble'] und HAIR_STYLES (Name → Eigenschaften)
import math as _hm

_hr = np.random.default_rng(42)

# ---------------------------------------------------------------- Kopf als Ellipsoid (Kollision)
_hv = np.where(M['scalp'])[0]
_HC = V[np.where(dom == b('Head'))[0]].mean(axis=0)
_HC[1] = (V[_hv, 1].max() + eyeY) / 2 - 0.005
_HR = np.array([np.abs(V[_hv, 0] - _HC[0]).max(), V[_hv, 1].max() - _HC[1], np.abs(V[_hv, 2] - _HC[2]).max()]) * 1.0


def _inside(p, margin):
    q = (p - _HC) / (_HR + margin)
    return np.sum(q * q) < 1.0


def _push_out(p, margin):
    q = (p - _HC) / (_HR + margin)
    r = np.sqrt(np.sum(q * q))
    if r < 1.0:
        return _HC + (p - _HC) / max(r, 1e-6)
    return p


# Hals und Schultern: lange Haare fallen außen darüber
_NECK = HEAD[b('Neck')]
_SHY = HEAD[b('LeftArm'), 1] + 0.03


def _body_push(p):
    # Rücken/Schultern als schräge Ebene hinter dem Hals
    if p[1] < _NECK[1] + 0.02 and p[2] < _NECK[2] + 0.04:
        back = _NECK[2] - 0.06 - 0.25 * max(0.0, (_NECK[1] - p[1]))
        if p[2] > back and abs(p[0]) < 0.09:
            p = p.copy()
            p[2] = back
    if p[1] < _SHY and abs(p[0]) < 0.2:
        p = p.copy()
        p[1] = max(p[1], _SHY - 0.25 * (abs(p[0]) - 0.0))
    return p


# ---------------------------------------------------------------- Wurzeln auf der Kopfhaut
def _tris(mask):
    out = []
    for _, vi, _ in bodyF:
        if all(mask[i] for i in vi):
            out.append(vi[:3])
            if len(vi) == 4:
                out.append([vi[0], vi[2], vi[3]])
    return np.array(out)


def _roots(mask, n, where=None):
    T_ = _tris(mask)
    a, b_, c = V[T_[:, 0]], V[T_[:, 1]], V[T_[:, 2]]
    area = 0.5 * np.linalg.norm(np.cross(b_ - a, c - a), axis=1)
    pts, nrm, near = [], [], []
    tries = 0
    while len(pts) < n and tries < n * 20:
        tries += 1
        k = _hr.choice(len(T_), p=area / area.sum())
        u, v = _hr.random(2)
        if u + v > 1:
            u, v = 1 - u, 1 - v
        p = a[k] + u * (b_[k] - a[k]) + v * (c[k] - a[k])
        if where is not None and not where(p):
            continue
        nn = NRM[T_[k, 0]] + NRM[T_[k, 1]] + NRM[T_[k, 2]]
        pts.append(p)
        nrm.append(nn / np.linalg.norm(nn))
        near.append(T_[k, 0])
    return np.array(pts), np.array(nrm), np.array(near)


# ---------------------------------------------------------------- Strähnen wachsen lassen
def _grow(p0, n0, direction, length, segs, gravity, stiff, margin, curl=0.0, spread=0.0):
    pts = [p0 + n0 * 0.002]
    d = direction / np.linalg.norm(direction)
    step = length / segs
    ph = _hr.random() * 6.28
    side = np.cross(d, n0)
    if np.linalg.norm(side) < 1e-6:
        side = np.array([1.0, 0, 0])
    side /= np.linalg.norm(side)
    for s in range(segs):
        p = pts[-1] + d * step
        if curl:
            p = p + side * _hm.sin(ph + s * 1.7) * curl * step
        p = _push_out(p, margin)
        p = _body_push(p)
        pts.append(p)
        out = (p - _HC) / np.linalg.norm(p - _HC)
        d = d * stiff + np.array([0, -1.0, 0]) * gravity + _hr.normal(0, spread, 3)
        q = (p - _HC) / (_HR + margin)
        rn = float(np.sqrt(np.sum(q * q)))
        if rn < 1.25 and direction @ out < 0.8:
            # nah am Kopf: anliegen (nur tangential weiter), nicht abstehen
            d = d - out * float(np.dot(d, out)) * 0.9
        if p[2] > _HC[2] + _HR[2] * 0.2 and p[1] < eyeY + 0.04:
            d = d + np.array([0, 0, -1.0]) * 0.8  # nicht vors Gesicht
        d /= np.linalg.norm(d)
    return np.array(pts)


def _flow(style):
    """Wuchsrichtung je Wurzel (Punkt, Normale) für eine Frisur – tangential zur Kopfhaut"""
    def f(p, n):
        rel = (p - _HC) / _HR
        back = np.array([0, 0, -1.0])
        down = np.array([0, -1.0, 0])
        up = np.array([0, 1.0, 0])
        side = np.array([np.sign(rel[0]) or 1.0, 0, 0])
        front = rel[2] > 0.15
        top = rel[1] > 0.35
        if style in ('ponytail', 'bun'):
            tie = _HC + np.array([0, _HR[1] * (0.05 if style == 'ponytail' else 0.55), -_HR[2] * 1.02])
            d = tie - p
        elif style == 'afro':
            d = n
        elif style == 'mohawk':
            d = up * 0.9 + back * 0.3
        elif front:
            # Stirn: nach hinten/oben gekämmt (nie ins Gesicht)
            d = back * 0.9 + up * 0.12 + side * 0.25 * abs(rel[0])
        elif top:
            d = back * 0.8 + side * (0.4 if style in ('medium', 'long', 'dreads') else 0.2)
        else:
            d = down * 0.8 + back * 0.45 + side * 0.15
        if style == 'undercut':
            d = back * 0.85 + up * 0.25
        d = d - n * float(np.dot(d, n)) * 0.85  # an die Kopfhaut anlegen
        if style not in ('mohawk', 'afro'):
            d = d + n * 0.04
        return d / np.linalg.norm(d)
    return f


# Frisuren: Kappe (Kopfhaut-Bereich, Höhe), Strähnen (Anzahl, Länge, Abschnitte, Breite, Schwerkraft,
# Steifigkeit, Abstand vom Kopf, Locken), wie stark sie im Spiel nachschwingen (swing 0..1)
HAIR_STYLES = {
    'buzz': dict(cap=('scalp', 0.003), n=0, swing=0.0),
    'short': dict(cap=('scalp', 0.010), n=1400, len=(0.03, 0.05), segs=3, w=0.012, grav=0.05, stiff=0.85, margin=0.012, swing=0.12),
    'curly': dict(cap=('scalp', 0.018), n=1100, len=(0.04, 0.06), segs=4, w=0.012, grav=0.12, stiff=0.75, margin=0.018, curl=0.3, swing=0.2, tex='curly'),
    'medium': dict(cap=('scalp', 0.014), n=1200, len=(0.08, 0.12), segs=5, w=0.014, grav=0.18, stiff=0.8, margin=0.016, swing=0.35),
    'long': dict(cap=('scalp_long', 0.014), n=1300, len=(0.2, 0.3), segs=9, w=0.016, grav=0.45, stiff=0.75, margin=0.018, swing=0.85),
    'dreads': dict(cap=('scalp_long', 0.012), n=120, len=(0.17, 0.26), segs=10, w=0.0065, grav=0.75, stiff=0.7, margin=0.018, tex='dread', swing=0.9, tube=True),
    'afro': dict(cap=('scalp', 0.045), n=0, swing=0.0),
    'mohawk': dict(cap=('scalp', 0.003), n=500, len=(0.06, 0.09), segs=4, w=0.012, grav=0.04, stiff=0.85, margin=0.01, region='mohawk', swing=0.3),
    'undercut': dict(cap=('scalp', 0.003), n=900, len=(0.08, 0.11), segs=5, w=0.013, grav=0.08, stiff=0.85, margin=0.014, region='top', swing=0.35),
    'ponytail': dict(cap=('scalp', 0.008), n=700, len=(0.07, 0.1), segs=4, w=0.012, grav=0.0, stiff=0.9, margin=0.008, tail=(0.22, 220), swing=0.9),
    'bun': dict(cap=('scalp', 0.008), n=700, len=(0.06, 0.09), segs=4, w=0.012, grav=0.0, stiff=0.9, margin=0.008, bun=0.045, swing=0.15),
}

# Haar-Knochen (Drehpunkte, MakeHuman-Ruhelage): hinten, links, rechts, oben
HAIR_BONES = {
    'HairBack': _HC + np.array([0, 0.03, -_HR[2] * 0.7]),
    'HairLeft': _HC + np.array([_HR[0] * 0.7, 0.03, 0]),
    'HairRight': _HC + np.array([-_HR[0] * 0.7, 0.03, 0]),
    'HairTop': _HC + np.array([0, _HR[1] * 0.8, 0.01]),
}
_HB_NAMES = list(HAIR_BONES)


def _bone_of(p):
    rel = p - _HC
    if rel[1] > _HR[1] * 0.45 and rel[2] > -_HR[2] * 0.3:
        return 3
    if rel[2] < -_HR[2] * 0.25:
        return 0
    return 1 if rel[0] > 0 else 2


def _ribbon(strands, width, nears, tex_u0, tex_w):
    """Strähnen → Dreiecke (zwei Ecken je Punkt, Breite quer zur Strähne, tangential zum Kopf)"""
    pos, nrm, uv, near, tt, bone, idx = [], [], [], [], [], [], []
    for k, (S, nv) in enumerate(zip(strands, nears)):
        base = len(pos)
        nseg = len(S) - 1
        u0 = tex_u0 + (_hr.integers(0, 4) * tex_w)
        bn = _bone_of(S[0])
        for i, p in enumerate(S):
            d = S[min(i + 1, nseg)] - S[max(i - 1, 0)]
            d /= np.linalg.norm(d) + 1e-9
            out = (p - _HC) / (np.linalg.norm(p - _HC) + 1e-9)
            sd = np.cross(d, out)
            sd /= np.linalg.norm(sd) + 1e-9
            t = i / nseg
            w = width * (1.0 - 0.55 * t)
            for s_ in (-1, 1):
                pos.append(p + sd * w * 0.5 * s_)
                nrm.append(out)
                uv.append([u0 + (0 if s_ < 0 else tex_w), t])
                near.append(nv)
                tt.append(t)
                bone.append(bn)
        for i in range(nseg):
            a = base + i * 2
            idx += [a, a + 2, a + 1, a + 1, a + 2, a + 3]
    return pos, nrm, uv, near, tt, bone, idx


def _tube(strands, radius, nears, sides=6):
    """Strähnen → echte Röhren (Dreadlocks: rund, ohne Durchsicht)"""
    pos, nrm, uv, near, tt, bone, idx = [], [], [], [], [], [], []
    for S, nv in zip(strands, nears):
        base = len(pos)
        nseg = len(S) - 1
        bn = _bone_of(S[0])
        r0 = radius * _hr.uniform(0.8, 1.2)
        tw = _hr.uniform(0, 1)
        for i, p in enumerate(S):
            d = S[min(i + 1, nseg)] - S[max(i - 1, 0)]
            d /= np.linalg.norm(d) + 1e-9
            a = np.cross(d, [0.0, 0.0, 1.0] if abs(d[2]) < 0.9 else [1.0, 0.0, 0.0])
            a /= np.linalg.norm(a)
            c = np.cross(d, a)
            t = i / nseg
            r = r0 * (0.75 + 0.25 * _hm.sin(t * 9 + tw * 6)) * (1.0 - 0.35 * t ** 2)
            if i == nseg:
                r *= 0.5
            for k in range(sides + 1):
                ang = 2 * _hm.pi * k / sides
                o = a * _hm.cos(ang) + c * _hm.sin(ang)
                pos.append(p + o * r)
                nrm.append(o)
                uv.append([k / sides, t * 3 + tw])
                near.append(nv)
                tt.append(t)
                bone.append(bn)
        for i in range(nseg):
            for k in range(sides):
                a0 = base + i * (sides + 1) + k
                b0 = a0 + sides + 1
                idx += [a0, b0, a0 + 1, a0 + 1, b0, b0 + 1]
    return pos, nrm, uv, near, tt, bone, idx


def _part_from(name, pos, nrm, uv, near, tt, bone, idx):
    pos = np.array(pos, np.float32)
    near = np.array(near)
    return {
        'name': name, 'vi': near,
        'pos': pos, 'nrm': np.array(nrm, np.float32),
        'uv': np.array(uv, np.float32),
        'color': np.ones((len(pos), 4), np.float32),
        'idx': np.array(idx, np.uint32),
        'morph': {k: (m[near] + 0).astype(np.float32) for k, m in morphs.items()},
        'hair_t': np.array(tt, np.float32), 'hair_bone': np.array(bone, np.int32),
    }


print('Frisuren (Haarsträhnen) …')
HAIR_PARTS = []
_cap_parts = {}
for _st, _cfg in HAIR_STYLES.items():
    _reg, _lift = _cfg['cap']
    _cp = build_part('hair_' + _st, faces_of(M[_reg]), hair(M[_reg], _lift, 'afro' if _st == 'afro' else 'round'))
    _cp['hair_t'] = np.zeros(len(_cp['pos']), np.float32)
    _cp['hair_bone'] = np.zeros(len(_cp['pos']), np.int32)
    HAIR_PARTS.append(_cp)
    if not _cfg.get('n'):
        continue
    _mask = M['scalp']
    _where = None
    if _cfg.get('region') == 'mohawk':
        _mask = M['mohawk']
    elif _cfg.get('region') == 'top':
        _where = lambda p: p[1] > _HC[1] + _HR[1] * 0.35
    elif _reg == 'scalp_long':
        _mask = M['scalp_long'] & (V[:, 1] > eyeY - 0.06)
        if _cfg.get('tube'):  # Dreads: nicht aus der Stirn ins Gesicht
            _where = lambda p: p[2] < _HC[2] + _HR[2] * 0.1
    R_, N_, NV_ = _roots(_mask, _cfg['n'], _where)
    _f = _flow(_st)
    strands, nears = [], []
    for p, n, nv in zip(R_, N_, NV_):
        L = _hr.uniform(*_cfg['len'])
        strands.append(_grow(p, n, _f(p, n), L, _cfg['segs'], _cfg['grav'], _cfg['stiff'], _cfg['margin'] + _lift, _cfg.get('curl', 0.0), 0.05))
        nears.append(nv)
    # Pferdeschwanz: vom Zopfgummi nach unten
    if 'tail' in _cfg:
        tl, cnt = _cfg['tail']
        tie = _HC + np.array([0, _HR[1] * 0.05, -_HR[2] * 1.05])
        nv0 = _hv[np.argmin(np.linalg.norm(V[_hv] - tie, axis=1))]
        for _ in range(cnt):
            p = tie + _hr.normal(0, 0.008, 3)
            d = np.array([0, -0.4, -0.6]) + _hr.normal(0, 0.12, 3)
            strands.append(_grow(p, np.array([0, 0, -1.0]), d, tl * _hr.uniform(0.85, 1.1), 8, 0.6, 0.8, 0.02, 0.0, 0.04))
            nears.append(nv0)
    # Dutt: kleine Kugel aus Strähnen
    if 'bun' in _cfg:
        r_ = _cfg['bun']
        cen = _HC + np.array([0, _HR[1] * 0.55, -_HR[2] * 1.1])
        nv0 = _hv[np.argmin(np.linalg.norm(V[_hv] - cen, axis=1))]
        for _ in range(260):
            a_ = _hr.normal(size=3)
            a_ /= np.linalg.norm(a_)
            t_ = np.cross(a_, _hr.normal(size=3))
            t_ /= np.linalg.norm(t_)
            pts_ = [cen + r_ * (a_ * _hm.cos(s) + t_ * _hm.sin(s)) for s in np.linspace(0, 2.2, 6)]
            strands.append(np.array(pts_))
            nears.append(nv0)
    if _cfg.get('tube'):  # keine Dreads vor dem Gesicht
        keep_ = [k_ for k_, S in enumerate(strands) if not np.any((S[:, 2] > _HC[2] + _HR[2] * 0.35) & (S[:, 1] < _HC[1] + _HR[1] * 0.6))]
        strands = [strands[k_] for k_ in keep_]
        nears = [nears[k_] for k_ in keep_]
    tex = _cfg.get('tex', 'straight')
    u0 = {'straight': 0.0, 'curly': 0.5, 'dread': 0.75}[tex]
    tw = 0.0625 if tex != 'dread' else 0.0625
    _r = _tube(strands, _cfg['w'], nears) if _cfg.get('tube') else _ribbon(strands, _cfg['w'], nears, u0, tw)
    HAIR_PARTS.append(_part_from('hair_' + _st + '_cards', *_r))
    print(f"  {_st:9s}: {len(strands):5d} Strähnen, {len(_r[0]):6d} Ecken")

# Bart: Stoppeln/Haare als Durchsicht-Textur auf den vorhandenen Bartflächen
# ---------------------------------------------------------------- Texturen
_W, _Hh = 512, 1024
_a = np.zeros((_Hh, _W))
_c = np.zeros((_Hh, _W))
_ys = np.arange(_Hh)[:, None] / _Hh
_xs = np.arange(_W)[None, :] / _W
def _line(xc_fn, width, tip, lo, hi, shade):
    """eine Linie (Haar) in eine Spalten-Scheibe zeichnen"""
    global _a, _c
    xc = xc_fn(_ys[:, 0])  # je Zeile Mitte in px
    x_lo = int(max(lo * _W, xc.min() - width - 2))
    x_hi = int(min(hi * _W, xc.max() + width + 2))
    if x_hi <= x_lo:
        return
    cols = np.arange(x_lo, x_hi)[None, :]
    d = np.abs(cols - xc[:, None])
    line = np.clip(width - d, 0, 1) * (_ys < tip)
    _a[:, x_lo:x_hi] = np.maximum(_a[:, x_lo:x_hi], line)
    _c[:, x_lo:x_hi] = np.maximum(_c[:, x_lo:x_hi], line * shade)


# glatte Haare (u 0..0.25: 4 Varianten): viele dünne Linien, Spitze ausgedünnt
for _k in range(900):
    x0 = _hr.random() * 0.25 * _W
    wob = _hr.uniform(-6, 6)
    _line(lambda y, x0=x0, wob=wob: x0 + wob * y, 1.2, _hr.uniform(0.55, 1.0), 0.0, 0.25, _hr.uniform(0.6, 1.0))
# Locken (u 0.5..0.75)
for _k in range(500):
    x0 = (0.5 + _hr.random() * 0.25) * _W
    ph = _hr.random() * 6.28
    _line(lambda y, x0=x0, ph=ph: x0 + 6 * np.sin(y * 60 + ph), 1.6, _hr.uniform(0.6, 1.0), 0.5, 0.75, _hr.uniform(0.6, 1.0))
# Dreads (u 0.75..1): dicke, gewickelte Stränge
for _k in range(4):
    x0 = (0.75 + (_k + 0.5) / 4 * 0.25) * _W
    _line(lambda y, x0=x0: x0 + 0 * y, 13.0, 0.97, 0.75, 1.0, 1.0)
_tw = 0.75 + 0.25 * np.sin(_ys * 140 + _xs * 300)
_c[:, int(0.75 * _W):] *= _tw[:, int(0.75 * _W):]
# Wurzel dunkler, Spitze heller
_col = (0.45 + 0.55 * _c) * (0.75 + 0.25 * _ys)
_rgba = np.stack([_col * 255] * 3 + [np.clip(_a * 1.4, 0, 1) * 255], axis=-1)
TEX['hair_strands'] = _png(_rgba)
# Kappe: feine Haarstruktur, opak
_capn = _noise(512, 160, 21, 2)
_capl = 0.5 + 0.5 * np.sin(np.arange(512)[:, None] * 1.9 + _capn * 9)
_cap = (0.55 + 0.25 * _capl + 0.2 * _capn) * 255
TEX['hair_cap'] = _png(np.stack([_cap] * 3, axis=-1))
# Stoppeln/Bart: Punkte (Durchsicht)
_sa = (_hr.random((1024, 1024)) < 0.2).astype(float)
TEX['stubble'] = _png(np.stack([np.full((1024, 1024), 255 * 0.9)] * 3 + [_sa * 255], axis=-1))
print(f'  Haar-Texturen fertig')


# Dreadlock-Oberfläche: verfilzte, gedrehte Wülste (grau – das Spiel färbt)
_dy, _dx = np.mgrid[0:512, 0:128] / np.array([512.0, 128.0])[:, None, None]
_dv = 0.5 + 0.5 * np.sin((_dy * 14 + _dx) * 2 * _hm.pi)
_dn = _noise(512, 24, 31, 3)[:, :128]
_dread = np.clip(150 + 70 * (_dv * 0.6 + _dn * 0.7 - 0.6), 0, 255)
TEX['dread_tex'] = _png(np.stack([_dread] * 3, axis=-1))
