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


def gf_mirror(tracks, meta):
    """Spiegeln wie GF (Animation::Mirror): links/rechts tauschen, Wurzel x → -x,
    Drehungen an der YZ-Ebene spiegeln (Quaternion y, z negieren), Ball-/Stoßrichtungen x → -x."""
    out = {}
    for n, keys in tracks.items():
        m_ = 'right' + n[4:] if n.startswith('left') else ('left' + n[5:] if n.startswith('right') else n)
        if n == 'player':
            out[m_] = [(fr, [-v[0], v[1], v[2]]) for fr, v in keys]
        else:
            out[m_] = [(fr, [v[0], -v[1], -v[2], v[3]]) for fr, v in keys]
    meta = dict(meta)
    if 'touch' in meta:
        tf, bx, by, bz = meta['touch']
        meta['touch'] = (tf, -bx, by, bz)
    for key in ('balldirection', 'incomingballdirection', 'bumpdirection'):
        if key in meta:
            v = [float(x) for x in meta[key].split(',')]
            v[0] = -v[0]
            meta[key] = ','.join(str(x) for x in v)
    for key in ('touchfoot', 'forcedfoot'):
        if key in meta:
            meta[key] = {'left': 'right', 'right': 'left'}.get(meta[key], meta[key])
    return out, meta


def gf_load(path, mirror=False):
    tracks, meta = gf_load_raw(path)
    if mirror:
        tracks, meta = gf_mirror(tracks, meta)
    return tracks, meta


def gf_load_raw(path):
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


def gf_retarget(path, mirror=False):
    tracks, meta = gf_load(path, mirror)
    return gf_retarget_tracks(tracks, meta)


def gf_retarget_tracks(tracks, meta):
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
    # Startausrichtung exakt wie GF (Körper im ersten Bild), Verlauf geglättet (ohne Hüftpendeln)
    # an den Enden ungeglättet (Anschluss an die nächste Bewegung stimmt genau), dazwischen geglättet
    n_ = len(raw_yaw)
    wgt = np.array([min(1.0, i / k, (n_ - 1 - i) / k) for i in range(n_)])
    ys = raw_yaw * (1 - wgt) + ys * wgt
    yaw0 = raw_yaw[0]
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
    # wie GF: Tempo/Richtung aus den ersten bzw. letzten beiden Schlüsselbildern der Wurzel
    pk = tracks.get('player', [])
    if len(pk) >= 2:
        def kv(k0, k1):
            (f0, p0), (f1, p1) = k0, k1
            m_ = (np.array(p1[:2]) - np.array(p0[:2])) / max(1, f1 - f0) * GF_FPS
            r_ = rr @ np.array([m_[0], m_[1], 0.0])
            return np.array([-r_[1], r_[0]])
        vin = kv(pk[0], pk[1])
        vout = kv(pk[-2], pk[-1])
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


# ----------------------------------------------------------------------------- Laufbewegungen erzeugen
# Wie GF (AnimCollection::GenerateAutoAnims): aus 10 Vorlagen (Stand, Dribbeln/Traben/Sprint mit
# verschiedenen Körperwinkeln) wird jeder erlaubte Übergang Vorlage A → Vorlage B in 9 Richtungen
# erzeugt (0,25 s). Das ist das eigentliche Laufen in GF: jede Tempo-/Richtungsänderung hat eine
# passende Bewegung, die genau beim aktuellen Tempo und Körperwinkel beginnt.

def q_mul(a, b_):
    ax, ay, az, aw = a
    bx, by, bz, bw = b_
    return np.array([aw * bx + ax * bw + ay * bz - az * by,
                     aw * by - ax * bz + ay * bw + az * bx,
                     aw * bz + ax * by - ay * bx + az * bw,
                     aw * bw - ax * bx - ay * by - az * bz])


def q_axis(angle, axis):
    s_ = math.sin(angle / 2)
    return np.array([axis[0] * s_, axis[1] * s_, axis[2] * s_, math.cos(angle / 2)])


def q_yaw(q):
    x, y, z, w = q
    return math.atan2(2 * (w * z + x * y), 1 - 2 * (y * y + z * z))


