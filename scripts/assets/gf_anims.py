# Bewegungen aus Gameplay Football (gemeinfrei, „Unlicense“; Teil von Google Research Football)
# auf unser Mixamo-Skelett übertragen. Wird von build_players.py mit exec() eingebunden und
# nutzt dessen Skelett (order, HEAD, TAIL, PARENT, MH_DIR, rot_between, mat_to_quat, b, ANIMS …).
#
# GF-Skelett: Z oben, Blick nach -Y, links = +X. 13 Gelenke (body, middle, neck, Schultern,
# Ellbogen, Oberschenkel, Knie, Knöchel) + „player“ (Wurzel, nur Position). Bilder mit 100 Hz.
# Jede Bewegung bringt mit: Wurzelbahn (Laufweg), Körperdrehung, Ballkontakt (Bild + Ballposition),
# Ballrichtung danach, erwartete Ballrichtung davor, Typ (movement, ballcontrol, trap, shortpass …).
#
# Ausgabe: Animationen „gf/<pfad>“ im player.glb (ohne Laufweg und ohne Gesamtdrehung – die macht
# die Simulation) und game/src/sim/anims.json mit allen Daten für die Simulation.

GF = os.path.join(SRC, 'gf', 'third_party', 'gfootball_engine', 'data', 'media', 'animations')
GF_FPS = 100.0
GF_DT_OUT = 0.04  # 25 Bilder/s im glb

# Ruhelage (alle Drehungen = Einheit): Gelenkposition relativ zum Elternteil
GF_SKEL = {
    'body': (None, (0, 0, 0.96)),
    'middle': ('body', (0, 0, 0.15)),
    'neck': ('middle', (0, -0.03, 0.5)),
    'left_shoulder': ('middle', (0.16, -0.01, 0.48)),
    'left_elbow': ('left_shoulder', (-0.01, 0.0, -0.33)),
    'right_shoulder': ('middle', (-0.16, -0.01, 0.48)),
    'right_elbow': ('right_shoulder', (0.01, 0.0, -0.33)),
    'left_thigh': ('body', (0.087, 0, -0.01)),
    'left_knee': ('left_thigh', (0, 0, -0.42)),
    'left_ankle': ('left_knee', (0, -0.04, -0.44)),
    'right_thigh': ('body', (-0.087, 0, -0.01)),
    'right_knee': ('right_thigh', (0, 0, -0.42)),
    'right_ankle': ('right_knee', (0, -0.04, -0.44)),
}
GF_ORDER = list(GF_SKEL)
# Knochenrichtung in Ruhe (zum Kind bzw. entlang des Glieds)
GF_DIR = {
    'body': (0, 0, 1), 'middle': (0, -0.03, 0.5), 'neck': (0, 0, 1),
    'left_shoulder': (-0.01, 0, -0.33), 'right_shoulder': (0.01, 0, -0.33),
    'left_elbow': (0, 0, -1), 'right_elbow': (0, 0, -1),
    'left_thigh': (0, 0, -0.42), 'right_thigh': (0, 0, -0.42),
    'left_knee': (0, -0.04, -0.44), 'right_knee': (0, -0.04, -0.44),
}
GF_MAP = {
    'Hips': 'body', 'Spine': 'middle', 'Spine1': 'middle', 'Spine2': 'middle', 'Neck': 'neck', 'Head': 'neck',
    'LeftArm': 'left_shoulder', 'LeftForeArm': 'left_elbow', 'RightArm': 'right_shoulder', 'RightForeArm': 'right_elbow',
    'LeftUpLeg': 'left_thigh', 'LeftLeg': 'left_knee', 'LeftFoot': 'left_ankle',
    'RightUpLeg': 'right_thigh', 'RightLeg': 'right_knee', 'RightFoot': 'right_ankle',
}
# GF (Z oben, vorn -Y, links +X) → Modell (Y oben, vorn +Z, links +X)
GC = np.array([[1.0, 0, 0], [0, 0, 1.0], [0, -1.0, 0]])


def q_to_m(q):
    x, y, z, w = q
    return np.array([
        [1 - 2 * (y * y + z * z), 2 * (x * y - z * w), 2 * (x * z + y * w)],
        [2 * (x * y + z * w), 1 - 2 * (x * x + z * z), 2 * (y * z - x * w)],
        [2 * (x * z - y * w), 2 * (y * z + x * w), 1 - 2 * (x * x + y * y)],
    ])


def slerp(a, b_, t):
    a = np.array(a)
    b_ = np.array(b_)
    d = np.dot(a, b_)
    if d < 0:
        b_, d = -b_, -d
    if d > 0.9995:
        r = a + (b_ - a) * t
        return r / np.linalg.norm(r)
    th = math.acos(min(1.0, d))
    return (math.sin((1 - t) * th) * a + math.sin(t * th) * b_) / math.sin(th)


