"""Kleine Werkzeugkiste für GF-Bewegungsdateien (.anim): lesen, Posen bauen, schreiben, Vorschau.

Koordinaten wie in GF: x = links der Figur, -y = vorn, z = oben. Drehungen als Quaternion
(x, y, z, w). Ein Bild = 10 ms.
"""
import math

import numpy as np

JOINTS = ['body', 'middle', 'neck', 'left_shoulder', 'left_elbow', 'right_shoulder', 'right_elbow',
          'left_thigh', 'left_knee', 'left_ankle', 'right_thigh', 'right_knee', 'right_ankle']
SKEL = {  # Knoten: (Eltern, Position) aus player.object
    'body': ('player', (0.0, 0.0, 0.96)),
    'middle': ('body', (0.0, 0.0, 0.15)),
    'neck': ('middle', (0.0, -0.03, 0.5)),
    'left_shoulder': ('middle', (0.16, -0.01, 0.48)),
    'left_elbow': ('left_shoulder', (-0.01, 0.0, -0.33)),
    'right_shoulder': ('middle', (-0.16, -0.01, 0.48)),
    'right_elbow': ('right_shoulder', (0.01, 0.0, -0.33)),
    'left_thigh': ('body', (0.087, 0.0, -0.01)),
    'left_knee': ('left_thigh', (0.0, 0.0, -0.42)),
    'left_ankle': ('left_knee', (0.0, -0.04, -0.44)),
    'right_thigh': ('body', (-0.087, 0.0, -0.01)),
    'right_knee': ('right_thigh', (0.0, 0.0, -0.42)),
    'right_ankle': ('right_knee', (0.0, -0.04, -0.44)),
}
MIRROR = {'left_shoulder': 'right_shoulder', 'left_elbow': 'right_elbow', 'left_thigh': 'right_thigh', 'left_knee': 'right_knee',
          'left_ankle': 'right_ankle'}
MIRROR.update({v: k for k, v in list(MIRROR.items())})


# ------------------------------------------------------------------ Quaternionen
def qmul(a, b):
    ax, ay, az, aw = a
    bx, by, bz, bw = b
    return np.array([aw * bx + ax * bw + ay * bz - az * by, aw * by - ax * bz + ay * bw + az * bx,
                     aw * bz + ax * by - ay * bx + az * bw, aw * bw - ax * bx - ay * by - az * bz])


def qnorm(q):
    return q / np.linalg.norm(q)


def qaxis(axis, deg):
    a = math.radians(deg) / 2
    ax = np.array(axis, dtype=float)
    ax /= np.linalg.norm(ax)
    return np.array([*(ax * math.sin(a)), math.cos(a)])


def euler(x=0.0, y=0.0, z=0.0):
    """Drehung in Grad: erst um x, dann y, dann z (lokal)"""
    return qnorm(qmul(qmul(qaxis((0, 0, 1), z), qaxis((0, 1, 0), y)), qaxis((1, 0, 0), x)))


def qrot(q, v):
    x, y, z, w = q
    m = np.array([[1 - 2 * (y * y + z * z), 2 * (x * y - z * w), 2 * (x * z + y * w)],
                  [2 * (x * y + z * w), 1 - 2 * (x * x + z * z), 2 * (y * z - x * w)],
                  [2 * (x * z - y * w), 2 * (y * z + x * w), 1 - 2 * (x * x + y * y)]])
    return m @ np.array(v)


def slerp(a, b, t):
    a = np.array(a)
    b = np.array(b)
    d = float(np.dot(a, b))
    if d < 0:
        b = -b
        d = -d
    if d > 0.9995:
        return qnorm(a + (b - a) * t)
    th = math.acos(d)
    return (a * math.sin((1 - t) * th) + b * math.sin(t * th)) / math.sin(th)