def gf_ranged(v):
    if v < 1.8:
        return 0.0
    if v < 4.2:
        return 3.5
    if v < 6.0:
        return 5.0
    return 7.0


def gf_vel_id(v):
    return {0.0: 0, 3.5: 1, 5.0: 2, 7.0: 3}[gf_ranged(v)]


def gf_tpl_info(tracks):
    pk = tracks['player']
    (f0, p0), (f1, p1) = pk[0], pk[1]
    (g0, q0), (g1, q1) = pk[-2], pk[-1]
    inm = (np.array(p1[:2]) - np.array(p0[:2])) / max(1, f1 - f0) * 100
    outm = (np.array(q1[:2]) - np.array(q0[:2])) / max(1, g1 - g0) * 100
    bk = tracks['body']
    return {
        'in_move': inm, 'out_move': outm,
        'in_vel': gf_ranged(np.linalg.norm(inm)), 'out_vel': gf_ranged(np.linalg.norm(outm)),
        'in_body': q_yaw(bk[0][1]), 'out_body': q_yaw(bk[-1][1]),
    }


def gf_curve(x, bias):
    # GF curve(): linear → Sinus-S (Änderung in der Mitte der Bewegung)
    return (math.sin((x - 0.5) * math.pi) * 0.5 + 0.5) * bias + x * (1 - bias)


def gf_autogen(tpl_dir):
    files = sorted(glob.glob(os.path.join(tpl_dir, '*.anim')))
    tpls = []
    for f in files:
        tr, _ = gf_load_raw(f)
        tpls.append((os.path.basename(f)[:-5], tr, gf_tpl_info(tr)))
    angles = [0.0, 0.25, -0.25, 0.5, -0.5, 0.75, -0.75, 0.99, -0.99]
    frame_count, margin, lean = 25, 0.01, 0.001
    out = []
    for n1, tr1, i1 in tpls:
        for n2, tr2, i2 in tpls:
            for ai, af in enumerate(angles):
                angle = af * math.pi
                vi, vo = gf_vel_id(i1['in_vel']), gf_vel_id(i2['out_vel'])
                legal = True
                if vo - vi > 1:
                    legal = False
                dot = math.cos(angle)
                if round(vo * dot - vi) < -3:
                    legal = False
                if vi == 3 and vo == 1 and (abs(i2['out_body']) > 0.25 * math.pi + margin or abs(angle) > 0.25 * math.pi + margin):
                    legal = False
                if vi > 0 and vo > 0 and abs(angle) > 0.5 * math.pi + margin:
                    legal = False
                if vi + vo > 4 and abs(angle) > 0.25 * math.pi + margin:
                    legal = False
                bdelta = (i2['out_body'] - i1['in_body'] + math.pi) % (2 * math.pi) - math.pi
                if abs(angle + bdelta) > math.pi + margin:
                    legal = False
                if not legal:
                    continue
                c_, s_ = math.cos(angle), math.sin(angle)
                outm = np.array([i2['out_move'][0] * c_ - i2['out_move'][1] * s_, i2['out_move'][0] * s_ + i2['out_move'][1] * c_])
                inm = i1['in_move']
                change = (outm - inm) * (100.0 / frame_count)
                avg = min(1.0, max(0.0, (vi + vo) / 6.0))
                gen = {}
                for node in tr1:
                    if node not in tr2:
                        continue
                    frames = sorted(set([k[0] for k in tr1[node]] + [k[0] for k in tr2[node]] + ([1, 23] + list(range(2, frame_count - 2, 4)) if node == 'player' else [])))
                    keys = []
                    cum = np.zeros(2)
                    prev = 0
                    for fr in frames:
                        quat = node != 'player'
                        a_ = gf_sample(tr1[node], fr, quat)
                        b_ = gf_sample(tr2[node], fr, quat)
                        ob = min(max(fr - 1.0, 0.0), frame_count - 3.0) / (frame_count - 3.0)
                        bias = ob ** (0.3 + 0.4 * avg + 0.3 * min(1.0, np.linalg.norm(change) / 20.0))
                        bias = gf_curve(bias, 0.7)
                        if node == 'player':
                            cum = cum + inm * ((fr - prev) * 0.01) * (1 - bias) + outm * ((fr - prev) * 0.01) * bias
                            h = a_[2] * (1 - bias) + b_[2] * bias
                            keys.append((fr, [cum[0], cum[1], h]))
                        else:
                            q = slerp(a_, b_, bias)
                            if node == 'body':
                                q = q_mul(q_axis(angle * (bias * 0.7 + ob * 0.3), (0, 0, 1)), q)
                                mv = inm * (1 - bias) + outm * bias
                                ch = change * (0.5 + 0.5 * np.linalg.norm(mv) / 8.0)
                                cl = np.linalg.norm(ch)
                                if cl > 1e-6:
                                    ang2 = math.atan2(ch[1], ch[0])
                                    ax_ = (-math.sin(ang2), math.cos(ang2), 0.0)  # (0,1,0) um ang2 gedreht
                                    q = q_mul(q_axis(cl * lean * (0.5 + 0.5 * math.sin(ob * math.pi)), ax_), q)
                            keys.append((fr, list(q)))
                        prev = fr
                    gen[node] = keys
                name = f"auto/v{vi}b{round(math.degrees(i1['in_body']))}_v{vo}b{round(math.degrees(i2['out_body']))}a{round(af * 180)}_{n1}_{n2}"
                out.append((name, gen))
    return out


