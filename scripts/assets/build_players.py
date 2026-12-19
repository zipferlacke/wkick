#!/usr/bin/env python3
"""
Baut web/assets/players/player.glb – realistische Spielerfigur für WKick.

Quellen (frei, siehe fetch_sources.sh):
  * MakeHuman/MPFB2 Basismodell (CC0) mit Körperformen (Targets), Mixamo-Skelett + Gewichten (CC0)
  * CMU Motion Capture (BVH, B. Hahne) – Laufen, Sprinten, Schüsse, Gehen, Stehen

Ergebnis:
  * ein Skinned Mesh, aufgeteilt in Teile mit eigenen Materialien:
      skin, hair, eyes, shirt, shorts, socks, boots  (Trikotfarben setzt das Spiel)
  * Morph-Targets für Abwechslung: african, asian, muscle, slim, heavy
  * Animationen (in place, 30 Bilder/s): idle, walk, jog, run, kick_r, kick_l, jump
Koordinaten: Meter, Y nach oben, Figur schaut nach +Z, Füße auf y = 0.

Aufruf:  python3 scripts/assets/build_players.py [quellordner]
"""
import glob
import gzip
import re
import json
import math
import os
import struct
import sys

import numpy as np

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), '..', '..'))
SRC = sys.argv[1] if len(sys.argv) > 1 else os.path.join(ROOT, '.assets-src')
DATA = os.path.join(SRC, 'mpfb', 'src', 'mpfb', 'data')
CMU = os.path.join(SRC, 'cmu', 'data')
OUT = os.path.join(ROOT, 'web', 'assets', 'players', 'player.glb')
SCALE = 0.1  # MakeHuman-Einheiten (dm) → m


# ----------------------------------------------------------------------------- Basismodell

def load_obj(path):
    v, vt, faces = [], [], []
    group = None
    for line in open(path):
        if line.startswith('v '):
            v.append([float(x) for x in line.split()[1:4]])
        elif line.startswith('vt '):
            vt.append([float(x) for x in line.split()[1:3]])
        elif line.startswith('g '):
            group = line.split()[1]
        elif line.startswith('f '):
            idx = [p.split('/') for p in line.split()[1:]]
            faces.append((group, [int(p[0]) - 1 for p in idx], [int(p[1]) - 1 if len(p) > 1 and p[1] else -1 for p in idx]))
    return np.array(v, dtype=np.float64), np.array(vt, dtype=np.float64), faces


def target(name):
    d = np.zeros((NV, 3))
    with gzip.open(os.path.join(DATA, 'targets', 'macrodetails', name), 'rt') as f:
        for line in f:
            if not line.strip() or line.startswith('#'):
                continue
            p = line.split()
            d[int(p[0])] = [float(p[1]), float(p[2]), float(p[3])]
    return d


base, UV, FACES = load_obj(os.path.join(DATA, '3dobjs', 'base.obj'))
NV = len(base)

MUSCLE = 0.35  # 0 = durchschnittlich, 1 = maximal (Fußballer: sportlich)


def body(ethnic='caucasian', muscle=MUSCLE, weight=0.0):
    """weight: -1 = schlank, 0 = normal, 1 = schwer"""
    w_tag = 'minweight' if weight < 0 else 'maxweight'
    wa = abs(weight)
    d = np.zeros_like(base)
    for mu_tag, mw in (('averagemuscle', 1 - muscle), ('maxmuscle', muscle)):
        d += mw * (1 - wa) * target(f'universal-male-young-{mu_tag}-averageweight.target.gz')
        if wa:
            d += mw * wa * target(f'universal-male-young-{mu_tag}-{w_tag}.target.gz')
        d += mw * (1 - wa) * target(f'proportions/male-young-{mu_tag}-averageweight-idealproportions.target.gz')
        if wa:
            d += mw * wa * target(f'proportions/male-young-{mu_tag}-{w_tag}-idealproportions.target.gz')
    d += target(f'{ethnic}-male-young.target.gz')
    return base + d


print('Körperformen …')
V0 = body()
morphs = {
    'african': body('african') - V0,
    'asian': body('asian') - V0,
    'muscle': body(muscle=1.0) - V0,
    'slim': body(weight=-1.0) - V0,
    'heavy': body(weight=1.0) - V0,
}

# Y-up, Front +Z, Füße auf 0, Meter
FOOT = V0[:, 1].min()


def to_m(p):
    q = (p - [0, FOOT, 0]) * SCALE
    return q


V = to_m(V0)
for k in morphs:
    morphs[k] = morphs[k] * SCALE

# ----------------------------------------------------------------------------- Skelett

rig = json.load(open(os.path.join(DATA, 'rigs', 'standard', 'rig.mixamo.json')))['bones']
wjs = json.load(open(os.path.join(DATA, 'rigs', 'standard', 'weights.mixamo.json')))['weights']


GROUP_VERTS = {}
for g_, vi_, _ in FACES:
    GROUP_VERTS.setdefault(g_, set()).update(vi_)


def joint_pos(spec):
    if spec['strategy'] == 'CUBE':
        return V[sorted(GROUP_VERTS[spec['cube_name']])].mean(axis=0)
    return V[spec['vertex_indices']].mean(axis=0)


order = []


def visit(name):
    order.append(name)
    for n, b in rig.items():
        if b['parent'] == name:
            visit(n)


visit('mixamorig:Hips')
BI = {n: i for i, n in enumerate(order)}
HEAD = np.array([joint_pos(rig[n]['head']) for n in order])
TAIL = np.array([joint_pos(rig[n]['tail']) for n in order])
PARENT = [BI[rig[n]['parent']] if rig[n]['parent'] else -1 for n in order]
NB = len(order)

# Gewichte: 4 stärkste je Vertex
W = np.zeros((NV, NB))
for n, lst in wjs.items():
    if n not in BI:
        continue
    for vi, w in lst:
        W[vi, BI[n]] += w
JI = np.argsort(-W, axis=1)[:, :4]
JW = np.take_along_axis(W, JI, axis=1)
s = JW.sum(axis=1, keepdims=True)
s[s == 0] = 1
JW = JW / s

# ----------------------------------------------------------------------------- Teile (Trikot usw.)


def b(n):
    return BI['mixamorig:' + n]


