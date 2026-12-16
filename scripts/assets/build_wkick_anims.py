#!/usr/bin/env python3
"""Eigene Bewegungen im GF-Format (.anim), die in dieselbe Bewegungssammlung kommen wie die
GF-Bewegungen und über dieselbe Auswahl aufgerufen werden.

Gehen (unter Dribbeltempo, ~1,5 m/s): GF kennt unter 1,8 m/s nur Stehen. Die Geh-Aufnahme
(CMU Motion Capture, schon auf das GF-Skelett übertragen in web/assets/players/player.glb,
Clip „walk“) wird hier in GF-Schritte zerlegt:
  - ein Schritt = halber Gehzyklus (0,5 s), Auftritt rechts; GF spiegelt ihn selbst für links
  - geradeaus, mit Richtungsänderung (±45/90/135/180° über den Schritt), Anlaufen, Anhalten
  - Laufweg (Knoten „player“) mit echtem Tempo, damit die Engine Tempo/Richtung daraus liest
  - Kennzeichen <wkick_walk>1</wkick_walk>: die Auswahl nimmt sie nur für Gehtempo

Aufruf: python3 scripts/assets/build_wkick_anims.py
Das Spiel packt die Dateien beim Bauen (game/build.rs).
"""
import json
import os
import struct
import sys

import numpy as np

ROOT = os.path.join(os.path.dirname(os.path.abspath(__file__)), '..', '..')
GLB = os.path.join(ROOT, 'web', 'assets', 'players', 'player.glb')
OUT = os.path.join(ROOT, 'game', 'data', 'wkick', 'animations', 'movement', 'walk')

J = [('Hips', 'body'), ('Spine', 'middle'), ('Head', 'neck'), ('LeftArm', 'left_shoulder'), ('LeftForeArm', 'left_elbow'),
     ('RightArm', 'right_shoulder'), ('RightForeArm', 'right_elbow'), ('LeftUpLeg', 'left_thigh'), ('LeftLeg', 'left_knee'),
     ('LeftFoot', 'left_ankle'), ('RightUpLeg', 'right_thigh'), ('RightLeg', 'right_knee'), ('RightFoot', 'right_ankle')]
# player.object: Eltern und Lage (GF-Koordinaten)
SKEL = {
    'body': (None, (0, 0, 0.96)), 'middle': ('body', (0, 0, 0.15)), 'neck': ('middle', (0, -0.03, 0.5)),
    'left_shoulder': ('middle', (0.16, -0.01, 0.48)), 'right_shoulder': ('middle', (-0.16, -0.01, 0.48)),
    'left_elbow': ('left_shoulder', (-0.01, 0, -0.33)), 'right_elbow': ('right_shoulder', (0.01, 0, -0.33)),
    'left_thigh': ('body', (0.087, 0, -0.01)), 'right_thigh': ('body', (-0.087, 0, -0.01)),
    'left_knee': ('left_thigh', (0, 0, -0.42)), 'right_knee': ('right_thigh', (0, 0, -0.42)),
    'left_ankle': ('left_knee', (0, -0.04, -0.44)), 'right_ankle': ('right_knee', (0, -0.04, -0.44)),
}
GC = np.array([[1.0, 0, 0], [0, 0, 1.0], [0, -1.0, 0]])


def glb_clip(name):
    f = open(GLB, 'rb').read()
    L = struct.unpack('<I', f[12:16])[0]
    js = json.loads(f[20:20 + L])
    B = f[20 + L + 8:]

    def acc(i):
        a = js['accessors'][i]
        v = js['bufferViews'][a['bufferView']]
        n = {'SCALAR': 1, 'VEC3': 3, 'VEC4': 4}[a['type']]
        off = v.get('byteOffset', 0) + a.get('byteOffset', 0)
        return np.frombuffer(B, dtype=np.float32, count=a['count'] * n, offset=off).reshape(a['count'], n).astype(float)
    an = [a for a in js['animations'] if a['name'] == name][0]
    out = {}
    for ch in an['channels']:
        s = an['samplers'][ch['sampler']]
        out[(js['nodes'][ch['target']['node']]['name'], ch['target']['path'])] = (acc(s['input'])[:, 0], acc(s['output']))
    return out


