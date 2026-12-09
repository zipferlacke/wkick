#!/usr/bin/env python3
"""
Baut die Rasen-Texturen nach Gameplay Football (proceduralpitch.cpp, gemeinfrei):

  web/assets/pitch/grass.png      – Grastextur (seamlessgrass08 aus GF) gemischt mit dem
                                    GF-Grundgrün (70 % Grün, 30 % Foto), nahtlos kachelbar
  web/assets/pitch/mow_normal.png – Normal-Map über das ganze Spielfeld: Mähmuster in Längs- und
                                    Querrichtung wie im Original (Streifen 11 m bzw. 5,5 m),
                                    die Streifen entstehen erst durch das Licht (je nach Blickwinkel)

Der großflächige Helligkeitsverlauf (Perlin-Rauschen, Abdunklung zum Rand) kommt im Spiel als
Vertex-Farbe auf ein feines Gitter (render/stadium.rs).

Aufruf:  python3 scripts/assets/build_pitch.py [quellordner]   (Quellen: fetch_sources.sh)
"""
import math
import os
import sys

import numpy as np
from PIL import Image

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), '..', '..'))
SRC = sys.argv[1] if len(sys.argv) > 1 else os.path.join(ROOT, '.assets-src')
GF = os.path.join(SRC, 'gf', 'third_party', 'gfootball_engine', 'data', 'media', 'textures', 'pitch')
OUT = os.path.join(ROOT, 'web', 'assets', 'pitch')

# Spielfeld wie im Spiel (env.rs): 105 × 68 m, Rasenfläche ringsum etwas größer
PITCH_L, PITCH_W = 105.0, 68.0
GRASS_L, GRASS_W = PITCH_L + 16.0, PITCH_W + 14.0


def grass_tile():
    tex = np.asarray(Image.open(os.path.join(GF, 'seamlessgrass08.bmp')).convert('RGB'), dtype=np.float32)
    # GetPitchDiffuseColor: Grundgrün (r:b-Verhältnis 0,5 → 1,0) × Helligkeit 2, 30 % Foto
    contrast, rtob, bright = 0.4, 1.0, 2.0
    base = np.array([(35 - contrast * 10) * rtob * bright, 46 * bright, (25 - contrast * 10) * (2 - rtob) * bright])
    mix = base * 0.7 + tex * 0.3
    img = Image.fromarray(np.clip(mix, 0, 255).astype(np.uint8))
    return img.resize((1024, 1024), Image.LANCZOS)


def curve(v, s):
    return v * (1 - s) + (-np.cos(v * math.pi) * 0.5 + 0.5) * s


def smooth_dir(coord, sharp):
    it = np.floor(coord)
    bias = coord - it
    bias = np.sin(bias * 2 * math.pi) * 0.5 + 0.5
    for _ in range(sharp):
        bias = curve(bias, 1.0)
    return bias * 2.0 - 1.0


def mow_normal(w=1024, h=704, repeat=1.0):
    xs = (np.arange(w) + 0.5) / w * GRASS_L - GRASS_L / 2
    ys = (np.arange(h) + 0.5) / h * GRASS_W - GRASS_W / 2
    X, Y = np.meshgrid(xs, ys)
    inside = (np.abs(X) < PITCH_L / 2) & (np.abs(Y) < PITCH_W / 2)
    rep = 11.0 * repeat
    sharp = 7 if repeat > 0.75 else 5
    nx = np.where(inside, smooth_dir(Y / rep, sharp) * 0.10, 0.0)
    ny = np.where(inside, smooth_dir(X / rep, sharp) * 0.12, 0.0)
    # (feines Rauschen des Originals liefert hier die Grastextur)
    n = np.stack([nx, ny, np.ones_like(nx)], -1)
    n /= np.linalg.norm(n, axis=-1, keepdims=True)
    # Bildzeile 0 = Seite y = -GRASS_W/2; Tangentenraum: u = Längsachse, v = Breite
    rgb = (n * 0.5 + 0.5) * 255
    return Image.fromarray(np.clip(rgb, 0, 255).astype(np.uint8))


def main():
    os.makedirs(OUT, exist_ok=True)
    grass_tile().save(os.path.join(OUT, 'grass.png'), optimize=True)
    mow_normal().save(os.path.join(OUT, 'mow_normal.png'), optimize=True)
    for f in ('grass.png', 'mow_normal.png'):
        print(f, os.path.getsize(os.path.join(OUT, f)) // 1024, 'KB')


if __name__ == '__main__':
    main()