dom = np.argmax(W, axis=1)
y = V[:, 1]
hipY = HEAD[b('LeftUpLeg'), 1]
kneeY = HEAD[b('LeftLeg'), 1]
ankleY = HEAD[b('LeftFoot'), 1]
neckY = HEAD[b('Neck'), 1]
waistY = hipY + 0.10
shortsY = kneeY + 0.13
sockTopY = kneeY - 0.07
bootTopY = ankleY + 0.05

# Masken je Vertex (ein Vertex kann zu mehreren Kleidungsvarianten gehören)
torso = {b('Hips'), b('Spine'), b('Spine1'), b('Spine2'), b('LeftShoulder'), b('RightShoulder')}
ARMS = {b('LeftArm'): 'L', b('RightArm'): 'R'}
FORE = {b('LeftForeArm'): 'L', b('RightForeArm'): 'R'}
THIGH = {b('LeftUpLeg'): 'L', b('RightUpLeg'): 'R'}


def along(i, bi):
    a_, t_ = HEAD[bi], TAIL[bi]
    return np.dot(V[i] - a_, t_ - a_) / np.dot(t_ - a_, t_ - a_)


M = {k: np.zeros(NV, bool) for k in ('torso', 'sleeve_s', 'sleeve_l', 'hips', 'thigh', 'socks', 'boots', 'neck')}
shortsY = kneeY + 0.09
for i in range(NV):
    d = dom[i]
    if d in torso:
        if y[i] > waistY:
            if d in (b('Spine2'), b('LeftShoulder'), b('RightShoulder')) and y[i] > neckY - 0.035 and abs(V[i, 0]) < 0.07:
                M['neck'][i] = True
            else:
                M['torso'][i] = True
        else:
            M['hips'][i] = True
    elif d in ARMS:
        u = along(i, d)
        M['sleeve_l'][i] = True
        if u < 0.5:
            M['sleeve_s'][i] = True
    elif d in FORE:
        if along(i, d) < 0.93:
            M['sleeve_l'][i] = True
    elif d in THIGH:
        if y[i] > shortsY:
            M['thigh'][i] = True
    elif d in (b('LeftLeg'), b('RightLeg')):
        if y[i] < bootTopY:
            M['boots'][i] = True
        elif y[i] < sockTopY:
            M['socks'][i] = True
    elif d in (b('LeftFoot'), b('RightFoot'), b('LeftToeBase'), b('RightToeBase')):
        (M['boots'] if y[i] < bootTopY else M['socks'])[i] = True

# Kopf: Kopfhaut, Bart
headI = b('Head')
eyeL = [f for f in FACES if f[0] == 'helper-l-eye']
eyeC = V[sorted({i for f in eyeL for i in f[1]})].mean(axis=0)
eyeY, eyeZ = eyeC[1], eyeC[2]
headV = np.where(dom == headI)[0]
neckV = np.where(dom == b('Neck'))[0]
chinY = V[headV][:, 1].min()
for k in ('scalp', 'scalp_long', 'mohawk', 'beard', 'mustache', 'goatee'):
    M[k] = np.zeros(NV, bool)
for i in headV:
    p = V[i]
    front = p[2] > eyeZ - 0.035
    scalp = (p[1] > eyeY + 0.055) or (p[1] > eyeY - 0.03 and not front and p[2] < eyeZ - 0.075) or (p[1] > eyeY + 0.035 and abs(p[0]) > 0.055)
    M['scalp'][i] = scalp
    M['scalp_long'][i] = scalp or (not front and p[2] < eyeZ - 0.06 and abs(p[0]) > 0.02)
    M['mohawk'][i] = scalp and abs(p[0]) < 0.024 and p[1] > eyeY + 0.03
    face = p[2] > eyeZ - 0.075 and abs(p[0]) < 0.075
    lips = eyeY - 0.088 < p[1] < eyeY - 0.058 and abs(p[0]) < 0.028 and p[2] > eyeZ + 0.005
    if face and p[1] < eyeY - 0.05 and not lips:
        M['beard'][i] = abs(p[0]) > 0.0 and not (p[1] > eyeY - 0.075 and abs(p[0]) > 0.035 and p[2] > eyeZ - 0.02 and p[1] > eyeY - 0.06)
    if face and eyeY - 0.066 < p[1] < eyeY - 0.052 and abs(p[0]) < 0.03 and p[2] > eyeZ + 0.005:
        M['mustache'][i] = True
    if face and p[1] < eyeY - 0.088 and abs(p[0]) < 0.022 and p[2] > eyeZ - 0.005:
        M['goatee'][i] = True
for i in neckV:
    if V[i, 2] < eyeZ - 0.07 and V[i, 1] > neckY:
        M['scalp_long'][i] = True

# Hautfarbe-Details als Vertexfarben: Augenbrauen, Lippen
vcol = np.ones((NV, 4))
for i in np.where(dom == headI)[0]:
    p = V[i]
    if p[2] > eyeZ - 0.01:
        if eyeY + 0.014 < p[1] < eyeY + 0.03 and 0.012 < abs(p[0]) < 0.058:
            vcol[i, :3] = [0.32, 0.25, 0.22]
        if eyeY - 0.083 < p[1] < eyeY - 0.062 and abs(p[0]) < 0.026 and p[2] > eyeZ + 0.01:
            vcol[i, :3] = [0.78, 0.5, 0.48]

# Normalen (glatt, über alle Körperflächen)


def normals(P, faces):
    N = np.zeros_like(P)
    for _, vi, _ in faces:
        p = P[vi]
        n = np.cross(p[2] - p[0], p[1] - p[0]) if len(vi) == 3 else np.cross(p[2] - p[0], p[3] - p[1])
        N[vi] += -n  # Windung von MakeHuman ist gegen den Uhrzeigersinn
    N /= np.linalg.norm(N, axis=1, keepdims=True) + 1e-9
    return N


bodyF = [f for f in FACES if f[0] == 'body']
eyeF = [f for f in FACES if f[0] in ('helper-l-eye', 'helper-r-eye')]
NRM = normals(V, bodyF + eyeF)
# Ausrichtung prüfen: Nasenspitze-Normale muss nach vorn (+Z) zeigen
_hv = np.array(sorted({i for f in bodyF for i in f[1]} & set(np.where(np.argmax(W, axis=1) == BI['mixamorig:Head'])[0])))
nose = _hv[np.argmax(V[_hv, 2])]
if NRM[nose, 2] < 0:
    NRM = -NRM
