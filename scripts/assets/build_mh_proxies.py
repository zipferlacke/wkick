# MakeHuman-Zubehör (CC0, makehuman_system_assets): Hauttexturen, Frisuren, Augenbrauen, Wimpern.
# Wird von build_player_mh.py ausgeführt (braucht V0, morphs, to_m, SCALE, NRM, b(), M, TEX, _png …).
#
# Quelle: https://files.makehumancommunity.org/asset_packs/makehuman_system_assets/
#         makehuman_system_assets_cc0.zip → entpackt nach .assets-src/mhsys (fetch_sources.sh)
#
# Zubehör („Proxies“) sitzt bei MakeHuman auf dem Grundkörper: jede Ecke ist in der .mhclo-Datei als
# Mischung aus drei Körper-Ecken plus Versatz beschrieben (Versatz mit der Kopf-/Körpergröße
# skaliert). So passt eine Frisur auf jede Körperform – auch auf unsere Morphs.
import os as _os

from PIL import Image as _PI

MHSYS = _os.path.join(ROOT, '.assets-src', 'mhsys')


def _load_proxy_obj(path):
    v, vt, faces = [], [], []
    for line in open(path):
        if line.startswith('v '):
            v.append([float(x) for x in line.split()[1:4]])
        elif line.startswith('vt '):
            vt.append([float(x) for x in line.split()[1:3]])
        elif line.startswith('f '):
            idx = [p.split('/') for p in line.split()[1:]]
            faces.append(([int(p[0]) - 1 for p in idx], [int(p[1]) - 1 for p in idx]))
    return np.array(v), np.array(vt), faces


def fit_proxy(folder):
    """Proxy auf den Körper setzen → (Teil-dict ohne Gewichte, Texturpfad)"""
    name = _os.path.basename(folder)
    clo = open(_os.path.join(folder, name + '.mhclo')).read().splitlines()
    scale = {}
    refs, obj, mat = [], None, None
    in_verts = False
    for line in clo:
        p = line.split()
        if not p or p[0].startswith('#'):
            continue
        if p[0] in ('x_scale', 'y_scale', 'z_scale'):
            ax = 'xyz'.index(p[0][0])
            a, b_, ref = int(p[1]), int(p[2]), float(p[3])
            scale[ax] = abs(V0[a, ax] - V0[b_, ax]) / ref
        elif p[0] == 'obj_file':
            obj = p[1]
        elif p[0] == 'material':
            mat = p[1]
        elif p[0] == 'verts':
            in_verts = True
        elif in_verts and p[0][0].isdigit():
            if len(p) == 1:
                refs.append(([int(p[0])] * 3, [1.0, 0, 0], [0.0, 0, 0]))
            elif len(p) >= 9:
                refs.append(([int(x) for x in p[:3]], [float(x) for x in p[3:6]], [float(x) for x in p[6:9]]))
        elif p[0] == 'delete_verts':
            in_verts = False
    sc = np.array([scale.get(0, 1.0), scale.get(1, 1.0), scale.get(2, 1.0)])
    vi = np.array([r[0] for r in refs])
    w = np.array([r[1] for r in refs])
    d = np.array([r[2] for r in refs])
    pos_mh = np.einsum('vk,vka->va', w, V0[vi]) + d * sc
    pos = to_m(pos_mh)
    morph = {k: np.einsum('vk,vka->va', w, m[vi]).astype(np.float32) for k, m in morphs.items()}
    v_obj, vt, faces = _load_proxy_obj(_os.path.join(folder, obj))
    assert len(v_obj) == len(pos), (name, len(v_obj), len(pos))
    # Ecken je (Position, UV) – OBJ hat getrennte UV-Indizes
    key, P_, UVs, VI, idx = {}, [], [], [], []
    for fv, ft in faces:
        poly = []
        for a, t in zip(fv, ft):
            k = (a, t)
            if k not in key:
                key[k] = len(P_)
                P_.append(a)
                UVs.append([vt[t, 0], 1 - vt[t, 1]])
            poly.append(key[k])
        for i in range(1, len(poly) - 1):
            idx += [poly[0], poly[i], poly[i + 1]]
    P_ = np.array(P_)
    tex = None
    if mat and _os.path.isfile(_os.path.join(folder, mat)):
        for line in open(_os.path.join(folder, mat)):
            if line.startswith('diffuseTexture'):
                tex = _os.path.normpath(_os.path.join(folder, _os.path.dirname(mat), line.split()[1]))
                if not _os.path.isfile(tex):
                    tex = _os.path.join(folder, line.split()[1])
    # dominanter Körper-Vertex (für die Gewichte) = größtes Mischgewicht
    near = vi[np.arange(len(vi)), np.argmax(w, axis=1)]
    pp = pos[P_]
    # Normalen aus den Flächen
    nrm = np.zeros_like(pp)
    I = np.array(idx).reshape(-1, 3)
    fn = np.cross(pp[I[:, 1]] - pp[I[:, 0]], pp[I[:, 2]] - pp[I[:, 0]])
    for k in range(3):
        np.add.at(nrm, I[:, k], fn)
    nrm /= np.linalg.norm(nrm, axis=1, keepdims=True) + 1e-12
    part = {
        'name': name, 'vi': near[P_], 'pos': pp.astype(np.float32), 'nrm': nrm.astype(np.float32),
        'uv': np.array(UVs, np.float32), 'color': np.ones((len(P_), 4), np.float32),
        'idx': np.array(idx, np.uint32), 'morph': {k: m[P_] for k, m in morph.items()},
    }
    return part, tex


