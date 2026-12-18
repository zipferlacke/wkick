#!/usr/bin/env python3
"""Volleys für WKick im GF-Format (game/data/wkick/animations/shot/volley_*.anim).

GF hat fast keine Schüsse aus der Luft (nur Kopfball, Fallrückzieher und einen Dropkick in
Kniehöhe). Die Volleys hier sind aus den GF-Schüssen abgeleitet: dieselbe Bewegung, nur trifft
der Schussfuß den Ball in der gewünschten Höhe (Fußgelenk per IK angehoben, Oberkörper je nach
Höhe nach hinten gelehnt, Standbein bleibt stehen). Ballposition beim Kontakt (extension,football)
liegt in dieser Höhe, damit die GF-Auswahl die Bewegung für Bälle in der Luft findet.

Vorschau: python3 scripts/assets/build_wkick_volleys.py --preview /tmp/volleys
"""
import argparse
import os
import sys

import numpy as np

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from gfanim import JOINTS, Anim, body_pose, fk, preview, solve_leg  # noqa: E402

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), '..', '..'))
GF = os.path.join(ROOT, 'game', 'data', 'gf', 'animations', 'shot')
OUT = os.path.join(ROOT, 'game', 'data', 'wkick', 'animations', 'shot')

# Quelle (GF-Schuss) → Name
SOURCES = [('idle/020.anim', 'idle'), ('walk/010_short.anim', 'walk'), ('sprint/030.anim', 'run')]
HEIGHTS = [0.35, 0.6, 0.85]
GROUND = 0.11


def smooth(t):
    t = min(1.0, max(0.0, t))
    return t * t * (3 - 2 * t)


def bump(f, touch, rise=14, hold=3, fall=14):
    if f <= touch:
        return smooth((f - (touch - rise)) / rise)
    if f <= touch + hold:
        return 1.0
    return 1.0 - smooth((f - touch - hold) / fall)


def build(src, h):
    a = Anim.load(src)
    touch, ball = sorted(a.touch.items())[0]
    n = a.frames()
    rots0, pp0 = a.pose(touch)
    pts = fk(rots0, pp0)
    foot = min(('left', 'right'), key=lambda s: np.linalg.norm(pts[s + '_ankle'][:2] - np.array(ball[:2])))
    other = 'left' if foot == 'right' else 'right'
    off = np.array(ball) - pts[foot + '_ankle']
    out = Anim()
    out.vars = dict(a.vars)
    worst = 0.0
    hk = (h - GROUND) / (HEIGHTS[-1] - GROUND)
    for f in range(n):
        rots, pp = a.pose(f)
        o = fk(rots, pp)
        w = bump(f, touch)
        # nach hinten lehnen (je höher, desto mehr) und leicht vom Schussbein weg neigen
        side = 1.0 if foot == 'right' else -1.0
        r = body_pose(rots, lean=-14.0 * hk * w, roll=side * 9.0 * hk * w)
        lift = (h - GROUND) * w
        tgt = o[foot + '_ankle'] + np.array([0.0, 0.0, lift])
        r, m1 = solve_leg(r, foot, pp, tgt, toe='down' if w > 0.5 else 'flat', knee_hint=40.0)
        r, m2 = solve_leg(r, other, pp, o[other + '_ankle'], toe='flat')
        worst = max(worst, m1, m2)
        for j in JOINTS:
            out.rot[j][f] = r[j]
        out.player[f] = tuple(pp)
    pts = fk(out.pose(touch)[0], out.pose(touch)[1])
    tb = pts[foot + '_ankle'] + np.array([off[0], off[1], 0.0])
    tb[2] = h
    out.touch[touch] = tuple(tb)
    return out, worst, foot


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('--preview')
    args = ap.parse_args()
    os.makedirs(OUT, exist_ok=True)
    for rel, nm in SOURCES:
        src = os.path.join(GF, rel)
        for h in HEIGHTS:
            an, worst, foot = build(src, h)
            name = f'volley_{nm}_{int(h * 100):03d}'
            an.save(os.path.join(OUT, name + '.anim'))
            print(f'{name}: Fuß {foot}, IK-Fehler {worst * 100:.1f} cm, Ball {tuple(round(v, 2) for v in list(an.touch.values())[0])}')
            if args.preview:
                os.makedirs(args.preview, exist_ok=True)
                t = list(an.touch)[0]
                preview(an, os.path.join(args.preview, name + '.png'), frames=[max(0, t - 12), t - 6, t, t + 6], ball=(lambda b: (lambda f: b))(list(an.touch.values())[0]), title=name)


if __name__ == '__main__':
    main()