# Dreiecks-Windung so wählen, dass Vorderseiten nach außen zeigen (glTF: gegen den Uhrzeigersinn)
_s = 0.0
for _, vi, _ in bodyF[::7]:
    p_ = V[vi]
    _s += np.dot(np.cross(p_[1] - p_[0], p_[2] - p_[0]), NRM[vi[0]])
FLIP = _s < 0



def tri(vi, ti):
    if len(vi) == 3:
        q = [(0, 1, 2)]
    else:
        q = [(0, 1, 2), (0, 2, 3)]
    out = []
    for a_, b_, c in q:
        t = [(vi[a_], ti[a_]), (vi[b_], ti[b_]), (vi[c], ti[c])]
        out.append(t if not FLIP else [t[0], t[2], t[1]])
    return out


# Nachbarschaft (für Glättung)
NEIGH = [set() for _ in range(NV)]
for _, vi, _ in bodyF:
    for k in range(len(vi)):
        NEIGH[vi[k]].add(vi[(k + 1) % len(vi)])
        NEIGH[vi[k - 1]].add(vi[k])


def smooth_disp(P, mask, iters=8):
    """Verschiebungen (Stoff gegenüber Haut) glätten → weicher Faltenwurf statt Kanten."""
    d = P - V
    idx = np.where(mask)[0]
    for _ in range(iters):
        nd = d.copy()
        for i in idx:
            nb = [j for j in NEIGH[i] if mask[j]]
            if nb:
                nd[i] = 0.5 * d[i] + 0.5 * d[nb].mean(axis=0)
        d = nd
    return V + d


armpitY = HEAD[b('LeftArm'), 1] - 0.09


def hang_torso(mask, ease, top=0.2, from_y=None):
    """Stoff hängt vom Oberkörper herab: Radius je Winkel = größter Radius darüber (Brust)."""
    P = V.copy()
    ids = np.where(mask)[0]
    spine = {b('Hips'), b('Spine'), b('Spine1'), b('Spine2')}
    ref = np.array([i for i in np.where(M['torso'] | M['hips'])[0] if dom[i] in spine and V[i, 1] < armpitY])
    zc = {}
    def center(yy):
        k = round(yy * 50)
        if k not in zc:
            sel = ref[np.abs(V[ref, 1] - yy) < 0.02]
            zc[k] = V[sel, 2].mean() if len(sel) else 0.0
        return zc[k]
    nb_t, step = 36, 0.02
    R = {}
    for i in ref:
        c = center(V[i, 1])
        th = math.atan2(V[i, 0], V[i, 2] - c)
        key = (int((th + math.pi) / (2 * math.pi) * nb_t) % nb_t, int(V[i, 1] / step))
        R[key] = max(R.get(key, 0), math.hypot(V[i, 0], V[i, 2] - c))
    for i in ids:
        c = center(V[i, 1])
        dx, dz = V[i, 0], V[i, 2] - c
        r = math.hypot(dx, dz)
        th = math.atan2(dx, dz)
        tb = int((th + math.pi) / (2 * math.pi) * nb_t) % nb_t
        yb = int(V[i, 1] / step)
        hi = int((V[i, 1] + top) / step) if from_y is None else int(from_y / step)
        rmax = r
        for yy in range(yb, hi + 1):
            for t2 in (tb - 1, tb, tb + 1):
                rmax = max(rmax, R.get((t2 % nb_t, yy), 0) * 0.97)
        if V[i, 1] >= armpitY or dom[i] not in spine:
            rmax = r  # Schultern/Brust oben: anliegend
        nr = r + 0.6 * (rmax - r) + ease
        P[i, 0] = dx / (r + 1e-9) * nr
        P[i, 2] = c + dz / (r + 1e-9) * nr
    return P


def tube(P, mask, bones, ease, fill=0.9, median=False):
    """Ärmel / Hosenbeine: weite Röhre um den Knochen."""
    for bi in bones:
        a_, t_ = HEAD[bi], TAIL[bi]
        ax = (t_ - a_) / np.linalg.norm(t_ - a_)
        ids = [i for i in np.where(mask)[0] if dom[i] == bi]
        if not ids:
            continue
        rad = []
        for i in ids:
            v = V[i] - a_
            rad.append(np.linalg.norm(v - np.dot(v, ax) * ax))
        rmax = np.percentile(rad, 92)
        rmed = np.median(rad)
        for i, r in zip(ids, rad):
            v = V[i] - a_
            h = np.dot(v, ax)
            perp = v - h * ax
            # Röhre: Radius wächst nach unten nicht mit dem Bein mit (Stoff fällt gerade)
            nr = (max(r, rmed * 1.02) if median else max(r, rmax * fill)) + ease
            if bi in ARMS:
                # Ärmel: an der Schulter anliegend, nach unten weiter werdend
                u = np.clip(h / np.linalg.norm(t_ - a_), 0, 1)
                k = np.clip((u - 0.12) / 0.3, 0, 1)
                nr = r + 0.005 + (nr - r - 0.005) * k
            P[i] = a_ + h * ax + perp / (r + 1e-9) * nr
    return P


def build_part(name, faces, P=None, inflate=0.0):
    """Eigene Vertexliste je Teil (Schlüssel: Vertex+UV)."""
    P = V if P is None else P
    key = {}
    verts = []
    idx = []
    for g_, vi, ti in faces:
        for t in tri(vi, ti):
            for k in t:
                if k not in key:
                    key[k] = len(verts)
                    verts.append(k)
                idx.append(key[k])
    vi = np.array([k[0] for k in verts])
    ti = np.array([k[1] for k in verts])
    pos = P[vi] + NRM[vi] * inflate
    return {
        'name': name, 'vi': vi,
        'pos': pos.astype(np.float32), 'nrm': NRM[vi].astype(np.float32),
        'uv': np.column_stack([UV[ti, 0], 1 - UV[ti, 1]]).astype(np.float32),
        'joints': JI[vi].astype(np.uint16), 'weights': JW[vi].astype(np.float32),
        'color': vcol[vi].astype(np.float32),
        'idx': np.array(idx, dtype=np.uint32),
        'morph': {k: (m[vi] + 0).astype(np.float32) for k, m in morphs.items()},
    }