def q2m(q):
    x, y, z, w = q
    return np.array([[1 - 2 * (y * y + z * z), 2 * (x * y - z * w), 2 * (x * z + y * w)],
                     [2 * (x * y + z * w), 1 - 2 * (x * x + z * z), 2 * (y * z - x * w)],
                     [2 * (x * z - y * w), 2 * (y * z + x * w), 1 - 2 * (x * x + y * y)]])


def m2q(m):
    t = np.trace(m)
    if t > 0:
        s = np.sqrt(t + 1.0) * 2
        q = [(m[2, 1] - m[1, 2]) / s, (m[0, 2] - m[2, 0]) / s, (m[1, 0] - m[0, 1]) / s, 0.25 * s]
    elif m[0, 0] > m[1, 1] and m[0, 0] > m[2, 2]:
        s = np.sqrt(1.0 + m[0, 0] - m[1, 1] - m[2, 2]) * 2
        q = [0.25 * s, (m[0, 1] + m[1, 0]) / s, (m[0, 2] + m[2, 0]) / s, (m[2, 1] - m[1, 2]) / s]
    elif m[1, 1] > m[2, 2]:
        s = np.sqrt(1.0 + m[1, 1] - m[0, 0] - m[2, 2]) * 2
        q = [(m[0, 1] + m[1, 0]) / s, 0.25 * s, (m[1, 2] + m[2, 1]) / s, (m[0, 2] - m[2, 0]) / s]
    else:
        s = np.sqrt(1.0 + m[2, 2] - m[0, 0] - m[1, 1]) * 2
        q = [(m[0, 2] + m[2, 0]) / s, (m[1, 2] + m[2, 1]) / s, 0.25 * s, (m[1, 0] - m[0, 1]) / s]
    q = np.array(q)
    return q / np.linalg.norm(q)


def rotz(a):
    c, s = np.cos(a), np.sin(a)
    return np.array([[c, -s, 0], [s, c, 0], [0, 0, 1.0]])


def sample(clip, t):
    """Lage zur Zeit t (Schleife): lokale GF-Drehungen (Matrizen) und Hüftverschiebung (GF)"""
    rots = {}
    for gl, gf in J:
        ts, v = clip[(gl, 'rotation')]
        dur = ts[-1]
        tt = t % dur
        k = min(np.searchsorted(ts, tt, side='right') - 1, len(ts) - 2)
        a = (tt - ts[k]) / max(1e-6, ts[k + 1] - ts[k])
        q0, q1 = v[k], v[k + 1]
        if np.dot(q0, q1) < 0:
            q1 = -q1
        q = q0 * (1 - a) + q1 * a
        q /= np.linalg.norm(q)
        rots[gf] = GC.T @ q2m(q) @ GC
    ts, v = clip[('Hips', 'translation')]
    tt = t % ts[-1]
    k = min(np.searchsorted(ts, tt, side='right') - 1, len(ts) - 2)
    a = (tt - ts[k]) / max(1e-6, ts[k + 1] - ts[k])
    hip = GC.T @ (v[k] * (1 - a) + v[k + 1] * a)
    return rots, hip


def fk_ankles(rots):
    W, P = {}, {}
    for n in ['body', 'middle', 'neck', 'left_shoulder', 'left_elbow', 'right_shoulder', 'right_elbow', 'left_thigh', 'left_knee',
              'left_ankle', 'right_thigh', 'right_knee', 'right_ankle']:
        par, off = SKEL[n]
        if par is None:
            W[n] = rots[n]
            P[n] = np.array(off, dtype=float)
        else:
            W[n] = W[par] @ rots[n]
            P[n] = P[par] + W[par] @ np.array(off, dtype=float)
    return P['left_ankle'], P['right_ankle']


def fmt(x):
    return f'{x:.6f}'


