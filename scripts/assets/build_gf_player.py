#!/usr/bin/env python3
"""
Spielerfigur aus Gameplay Football (Bastiaan Konings Schuiling, gemeinfrei; Google Research
Football) als web/assets/players/player.glb:

  - Körper: media/objects/players/models/fullbody.ase (Trikot, Hose, Stutzen, Arme, Kopf, Schuhe)
  - Skelett: player.object (13 Gelenke) – die GF-Bewegungen laufen direkt darauf, ohne Umrechnung
  - Gewichte: Vertex-Farben im ASE wie im Original (Farbwert/10 = Gelenk, Rest = Gewicht)
  - Bindungslage: base.anim.util (wie HumanoidBase::PrepareFullbodyModel)
  - Frisuren: hairstyles/*.ase am Hals (wie UpdateFullbodyNodes)
  - Texturen: Trikot-Falten (kit_UVWnormal), Arm-/Knie-Normalen, Schuhe
  - Bewegungen: alle GF-Bewegungen (+ gespiegelt, + aus Vorlagen erzeugte Laufbewegungen) und die
    allgemeinen Laufschleifen (Stehen, Gehen, Traben, Laufen, Schuss, Sprung) für Figuren ohne Simulation

Die Gelenke heißen wie bisher (Hips, Spine, Head, LeftArm …), damit Spielcode und Darstellung gleich
bleiben. LeftHand/RightHand sind Hilfspunkte am Unterarmende (für Haltungen beim Einwurf).

Aufruf: python3 scripts/assets/build_gf_player.py [quellordner]
Braucht dieselben Quellen wie build_players.py (fetch_sources.sh).
"""
import io
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
_src = open(os.path.join(HERE, 'build_players.py')).read()
_cut = _src.index('# ----------------------------------------------------------------------------- glTF schreiben')
_gf = open(os.path.join(HERE, 'gf_anims.py')).read()
_gf_top, _gf_bottom = _gf.split('GF_INFO = {}', 1)
import re as _re
_gf_bottom = _re.sub(r'^(\s*)ANIMS\[name\] = \(rots, hips, GF_DT_OUT, False\)$',
                     lambda m_: m_.group(0) + '\n' + m_.group(1) + 'GF_ANIMS[name] = (*_LAST_GF, GF_DT_OUT, False)',
                     _gf_bottom, flags=_re.M)
assert _gf_bottom.count('GF_ANIMS[name]') == 2

# build_players.py (MakeHuman-Skelett, CMU-Laufschleifen) ausführen, aber statt gf_anims.py die
# GF-Bewegungen zusätzlich direkt für das GF-Skelett ausgeben
GF_ANIMS = {}
_src = _src[:_cut].replace(
    "exec(open(os.path.join(os.path.dirname(os.path.abspath(__file__)), 'gf_anims.py')).read())",
    "exec(_gf_top)\nexec(_gf_override)\nGF_INFO = {}\nexec(_gf_bottom)",
)

_gf_override = r'''
_orig_retarget_tracks = gf_retarget_tracks
J_NAMES = ['Hips', 'Spine', 'Head', 'LeftArm', 'LeftForeArm', 'LeftHand', 'RightArm', 'RightForeArm', 'RightHand',
           'LeftUpLeg', 'LeftLeg', 'LeftFoot', 'RightUpLeg', 'RightLeg', 'RightFoot']
J_GF = ['body', 'middle', 'neck', 'left_shoulder', 'left_elbow', None, 'right_shoulder', 'right_elbow', None,
        'left_thigh', 'left_knee', 'left_ankle', 'right_thigh', 'right_knee', 'right_ankle']


def gf_local_tracks(tracks):
    last = max(k[-1][0] for k in tracks.values())
    frames = np.arange(0, last + 1e-6, GF_DT_OUT * GF_FPS)
    if frames[-1] < last:
        frames = np.append(frames, last)
    raw_yaw = []
    for fr in frames:
        R, P, root = gf_world(tracks, fr)
        raw_yaw.append(yaw_of(R['body']))
    raw_yaw = np.unwrap(np.array(raw_yaw))
    k = 3
    ys = np.array([raw_yaw[max(0, i - k):i + k + 1].mean() for i in range(len(raw_yaw))])
    n_ = len(raw_yaw)
    wgt = np.array([min(1.0, i / k, (n_ - 1 - i) / k) for i in range(n_)])
    ys = raw_yaw * (1 - wgt) + ys * wgt
    rots = np.zeros((len(frames), len(J_NAMES), 4))
    rots[..., 3] = 1
    hips = np.zeros((len(frames), 3))
    for i, fr in enumerate(frames):
        R, P, root = gf_world(tracks, fr)
        Gz = rotz(-ys[i])
        for j, g_ in enumerate(J_GF):
            if g_ is None:
                continue
            par = GF_SKEL[g_][0]
            if par is None:
                L = Gz @ R[g_]
            else:
                L = R[par].T @ R[g_]
            rots[i, j] = mat_to_quat(GC @ L @ GC.T)
        hips[i] = [0.0, 0.96 + root[2], 0.0]
    return rots, hips


def gf_retarget_tracks(tracks, meta):
    global _LAST_GF
    rots, hips, info = _orig_retarget_tracks(tracks, meta)
    _LAST_GF = gf_local_tracks(tracks)
    return rots, hips, info
'''

