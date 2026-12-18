#!/usr/bin/env python3
"""Trick-Bewegungen für WKick im GF-Format (game/data/wkick/animations/trick/*.anim).

GF hat keine Tricks. Die Bewegungen sind von Hand aus Schlüsselposen gebaut: Grundhaltung ist
die GF-Ballannahme im Stand (ballcontrol/idle/000, Bild 0), darauf kommen Gelenkdrehungen je
Schlüsselbild. Jede Bewegung ist für den rechten Fuß gebaut; GF spiegelt beim Laden jede
Bewegung (→ linker Fuß / andere Seite).

Jede Datei ist eine Ballführung (<type>ballcontrol</type>) mit einem Ballkontakt
(extension,football = Position des Fußes beim Kontakt) und WKick-Variablen:
  <trick>        Name (stepover, bodyfeint, dragback, heel, roulette, chip, nutmeg, flickup, juggle, jugglewalk)
  <trick_ball>   Ball nach dem Kontakt in m/s, bezogen auf die Blickrichtung am Anfang (x links, -y vorn, z oben)
  <trick_fake>   Richtung, in die angetäuscht wird (für Verteidiger, die darauf reinfallen)
  <trick_through> Ball darf durch die Beine des Gegners (Beinschuss)

Vorschau: python3 scripts/assets/build_wkick_tricks.py --preview /tmp/tricks
"""
import argparse
import math
import os
import sys

import numpy as np

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from gfanim import JOINTS, Anim, body_pose, euler, fk, preview, qmul, solve_leg  # noqa: E402

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), '..', '..'))
GF = os.path.join(ROOT, 'game', 'data', 'gf', 'animations')
OUT = os.path.join(ROOT, 'game', 'data', 'wkick', 'animations', 'trick')

BASE = Anim.load(os.path.join(GF, 'ballcontrol', 'idle', '000.anim')).pose(0)[0]


def P(**off):
    """Pose: Grundhaltung + Drehungen je Gelenk, z. B. right_thigh=(-40, 0, 0) (x, y, z in Grad).
    Beine: x negativ = nach vorn, Knie x positiv = beugen, Fuß x positiv = Spitze runter,
    Oberschenkel y positiv = rechtes Bein nach außen (links: negativ), body z = Drehung nach links."""
    out = {}
    for j in JOINTS:
        o = off.get(j)
        out[j] = BASE[j] if o is None else qmul(BASE[j], euler(*o))
    return out


def build(name, keys, touch_frame, ball_pos, ball, **vars_):
    """keys: [(Bild, Ziel)] mit Ziel = dict(pos=(x, y), dz, yaw, roll, lean, twist, R/L = Fußgelenk-Ziel
    (x, y, z) in Weltkoordinaten der Bewegung, rt/lt = Fußhaltung, arms = Armschwung -1..1).
    ball_pos: Ballmitte beim Kontakt (Bild touch_frame)."""
    a = Anim()
    worst = 0.0
    for f, k in keys:
        x, y = k['pos']
        pp = (x, y, Z0 + k.get('dz', 0.0))
        r = body_pose(BASE, yaw=k.get('yaw', 0.0), roll=k.get('roll', 0.0), lean=k.get('lean', 0.0), twist=k.get('twist', 0.0))
        sw = k.get('arms', 0.0)
        r['left_shoulder'] = qmul(BASE['left_shoulder'], euler(-30 * sw, -12 - k.get('arm_out', 0.0), 0))
        r['right_shoulder'] = qmul(BASE['right_shoulder'], euler(30 * sw, 12 + k.get('arm_out', 0.0), 0))
        for side, key in (('right', 'R'), ('left', 'L')):
            tgt = k.get(key)
            if tgt is None:
                continue
            r, miss = solve_leg(r, side, pp, tgt, toe=k.get(key.lower() + 't', 'flat'))
            worst = max(worst, miss)
        a.player[f] = pp
        for j in JOINTS:
            a.rot[j][f] = r[j]
    if worst > 0.05:
        print(f'  {name}: Fußziel um {worst * 100:.0f} cm verfehlt')
    a.touch[touch_frame] = tuple(ball_pos)
    a.vars['type'] = 'ballcontrol'
    a.vars['trick'] = name
    a.vars['trick_ball'] = ', '.join(f'{v:.3f}' for v in ball)
    for k, v in vars_.items():
        a.vars[k] = v
    return a