def gf_load(path):
    tracks, meta = {}, {}
    txt = open(path).read()
    body_txt = txt.split('<', 1)[0]
    for line in body_txt.strip().split('\n'):
        f = [x.strip() for x in line.strip().split(',') if x.strip()]
        if not f:
            continue
        name = f[0]
        if name == 'extension':
            if f[1] == 'football':
                meta['touch'] = (int(f[2]), float(f[3]), float(f[4]), float(f[5]))
            continue
        keys = []
        step = 4 if name == 'player' else 5
        for k in range(1, len(f), step):
            fr = int(f[k])
            vals = [float(v) for v in f[k + 1:k + step]]
            keys.append((fr, vals))
        tracks[name] = keys
    for m_ in re.finditer(r'<([a-z_]+)>\s*([^<]*?)\s*</\1>', txt):
        meta[m_.group(1)] = m_.group(2).strip()
    return tracks, meta


def gf_sample(keys, fr, quat):
    if fr <= keys[0][0]:
        return np.array(keys[0][1])
    for (f0, v0), (f1, v1) in zip(keys, keys[1:]):
        if f0 <= fr <= f1:
            t = (fr - f0) / max(1, f1 - f0)
            if quat:
                return slerp(v0, v1, t)
            return np.array(v0) + (np.array(v1) - np.array(v0)) * t
    return np.array(keys[-1][1])


def gf_world(tracks, fr):
    """Weltdrehung/-position je GF-Gelenk (GF-Koordinaten) + Wurzelposition."""
    root = gf_sample(tracks['player'], fr, False) if 'player' in tracks else np.zeros(3)
    R, P = {}, {}
    for n in GF_ORDER:
        par, off = GF_SKEL[n]
        q = gf_sample(tracks[n], fr, True) if n in tracks else np.array([0, 0, 0, 1.0])
        lr = q_to_m(q)
        if par is None:
            R[n] = lr
            P[n] = root + np.array(off)
        else:
            R[n] = R[par] @ lr
            P[n] = P[par] + R[par] @ np.array(off)
    return R, P, root


def yaw_of(Rb):
    f = Rb @ np.array([0, -1.0, 0])  # Blick des Beckens
    return math.atan2(f[0], -f[1])  # 0 = -Y; positiv = nach links (+X)


def rotz(a):
    c, s_ = math.cos(a), math.sin(a)
    return np.array([[c, -s_, 0], [s_, c, 0], [0, 0, 1.0]])


# Ausrichtung MakeHuman-Ruhe → GF-Ruhe (in Modellkoordinaten)
GF_Q = {}
for mh, gfn in GF_MAP.items():
    bi = b(mh)
    if gfn.endswith('ankle'):
        GF_Q[bi] = np.eye(3)  # Fuß: Ruhe = Ruhe (GF-Fuß flach, MH-Fuß schräg)
    else:
        GF_Q[bi] = rot_between(MH_DIR[bi], GC @ np.array(GF_DIR[gfn], dtype=float))
GF_HIP = 0.96
NOFINGER = [bi for bi, n in enumerate(order) if 'Hand' not in n.split(':')[1] or n.split(':')[1] in ('LeftHand', 'RightHand')]


