#!/usr/bin/env python3
"""Packt alle Bewegungsdateien (GF-Format .anim) in eine Textdatei, die das Spiel einbindet.

Quellen:
  game/data/gf/animations/**      – Gameplay Football (gemeinfrei), Pfad im Spiel „media/animations/…“
  game/data/wkick/animations/**   – eigene Bewegungen im selben Format, Pfad „media/animations/wkick/…“

Ausgabe: game/data/animations.pack (nur zum Ansehen; das Spiel packt beim Bauen selbst, build.rs)
"""
import os, sys
root = os.path.join(os.path.dirname(os.path.abspath(__file__)), '..', '..', 'game', 'data')
out = []
for base, prefix in [('gf/animations', 'media/animations'), ('wkick/animations', 'media/animations/wkick')]:
    d = os.path.join(root, base)
    if not os.path.isdir(d):
        continue
    for dp, _, fs in os.walk(d):
        for f in fs:
            if not (f.endswith('.anim') or f.endswith('.anim.util')):
                continue
            full = os.path.join(dp, f)
            rel = os.path.relpath(full, d).replace(os.sep, '/')
            with open(full, encoding='utf-8', errors='replace') as fh:
                text = fh.read()
            out.append((prefix + '/' + rel, text))
out.sort()
with open(os.path.join(root, 'animations.pack'), 'w', encoding='utf-8') as fh:
    for p, t in out:
        fh.write('### ' + p + '\n')
        fh.write(t)
        if not t.endswith('\n'):
            fh.write('\n')
print(len(out), 'Bewegungen gepackt')