def faces_of(mask, need=0.5):
    return [f for f in bodyF if sum(mask[i] for i in f[1]) > need * len(f[1])]


def taper(mask, rings=3):
    """0 am Rand der Region → 1 innen (für weiche Haaransätze)."""
    dist = np.full(NV, 99)
    edge = [i for i in np.where(mask)[0] if any(not mask[j] for j in NEIGH[i])]
    front = list(edge)
    for i in edge:
        dist[i] = 0
    k = 0
    while front and k < rings:
        k += 1
        nxt = []
        for i in front:
            for j in NEIGH[i]:
                if mask[j] and dist[j] > k:
                    dist[j] = k
                    nxt.append(j)
        front = nxt
    return np.clip(dist / rings, 0.25, 1.0)


def hair(mask, h, shape='round'):
    t = taper(mask)
    P = V.copy()
    ids = np.where(mask)[0]
    top = V[ids, 1].max()
    for i in ids:
        lift = h * t[i]
        if shape == 'afro':
            lift *= 0.7 + 0.6 * np.clip((V[i, 1] - eyeY) / (top - eyeY + 1e-9), 0, 1)
        P[i] = V[i] + NRM[i] * lift
    return P


print('Kleidung und Frisuren …')
parts = []
covered = M['socks'] | M['boots']
skinF = [f for f in bodyF if not all(covered[i] for i in f[1])]
parts.append(build_part('skin', skinF))

# Trikot kurz/lang: Rumpf hängt herab, Ärmel als weite Röhre
for nm, slv in (('shirt_short', 'sleeve_s'), ('shirt_long', 'sleeve_l')):
    mask = M['torso'] | M[slv]
    P = hang_torso(M['torso'], 0.016)
    P = tube(P, M[slv], list(ARMS) + list(FORE), 0.012, 0.0, median=True)
    P = smooth_disp(P, mask, 30)  # Übergang Rumpf → Ärmel ohne Knick
    # nirgends zu dicht an der Haut (sonst sticht sie am Übergang Rumpf/Ärmel durch)
    _d = ((P - V) * NRM).sum(axis=1)
    _m = mask & (_d < 0.008)
    P[_m] += NRM[_m] * (0.008 - _d[_m])[:, None]
    _sp = build_part(nm, faces_of(mask), P, 0.002)
    # Trikot fällt über den Hosenbund: Rumpf-Unterkante tiefer und etwas weiter → kein Spalt zur Hose
    _tor = np.array([dom[i] in (b('Hips'), b('Spine'), b('Spine1'), b('Spine2')) for i in _sp['vi']])
    _y = _sp['pos'][:, 1]
    _y0 = _y[_tor].min()
    _t = np.clip(1 - (_y - _y0) / 0.10, 0, 1) * _tor
    _c = V[np.where(M['torso'])[0]].mean(axis=0)
    _rad = _sp['pos'][:, [0, 2]] - _c[[0, 2]]
    _rad /= np.linalg.norm(_rad, axis=1, keepdims=True) + 1e-9
    _sp['pos'][:, 1] -= (0.06 * _t).astype(np.float32)
    _sp['pos'][:, 0] += (_rad[:, 0] * 0.012 * _t).astype(np.float32)
    _sp['pos'][:, 2] += (_rad[:, 1] * 0.012 * _t).astype(np.float32)
    parts.append(_sp)
# Hose: weit, Beine als Röhren
mask = M['hips'] | M['thigh']
P = V + NRM * 0.016
P = tube(P, M['thigh'], list(THIGH), 0.024, 0.0, median=True)
P = smooth_disp(P, mask)
parts.append(build_part('shorts', faces_of(mask), P, 0.0))
parts.append(build_part('socks', faces_of(M['socks']), None, 0.004))
# Schuh: Zehen glätten (Laplace auf Positionen), dann leicht aufblasen
Pb = V.copy()
bm = M['boots']
for _ in range(25):
    nP = Pb.copy()
    for i in np.where(bm)[0]:
        nb = [j for j in NEIGH[i] if bm[j]]
        if nb and V[i, 1] > 0.012:
            nP[i] = 0.4 * Pb[i] + 0.6 * Pb[nb].mean(axis=0)
    Pb = nP
parts.append(build_part('boots', faces_of(M['boots']), Pb, 0.008))
# Frisuren (nur eine wird angezeigt)
parts.append(build_part('hair_buzz', faces_of(M['scalp']), hair(M['scalp'], 0.003)))
parts.append(build_part('hair_short', faces_of(M['scalp']), hair(M['scalp'], 0.014)))
parts.append(build_part('hair_medium', faces_of(M['scalp']), hair(M['scalp'], 0.026)))
parts.append(build_part('hair_long', faces_of(M['scalp_long']), hair(M['scalp_long'], 0.03)))
parts.append(build_part('hair_afro', faces_of(M['scalp']), hair(M['scalp'], 0.05, 'afro')))
parts.append(build_part('hair_mohawk', faces_of(M['mohawk']), hair(M['mohawk'], 0.035)))
# Bart
parts.append(build_part('beard', faces_of(M['beard']), hair(M['beard'], 0.004)))
parts.append(build_part('mustache', faces_of(M['mustache']), hair(M['mustache'], 0.004)))
parts.append(build_part('goatee', faces_of(M['goatee']), hair(M['goatee'], 0.005)))
# Augen: Lederhaut weiß, Iris braun (Farbe setzt das Spiel nicht), Pupille schwarz
for side in ('helper-l-eye', 'helper-r-eye'):
    ev = sorted({i for f in FACES if f[0] == side for i in f[1]})
    c = V[ev].mean(axis=0)
    front = V[ev][np.argmax(V[ev, 2])]
    for i in ev:
        d = np.linalg.norm((V[i] - front)[[0, 1]])
        if V[i, 2] > c[2]:
            if d < 0.003:
                vcol[i, :3] = [0.03, 0.02, 0.02]
            elif d < 0.0075:
                vcol[i, :3] = [0.3, 0.19, 0.1]
            else:
                vcol[i, :3] = [0.78, 0.74, 0.7]
        else:
            vcol[i, :3] = [0.7, 0.66, 0.62]