def _tex_gray(path, size=1024):
    """Haar-Textur grau machen (das Spiel färbt mit der Haarfarbe), Alpha behalten"""
    im = _PI.open(path).convert('RGBA').resize((size, size), _PI.LANCZOS)
    a = np.asarray(im, float)
    lum = a[..., 0] * 0.3 + a[..., 1] * 0.55 + a[..., 2] * 0.15
    hi = np.percentile(lum[a[..., 3] > 128], 92) if (a[..., 3] > 128).any() else 255
    g = np.clip(lum / max(hi, 1) * 235, 0, 255)
    return _png(np.stack([g, g, g, a[..., 3]], axis=-1))


def _tex_rgb(path, size=1024):
    im = _PI.open(path).convert('RGB').resize((size, size), _PI.LANCZOS)
    return _png(np.asarray(im))


# wie stark die Frisuren im Spiel nachschwingen
MH_SWING = {'short01': 0.15, 'short02': 0.12, 'short03': 0.2, 'short04': 0.15, 'bob01': 0.4, 'bob02': 0.4,
            'long01': 0.85, 'ponytail01': 0.9, 'braid01': 0.4, 'afro01': 0.12}
PROXY_PARTS = []
if _os.path.isdir(MHSYS):
    print('MakeHuman-Zubehör …')
    # Hauttexturen (hell, mittel, dunkel) – das Spiel nimmt die passende und färbt nach
    for key, rel in (('skin_light', 'skins/young_caucasian_male/young_lightskinned_male_diffuse.png'),
                     ('skin_medium', 'skins/young_asian_male/young_lightskinned_male_diffuse3.png'),
                     ('skin_dark', 'skins/young_african_male/young_darkskinned_male_diffuse.png')):
        TEX[key] = _tex_rgb(_os.path.join(MHSYS, rel))
    for kind, names in (('hair', sorted(_os.listdir(_os.path.join(MHSYS, 'hair')))),
                        ('eyebrows', ['eyebrow001']), ('eyelashes', ['eyelashes01'])):
        for n in names:
            folder = _os.path.join(MHSYS, kind, n)
            if not _os.path.isfile(_os.path.join(folder, n + '.mhclo')):
                continue
            part, tex = fit_proxy(folder)
            tag = {'hair': 'hair_mh' + n + '_cards', 'eyebrows': 'eyebrows', 'eyelashes': 'eyelashes'}[kind]
            if kind == 'hair':
                # Abstand von der Kopfhaut → wie stark die Ecke nachschwingt, und welcher Haar-Knochen
                from scipy.spatial import cKDTree as _KD
                _kd = _KD(V[_hv])
                dist, ii = _kd.query(part['pos'])
                part['hair_t'] = np.clip((dist - 0.012) / 0.18, 0, 1).astype(np.float32)
                part['hair_bone'] = np.array([_bone_of(V[_hv][k]) for k in ii], np.int32)
                part['swing'] = MH_SWING.get(n, 0.3)
            part['name'] = tag
            part['tex'] = 'tex_' + tag
            TEX['tex_' + tag] = _tex_gray(tex, 1024 if kind == 'hair' else 256)
            PROXY_PARTS.append(part)
            print(f'  {tag}: {len(part["pos"])} Ecken')

    # Augen: MakeHuman-Augäpfel mit Foto-Iris (braun), sehr glatt → Glanzlicht
    _ef = _os.path.join(MHSYS, 'eyes', 'low-poly')
    if _os.path.isfile(_os.path.join(_ef, 'low-poly.mhclo')):
        part, _ = fit_proxy(_ef)
        part['name'] = 'eyes_mh'
        part['tex'] = 'tex_eyes_mh'
        TEX['tex_eyes_mh'] = _tex_rgb(_os.path.join(MHSYS, 'eyes', 'materials', 'brown_eye.png'), 512)
        PROXY_PARTS.append(part)
        print(f'  eyes_mh: {len(part["pos"])} Ecken')

    # Fußballschuh: MakeHuman-Sportschuh (weiß mit Streifen) – das Spiel färbt ihn in der Schuhfarbe
    _sf = _os.path.join(MHSYS, 'clothes', 'shoes05')
    if _os.path.isfile(_os.path.join(_sf, 'shoes05.mhclo')):
        part, tex = fit_proxy(_sf)
        part['name'] = 'boots'
        part['tex'] = 'tex_boots'
        # nur der Schuh – der hohe Socken-Teil des Modells fällt weg (unsere Stutzen gehen hinein)
        _tri = part['idx'].reshape(-1, 3)
        _tri = _tri[part['pos'][_tri][:, :, 1].mean(axis=1) < 0.125]
        part['idx'] = _tri.reshape(-1).astype(np.uint32)
        _im = np.asarray(_PI.open(tex).convert('L').resize((1024, 1024), _PI.LANCZOS), float)
        _im = np.clip(_im / max(np.percentile(_im, 90), 1) * 235, 0, 255)
        TEX['tex_boots'] = _png(np.stack([_im] * 3, axis=-1))
        PROXY_PARTS.append(part)
        print(f'  boots: {len(part["pos"])} Ecken (shoes05)')

    # abgeleitete Frisuren (aus den MakeHuman-Frisuren umgeformt)
    from scipy.spatial import cKDTree as _KD
    _kd = _KD(V[_hv])
    _byname = {p_['name']: p_ for p_ in PROXY_PARTS}

    def _derive(src, tag, k=1.0, keep=None, lift=0.0, swing=0.15):
        q = {kk: (vv.copy() if isinstance(vv, np.ndarray) else vv) for kk, vv in _byname[src].items()}
        q['morph'] = dict(q['morph'])
        dist, ii = _kd.query(q['pos'])
        sp = V[_hv][ii]
        d = q['pos'] - sp
        n = d / (np.linalg.norm(d, axis=1, keepdims=True) + 1e-9)
        q['pos'] = (sp + d * k + n * lift).astype(np.float32)
        if keep is not None:
            tri = q['idx'].reshape(-1, 3)
            ok = keep(q['pos'][tri].mean(axis=1))
            q['idx'] = tri[ok].reshape(-1).astype(np.uint32)
        dist, ii = _kd.query(q['pos'])
        q['hair_t'] = np.clip((dist - 0.012) / 0.18, 0, 1).astype(np.float32)
        q['swing'] = swing
        q['name'] = tag
        PROXY_PARTS.append(q)
        print(f'  {tag}: aus {src}')

    if 'hair_mhshort01_cards' in _byname and 'hair_mhafro01_cards' in _byname:
        # kurz geschoren: Kurzhaar ganz an den Kopf gedrückt
        # Irokese: Seiten geschoren, in der Mitte ein hoher Kamm
        _keep = lambda c: (np.abs(c[:, 0] - _HC[0]) < 0.03) & (c[:, 1] > _HC[1] - 0.02)
        _derive('hair_mhshort01_cards', 'hair_mhmohawk_cards', k=2.4, keep=_keep, swing=0.3)
        _derive('hair_mhshort02_cards', '_crest2', k=2.0, keep=_keep, swing=0.3)
        _a, _b = PROXY_PARTS[-2], PROXY_PARTS.pop()
        _n0 = len(_a['pos'])
        for _k in ('pos', 'nrm', 'uv', 'color', 'vi', 'hair_t', 'hair_bone'):
            _a[_k] = np.concatenate([_a[_k], _b[_k]])
        _a['morph'] = {mk: np.concatenate([_a['morph'][mk], _b['morph'][mk]]) for mk in _a['morph']}
        _a['idx'] = np.concatenate([_a['idx'], _b['idx'] + _n0]).astype(np.uint32)
        # großer Afro
        _derive('hair_mhafro01_cards', 'hair_mhafrobig_cards', k=1.5, swing=0.15)
        # zweite Lage innen, damit der große Afro dicht bleibt
        _a, _b = PROXY_PARTS[-1], _byname['hair_mhafro01_cards']
        _n0 = len(_a['pos'])
        for _k in ('pos', 'nrm', 'uv', 'color', 'vi', 'hair_t', 'hair_bone'):
            _a[_k] = np.concatenate([_a[_k], _b[_k]])
        _a['morph'] = {mk: np.concatenate([_a['morph'][mk], _b['morph'][mk]]) for mk in _a['morph']}
        _a['idx'] = np.concatenate([_a['idx'], _b['idx'] + _n0]).astype(np.uint32)
        for t_, s_ in (('hair_mhmohawk_cards', 'hair_mhshort01_cards'),
                       ('hair_mhafrobig_cards', 'hair_mhafro01_cards')):
            TEX['tex_' + t_] = TEX['tex_' + s_]
        for q in PROXY_PARTS:
            if q['name'].startswith('hair_'):
                q['tex'] = 'tex_' + q['name']
else:
    print('MakeHuman-Zubehör fehlt (.assets-src/mhsys) – fetch_sources.sh ausführen')