def write_anim(name, frames, xml):
    """frames: Liste (frame, player_pos(3), {knoten: drehmatrix})"""
    lines = []
    lines.append('player,' + ','.join(f'{f},{fmt(p[0])},{fmt(p[1])},{fmt(p[2])}' for f, p, _ in frames))
    for _, gf in J:
        parts = []
        for f, _, R in frames:
            q = m2q(R[gf])
            parts.append(f'{f},{fmt(q[0])},{fmt(q[1])},{fmt(q[2])},{fmt(q[3])}')
        lines.append(gf + ',' + ','.join(parts))
    body = '\n'.join(lines) + '\n'
    for k, v in xml.items():
        body += f'<{k}>\n\t{v}\n</{k}>\n'
    with open(os.path.join(OUT, name), 'w') as fh:
        fh.write(body)


def smooth(x):
    return x * x * (3 - 2 * x)


def build():
    clip = glb_clip('walk')
    idle = glb_clip('idle')
    dur = clip[('Hips', 'rotation')][0][-1]
    speed = 1.5  # natürliches Tempo der Aufnahme (m/s)
    half = dur / 2
    # Schritt so legen, dass am Anfang der linke Fuß steht und der rechte nach vorn geht (wie die
    # GF-Schritte): Anfang dort, wo der rechte Knöchel am tiefsten und hinten ist
    best_t, best = 0.0, 1e9
    for t in np.linspace(0, dur, 101)[:-1]:
        r, _ = sample(clip, t)
        la, ra = fk_ankles(r)
        score = ra[2] - la[2] + max(0, -ra[1]) * 0.0 + (ra[1] - la[1]) * -1.0
        if ra[1] > la[1] and score < best:  # rechter Fuß hinten (vorn = −y)
            best, best_t = score, t
    t0 = best_t
    n = int(round(half * 100))
    keys = list(range(0, n + 1, 2))
    if keys[-1] != n:
        keys.append(n)
    idle_r, _ = sample(idle, 0.0)

    def yaw_of(R):
        f = R @ np.array([0, -1.0, 0])
        return np.arctan2(-f[0], -f[1]) * -1.0

    def pose_at(s, v_in, v_out):
        r, hip = sample(clip, t0 + s * half)
        # Schulterdrehung der Aufnahme (±17°) auf die Hälfte: beim ruhigen Gehen sonst zu viel Pendeln
        for k in ('middle', 'neck'):
            r[k] = rotz(-0.5 * yaw_of(r[k])) @ r[k]
        blend = 0.0
        if v_in == 0.0:
            blend = 1 - smooth(min(1.0, s * 1.6))
        if v_out == 0.0:
            blend = max(blend, smooth(max(0.0, (s - 0.45) / 0.55)))
        if blend > 0:
            for k in r:
                qa, qb = m2q(r[k]), m2q(idle_r[k])
                if np.dot(qa, qb) < 0:
                    qb = -qb
                qq = qa * (1 - blend) + qb * blend
                r[k] = q2m(qq / np.linalg.norm(qq))
        return r, hip, blend

    MIR = np.diag([-1.0, 1.0, 1.0])

    def mir_name(k):
        return 'right' + k[4:] if k.startswith('left') else ('left' + k[5:] if k.startswith('right') else k)

    def rot_frac(C, a):
        # Anteil a einer Drehung (über die Drehachse)
        q = m2q(C)
        if q[3] < 0:
            q = -q
        ang = 2 * np.arccos(min(1.0, q[3]))
        if ang < 1e-6:
            return np.eye(3)
        axis = q[:3] / np.linalg.norm(q[:3])
        h = ang * a / 2
        return q2m(np.concatenate([axis * np.sin(h), [np.cos(h)]]))

    def straight(s):
        # Geh-Haltung geradeaus mit herausgenommener Hüftdrehung (wie in make)
        r, _, _ = pose_at(s, speed, speed)
        y0 = yaw_of(pose_at(0.0, speed, speed)[0]['body'])
        y1 = yaw_of(pose_at(1.0, speed, speed)[0]['body'])
        lin = y0 * (1 - s) + y1 * s
        dy = (yaw_of(r['body']) - lin + np.pi) % (2 * np.pi) - np.pi
        rr = dict(r)
        rr['body'] = rotz(-(lin + 0.75 * dy)) @ r['body']
        return rr

    # Schrittwechsel ohne Sprung: GF hängt an diesen Schritt den gespiegelten an. Die Aufnahme ist
    # nicht ganz symmetrisch – am Schrittende stehen Schultern/Oberkörper anders als am Anfang des
    # gespiegelten Schritts (bis 17°, sieht wie Hin-und-her-Wackeln aus). Darum wird jede Gelenk-
    # drehung über den Schritt so nachgeführt, dass das Ende genau der Spiegelung des Anfangs ist.
    p0, p1 = straight(0.0), straight(1.0)
    CORR = {}
    for k in p0:
        target = MIR @ p0[mir_name(k)] @ MIR
        C = p1[k].T @ target
        CORR[k] = C
        q = m2q(C)
        print(f'  Schrittende {k:15s} {np.degrees(2 * np.arccos(min(1.0, abs(q[3])))):5.1f}°')

    def make(name, turn, v_in, v_out):
        # Hüftdrehung am Anfang und Ende herausnehmen: GF liest die Richtung am Schrittende aus der
        # Körperdrehung des letzten Bilds; das Pendeln dazwischen auf ein Viertel gedämpft (die
        # Figur dreht sonst bei jedem Schritt um ±5° – sieht beim langsamen Gehen wie Wackeln aus)
        y0 = yaw_of(pose_at(0.0, v_in, v_out)[0]['body'])
        y1 = yaw_of(pose_at(1.0, v_in, v_out)[0]['body'])
        frames = []
        pos = np.zeros(3)
        ang = 0.0
        prev_f = 0
        for f in keys:
            s = f / n
            # Anlaufen/Anhalten: Haltung aus dem Stand ein-/ausblenden
            r, hip, blend = pose_at(s, v_in, v_out)
            a = turn * smooth(s)
            R = rotz(a)
            rr = dict(r)
            lin = y0 * (1 - s) + y1 * s
            y = yaw_of(r['body'])
            dy = (y - lin + np.pi) % (2 * np.pi) - np.pi
            rr['body'] = rotz(-(lin + 0.75 * dy)) @ r['body']
            for k in rr:
                rr[k] = rr[k] @ rot_frac(CORR[k], smooth(s) * (1 - blend))
            rr['body'] = R @ rr['body']
            # Tempo über den Schritt
            vin = v_in
            vout = v_out
            dt = (f - prev_f) * 0.01
            vf = vin + (vout - vin) * smooth(s)
            dirv = R @ np.array([0, -1.0, 0])
            pos = pos + dirv * vf * dt
            prev_f = f
            # Laufweg ohne Hüftpendeln (sonst liest die Engine am Anfang ein falsches Tempo), Auf und Ab bleibt
            frames.append((f, np.array([pos[0], pos[1], (hip[2] - 0.96) * (1 - blend)]), rr))
        xml = {'type': 'movement', 'steps': '1', 'idlelevel': '1', 'wkick_walk': '1'}
        write_anim(name, frames, xml)

    os.makedirs(OUT, exist_ok=True)
    make('000.anim', 0.0, speed, speed)
    for deg in (45, 90, 135, 180):
        make(f'{deg:03d}.anim', np.radians(deg) * 0.999, speed, speed * (0.8 if deg >= 135 else 1.0))
    make('000_start.anim', 0.0, 0.0, speed)
    make('000_stop.anim', 0.0, speed, 0.0)
    for deg in (45, 90):
        make(f'{deg:03d}_start.anim', np.radians(deg), 0.0, speed)
    print('Gehen:', sorted(os.listdir(OUT)))