parts.append(build_part('eyes', eyeF))
for p in parts:
    print(f"  Teil {p['name']:12s}: {len(p['pos']):6d} Vertices, {len(p['idx']) // 3:6d} Dreiecke")

# ----------------------------------------------------------------------------- Animationen (BVH)


def euler_to_mat(order_, angles):
    m = np.eye(3)
    for ax, a in zip(order_, angles):
        a = math.radians(a)
        c, s_ = math.cos(a), math.sin(a)
        if ax == 'X':
            r = np.array([[1, 0, 0], [0, c, -s_], [0, s_, c]])
        elif ax == 'Y':
            r = np.array([[c, 0, s_], [0, 1, 0], [-s_, 0, c]])
        else:
            r = np.array([[c, -s_, 0], [s_, c, 0], [0, 0, 1]])
        m = m @ r
    return m


def load_bvh(path):
    joints, parents, offsets, chans = [], [], [], []
    stack = []
    lines = open(path).read().split('\n')
    i = 0
    while not lines[i].strip().startswith('MOTION'):
        t = lines[i].split()
        if t and t[0] in ('ROOT', 'JOINT'):
            joints.append(t[1])
            parents.append(stack[-1] if stack else -1)
            pending = len(joints) - 1
        elif t and t[0] == 'End':
            pending = None
            stack.append(-2)
        elif t and t[0] == '{':
            if pending is not None:
                stack.append(pending)
            pending = None
        elif t and t[0] == '}':
            stack.pop()
        elif t and t[0] == 'OFFSET' and stack and stack[-1] != -2 and len(offsets) < len(joints):
            offsets.append([float(x) for x in t[1:4]])
        elif t and t[0] == 'CHANNELS':
            chans.append(t[2:])
        i += 1
    nf = int(lines[i + 1].split()[1])
    ft = float(lines[i + 2].split()[2])
    data = np.array([[float(x) for x in l.split()] for l in lines[i + 3:i + 3 + nf] if l.strip()])
    return joints, parents, np.array(offsets), chans, data, ft


def bvh_world(joints, parents, offsets, chans, frame):
    n = len(joints)
    R = [None] * n
    P = [None] * n
    c = 0
    for j in range(n):
        ch = chans[j]
        vals = frame[c:c + len(ch)]
        c += len(ch)
        pos = offsets[j].copy()
        rot_axes, rot_vals = [], []
        for name, v in zip(ch, vals):
            if name.endswith('position'):
                pos['XYZ'.index(name[0])] = v
            else:
                rot_axes.append(name[0])
                rot_vals.append(v)
        lr = euler_to_mat(rot_axes, rot_vals)
        p = parents[j]
        if p < 0:
            R[j], P[j] = lr, pos
        else:
            R[j] = R[p] @ lr
            P[j] = P[p] + R[p] @ pos
    return np.array(R), np.array(P)


# CMU → Mixamo
MAP = {
    'Hips': 'Hips', 'LeftUpLeg': 'LeftUpLeg', 'LeftLeg': 'LeftLeg', 'LeftFoot': 'LeftFoot', 'LeftToeBase': 'LeftToeBase',
    'RightUpLeg': 'RightUpLeg', 'RightLeg': 'RightLeg', 'RightFoot': 'RightFoot', 'RightToeBase': 'RightToeBase',
    'LowerBack': 'Spine', 'Spine': 'Spine1', 'Spine1': 'Spine2', 'Neck': 'Neck', 'Head': 'Head',
    'LeftShoulder': 'LeftShoulder', 'LeftArm': 'LeftArm', 'LeftForeArm': 'LeftForeArm', 'LeftHand': 'LeftHand',
    'RightShoulder': 'RightShoulder', 'RightArm': 'RightArm', 'RightForeArm': 'RightForeArm', 'RightHand': 'RightHand',
}
# Richtung des CMU-Knochens: zum Kind-Gelenk
CMU_CHILD = {
    'Hips': 'LowerBack', 'LeftUpLeg': 'LeftLeg', 'LeftLeg': 'LeftFoot', 'LeftFoot': 'LeftToeBase',
    'RightUpLeg': 'RightLeg', 'RightLeg': 'RightFoot', 'RightFoot': 'RightToeBase',
    'LowerBack': 'Spine', 'Spine': 'Spine1', 'Spine1': 'Neck', 'Neck': 'Head', 'Head': None,
    'LeftShoulder': 'LeftArm', 'LeftArm': 'LeftForeArm', 'LeftForeArm': 'LeftHand', 'LeftHand': 'LeftFingerBase',
    'RightShoulder': 'RightArm', 'RightArm': 'RightForeArm', 'RightForeArm': 'RightHand', 'RightHand': 'RightFingerBase',
    'LeftToeBase': None, 'RightToeBase': None,
}
# Richtung in MakeHuman: Kopf → Schwanz des Knochens
MH_DIR = (TAIL - HEAD)
MH_DIR /= np.linalg.norm(MH_DIR, axis=1, keepdims=True)


def rot_between(a, b_):
    a = a / np.linalg.norm(a)
    b_ = b_ / np.linalg.norm(b_)
    v = np.cross(a, b_)
    c = np.dot(a, b_)
    if c < -0.9999:
        ax = np.cross(a, [1, 0, 0])
        if np.linalg.norm(ax) < 1e-6:
            ax = np.cross(a, [0, 1, 0])
        ax /= np.linalg.norm(ax)
        return 2 * np.outer(ax, ax) - np.eye(3)
    vx = np.array([[0, -v[2], v[1]], [v[2], 0, -v[0]], [-v[1], v[0], 0]])
    return np.eye(3) + vx + vx @ vx / (1 + c)