exec(_src)
_full = open(os.path.join(HERE, 'build_players.py')).read()
_gl = _full[_full.index('class Glb:'):_full.index('g = Glb()')]
exec(_gl)


NJ = len(J_NAMES)

# ----------------------------------------------------------------------------- CMU-Schleifen → GF-Skelett
# Welt-Drehung eines MH-Knochens → Welt-Drehung des GF-Gelenks (Umkehrung von gf_retarget_tracks)
MH_FOR = {'body': 'Hips', 'middle': 'Spine2', 'neck': 'Head', 'left_shoulder': 'LeftArm', 'left_elbow': 'LeftForeArm',
          'right_shoulder': 'RightArm', 'right_elbow': 'RightForeArm', 'left_thigh': 'LeftUpLeg', 'left_knee': 'LeftLeg',
          'left_ankle': 'LeftFoot', 'right_thigh': 'RightUpLeg', 'right_knee': 'RightLeg', 'right_ankle': 'RightFoot'}
GF_PAR_J = {}
for j, g_ in enumerate(J_GF):
    if g_ is None:
        continue
    par = GF_SKEL[g_][0]
    GF_PAR_J[j] = J_GF.index(par) if par else -1

for name in ('idle', 'walk', 'jog', 'run', 'kick_r', 'kick_l', 'jump'):
    if name not in ANIMS:
        continue
    rots_mh, hips_mh, dt, loop = ANIMS[name]
    n = len(rots_mh)
    out = np.zeros((n, NJ, 4))
    out[..., 3] = 1
    for i in range(n):
        Wm = [None] * NB
        for bi in range(NB):
            lr = q_to_m(rots_mh[i, bi])
            Wm[bi] = (Wm[PARENT[bi]] @ lr) if PARENT[bi] >= 0 else lr
        Wg = {}
        for j, g_ in enumerate(J_GF):
            if g_ is None:
                continue
            bi = b(MH_FOR[g_])
            Wg[j] = Wm[bi] @ GF_Q[bi].T
        for j in Wg:
            pj = GF_PAR_J[j]
            L = Wg[j] if pj < 0 else Wg[pj].T @ Wg[j]
            out[i, j] = mat_to_quat(L)
    hips_gf = np.column_stack([hips_mh[:, 0] * 0.96 / HIP_H, hips_mh[:, 1] * 0.96 / HIP_H, hips_mh[:, 2] * 0.96 / HIP_H])
    GF_ANIMS[name] = (out, hips_gf, dt, loop)
print(f'GF-Skelett: {len(GF_ANIMS)} Bewegungen')

# ----------------------------------------------------------------------------- ASE lesen
from PIL import Image

GFM = os.path.join(SRC, 'gf', 'third_party', 'gfootball_engine', 'data', 'media', 'objects', 'players')


