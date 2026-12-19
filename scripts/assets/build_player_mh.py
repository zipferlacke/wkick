#!/usr/bin/env python3
"""
Spielerfigur für WKick: MakeHuman-Körper (CC0) auf dem Gameplay-Football-Skelett.

Warum: Die GF-Figur (build_gf_player.py) ist sehr grob (Kopf als Klotz, kein Gesicht). Der
MakeHuman-Körper hat ein echtes Gesicht, Hände und Muskeln. Die GF-Bewegungen sollen aber genau so
weiterlaufen wie bisher – also bekommt der MakeHuman-Körper das GF-Skelett:

  1. MakeHuman-Körper, Kleidung, Frisuren und Morphs bauen (wie build_players.py)
  2. den Körper in die GF-Ruhelage bringen (alle Gelenkdrehungen 0: aufrecht, Arme hängen,
     Beine senkrecht, Füße flach) – jeder MakeHuman-Knochen wird dazu einmal gedreht/gestreckt
     (Linear Blend Skinning mit den MakeHuman-Gewichten)
  3. MakeHuman-Gewichte auf die 13 GF-Gelenke zusammenfassen (Hüfte → body, Wirbelsäule → middle,
     Hals/Kopf → neck, Oberarm → shoulder, Unterarm+Hand → elbow, Ober-/Unterschenkel, Fuß)
  4. Gelenkpositionen: Beine genau wie GF (Ballkontakte), Oberkörper/Arme vom MakeHuman-Körper
  5. alle GF-Bewegungen wie in build_gf_player.py

Aufruf: python3 scripts/assets/build_player_mh.py [quellordner]     (Quellen: fetch_sources.sh)
Ergebnis: web/assets/players/player.glb
"""
import io
import json
import os
import struct
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
# build_gf_player.py bis vor das Einlesen der GF-Figur ausführen: MakeHuman-Teile (parts), Skelett
# (HEAD/TAIL/order), Gewichte (JI/JW), GF-Bewegungen (GF_ANIMS), GF-Skelett (GF_SKEL), GC …
_src = open(os.path.join(HERE, 'build_gf_player.py')).read()
_src = _src[:_src.index('objs, mats = read_ase(')]
__file__ = os.path.join(HERE, 'build_gf_player.py')
exec(compile(_src, __file__, 'exec'))
__file__ = os.path.join(HERE, 'build_player_mh.py')
import numpy as np  # noqa: E402

TEX = {}  # Name → PNG-Bytes (Hautdetails, Stoff, Haare …), von build_textures.py / build_hair.py gefüllt