def mat_to_quat(m):
    t = np.trace(m)
    if t > 0:
        s_ = math.sqrt(t + 1) * 2
        q = [(m[2, 1] - m[1, 2]) / s_, (m[0, 2] - m[2, 0]) / s_, (m[1, 0] - m[0, 1]) / s_, 0.25 * s_]
    elif m[0, 0] > m[1, 1] and m[0, 0] > m[2, 2]:
        s_ = math.sqrt(1 + m[0, 0] - m[1, 1] - m[2, 2]) * 2
        q = [0.25 * s_, (m[0, 1] + m[1, 0]) / s_, (m[0, 2] + m[2, 0]) / s_, (m[2, 1] - m[1, 2]) / s_]
    elif m[1, 1] > m[2, 2]:
        s_ = math.sqrt(1 + m[1, 1] - m[0, 0] - m[2, 2]) * 2
        q = [(m[0, 1] + m[1, 0]) / s_, 0.25 * s_, (m[1, 2] + m[2, 1]) / s_, (m[0, 2] - m[2, 0]) / s_]
    else:
        s_ = math.sqrt(1 + m[2, 2] - m[0, 0] - m[1, 1]) * 2
        q = [(m[0, 2] + m[2, 0]) / s_, (m[1, 2] + m[2, 1]) / s_, 0.25 * s_, (m[1, 0] - m[0, 1]) / s_]
    q = np.array(q)
    return q / np.linalg.norm(q)


# Finger leicht gekrümmt (entspannte Hand)
def finger_curl(name):
    if 'Hand' in name and name[-1] in '123':
        ang = 0.25 if 'Thumb' in name else 0.45
        side = 1 if 'Left' in name else -1
        if 'Thumb' in name:
            return euler_to_mat('Y', [math.degrees(ang) * side])
        return euler_to_mat('Z', [math.degrees(ang) * -side])
    return np.eye(3)


CURL = [finger_curl(n) for n in order]
HIP_H = HEAD[b('Hips'), 1]