# ------------------------------------------------------------------ Datei
class Anim:
    def __init__(self):
        self.rot = {j: {} for j in JOINTS}  # Gelenk → {Bild: q}
        self.player = {}  # Bild → (x, y, z)
        self.touch = {}  # Bild → Ballposition
        self.vars = {}

    @staticmethod
    def load(path):
        a = Anim()
        for line in open(path):
            line = line.strip()
            if not line:
                continue
            t = line.split(',')
            if t[0] == 'extension' and t[1] == 'football':
                for k in range(2, len(t) - 3, 4):
                    a.touch[int(t[k])] = tuple(float(v) for v in t[k + 1:k + 4])
            elif t[0] == 'player':
                for k in range(1, len(t) - 3, 4):
                    a.player[int(t[k])] = tuple(float(v) for v in t[k + 1:k + 4])
            elif t[0] in a.rot:
                for k in range(1, len(t) - 4, 5):
                    a.rot[t[0]][int(t[k])] = np.array([float(v) for v in t[k + 1:k + 5]])
        txt = open(path).read()
        import re
        for m in re.finditer(r'<(\w+)>\s*(.*?)\s*</\1>', txt, re.S):
            a.vars[m.group(1)] = m.group(2).strip()
        return a

    def frames(self):
        return max([max(d) for d in self.rot.values() if d] + [max(self.player)]) + 1

    @staticmethod
    def _interp(d, f):
        ks = sorted(d)
        if f <= ks[0]:
            return d[ks[0]]
        if f >= ks[-1]:
            return d[ks[-1]]
        for a, b in zip(ks, ks[1:]):
            if a <= f <= b:
                t = (f - a) / (b - a)
                va, vb = d[a], d[b]
                if len(va) == 4:
                    return slerp(va, vb, t)
                return tuple(np.array(va) + (np.array(vb) - np.array(va)) * t)

    def pose(self, f):
        return {j: self._interp(self.rot[j], f) for j in JOINTS}, self._interp(self.player, f)

    def save(self, path):
        out = []
        n = self.frames()
        pk = sorted(self.player)
        out.append('player,' + ','.join(f'{k},{self.player[k][0]:.6f},{self.player[k][1]:.6f},{self.player[k][2]:.6f}' for k in pk))
        for j in JOINTS:
            ks = sorted(self.rot[j])
            out.append(j + ',' + ','.join(f'{k},' + ','.join(f'{v:.6f}' for v in qnorm(self.rot[j][k])) for k in ks))
        if self.touch:
            out.append('extension,football,' + ','.join(f'{k},{v[0]:.6f},{v[1]:.6f},{v[2]:.6f}' for k, v in sorted(self.touch.items())))
        for k, v in self.vars.items():
            out.append(f'<{k}>\n\t{v}\n</{k}>')
        assert n == self.frames()
        open(path, 'w').write('\n'.join(out) + '\n')


# ------------------------------------------------------------------ Vorwärtskinematik
def fk(rots, player_pos):
    world = {'player': (np.array([0, 0, 0, 1.0]), np.array(player_pos, dtype=float))}

    def get(j):
        if j in world:
            return world[j]
        par, pos = SKEL[j]
        pr, pp = get(par)
        r = qnorm(qmul(pr, rots[j]))
        p = qrot(pr, pos) + pp
        world[j] = (r, p)
        return world[j]

    for j in JOINTS:
        get(j)
    pts = {j: world[j][1] for j in JOINTS}
    # Endpunkte: Fußspitze, Hände, Kopf
    for side in ('left', 'right'):
        r, p = world[side + '_ankle']
        pts[side + '_toe'] = p + qrot(r, (0, -0.16, -0.07))
        pts[side + '_heel'] = p + qrot(r, (0, 0.05, -0.07))
        r, p = world[side + '_elbow']
        pts[side + '_hand'] = p + qrot(r, (0, 0, -0.3))
    r, p = world['neck']
    pts['head'] = p + qrot(r, (0, 0, 0.18))
    return pts


BONES = [('body', 'middle'), ('middle', 'neck'), ('neck', 'head'), ('middle', 'left_shoulder'), ('left_shoulder', 'left_elbow'),
         ('left_elbow', 'left_hand'), ('middle', 'right_shoulder'), ('right_shoulder', 'right_elbow'), ('right_elbow', 'right_hand'),
         ('body', 'left_thigh'), ('left_thigh', 'left_knee'), ('left_knee', 'left_ankle'), ('left_ankle', 'left_toe'), ('left_ankle', 'left_heel'),
         ('body', 'right_thigh'), ('right_thigh', 'right_knee'), ('right_knee', 'right_ankle'), ('right_ankle', 'right_toe'), ('right_ankle', 'right_heel')]