def smooth_neckline(p):
    """Halsausschnitt: der Rand folgt den Vierecken der Figur (Treppe) → Höhe rundherum glätten"""
    I = p['idx'].reshape(-1, 3)
    pk = np.round(p['pos'] * 2000).astype(np.int64)
    _, gid = np.unique(pk, axis=0, return_inverse=True)
    gid = gid.reshape(-1)
    E = {}
    for t in I:
        for a, b_ in ((t[0], t[1]), (t[1], t[2]), (t[2], t[0])):
            k = (min(gid[a], gid[b_]), max(gid[a], gid[b_]))
            E[k] = E.get(k, 0) + 1
    bnd = {g for k, c in E.items() if c == 1 for g in k}
    pos = p['pos'].astype(np.float64)
    ys = pos[:, 1]
    top = ys.max()
    sel = np.array([gid[i] in bnd and ys[i] > top - 0.09 and abs(pos[i, 0]) < 0.11 for i in range(len(pos))])
    if sel.sum() < 8:
        return p
    c = pos[sel].mean(axis=0)
    ang = np.arctan2(pos[sel, 0] - c[0], pos[sel, 2] - c[2])
    order = np.argsort(ang)
    y = pos[sel, 1][order]
    n = len(y)
    k = max(3, n // 10)
    ys2 = np.array([np.mean(np.take(y, range(i - k, i + k + 1), mode='wrap')) for i in range(n)])
    newy = np.empty(n)
    newy[order] = ys2
    pos[np.where(sel)[0], 1] = newy
    return dict(p, pos=pos.astype(np.float32))


def smooth_border(p, iters=12):
    """Rand einer Fläche (Haaransatz der Kappe) entlang der Randlinie glätten – keine Treppenstufen"""
    I = p['idx'].reshape(-1, 3)
    pk = np.round(p['pos'] * 2000).astype(np.int64)
    _, gid = np.unique(pk, axis=0, return_inverse=True)
    gid = gid.reshape(-1)
    E = {}
    for t in I:
        for a, b_ in ((t[0], t[1]), (t[1], t[2]), (t[2], t[0])):
            k = (min(gid[a], gid[b_]), max(gid[a], gid[b_]))
            E[k] = E.get(k, 0) + 1
    nb = {}
    for (a, b_), c in E.items():
        if c == 1:
            nb.setdefault(a, []).append(b_)
            nb.setdefault(b_, []).append(a)
    G = gid.max() + 1
    gp = np.zeros((G, 3))
    gp[gid] = p['pos']
    for _ in range(iters):
        ng = gp.copy()
        for g_, ns in nb.items():
            if len(ns) == 2:
                ng[g_] = 0.5 * gp[g_] + 0.25 * (gp[ns[0]] + gp[ns[1]])
        gp = ng
    return dict(p, pos=gp[gid].astype(np.float32))


parts = [smooth_neckline(p) if p['name'].startswith('shirt_') else p for p in parts]


def lower_socks(p, drop=0.055):
    """Stutzen bis in den Schuh verlängern (unterer Rand tiefer, etwas enger)"""
    pos = p['pos'].astype(np.float64)
    y0 = pos[:, 1].min()
    t = np.clip(1 - (pos[:, 1] - y0) / 0.06, 0, 1)
    pos[:, 1] -= drop * t
    return dict(p, pos=pos.astype(np.float32))


parts = [lower_socks(p) if p['name'] == 'socks' else p for p in parts]
exec(open(os.path.join(HERE, 'build_textures.py')).read())
exec(open(os.path.join(HERE, 'build_hair.py')).read())
exec(open(os.path.join(HERE, 'build_mh_proxies.py')).read())
PROXY_PARTS = [smooth_border(p) if p['name'] == 'boots' else p for p in PROXY_PARTS]
# alte Frisur-Helme aus build_players.py durch die neuen Frisuren ersetzen
parts = [p for p in parts if not p['name'].startswith('hair_') and not (p['name'] == 'eyes' and any(q['name'] == 'eyes_mh' for q in PROXY_PARTS))
         and not (p['name'] in ('boots', 'sole') and any(q['name'] == 'boots' for q in PROXY_PARTS))] + [smooth_border(p) if p['name'] in ('hair_buzz', 'hair_dreads') else p for p in HAIR_PARTS if p['name'].startswith(('hair_dreads', 'hair_buzz')) or not PROXY_PARTS] + [dict(smooth_border(p), name='hair_mhmohawk') for p in HAIR_PARTS if p['name'] == 'hair_buzz' and PROXY_PARTS] + PROXY_PARTS


def rot_between_v(a, b_):
    a = a / np.linalg.norm(a)
    b_ = b_ / np.linalg.norm(b_)
    v = np.cross(a, b_)
    c = float(np.dot(a, b_))
    if np.linalg.norm(v) < 1e-9:
        return np.eye(3) if c > 0 else -np.eye(3)
    vx = np.array([[0, -v[2], v[1]], [v[2], 0, -v[0]], [-v[1], v[0], 0]])
    return np.eye(3) + vx + vx @ vx * (1 / (1 + c))


def bone(n):
    return BI['mixamorig:' + n]


def seg(old_head, old_tail, new_head, new_dir, new_len=None):
    """4×4: alten Knochen auf neue Lage (Drehung um den Kopf, optional Länge entlang der Achse)."""
    d0 = old_tail - old_head
    L0 = np.linalg.norm(d0)
    R = rot_between_v(d0, new_dir)
    S = np.eye(3)
    if new_len is not None:
        ax = d0 / L0
        S = np.eye(3) + (new_len / L0 - 1) * np.outer(ax, ax)
    T = np.eye(4)
    T[:3, :3] = R @ S
    T[:3, 3] = new_head - T[:3, :3] @ old_head
    return T


# ----------------------------------------------------------------------------- Ziel-Ruhelage
DY = 0.95 - HEAD[bone('LeftUpLeg'), 1]  # Hüftgelenke auf GF-Höhe (body 0,96 − 0,01)
SH = np.array([0.0, DY, 0.0])
ARM_OUT = np.radians(6.0)  # Arme leicht vom Körper weg (sonst stecken die Hände in der Hüfte)

P = {}  # Zielposition je GF-Knoten (Modellkoordinaten: Y oben, vorn +Z, links +X)
P['Hips'] = np.array([0.0, 0.96, 0.0])
P['Spine'] = P['Hips'] + GC @ np.array(GF_SKEL['middle'][1], float)
P['Head'] = HEAD[bone('Head')] + SH
P['Head'][0] = 0.0
T = {}  # MakeHuman-Knochen → 4×4
T_torso = np.eye(4)
T_torso[:3, 3] = SH
for side, sx in (('Left', 1.0), ('Right', -1.0)):
    sh = HEAD[bone(side + 'Arm')] + SH
    L_up = np.linalg.norm(TAIL[bone(side + 'Arm')] - HEAD[bone(side + 'Arm')])
    L_lo = np.linalg.norm(TAIL[bone(side + 'ForeArm')] - HEAD[bone(side + 'ForeArm')])
    down = np.array([sx * np.sin(ARM_OUT), -np.cos(ARM_OUT), 0.0])
    P[side + 'Arm'] = sh
    P[side + 'ForeArm'] = sh + down * L_up
    P[side + 'Hand'] = P[side + 'ForeArm'] + down * L_lo
    T[side + 'Arm'] = seg(HEAD[bone(side + 'Arm')], TAIL[bone(side + 'Arm')], sh, down)
    T[side + 'ForeArm'] = seg(HEAD[bone(side + 'ForeArm')], TAIL[bone(side + 'ForeArm')], P[side + 'ForeArm'], down)
    gf = 'left' if side == 'Left' else 'right'
    th = HEAD[bone(side + 'UpLeg')] + SH
    P[side + 'UpLeg'] = th
    P[side + 'Leg'] = th + GC @ np.array(GF_SKEL[gf + '_knee'][1], float)
    P[side + 'Foot'] = P[side + 'Leg'] + GC @ np.array(GF_SKEL[gf + '_ankle'][1], float)
    kd = P[side + 'Leg'] - th
    ad = P[side + 'Foot'] - P[side + 'Leg']
    T[side + 'UpLeg'] = seg(HEAD[bone(side + 'UpLeg')], TAIL[bone(side + 'UpLeg')], th, kd, np.linalg.norm(kd))
    T[side + 'Leg'] = seg(HEAD[bone(side + 'Leg')], TAIL[bone(side + 'Leg')], P[side + 'Leg'], ad, np.linalg.norm(ad))
    # Fuß: Lage wie bei MakeHuman (flach), nur ans neue Fußgelenk verschoben
    tf = np.eye(4)
    tf[:3, 3] = P[side + 'Foot'] - HEAD[bone(side + 'Foot')]
    T[side + 'Foot'] = tf

# alle MakeHuman-Knochen: eigener Eintrag oder vom Elternknochen erben
TB = [None] * NB
for bi, n in enumerate(order):
    short = n.split(':')[1]
    if short in T:
        TB[bi] = T[short]
    elif PARENT[bi] >= 0 and TB[PARENT[bi]] is not None:
        TB[bi] = TB[PARENT[bi]]
    else:
        TB[bi] = T_torso
for short in ('Hips', 'Spine', 'Spine1', 'Spine2', 'Neck', 'Head', 'LeftShoulder', 'RightShoulder'):
    TB[bone(short)] = T_torso
for side in ('Left', 'Right'):
    for bi, n in enumerate(order):
        sn = n.split(':')[1]
        if sn.startswith(side + 'Hand'):
            TB[bi] = T[side + 'ForeArm']
        if sn.startswith(side + 'Toe'):
            TB[bi] = T[side + 'Foot']
TBA = np.array(TB)

# MakeHuman-Knochen → GF-Knoten (Index in J_NAMES)
JN = {n: i for i, n in enumerate(J_NAMES)}


def gf_joint(short):
    for side in ('Left', 'Right'):
        if short.startswith(side + 'Hand') or short == side + 'ForeArm':
            return JN[side + 'ForeArm']
        if short == side + 'Arm':
            return JN[side + 'Arm']
        if short == side + 'UpLeg':
            return JN[side + 'UpLeg']
        if short == side + 'Leg':
            return JN[side + 'Leg']
        if short in (side + 'Foot', side + 'ToeBase', side + 'Toe_End'):
            return JN[side + 'Foot']
        if short == side + 'Shoulder':
            return JN['Spine']
    if short == 'Hips':
        return JN['Hips']
    if short in ('Spine', 'Spine1', 'Spine2'):
        return JN['Spine']
    return JN['Head']  # Hals, Kopf, Augen, Kopfende


MH2GF = np.array([gf_joint(n.split(':')[1]) for n in order])


def pose_part(p):
    """Teil in die GF-Ruhelage bringen, Gewichte auf GF-Gelenke umrechnen."""
    vi = p['vi']
    j = JI[vi]
    w = JW[vi]
    M = np.einsum('vk,vkab->vab', w, TBA[j])  # gemischte 4×4 je Vertex
    pos = np.einsum('vab,vb->va', M[:, :3, :3], p['pos'].astype(np.float64)) + M[:, :3, 3]
    lin = M[:, :3, :3]
    nrm = np.einsum('vab,vb->va', np.linalg.inv(lin).transpose(0, 2, 1), p['nrm'].astype(np.float64))
    nrm /= np.linalg.norm(nrm, axis=1, keepdims=True) + 1e-9
    morph = {k: np.einsum('vab,vb->va', lin, d.astype(np.float64)).astype(np.float32) for k, d in p['morph'].items()}
    G = np.zeros((len(vi), len(J_NAMES)))
    for k in range(4):
        np.add.at(G, (np.arange(len(vi)), MH2GF[j[:, k]]), w[:, k])
    gj = np.argsort(-G, axis=1)[:, :4]
    gw = np.take_along_axis(G, gj, axis=1)
    gw /= gw.sum(axis=1, keepdims=True) + 1e-9
    out = dict(p, pos=pos.astype(np.float32), nrm=nrm.astype(np.float32), morph=morph,
               joints=gj.astype(np.uint16), weights=gw.astype(np.float32))
    if 'hair_t' in p and p['name'].endswith('_cards'):
        # Strähnen: Wurzel am Kopf, zur Spitze hin am Haar-Knochen (schwingt im Spiel nach)
        sw = p['swing'] if 'swing' in p else HAIR_STYLES[p['name'][5:-6]]['swing']
        wt = np.clip(p['hair_t'] ** 1.2 * (0.35 + 0.65 * sw), 0, 1)
        jj = np.zeros((len(vi), 4), np.uint16)
        ww = np.zeros((len(vi), 4), np.float32)
        jj[:, 0] = JN['Head']
        jj[:, 1] = len(J_NAMES) + p['hair_bone']
        ww[:, 0] = 1 - wt
        ww[:, 1] = wt
        out['joints'], out['weights'] = jj, ww
    return out


print('MakeHuman → GF-Ruhelage …')
mh_parts = [pose_part(p) for p in parts]
for p in mh_parts:
    if p['name'] == 'skin' and 'skin_albedo' in TEX:
        p['color'] = np.ones_like(p['color'])  # Brauen/Lippen kommen jetzt aus der Textur
skin = next(p for p in mh_parts if p['name'] == 'skin')
top = float(skin['pos'][:, 1].max())
print(f'  Größe der Figur: {top:.3f} m, Füße bei {float(skin["pos"][:, 1].min()):.3f} m')

# Gelenkpositionen (Modell) → Knoten-Verschiebung zum Elternknoten
JPAR = []
for j_, g_ in enumerate(J_GF):
    if g_ is None:
        JPAR.append(j_ - 1)
    else:
        par = GF_SKEL[g_][0]
        JPAR.append(J_GF.index(par) if par else -1)
JPOS = np.array([P[n] for n in J_NAMES])

# ----------------------------------------------------------------------------- glTF schreiben
OUT = os.path.join(ROOT, 'web', 'assets', 'players', 'player.glb')
g = Glb()
images, textures = [], []


def add_image(raw):
    while len(g.bin) % 4:
        g.bin.append(0)
    g.views.append({'buffer': 0, 'byteOffset': len(g.bin), 'byteLength': len(raw)})
    g.bin += raw
    images.append({'bufferView': len(g.views) - 1, 'mimeType': 'image/png'})
    textures.append({'source': len(images) - 1, 'sampler': 0})
    return len(textures) - 1


if PROXY_PARTS:  # mit den MakeHuman-Texturen nicht mehr gebraucht
    for _k in ('skin_albedo', 'hair_strands'):
        TEX.pop(_k, None)
_img_of = {}
TI = {}
for k, v in TEX.items():  # gleiche Bilder nur einmal speichern
    if v not in _img_of:
        _img_of[v] = add_image(v)
    TI[k] = _img_of[v]


def mat(name, color, rough, tex=None, normal=None, double=False, extra=None):
    m = {'name': name, 'pbrMetallicRoughness': {'baseColorFactor': color + [1], 'metallicFactor': 0, 'roughnessFactor': rough}}
    if tex in TI:
        m['pbrMetallicRoughness']['baseColorTexture'] = {'index': TI[tex]}
    if normal in TI:
        m['normalTexture'] = {'index': TI[normal]}
    if double:
        m['doubleSided'] = True
    if extra:
        m.update(extra)
    return m


MATS = {
    'skin': mat('skin', [0.86, 0.66, 0.55], 0.55, 'skin_albedo', 'skin_normal'),
    'eyes': mat('eyes', [1, 1, 1], 0.2),
    'shirt_short': mat('shirt_short', [1, 1, 1], 0.8, None, 'cloth_normal'),
    'shirt_long': mat('shirt_long', [1, 1, 1], 0.8, None, 'cloth_normal'),
    'shorts': mat('shorts', [1, 1, 1], 0.7, None, 'cloth_normal'),
    'socks': mat('socks', [1, 1, 1], 0.85, None, 'sock_normal'),
    'boots': mat('boots', [0.1, 0.1, 0.1], 0.4),
    'beard': mat('beard', [1, 1, 1], 0.9, 'stubble', double=True, extra={'alphaMode': 'MASK', 'alphaCutoff': 0.5}),
    'mustache': mat('mustache', [1, 1, 1], 0.9, 'stubble', double=True, extra={'alphaMode': 'MASK', 'alphaCutoff': 0.4}),
    'goatee': mat('goatee', [1, 1, 1], 0.9, 'stubble', double=True, extra={'alphaMode': 'MASK', 'alphaCutoff': 0.4}),
}
for _st in HAIR_STYLES:
    MATS['hair_' + _st] = mat('hair_' + _st, [1, 1, 1], 0.75, 'hair_cap')
    MATS['hair_' + _st + '_cards'] = mat('hair_' + _st + '_cards', [1, 1, 1], 0.6, 'hair_strands', double=True,
                                         extra={'alphaMode': 'MASK', 'alphaCutoff': 0.35})
MATS['hair_dreads_cards'] = mat('hair_dreads_cards', [1, 1, 1], 0.7, 'dread_tex')
MATS['hair_mhmohawk'] = mat('hair_mhmohawk', [1, 1, 1], 0.75, 'hair_cap')
for p in mh_parts:
    if p['name'] == 'boots' and 'tex' in p:
        MATS['boots'] = mat('boots', [1, 1, 1], 0.45, p['tex'])
        continue
    if p['name'] == 'eyes_mh':
        MATS['eyes_mh'] = mat('eyes_mh', [1, 1, 1], 0.06, p['tex'])
        continue
    if 'tex' in p:  # MakeHuman-Zubehör mit eigener Textur (Durchsicht)
        MATS[p['name']] = mat(p['name'], [1, 1, 1], 0.55 if p['name'] != 'eyelashes' else 0.8, p['tex'], double=True,
                              extra={'alphaMode': 'MASK', 'alphaCutoff': 0.45 if p['name'].startswith('hair') else 0.35})
if 'skin_light' in TEX:
    MATS['skin'] = mat('skin', [1, 1, 1], 0.55, 'skin_light', 'skin_normal')
materials, MI = [], {}
for p in mh_parts:
    n = p['name']
    m = MATS.get(n)
    if m is None:
        m = mat(n, [0.2, 0.13, 0.08], 0.85, double=True)
    MI[n] = len(materials)
    materials.append(m)

# Hautvarianten als eigene (nicht benutzte) Materialien – das Spiel holt sie über den Namen
for _k in ('skin_light', 'skin_medium', 'skin_dark'):
    if _k in TEX:
        MI[_k] = len(materials)
        materials.append(mat(_k, [1, 1, 1], 0.55, _k, 'skin_normal'))
nodes = [{'name': 'player', 'children': [1]}, {'name': 'armature', 'children': [2]}]
NJ = len(J_NAMES)
for j_ in range(NJ):
    t_ = JPOS[j_] - (JPOS[JPAR[j_]] if JPAR[j_] >= 0 else 0)
    node = {'name': J_NAMES[j_], 'translation': [float(x) for x in t_]}
    ch = [2 + c for c in range(NJ) if JPAR[c] == j_]
    if ch:
        node['children'] = ch
    nodes.append(node)
# Haar-Knochen: Kinder des Kopfes (nicht animiert; das Spiel lässt sie nachschwingen)
head_node = 2 + JN['Head']
HB_POS = [HAIR_BONES[n] + SH for n in _HB_NAMES]
for k_, n_ in enumerate(_HB_NAMES):
    nodes.append({'name': n_, 'translation': [float(x) for x in HB_POS[k_] - JPOS[JN['Head']]]})
    nodes[head_node].setdefault('children', []).append(len(nodes) - 1)
JOINT_NODES = list(range(2, 2 + NJ)) + list(range(2 + NJ, 2 + NJ + len(_HB_NAMES)))
ALLPOS = list(JPOS) + HB_POS
IBM = np.zeros((len(ALLPOS), 16), dtype=np.float32)
for j_, p_ in enumerate(ALLPOS):
    m4 = np.eye(4)
    m4[:3, 3] = p_
    IBM[j_] = np.linalg.inv(m4).T.reshape(-1)
ibm_acc = g.add(IBM, typ='MAT4')
skins = [{'inverseBindMatrices': ibm_acc, 'joints': JOINT_NODES, 'skeleton': 2}]

MORPHS = list(mh_parts[0]['morph'])
meshes = []
for p in mh_parts:
    attrs = {
        'POSITION': g.add(p['pos'], 34962, minmax=True),
        'NORMAL': g.add(p['nrm'], 34962),
        'TEXCOORD_0': g.add(p['uv'], 34962),
        'JOINTS_0': g.add(p['joints'], 34962),
        'WEIGHTS_0': g.add(p['weights'], 34962),
    }
    if not np.allclose(p['color'], 1.0):
        attrs['COLOR_0'] = g.add(p['color'], 34962)
    prim = {'attributes': attrs, 'indices': g.add(p['idx'], 34963), 'material': MI[p['name']]}
    mesh = {'name': p['name'], 'primitives': [prim]}
    if not p['name'].endswith('_cards') or 'tex' in p:  # Strähnen: ohne Körperformen (Abstand zum Kopf reicht)
        prim['targets'] = [{'POSITION': g.add(p['morph'][k], 34962, minmax=True)} for k in MORPHS]
        mesh['weights'] = [0.0] * len(MORPHS)
        mesh['extras'] = {'targetNames': MORPHS}
    meshes.append(mesh)
    nodes.append({'name': p['name'], 'mesh': len(meshes) - 1, 'skin': 0})
    nodes[0]['children'].append(len(nodes) - 1)

animations = []
for name, (rots, hips, dt, loop) in GF_ANIMS.items():
    n = len(rots)
    tacc = g.add(np.arange(n, dtype=np.float32) * dt, minmax=True)
    samplers, channels = [], []
    for j_ in range(NJ):
        if J_GF[j_] is None:
            continue
        samplers.append({'input': tacc, 'output': g.add(rots[:, j_].astype(np.float32)), 'interpolation': 'LINEAR'})
        channels.append({'sampler': len(samplers) - 1, 'target': {'node': 2 + j_, 'path': 'rotation'}})
    samplers.append({'input': tacc, 'output': g.add(hips.astype(np.float32)), 'interpolation': 'LINEAR'})
    channels.append({'sampler': len(samplers) - 1, 'target': {'node': 2, 'path': 'translation'}})
    animations.append({'name': name, 'samplers': samplers, 'channels': channels, 'extras': {'loop': loop}})

doc = {
    'asset': {'version': '2.0', 'generator': 'WKick build_player_mh.py',
              'copyright': 'Körper: MakeHuman/MPFB2 (CC0). Bewegungen: Gameplay Football (B. Konings Schuiling, gemeinfrei) / Google Research Football. Laufschleifen: CMU Graphics Lab Motion Capture Database.'},
    'scene': 0, 'scenes': [{'nodes': [0]}], 'nodes': nodes, 'meshes': meshes, 'skins': skins,
    'materials': materials, 'animations': animations, 'accessors': g.accessors, 'bufferViews': g.views,
    'buffers': [{'byteLength': len(g.bin)}],
    'samplers': [{'magFilter': 9729, 'minFilter': 9987}],
    'extras': {'kickContact': KICK_T, 'modelHeight': top, 'hairSwing': {k: v['swing'] for k, v in HAIR_STYLES.items()}},
}
if images:
    doc['images'] = images
    doc['textures'] = textures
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