def retarget(path, f0, f1, step=4, mirror=False, heading=None):
    joints, parents, offsets, chans, data, ft = load_bvh(path)
    J = {n: i for i, n in enumerate(joints)}
    R0, P0 = bvh_world(joints, parents, offsets, chans, data[0])  # T-Pose
    scale = HIP_H / (P0[J['Hips'], 1] - min(P0[J['LeftToeBase'], 1], P0[J['RightToeBase'], 1]) + 1e-9)
    floor0 = min(P0[J['LeftToeBase'], 1], P0[J['RightToeBase'], 1])
    # Ausrichtung je Knochen: MakeHuman-Ruhe → CMU-T-Pose
    Q = {}
    for c, m in MAP.items():
        bi = b(m)
        ch = CMU_CHILD[c]
        d_cmu = None
        while ch and ch in J:
            d_cmu = P0[J[ch]] - P0[J[c]]
            if np.linalg.norm(d_cmu) > 1e-4:
                break
            ch = next((joints[k] for k in range(len(joints)) if parents[k] == J[ch]), None)
        if d_cmu is not None and np.linalg.norm(d_cmu) > 1e-4:
            Q[bi] = rot_between(MH_DIR[bi], d_cmu)
        else:
            Q[bi] = np.eye(3)
    frames = list(range(f0, f1, step))
    # Blickrichtung → +Z: Laufrichtung (Hüftweg) bzw. bei Stand die Hüft-Ausrichtung
    hp0 = bvh_world(joints, parents, offsets, chans, data[f0])[1][J['Hips']]
    hp1 = bvh_world(joints, parents, offsets, chans, data[min(f1, len(data) - 1)])[1][J['Hips']]
    mv = (hp1 - hp0)[[0, 2]]
    if heading is not None:
        yaw = heading
    elif np.linalg.norm(mv) > 8:
        yaw = math.atan2(mv[0], mv[1])
    else:
        Rk = bvh_world(joints, parents, offsets, chans, data[(f0 + f1) // 2])[0][J['Hips']]
        fwd = Rk @ R0[J['Hips']].T @ np.array([0, 0, 1.0])
        yaw = math.atan2(fwd[0], fwd[2])
    G = euler_to_mat('Y', [-math.degrees(yaw)])
    rots = np.zeros((len(frames), NB, 4))
    hips = np.zeros((len(frames), 3))
    for k, fi in enumerate(frames):
        R, P = bvh_world(joints, parents, offsets, chans, data[fi])
        Wm = [None] * NB
        for bi, n in enumerate(order):
            short = n.split(':')[1]
            src = next((c for c, m in MAP.items() if m == short), None)
            if src is not None and src in J:
                D = G @ R[J[src]] @ R0[J[src]].T
                Wm[bi] = D @ Q[bi]
            else:
                Wm[bi] = (Wm[PARENT[bi]] if PARENT[bi] >= 0 else np.eye(3)) @ CURL[bi]
        for bi in range(NB):
            pw = Wm[PARENT[bi]] if PARENT[bi] >= 0 else np.eye(3)
            rots[k, bi] = mat_to_quat(pw.T @ Wm[bi])
        rel = G @ (P[J['Hips']] - hp0)
        hips[k] = [rel[0] * scale, (P[J['Hips'], 1] - floor0) * scale, rel[2] * scale]
    # in place: waagerechte Bewegung entfernen (Mittelwert + Trend)
    t = np.arange(len(frames))
    for ax in (0, 2):
        a, c0 = np.polyfit(t, hips[:, ax], 1)
        hips[:, ax] -= a * t + c0
    # Hüfthöhe: Ruhehöhe des Modells
    if mirror:
        rots, hips = mirror_anim(rots, hips)
    return rots, hips, ft * step


def mirror_anim(rots, hips):
    swap = []
    for n in order:
        o = n.replace('Left', '#').replace('Right', 'Left').replace('#', 'Right')
        swap.append(BI[o])
    r2 = rots[:, swap].copy()
    r2[..., 1] *= -1  # Spiegelung an der YZ-Ebene: x bleibt, y/z der Achse kehren
    r2[..., 2] *= -1
    h2 = hips.copy()
    h2[:, 0] *= -1
    return r2, h2


ANIMS = {}


def find_cycle(path, start, min_s, max_s):
    """Bestes Schleifenende: Pose (Füße relativ zur Hüfte) am ähnlichsten zum Anfang."""
    joints, parents, offsets, chans, data, ft = load_bvh(path)
    J = {n: i for i, n in enumerate(joints)}

    def sig(fi):
        R, P = bvh_world(joints, parents, offsets, chans, data[fi])
        h = P[J['Hips']]
        return np.concatenate([P[J[n]] - h for n in ('LeftFoot', 'RightFoot', 'LeftHand', 'RightHand', 'LeftLeg', 'RightLeg')])

    s0 = sig(start)
    best, bf = 1e9, None
    for fi in range(start + int(min_s / ft), min(len(data) - 1, start + int(max_s / ft)), 2):
        d = np.linalg.norm(sig(fi) - s0)
        if d < best:
            best, bf = d, fi
    return bf


def seam(rots, hips, n=3):
    """Schleife glätten: letzte Bilder Richtung erstes Bild überblenden."""
    for k in range(n):
        a = (k + 1) / (n + 1)
        i = len(rots) - n + k
        for bi in range(NB):
            q0, q1 = rots[i, bi], rots[0, bi]
            if np.dot(q0, q1) < 0:
                q1 = -q1
            q = q0 * (1 - a) + q1 * a
            rots[i, bi] = q / np.linalg.norm(q)
        hips[i] = hips[i] * (1 - a) + hips[0] * a
    return rots, hips


def continuity(rots):
    for k in range(1, len(rots)):
        flip = np.sum(rots[k] * rots[k - 1], axis=1) < 0
        rots[k][flip] *= -1
    return rots


def kick_window(path, foot='RightToeBase', before=0.75, after=0.65):
    joints, parents, offsets, chans, data, ft = load_bvh(path)
    J = {n: i for i, n in enumerate(joints)}
    prev, best, bf = None, 0, 0
    for fi in range(0, len(data), 2):
        p = bvh_world(joints, parents, offsets, chans, data[fi])[1][J[foot]]
        if prev is not None:
            v = np.linalg.norm(p - prev)
            if v > best:
                best, bf = v, fi
        prev = p
    return max(0, bf - int(before / ft)), min(len(data) - 1, bf + int(after / ft)), bf


def cmu(f):
    return os.path.join(CMU, f + '.bvh')


print('Animationen …')
# Fortbewegung (Schleifen)
def left_forward_start(path, a, period):
    """Startbild, an dem der linke Fuß am weitesten vorne ist (gleiche Phase für alle Schleifen)."""
    joints, parents, offsets, chans, data, ft = load_bvh(path)
    J = {n: i for i, n in enumerate(joints)}
    h0 = bvh_world(joints, parents, offsets, chans, data[a])[1][J['Hips']]
    h1 = bvh_world(joints, parents, offsets, chans, data[min(len(data) - 1, a + int(period / ft))])[1][J['Hips']]
    d = (h1 - h0)[[0, 2]]
    d = d / (np.linalg.norm(d) + 1e-9)
    best, bf = -1e9, a
    for fi in range(a, min(len(data) - 1, a + int(period / ft)), 2):
        P = bvh_world(joints, parents, offsets, chans, data[fi])[1]
        rel = (P[J['LeftFoot']] - P[J['Hips']])[[0, 2]]
        v = np.dot(rel, d)
        if v > best:
            best, bf = v, fi
    return bf


for name, f, start in (('walk', '008/08_01', 40), ('jog', '016/16_35', 4), ('run', '009/09_01', 4)):
    p = cmu(f)
    start = left_forward_start(p, start, 0.9 if name == 'walk' else 0.6)
    end = find_cycle(p, start, 0.5 if name != 'walk' else 0.9, 0.9 if name != 'walk' else 1.4)
    rots, hips, dt = retarget(p, start, end, step=4)
    ANIMS[name] = (*seam(continuity(rots), hips), dt, True)
    print(f'  {name}: {f} Bilder {start}–{end} ({(end - start) / 120:.2f} s)')

# Schuss rechts (und gespiegelt links)
p = cmu('010/10_05')
a, e, kf = kick_window(p)
rots, hips, dt = retarget(p, a, e, step=4)
ANIMS['kick_r'] = (continuity(rots), hips, dt, False)
rots, hips, dt = retarget(p, a, e, step=4, mirror=True)
ANIMS['kick_l'] = (continuity(rots), hips, dt, False)
KICK_T = (kf - a) / 120
print(f'  kick: 10_05 Bilder {a}–{e}, Treffpunkt nach {KICK_T:.2f} s')

# Stehen: ruhige Phase vor dem Anlauf von 10_01 (Schleife)
p = cmu('010/10_01')
end = find_cycle(p, 20, 1.2, 2.6)
rots, hips, dt = retarget(p, 20, end, step=4)
ANIMS['idle'] = (*seam(continuity(rots), hips, 6), dt, True)
# Sprung (Jubel / Kopfball)
p = cmu('013/13_11')
rots, hips, dt = retarget(p, 200, 330, step=4)
ANIMS['jump'] = (continuity(rots), hips, dt, False)

# Gameplay Football (gemeinfrei): ~290 Fußball-Bewegungen mit Ballkontakt-Daten
exec(open(os.path.join(os.path.dirname(os.path.abspath(__file__)), 'gf_anims.py')).read())

# ----------------------------------------------------------------------------- glTF schreiben

class Glb:
    def __init__(self):
        self.bin = bytearray()
        self.views, self.accessors = [], []

    def add(self, arr, target=None, comp=None, typ=None, minmax=False):
        arr = np.ascontiguousarray(arr)
        while len(self.bin) % 4:
            self.bin.append(0)
        off = len(self.bin)
        self.bin += arr.tobytes()
        v = {'buffer': 0, 'byteOffset': off, 'byteLength': arr.nbytes}
        if target:
            v['target'] = target
        self.views.append(v)
        ct = {np.float32: 5126, np.uint32: 5125, np.uint16: 5123, np.uint8: 5121}[arr.dtype.type]
        n = arr.shape[0]
        comps = 1 if arr.ndim == 1 else arr.shape[1]
        t = typ or {1: 'SCALAR', 2: 'VEC2', 3: 'VEC3', 4: 'VEC4', 16: 'MAT4'}[comps]
        acc = {'bufferView': len(self.views) - 1, 'componentType': ct, 'count': n, 'type': t}
        if minmax:
            acc['min'] = arr.min(axis=0).tolist() if arr.ndim > 1 else [float(arr.min())]
            acc['max'] = arr.max(axis=0).tolist() if arr.ndim > 1 else [float(arr.max())]
        self.accessors.append(acc)
        return len(self.accessors) - 1


g = Glb()
nodes = []
# Knoten 0: Wurzel „player“, 1: „armature“, 2…: Gelenke, danach Mesh-Knoten
nodes.append({'name': 'player', 'children': [1, 2 + NB]})
nodes.append({'name': 'armature', 'children': [2]})
for bi, n in enumerate(order):
    pp = PARENT[bi]
    tr = HEAD[bi] - (HEAD[pp] if pp >= 0 else 0)
    node = {'name': n.replace('mixamorig:', ''), 'translation': [float(x) for x in tr]}
    ch = [2 + c for c in range(NB) if PARENT[c] == bi]
    if ch:
        node['children'] = ch
    nodes.append(node)
JOINT_NODES = list(range(2, 2 + NB))
IBM = np.zeros((NB, 16), dtype=np.float32)
for bi in range(NB):
    m = np.eye(4)
    m[:3, 3] = -HEAD[bi]
    IBM[bi] = m.T.reshape(-1)  # spaltenweise
ibm_acc = g.add(IBM, typ='MAT4')

# Eingebettete Augentextur (MakeHuman, CC0) – optional
images, textures = [], []
eye_png = os.path.join(SRC, 'mh', 'makehuman', 'data', 'eyes', 'materials', 'brown_eye.png')
if os.path.exists(eye_png):
    raw = open(eye_png, 'rb').read()
    while len(g.bin) % 4:
        g.bin.append(0)
    g.views.append({'buffer': 0, 'byteOffset': len(g.bin), 'byteLength': len(raw)})
    g.bin += raw
    images.append({'bufferView': len(g.views) - 1, 'mimeType': 'image/png'})
    textures.append({'source': 0})

MAT = {}
for p in parts:
    n = p['name']
    MAT[n] = {'baseColorFactor': [0.5, 0.5, 0.5, 1], 'metallicFactor': 0, 'roughnessFactor': 0.7}
MAT['skin'] = {'baseColorFactor': [0.86, 0.66, 0.55, 1], 'metallicFactor': 0, 'roughnessFactor': 0.55}
MAT['eyes'] = {'baseColorFactor': [1, 1, 1, 1], 'metallicFactor': 0, 'roughnessFactor': 0.2}
if textures:
    MAT['eyes']['baseColorTexture'] = {'index': 0}
materials = [{'name': k, 'pbrMetallicRoughness': v, 'doubleSided': k not in ('skin', 'eyes')} for k, v in MAT.items()]
MI = {k: i for i, k in enumerate(MAT)}
MORPH_NAMES = list(morphs)
prims = []
for p in parts:
    attrs = {
        'POSITION': g.add(p['pos'], 34962, minmax=True),
        'NORMAL': g.add(p['nrm'], 34962),
        'TEXCOORD_0': g.add(p['uv'], 34962),
        'JOINTS_0': g.add(p['joints'], 34962),
        'WEIGHTS_0': g.add(p['weights'], 34962),
    }
    if p['name'] in ('skin', 'eyes'):
        attrs['COLOR_0'] = g.add(p['color'], 34962)
    targets = [{'POSITION': g.add(p['morph'][k], 34962, minmax=True)} for k in MORPH_NAMES]
    prims.append({'attributes': attrs, 'indices': g.add(p['idx'], 34963), 'material': MI[p['name']], 'targets': targets})
meshes = [{'name': 'body', 'primitives': prims, 'weights': [0.0] * len(MORPH_NAMES), 'extras': {'targetNames': MORPH_NAMES}}]
nodes.append({'name': 'body', 'mesh': 0, 'skin': 0})
skins = [{'inverseBindMatrices': ibm_acc, 'joints': JOINT_NODES, 'skeleton': 2}]

animations = []
for name, (rots, hips, dt, loop) in ANIMS.items():
    n = len(rots)
    tacc = g.add(np.arange(n, dtype=np.float32) * dt, minmax=True)
    samplers, channels = [], []
    for bi in (NOFINGER if name.startswith('gf/') else range(NB)):
        samplers.append({'input': tacc, 'output': g.add(rots[:, bi].astype(np.float32)), 'interpolation': 'LINEAR'})
        channels.append({'sampler': len(samplers) - 1, 'target': {'node': 2 + bi, 'path': 'rotation'}})
    tr = np.column_stack([HEAD[0, 0] + hips[:, 0], hips[:, 1], HEAD[0, 2] + hips[:, 2]]).astype(np.float32)
    samplers.append({'input': tacc, 'output': g.add(tr), 'interpolation': 'LINEAR'})
    channels.append({'sampler': len(samplers) - 1, 'target': {'node': 2, 'path': 'translation'}})
    animations.append({'name': name, 'samplers': samplers, 'channels': channels, 'extras': {'loop': loop}})

doc = {
    'asset': {'version': '2.0', 'generator': 'WKick build_players.py',
              'copyright': 'Modell: MakeHuman/MPFB2 (CC0). Bewegungen: CMU Graphics Lab Motion Capture Database (mocap.cs.cmu.edu), BVH: B. Hahne; Gameplay Football / Google Research Football (gemeinfrei).'},
    'scene': 0, 'scenes': [{'nodes': [0]}], 'nodes': nodes, 'meshes': meshes, 'skins': skins,
    'materials': materials, 'animations': animations, 'accessors': g.accessors, 'bufferViews': g.views,
    'buffers': [{'byteLength': len(g.bin)}],
    'extras': {'kickContact': KICK_T},
}
if images:
    doc['images'] = images
    doc['textures'] = textures
    doc['samplers'] = [{}]
js = json.dumps(doc, separators=(',', ':')).encode()
while len(js) % 4:
    js += b' '
while len(g.bin) % 4:
    g.bin.append(0)
os.makedirs(os.path.dirname(OUT), exist_ok=True)
with open(OUT, 'wb') as f:
    f.write(struct.pack('<III', 0x46546C67, 2, 12 + 8 + len(js) + 8 + len(g.bin)))
    f.write(struct.pack('<II', len(js), 0x4E4F534A) + js)
    f.write(struct.pack('<II', len(g.bin), 0x004E4942) + bytes(g.bin))
print(f'Fertig: {OUT} ({os.path.getsize(OUT) / 1e6:.1f} MB)')