GF_INFO = {}
if os.path.isdir(GF):
    print('Gameplay-Football-Bewegungen …')
    files = sorted(glob.glob(os.path.join(GF, '**', '*.anim'), recursive=True))
    skip = ('templates',)  # Vorlagen: siehe gf_autogen
    for f in files:
        rel_ = os.path.relpath(f, GF)[:-5]
        if rel_.split(os.sep)[0] in skip:
            continue
        # jede Bewegung auch gespiegelt (wie GF) – sonst fehlen die Varianten zur anderen Seite
        for mirror in (False, True):
            try:
                rots, hips, info = gf_retarget(f, mirror)
            except Exception as e:  # einzelne kaputte Dateien überspringen
                print('  übersprungen', rel_, e)
                continue
            name = 'gf/' + rel_.replace(os.sep, '/') + ('_mirror' if mirror else '')
            info['cat'] = rel_.split(os.sep)[0]
            gf_parts = rel_.split(os.sep)
            info['vel'] = next((x for x in gf_parts if x in ('idle', 'walk', 'dribble', 'sprint')), 'idle')
            ANIMS[name] = (rots, hips, GF_DT_OUT, False)
            GF_INFO[name] = info
    tpl_dir = os.path.join(GF, 'templates')
    if os.path.isdir(tpl_dir):
        gen = gf_autogen(tpl_dir)
        seen = set()
        for nm_, tr in gen:
            for mirror in (False, True):
                tr2, meta2 = (gf_mirror(tr, {}) if mirror else (tr, {}))
                try:
                    rots, hips, info = gf_retarget_tracks(tr2, meta2)
                except Exception as e:
                    print('  übersprungen', nm_, e)
                    continue
                name = 'gf/movement/' + nm_ + ('_mirror' if mirror else '')
                # gleiche Bewegung aus gleichwertigen Vorlagen nur einmal
                sig = (round(info['vin'][0], 1), round(info['vin'][1], 1), round(info['vout'][0], 1), round(info['vout'][1], 1), round(info['yaw'][-1], 1))
                if sig in seen:
                    continue
                seen.add(sig)
                info['type'] = 'movement'
                info['cat'] = 'movement'
                info['auto'] = True
                v_in = float(np.hypot(*info['vin']))
                info['vel'] = 'idle' if v_in < 1.8 else ('dribble' if v_in < 4.2 else ('walk' if v_in < 6.0 else 'sprint'))
                ANIMS[name] = (rots, hips, GF_DT_OUT, False)
                GF_INFO[name] = info
        print(f'  {len(seen)} Laufbewegungen aus Vorlagen erzeugt')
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