def fk(rots):
    W, P = {}, {}
    for n in ['body', 'middle', 'neck', 'left_shoulder', 'left_elbow', 'right_shoulder', 'right_elbow', 'left_thigh', 'left_knee',
              'left_ankle', 'right_thigh', 'right_knee', 'right_ankle']:
        par, off = SKEL[n]
        if par is None:
            W[n] = rots[n]
            P[n] = np.array(off, dtype=float)
        else:
            W[n] = W[par] @ rots[n]
            P[n] = P[par] + W[par] @ np.array(off, dtype=float)
    return W, P


def rotv(axis, ang):
    axis = np.asarray(axis, float)
    axis = axis / np.linalg.norm(axis)
    K = np.array([[0, -axis[2], axis[1]], [axis[2], 0, -axis[0]], [-axis[1], axis[0], 0]])
    return np.eye(3) + np.sin(ang) * K + (1 - np.cos(ang)) * K @ K


def arm_ik(rots, side, hand_target, palm_bend=1.9):
    """Schulter (3 Achsen) und Ellbogen (Beugen) so drehen, dass die Hand (Unterarmende) am Ziel ist"""
    sh, el = side + '_shoulder', side + '_elbow'
    best = None
    rng = np.random.default_rng(1)
    base_sh = rots[sh].copy()
    for _ in range(4000):
        if best is None:
            a = np.zeros(3)
            e = palm_bend
        else:
            a = best[1] + rng.normal(0, 0.15, 3)
            e = best[2] + rng.normal(0, 0.1)
        r = dict(rots)
        r[sh] = base_sh @ rotv([1, 0, 0], a[0]) @ rotv([0, 1, 0], a[1]) @ rotv([0, 0, 1], a[2])
        r[el] = rotv([1, 0, 0], -abs(e))
        W, P = fk(r)
        hand = P[el] + W[el] @ np.array([0, 0, -0.28])
        err = np.linalg.norm(hand - hand_target)
        if best is None or err < best[0]:
            best = (err, a, e, r[sh], r[el])
    return best[3], best[4], best[0]