Z0 = -0.12  # Körperhöhe wie in der GF-Grundhaltung (Knie leicht gebeugt)
G = 0.09  # Fußgelenk-Höhe, wenn der Fuß steht
BR = 0.11  # Ballradius


def K(pos, **kw):
    kw['pos'] = pos
    return kw


def tricks():
    out = {}
    # Dribbelschritt: linker Fuß steht vorn, rechter kommt von hinten
    L0 = (0.12, -0.25, G)

    # ---------------------------------------------------------------- Übersteiger (rechts über den Ball, links weg)
    B = (0.0, -0.56, BR)
    keys = [
        (0, K((0, 0), L=L0, R=(-0.12, 0.15, 0.16), arms=0.5)),
        (6, K((-0.02, -0.18), L=L0, R=(0.10, -0.50, 0.30), twist=6, arms=0.2)),
        (12, K((-0.06, -0.26), L=L0, R=(0.0, -0.74, 0.30), roll=-6, yaw=-8, twist=-6)),
        (18, K((-0.12, -0.30), L=L0, R=(-0.26, -0.64, 0.22), roll=-12, yaw=-14, twist=-10, arm_out=15)),
        (24, K((-0.18, -0.32), L=L0, R=(-0.34, -0.50, G), roll=-10, yaw=-10, twist=-6, arm_out=10)),
        (28, K((-0.18, -0.36), L=(-0.07, -0.47, 0.14), R=(-0.34, -0.50, G), roll=2, yaw=2)),
        (32, K((-0.16, -0.39), L=(-0.13, -0.51, 0.11), R=(-0.34, -0.50, G), roll=6, yaw=15, twist=5)),
        (36, K((-0.07, -0.46), L=(0.05, -0.64, G), R=(-0.24, -0.46, 0.15), yaw=35, arms=-0.4)),
        (41, K((0.05, -0.56), L=(0.05, -0.64, G), R=(0.02, -0.80, 0.12), yaw=45, arms=0.2)),
        (46, K((0.18, -0.69), L=(0.16, -0.56, 0.13), R=(0.12, -0.90, G), yaw=45, arms=0.5)),
    ]
    out['stepover'] = build('stepover', keys, 32, B, (1.5, -1.8, 0.0), trick_fake='-1, 0, 0')

    # ---------------------------------------------------------------- Körpertäuschung (rechts antäuschen, links weg)
    keys = [
        (0, K((0, 0), L=L0, R=(-0.12, 0.15, 0.16), arms=0.5)),
        (8, K((-0.08, -0.20), L=L0, R=(-0.38, -0.40, 0.16), roll=-12, yaw=-15, twist=-10, arm_out=15)),
        (14, K((-0.15, -0.28), L=L0, R=(-0.42, -0.45, G), roll=-14, yaw=-18, twist=-12, arm_out=20)),
        (20, K((-0.15, -0.33), L=(-0.06, -0.48, 0.14), R=(-0.42, -0.45, G), roll=4, yaw=5)),
        (24, K((-0.13, -0.36), L=(-0.13, -0.51, 0.11), R=(-0.42, -0.45, G), roll=6, yaw=15)),
        (30, K((-0.03, -0.45), L=(0.03, -0.62, G), R=(-0.30, -0.45, 0.15), yaw=35, arms=-0.4)),
        (36, K((0.10, -0.56), L=(0.03, -0.62, G), R=(0.02, -0.78, 0.12), yaw=45, arms=0.2)),
        (42, K((0.22, -0.68), L=(0.17, -0.55, 0.13), R=(0.14, -0.88, G), yaw=45, arms=0.5)),
    ]
    out['bodyfeint'] = build('bodyfeint', keys, 24, (0.0, -0.56, BR), (1.7, -1.6, 0.0), trick_fake='-1, 0, 0')

    # ---------------------------------------------------------------- Zurückziehen (Sohle, Drehung über rechts)
    B = (-0.05, -0.50, BR)
    keys = [
        (0, K((0, 0), L=L0, R=(-0.12, 0.15, 0.16), arms=0.5)),
        (6, K((0, -0.12), L=L0, R=(-0.05, -0.47, 0.27), rt='up', lean=-3)),
        (10, K((0, -0.14), L=L0, R=(-0.05, -0.43, 0.24), rt='up', lean=-6)),
        (16, K((0, -0.12), L=L0, R=(-0.10, -0.12, 0.18), yaw=-40, lean=-3)),
        (22, K((0, -0.06), L=(0.10, -0.20, 0.14), R=(-0.18, -0.02, G), yaw=-90)),
        (28, K((0, 0.02), L=(0.02, 0.10, 0.15), R=(-0.18, -0.02, G), yaw=-135)),
        (34, K((0, 0.12), L=(-0.10, 0.22, G), R=(-0.05, 0.05, 0.14), yaw=-170)),
        (40, K((0, 0.25), L=(-0.10, 0.22, G), R=(0.08, 0.45, 0.12), yaw=-180, arms=-0.3)),
        (46, K((0, 0.38), L=(-0.10, 0.30, 0.13), R=(0.10, 0.55, G), yaw=-180, arms=0.4)),
    ]
    out['dragback'] = build('dragback', keys, 10, B, (0.0, 2.0, 0.0))

    # ---------------------------------------------------------------- Hackenpass
    B = (-0.05, -0.42, BR)
    keys = [
        (0, K((0, 0), L=L0, R=(-0.12, 0.15, 0.16), arms=0.5)),
        (8, K((0, -0.18), L=L0, R=(-0.08, -0.45, 0.20))),
        (14, K((0, -0.26), L=L0, R=(-0.06, -0.64, 0.17), lean=-3)),
        (20, K((0, -0.29), L=L0, R=(-0.05, -0.57, 0.18), lean=6)),
        (26, K((0, -0.30), L=L0, R=(-0.06, -0.48, 0.32), lean=8)),
        (36, K((0, -0.30), L=L0, R=(-0.14, -0.40, G))),
    ]
    out['heel'] = build('heel', keys, 20, B, (0.0, 10.0, 0.0))

    # ---------------------------------------------------------------- Roulette (360° nach links, Sohle)
    keys = [
        (0, K((0, 0), L=L0, R=(-0.12, 0.15, 0.16), arms=0.5)),
        (6, K((0, -0.12), L=L0, R=(0.0, -0.43, 0.24), rt='up')),
        (12, K((0.05, -0.20), L=(0.16, -0.30, 0.13), R=(0.0, -0.34, G), yaw=90, arm_out=20)),
        (18, K((0.12, -0.26), L=(0.12, -0.44, 0.22), lt='up', R=(0.0, -0.34, G), yaw=180, arm_out=25)),
        (24, K((0.24, -0.30), L=(0.30, -0.40, G), R=(0.10, -0.25, 0.15), yaw=270, arm_out=20)),
        (30, K((0.33, -0.38), L=(0.30, -0.40, G), R=(0.42, -0.56, 0.13), yaw=330)),
        (36, K((0.42, -0.50), L=(0.38, -0.40, 0.14), R=(0.44, -0.62, G), yaw=360)),
        (41, K((0.50, -0.62), L=(0.52, -0.82, 0.12), R=(0.44, -0.62, G), yaw=375, arms=-0.3)),
        (46, K((0.58, -0.76), L=(0.56, -0.90, G), R=(0.52, -0.66, 0.14), yaw=380, arms=0.4)),
    ]
    out['roulette'] = build('roulette', keys, 18, (0.12, -0.50, BR), (1.2, -1.4, 0.0), trick_fake='0, 1, 0')

    # ---------------------------------------------------------------- Lupfer (Ball über den Gegner heben)
    B = (0.0, -0.45, BR)
    keys = [
        (0, K((0, 0), L=L0, R=(-0.12, 0.15, 0.16), arms=0.5)),
        (6, K((0, -0.12), L=L0, R=(-0.02, -0.18, 0.13))),
        (10, K((0, -0.16), L=L0, R=(0.0, -0.29, 0.10), lean=-4)),
        (14, K((0, -0.22), L=L0, R=(0.0, -0.52, 0.34), lean=-6, arms=-0.4)),
        (20, K((0, -0.38), L=(0.10, -0.25, 0.14), R=(-0.08, -0.62, G), arms=-0.5)),
        (26, K((0, -0.56), L=(0.10, -0.86, G), R=(-0.08, -0.62, 0.12), arms=0.5)),
        (32, K((0, -0.76), L=(0.10, -0.86, G), R=(-0.10, -1.08, 0.12), arms=-0.5)),
        (38, K((0, -0.96), L=(0.10, -0.92, 0.13), R=(-0.10, -1.20, G), arms=0.5)),
    ]
    out['chip'] = build('chip', keys, 10, B, (0.0, -4.0, 4.4))

    # ---------------------------------------------------------------- Beinschuss (Ball durch die Beine, rechts herum)
    B = (0.0, -0.46, BR)
    keys = [
        (0, K((0, 0), L=L0, R=(-0.12, 0.15, 0.16), arms=0.5)),
        (5, K((0, -0.14), L=L0, R=(-0.02, -0.22, 0.14))),
        (8, K((0, -0.20), L=L0, R=(0.0, -0.32, 0.11), lean=4)),
        (14, K((-0.06, -0.32), L=(0.10, -0.30, 0.14), R=(-0.10, -0.56, G), yaw=-10, arms=-0.4)),
        (20, K((-0.16, -0.48), L=(-0.10, -0.74, G), R=(-0.10, -0.56, 0.13), yaw=-25, arms=0.4)),
        (26, K((-0.28, -0.66), L=(-0.10, -0.74, G), R=(-0.36, -0.90, 0.12), yaw=-25, arms=-0.4)),
        (32, K((-0.36, -0.86), L=(-0.24, -0.90, 0.13), R=(-0.40, -1.04, G), yaw=-12, arms=0.4)),
        (36, K((-0.38, -1.00), L=(-0.28, -1.20, 0.12), R=(-0.40, -1.04, G), yaw=-5)),
    ]
    out['nutmeg'] = build('nutmeg', keys, 8, B, (0.0, -6.5, 0.2), trick_through='true')

    # ---------------------------------------------------------------- Hochhalten: Ball hochholen (rechte Fußspitze)
    RS, LS = (-0.20, -0.06, G), (0.20, -0.06, G)
    B = (-0.20, -0.36, BR)
    keys = [
        (0, K((0, 0), L=LS, R=RS, arm_out=10)),
        (5, K((0, 0), L=LS, R=(-0.20, -0.12, 0.10), arm_out=12)),
        (9, K((0, -0.02), L=LS, R=(-0.20, -0.20, 0.10), arm_out=15)),
        (14, K((0, -0.02), L=LS, R=(-0.20, -0.26, 0.30), rt='up', arm_out=18)),
        (22, K((0, -0.02), L=LS, R=(-0.20, -0.12, 0.16), arm_out=15)),
        (30, K((0, -0.02), L=LS, R=RS, arm_out=12)),
    ]
    out['flickup'] = build('flickup', keys, 9, B, (0.0, 0.2, 3.3))

    # ---------------------------------------------------------------- Hochhalten im Stand (Spann)
    B = (-0.20, -0.34, 0.30)
    keys = [
        (0, K((0, 0), L=LS, R=RS, arm_out=20)),
        (6, K((0, 0), L=LS, R=(-0.20, -0.18, 0.22), arm_out=22)),
        (10, K((0, 0), L=LS, R=(-0.20, -0.24, 0.20), rt='down', arm_out=24)),
        (16, K((0, 0), L=LS, R=(-0.20, -0.20, 0.24), arm_out=22)),
        (26, K((0, 0), L=LS, R=RS, arm_out=20)),
        (50, K((0, 0), L=LS, R=RS, arm_out=20)),
    ]
    out['juggle'] = build('juggle', keys, 10, B, (0.0, 0.05, 3.1))

    # ---------------------------------------------------------------- Hochhalten im Gehen (1,3 m/s)
    def wy(f):
        return -1.3 * f * 0.01
    keys = [
        (0, K((0, wy(0)), L=(0.12, -0.12, G), R=(-0.12, 0.08, 0.13), arm_out=20)),
        (6, K((0, wy(6)), L=(0.12, -0.12, G), R=(-0.16, wy(6) - 0.18, 0.22), arm_out=22)),
        (10, K((0, wy(10)), L=(0.12, -0.12, G), R=(-0.16, wy(10) - 0.24, 0.20), rt='down', arm_out=24)),
        (16, K((0, wy(16)), L=(0.12, -0.12, 0.12), R=(-0.14, wy(16) - 0.22, 0.22), arm_out=22)),
        (26, K((0, wy(26)), L=(0.12, wy(26) - 0.1, 0.14), R=(-0.12, wy(26) - 0.16, G), arm_out=20)),
        (38, K((0, wy(38)), L=(0.12, wy(38) - 0.22, G), R=(-0.12, wy(26) - 0.16, G), arm_out=20)),
        (50, K((0, wy(50)), L=(0.12, wy(38) - 0.22, G), R=(-0.12, wy(50) + 0.08, 0.13), arm_out=20)),
    ]
    out['jugglewalk'] = build('jugglewalk', keys, 10, (-0.16, wy(10) - 0.34, 0.30), (0.0, -1.3, 3.1))
    return out