def gf_retarget(path):
    tracks, meta = gf_load(path)
    last = max(k[-1][0] for k in tracks.values())
    frames = np.arange(0, last + 1e-6, GF_DT_OUT * GF_FPS)
    if frames[-1] < last:
        frames = np.append(frames, last)
    # Körperdrehung (geglättet) und Wurzelweg
    raw_yaw, roots, hipz = [], [], []
    for fr in frames:
        R, P, root = gf_world(tracks, fr)
        raw_yaw.append(yaw_of(R['body']))
        roots.append(root[:2].copy())
        hipz.append(root[2])
    raw_yaw = np.unwrap(np.array(raw_yaw))
    k = 3
    ys = np.array([raw_yaw[max(0, i - k):i + k + 1].mean() for i in range(len(raw_yaw))])
    yaw0 = ys[0]
    yaw = ys - yaw0
    rots = np.zeros((len(frames), NB, 4))
    rots[..., 3] = 1
    hips = np.zeros((len(frames), 3))
    for i, fr in enumerate(frames):
        R, P, root = gf_world(tracks, fr)
        Gz = rotz(-(yaw0 + yaw[i]))  # Gesamtdrehung entfernen (macht die Simulation)
        Wm = [None] * NB
        for bi, n in enumerate(order):
            short = n.split(':')[1]
            gfn = GF_MAP.get(short)
            if gfn is not None:
                D = GC @ (Gz @ R[gfn]) @ GC.T
                Wm[bi] = D @ GF_Q[bi]
            else:
                Wm[bi] = (Wm[PARENT[bi]] if PARENT[bi] >= 0 else np.eye(3)) @ CURL[bi]
        for bi in range(NB):
            pw = Wm[PARENT[bi]] if PARENT[bi] >= 0 else np.eye(3)
            rots[i, bi] = mat_to_quat(pw.T @ Wm[bi])
        hips[i] = [0.0, HIP_H * (GF_HIP + hipz[i]) / GF_HIP, 0.0]
    # Laufweg im Start-Blickrahmen: vorn / links (m), Drehung (rad, + = links)
    rr = rotz(-yaw0)
    rel = np.array([rr @ np.array([r[0], r[1], 0.0]) for r in roots])
    fwd = -rel[:, 1]
    left = rel[:, 0]
    dur = float(last / GF_FPS)

    def vel(a, b_):
        fa, fb = int(round(a)), int(round(b_))
        d = np.array([fwd[fb] - fwd[fa], left[fb] - left[fa]])
        return d / max(1e-6, (fb - fa) * GF_DT_OUT)
    n = len(frames)
    w = max(1, min(3, n // 4))
    vin = vel(0, w)
    vout = vel(n - 1 - w, n - 1)
    info = {
        'dur': round(dur, 3),
        'fwd': [round(float(x), 3) for x in fwd],
        'left': [round(float(x), 3) for x in left],
        'yaw': [round(float(x), 3) for x in yaw],
        'vin': [round(float(x), 2) for x in vin],
        'vout': [round(float(x), 2) for x in vout],
        'type': meta.get('type', 'movement'),
    }
    if 'touch' in meta:
        tf, bx, by, bz = meta['touch']
        p = rr @ np.array([bx, by, 0.0])
        info['touch_t'] = round(tf / GF_FPS, 3)
        info['ball'] = [round(float(-p[1]), 3), round(float(p[0]), 3), round(bz, 3)]  # vorn, links, Höhe
    for key in ('balldirection', 'incomingballdirection'):
        if key in meta:
            v = [float(x) for x in meta[key].split(',')]
            p = rr @ np.array([v[0], v[1], 0.0])
            info['ballout' if key == 'balldirection' else 'ballin'] = [round(float(-p[1]), 3), round(float(p[0]), 3), round(v[2], 3)]
    for key in ('touch_maxpowerfactor', 'touch_difficultyfactor', 'incomingballdirection_maxdeviation', 'outgoingballdirection_maxdeviation'):
        if key in meta:
            info[key] = float(meta[key])
    for key in ('outgoing_special_state', 'incoming_special_state', 'triptype', 'lastditch', 'touchfoot', 'forcedfoot'):
        if key in meta:
            info[key] = meta[key]
    if 'bumpdirection' in meta:
        v = [float(x) for x in meta['bumpdirection'].split(',')]
        p = rr @ np.array([v[0], v[1], 0.0])
        info['bump'] = [round(float(-p[1]), 3), round(float(p[0]), 3)]
    return rots, hips, info


GF_INFO = {}
if os.path.isdir(GF):
    print('Gameplay-Football-Bewegungen …')
    files = sorted(glob.glob(os.path.join(GF, '**', '*.anim'), recursive=True))
    skip = ('templates',)
    for f in files:
        rel_ = os.path.relpath(f, GF)[:-5]
        if rel_.split(os.sep)[0] in skip:
            continue
        try:
            rots, hips, info = gf_retarget(f)
        except Exception as e:  # einzelne kaputte Dateien überspringen
            print('  übersprungen', rel_, e)
            continue
        name = 'gf/' + rel_.replace(os.sep, '/')
        info['cat'] = rel_.split(os.sep)[0]
        gf_parts = rel_.split(os.sep)
        info['vel'] = next((x for x in gf_parts if x in ('idle', 'walk', 'dribble', 'sprint')), 'idle')
        ANIMS[name] = (rots, hips, GF_DT_OUT, False)
        GF_INFO[name] = info
    print(f'  {len(GF_INFO)} Bewegungen übertragen')
    with open(os.path.join(ROOT, 'game', 'src', 'sim', 'anims.json'), 'w') as fh:
        json.dump(GF_INFO, fh, separators=(',', ':'))
else:
    print('Hinweis: Gameplay-Football-Bewegungen fehlen (fetch_sources.sh)')

if os.environ.get('GF_DEBUG'):
    dbg = {}
    for nm in os.environ['GF_DEBUG'].split(','):
        if nm in ANIMS:
            dbg[nm.replace('/', '_')] = ANIMS[nm][0]
            dbg[nm.replace('/', '_') + '_hips'] = ANIMS[nm][1]
    np.savez('/tmp/gf_debug.npz', HEAD=HEAD, PARENT=np.array(PARENT), names=np.array(order), **dbg)
    print('Debug gespeichert')