def build_special(name, var1, dur, hand_r, hand_l=None, neck_pitch=0.0, neck_yaw=0.0):
    """Stehbewegung mit Armhaltung (Handy/Foto): einblenden, halten (leichtes Wackeln), ausblenden"""
    idle = glb_clip('idle')
    r0, hip0 = sample(idle, 0.0)
    rot_r = arm_ik(r0, 'right', np.array(hand_r))
    rot_l = arm_ik(r0, 'left', np.array(hand_l)) if hand_l is not None else None
    n = int(dur * 100)
    frames = []
    for f in list(range(0, n + 1, 4)) + ([n] if n % 4 else []):
        s = f / n
        r, hip = sample(idle, s * dur)
        # Haltung ein- (0,35 s) und ausblenden (0,35 s)
        w = min(1.0, f / 35.0, (n - f) / 35.0)
        w = smooth(max(0.0, w))
        def blend(a, b):
            qa, qb = m2q(a), m2q(b)
            if np.dot(qa, qb) < 0:
                qb = -qb
            q = qa * (1 - w) + qb * w
            return q2m(q / np.linalg.norm(q))
        wob = np.sin(f * 0.07) * 0.03
        r['right_shoulder'] = blend(r['right_shoulder'], rot_r[0] @ rotv([1, 0, 0], wob))
        r['right_elbow'] = blend(r['right_elbow'], rot_r[1])
        if rot_l is not None:
            r['left_shoulder'] = blend(r['left_shoulder'], rot_l[0] @ rotv([1, 0, 0], -wob))
            r['left_elbow'] = blend(r['left_elbow'], rot_l[1])
        r['neck'] = blend(r['neck'], r['neck'] @ rotv([1, 0, 0], neck_pitch) @ rotv([0, 0, 1], neck_yaw))
        frames.append((f, np.array([0.0, 0.0, (hip[2] - 0.96)]), r))
    xml = {'type': 'special', 'specialvar1': str(var1), 'idlelevel': '1'}
    out = os.path.join(ROOT, 'game', 'data', 'wkick', 'animations', 'special')
    os.makedirs(out, exist_ok=True)
    global OUT
    keep = OUT
    OUT = out
    write_anim(name, frames, xml)
    OUT = keep
    print(f'  {name}: Hand rechts Abweichung {rot_r[2] * 100:.1f} cm' + (f', links {rot_l[2] * 100:.1f} cm' if rot_l else ''))


if __name__ == '__main__':
    build()
    # Handy hochhalten: Selfie (Hand vor dem Gesicht, Arm gestreckt), aufs Handy schauen, Foto (beide Hände)
    build_special('selfie.anim', 10, 2.4, [-0.12, -0.45, 1.62], neck_pitch=0.08, neck_yaw=0.25)
    build_special('phone.anim', 11, 3.0, [-0.06, -0.30, 1.18], neck_pitch=0.45)
    build_special('photo.anim', 12, 2.2, [-0.05, -0.32, 1.60], hand_l=[0.07, -0.32, 1.60], neck_pitch=0.05)