def read_ase(path):
    """Geometrie-Objekte: Name, Material, Ecken (Position/Normale/UV/Farbe je Dreiecksecke)."""
    objs = []
    cur = None
    mats = []
    for line in open(path):
        t = line.split()
        if not t:
            continue
        k = t[0]
        if k == '*MATERIAL_NAME' and cur is None:
            mats.append(line.split('"')[1])
        elif k == '*GEOMOBJECT':
            cur = {'v': [], 'f': [], 'tv': [], 'tf': [], 'cv': [], 'cf': [], 'vn': [], 'mat': 0}
            objs.append(cur)
        elif cur is None:
            continue
        elif k == '*NODE_NAME' and 'name' not in cur:
            cur['name'] = line.split('"')[1]
        elif k == '*MESH_VERTEX':
            cur['v'].append([float(x) for x in t[2:5]])
        elif k == '*MESH_FACE':
            cur['f'].append([int(t[3]), int(t[5]), int(t[7])])
        elif k == '*MESH_TVERT':
            cur['tv'].append([float(x) for x in t[2:4]])
        elif k == '*MESH_TFACE':
            cur['tf'].append([int(x) for x in t[2:5]])
        elif k == '*MESH_VERTCOL':
            cur['cv'].append([round(float(x) * 255) for x in t[2:5]])
        elif k == '*MESH_CFACE':
            cur['cf'].append([int(x) for x in t[2:5]])
        elif k == '*MESH_VERTEXNORMAL':
            cur['vn'].append([float(x) for x in t[2:5]])
        elif k == '*MATERIAL_REF':
            cur['mat'] = int(t[1])
    return objs, mats


# Bindungslage: base.anim.util (Welt, GF-Koordinaten)
base_tracks, _ = gf_load_raw(os.path.join(GF, 'base.anim.util'))
BR, BP, _ = gf_world(base_tracks, 0)
# Gelenk-Welt in Modellkoordinaten (Bindung) für alle 15 Knoten
BIND = []
for j, g_ in enumerate(J_GF):
    if g_ is None:
        el = J_GF[j - 1]
        R_ = BR[el]
        P_ = BP[el] + BR[el] @ np.array([0, 0, -0.28])
    else:
        R_, P_ = BR[g_], BP[g_]
    m = np.eye(4)
    m[:3, :3] = GC @ R_ @ GC.T
    m[:3, 3] = GC @ P_
    BIND.append(m)
# Gelenk-Index im Original (Reihenfolge GetNodes) → unser Knoten
GF_IDX = [0, 1, 2, 3, 4, 6, 7, 9, 10, 11, 12, 13, 14]