def ball_path(a, name):
    """Ball für die Vorschau: liegt bis zum Kontakt am Kontaktpunkt, danach Wurf/Rollen mit trick_ball"""
    (tf, tp), = a.touch.items()
    bv = np.array([float(x) for x in a.vars['trick_ball'].split(',')])
    if name == 'heel':
        bv = np.array([0, 6.0, 0])

    def f(fr):
        t = (fr - tf) * 0.01
        if t <= 0:
            if name in ('juggle', 'jugglewalk'):
                # fällt von oben auf den Fuß
                return np.array(tp) + np.array([0, 0, -3.1 * t - 0.5 * 9.81 * t * t]) if t > -0.6 else None
            return np.array(tp)
        p = np.array(tp) + bv * t
        if bv[2] > 0:
            p[2] = tp[2] + bv[2] * t - 0.5 * 9.81 * t * t
        return p
    return f


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('--preview', help='Ordner für Vorschaubilder')
    args = ap.parse_args()
    os.makedirs(OUT, exist_ok=True)
    for name, a in tricks().items():
        a.save(os.path.join(OUT, name + '.anim'))
        if args.preview:
            os.makedirs(args.preview, exist_ok=True)
            n = a.frames()
            frames = sorted(set(list(range(0, n, max(1, n // 9))) + list(a.touch)))
            preview(a, os.path.join(args.preview, name + '.png'), frames=frames, ball=ball_path(a, name), title=name)
        print(f'{name}: {a.frames()} Bilder, Kontakt {list(a.touch.items())[0]}')


if __name__ == '__main__':
    main()