def preview(anim, path, frames=None, ball=None, title=''):
    """Kontaktbogen: je Bild Seite (von rechts), vorn, oben. Rechtes Bein rot, linkes blau.
    ball: Funktion Bild → Ballposition (oder None)"""
    import cairocffi as cairo
    n = anim.frames()
    frames = frames or list(range(0, n, max(1, n // 8)))
    W, H = 150, 190
    surf = cairo.ImageSurface(cairo.FORMAT_RGB24, W * len(frames), H * 3 + 20)
    c = cairo.Context(surf)
    c.set_source_rgb(1, 1, 1)
    c.paint()
    views = [(lambda p: (-p[1], p[2])), (lambda p: (-p[0], p[2])), (lambda p: (-p[0], -p[1]))]
    for col, f in enumerate(frames):
        rots, pp = anim.pose(f)
        pts = fk(rots, pp)
        for row, v in enumerate(views):
            ox, oy = col * W + W / 2, 20 + row * H + (H - 15 if row < 2 else H / 2)
            s = 85

            c0 = np.array([pp[0], pp[1], 0.0])

            def P(q):
                x, y = v(np.array(q) - c0)
                return ox + x * s, oy - y * s

            c.set_source_rgb(0.85, 0.85, 0.85)
            c.set_line_width(1)
            if row < 2:
                c.move_to(col * W, oy)
                c.line_to(col * W + W, oy)
                c.stroke()
            for a, b in BONES:
                col_ = (0.85, 0.1, 0.1) if 'right' in a + b and 'left' not in a + b else ((0.1, 0.3, 0.9) if 'left' in a + b else (0.2, 0.2, 0.2))
                c.set_source_rgb(*col_)
                c.set_line_width(3)
                c.move_to(*P(pts[a]))
                c.line_to(*P(pts[b]))
                c.stroke()
            if ball:
                bp = ball(f)
                if bp is not None:
                    c.set_source_rgb(0.1, 0.6, 0.1)
                    bx, by = P(bp)
                    c.arc(bx, by, 0.11 * s, 0, 2 * math.pi)
                    c.fill()
        c.set_source_rgb(0, 0, 0)
        c.move_to(col * W + 5, 14)
        c.show_text(f'{title} {f}')
    surf.write_to_png(path)


# ------------------------------------------------------------------ Posen aus Zielpunkten (IK)
def body_pose(base, yaw=0.0, roll=0.0, lean=0.0, twist=0.0):
    """Rumpf: yaw = Drehung (links positiv), roll = Seitneigung (links positiv), lean = vorbeugen,
    twist = Oberkörper gegen Becken gedreht"""
    r = dict(base)
    r['body'] = qmul(euler(z=yaw), qmul(base['body'], euler(x=-lean, y=roll)))
    r['middle'] = qmul(base['middle'], euler(z=twist))
    return r


def solve_leg(rots, side, player_pos, ankle_target, toe='flat', knee_hint=25.0):
    """Bein so beugen, dass das Fußgelenk bei ankle_target liegt (Welt, m). toe: 'flat' (Sohle
    parallel zum Boden), 'up' (Spitze hoch, Sohle/Ferse zum Ball), 'down' (Spitze runter, Spann)"""
    from scipy.optimize import least_squares
    th, kn, an = side + '_thigh', side + '_knee', side + '_ankle'
    base = {k: rots[k] for k in (th, kn, an)}
    tgt = np.array(ankle_target, dtype=float)

    def apply(x):
        r = dict(rots)
        r[th] = qmul(base[th], euler(x[0], x[1], x[2]))
        r[kn] = qmul(base[kn], euler(x[3], 0, 0))
        return r

    def err(x):
        r = apply(x)
        pts = fk(r, player_pos)
        e = list((pts[an] - tgt) * 10)
        e += [x[2] * 0.004, x[1] * 0.002]  # wenig verdrehen
        e += [min(0.0, x[3] + 5.0) * 0.2]  # Knie nicht überstrecken
        return e

    x0 = np.array([0, 0, 0, knee_hint], dtype=float)
    res = least_squares(err, x0, bounds=([-95, -45, -45, -10], [60, 45, 45, 130]))
    r = apply(res.x)
    # Fuß ausrichten: Fußspitze relativ zum Fußgelenk
    want = {'flat': -0.065, 'up': 0.05, 'down': -0.15}[toe]

    def ferr(a):
        rr = dict(r)
        rr[an] = qmul(base[an], euler(a[0], 0, 0))
        pts = fk(rr, player_pos)
        return [(pts[side + '_toe'][2] - pts[an][2]) - want]

    fa = least_squares(ferr, [0.0], bounds=([-60], [70])).x[0]
    r[an] = qmul(base[an], euler(fa, 0, 0))
    miss = np.linalg.norm(fk(r, player_pos)[an] - tgt)
    return r, miss