objs, mats = read_ase(os.path.join(GFM, 'models', 'fullbody.ase'))
# Materialname im Original → unser Name
MAT_OF = {'shoe': 'boots', 'knee': 'skin_knee', 'shoe_sole': 'sole', 'arm': 'skin_arm', 'skin': 'skin', 'kit': 'kit'}
parts = {}
for o in objs:
    mname = MAT_OF.get(mats[o['mat']], 'skin')
    P = parts.setdefault(mname, {'pos': [], 'nrm': [], 'uv': [], 'j': [], 'w': [], 'idx': [], 'key': {}})
    for fi, f in enumerate(o['f']):
        for c in range(3):
            vi = f[c]
            pos = GC @ np.array(o['v'][vi])
            nrm = GC @ np.array(o['vn'][fi * 3 + c]) if len(o['vn']) > fi * 3 + c else np.array([0, 1.0, 0])
            tv = o['tv'][o['tf'][fi][c]] if o['tf'] else [0, 0]
            col = o['cv'][o['cf'][fi][c]] if o['cf'] else [9, 0, 0]
            jw = []
            for cc in col:
                jid = int(cc // 10)
                w_ = (cc - jid * 10) / 9.0
                if w_ > 0.01:
                    jw.append((GF_IDX[min(jid, 12)], w_))
            if not jw:
                jw = [(0, 1.0)]
            tot = sum(w_ for _, w_ in jw)
            jw = (jw + [(0, 0.0)] * 4)[:4]
            key = (tuple(np.round(pos, 5)), tuple(np.round(nrm, 3)), tuple(np.round(tv, 4)))
            if key in P['key']:
                P['idx'].append(P['key'][key])
                continue
            P['key'][key] = len(P['pos'])
            P['idx'].append(len(P['pos']))
            P['pos'].append(pos)
            P['nrm'].append(nrm / max(1e-6, np.linalg.norm(nrm)))
            P['uv'].append([tv[0], 1.0 - tv[1]])
            P['j'].append([x[0] for x in jw])
            P['w'].append([x[1] / tot for x in jw])
for k, P in parts.items():
    print(f'  {k}: {len(P["pos"])} Ecken, {len(P["idx"]) // 3} Dreiecke')

# Frisuren (am Hals, ohne Gewichte)
HAIR = {}
for f in sorted(os.listdir(os.path.join(GFM, 'hairstyles'))):
    if not f.endswith('.ase'):
        continue
    hobjs, _ = read_ase(os.path.join(GFM, 'hairstyles', f))
    pos, nrm, uv, idx = [], [], [], []
    for o in hobjs:
        for fi, fc in enumerate(o['f']):
            for c in range(3):
                vi = fc[c]
                pos.append(GC @ np.array(o['v'][vi]))
                n_ = GC @ np.array(o['vn'][fi * 3 + c]) if len(o['vn']) > fi * 3 + c else np.array([0, 1.0, 0])
                nrm.append(n_ / max(1e-6, np.linalg.norm(n_)))
                tv = o['tv'][o['tf'][fi][c]] if o['tf'] else [0, 0]
                uv.append([tv[0], 1 - tv[1]])
                idx.append(len(idx))
    HAIR[f[:-4]] = {'pos': pos, 'nrm': nrm, 'uv': uv, 'idx': idx}
print(f'  Frisuren: {", ".join(HAIR)}')


def png_bytes(path, size=None, gray=False):
    im = Image.open(path).convert('RGB')
    if gray:
        im = im.convert('L').convert('RGB')
    if size:
        im = im.resize((size, size), Image.LANCZOS)
    bio = io.BytesIO()
    im.save(bio, 'PNG', optimize=True)
    return bio.getvalue()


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


TX = os.path.join(GFM, 'textures')
t_kitn = add_image(png_bytes(os.path.join(TX, 'kit_UVWnormal.bmp'), 1024))
t_kit = add_image(png_bytes(os.path.join(TX, 'kit_template.bmp'), 256))
t_armn = add_image(png_bytes(os.path.join(TX, 'arm_normal.bmp'), 512))
t_kneen = add_image(png_bytes(os.path.join(TX, 'knee_normal.bmp'), 256))
t_shoe = add_image(png_bytes(os.path.join(TX, 'shoe.bmp'), 256))

MAT = {
    'kit': {'pbrMetallicRoughness': {'baseColorTexture': {'index': t_kit}, 'metallicFactor': 0, 'roughnessFactor': 0.8},
            'normalTexture': {'index': t_kitn}},
    'skin': {'pbrMetallicRoughness': {'baseColorFactor': [0.86, 0.66, 0.55, 1], 'metallicFactor': 0, 'roughnessFactor': 0.6}},
    'skin_arm': {'pbrMetallicRoughness': {'baseColorFactor': [0.86, 0.66, 0.55, 1], 'metallicFactor': 0, 'roughnessFactor': 0.6},
                 'normalTexture': {'index': t_armn}},
    'skin_knee': {'pbrMetallicRoughness': {'baseColorFactor': [0.86, 0.66, 0.55, 1], 'metallicFactor': 0, 'roughnessFactor': 0.6},
                  'normalTexture': {'index': t_kneen}},
    'boots': {'pbrMetallicRoughness': {'baseColorTexture': {'index': t_shoe}, 'metallicFactor': 0, 'roughnessFactor': 0.45}},
    'sole': {'pbrMetallicRoughness': {'baseColorFactor': [0.05, 0.05, 0.05, 1], 'metallicFactor': 0, 'roughnessFactor': 0.7}},
}
for h in HAIR:
    MAT['hair_' + h] = {'pbrMetallicRoughness': {'baseColorFactor': [0.2, 0.13, 0.08, 1], 'metallicFactor': 0, 'roughnessFactor': 0.85},
                        'doubleSided': True}
materials = []
for k, v in MAT.items():
    m = {'name': k}
    m.update(v)
    materials.append(m)
MI = {k: i for i, k in enumerate(MAT)}

# Knoten: 0 player, 1 armature, 2..2+NJ Gelenke, danach Körper und Frisuren
nodes = [{'name': 'player', 'children': [1]}, {'name': 'armature', 'children': [2]}]
JPAR = []
for j, g_ in enumerate(J_GF):
    if g_ is None:
        JPAR.append(j - 1)
    else:
        par = GF_SKEL[g_][0]
        JPAR.append(J_GF.index(par) if par else -1)
for j in range(NJ):
    g_ = J_GF[j]
    off = np.array([0, 0, -0.28]) if g_ is None else np.array(GF_SKEL[g_][1], dtype=float)
    node = {'name': J_NAMES[j], 'translation': [float(x) for x in GC @ off]}
    ch = [2 + c for c in range(NJ) if JPAR[c] == j]
    nodes.append(node)
    if ch:
        node['children'] = ch
JOINT_NODES = list(range(2, 2 + NJ))
IBM = np.zeros((NJ, 16), dtype=np.float32)
for j in range(NJ):
    IBM[j] = np.linalg.inv(BIND[j]).T.reshape(-1)
ibm_acc = g.add(IBM, typ='MAT4')

prims = []
for k, P in parts.items():
    attrs = {
        'POSITION': g.add(np.array(P['pos'], dtype=np.float32), 34962, minmax=True),
        'NORMAL': g.add(np.array(P['nrm'], dtype=np.float32), 34962),
        'TEXCOORD_0': g.add(np.array(P['uv'], dtype=np.float32), 34962),
        'JOINTS_0': g.add(np.array(P['j'], dtype=np.uint16), 34962),
        'WEIGHTS_0': g.add(np.array(P['w'], dtype=np.float32), 34962),
    }
    prims.append({'attributes': attrs, 'indices': g.add(np.array(P['idx'], dtype=np.uint32), 34963), 'material': MI[k]})
meshes = [{'name': 'body', 'primitives': prims}]
body_node = len(nodes)
nodes.append({'name': 'body', 'mesh': 0, 'skin': 0})
nodes[0]['children'].append(body_node)
head_node = 2 + J_NAMES.index('Head')
for h, H in HAIR.items():
    prim = {'attributes': {
        'POSITION': g.add(np.array(H['pos'], dtype=np.float32), 34962, minmax=True),
        'NORMAL': g.add(np.array(H['nrm'], dtype=np.float32), 34962),
        'TEXCOORD_0': g.add(np.array(H['uv'], dtype=np.float32), 34962),
    }, 'indices': g.add(np.array(H['idx'], dtype=np.uint32), 34963), 'material': MI['hair_' + h]}
    meshes.append({'name': 'hair_' + h, 'primitives': [prim]})
    nodes.append({'name': 'hair_' + h, 'mesh': len(meshes) - 1})
    nodes[head_node].setdefault('children', []).append(len(nodes) - 1)
skins = [{'inverseBindMatrices': ibm_acc, 'joints': JOINT_NODES, 'skeleton': 2}]

animations = []
for name, (rots, hips, dt, loop) in GF_ANIMS.items():
    n = len(rots)
    tacc = g.add(np.arange(n, dtype=np.float32) * dt, minmax=True)
    samplers, channels = [], []
    for j in range(NJ):
        if J_GF[j] is None:
            continue
        samplers.append({'input': tacc, 'output': g.add(rots[:, j].astype(np.float32)), 'interpolation': 'LINEAR'})
        channels.append({'sampler': len(samplers) - 1, 'target': {'node': 2 + j, 'path': 'rotation'}})
    samplers.append({'input': tacc, 'output': g.add(hips.astype(np.float32)), 'interpolation': 'LINEAR'})
    channels.append({'sampler': len(samplers) - 1, 'target': {'node': 2, 'path': 'translation'}})
    animations.append({'name': name, 'samplers': samplers, 'channels': channels, 'extras': {'loop': loop}})

doc = {
    'asset': {'version': '2.0', 'generator': 'WKick build_gf_player.py',
              'copyright': 'Figur, Texturen, Frisuren und Fußball-Bewegungen: Gameplay Football (B. Konings Schuiling, gemeinfrei) / Google Research Football. Laufschleifen: CMU Graphics Lab Motion Capture Database.'},
    'scene': 0, 'scenes': [{'nodes': [0]}], 'nodes': nodes, 'meshes': meshes, 'skins': skins,
    'materials': materials, 'animations': animations, 'accessors': g.accessors, 'bufferViews': g.views,
    'buffers': [{'byteLength': len(g.bin)}], 'images': images, 'textures': textures,
    'samplers': [{'magFilter': 9729, 'minFilter': 9987}],
    'extras': {'kickContact': KICK_T},
}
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
