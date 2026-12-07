#!/usr/bin/env bash
# Lädt die freien Quellen für die Spielerfiguren (nur nötig, um player.glb neu zu bauen):
#  - MPFB2 / MakeHuman: Basismodell, Körper-Formen, Mixamo-Skelett + Gewichte (Assets CC0)
#  - CMU Motion Capture (BVH-Umwandlung von B. Hahne, frei nutzbar)
set -euo pipefail
OUT="${1:-$(dirname "$0")/../../.assets-src}"
mkdir -p "$OUT" && cd "$OUT"
if [ ! -d mpfb ]; then
  git clone -q --depth 1 --filter=blob:none --sparse https://github.com/makehumancommunity/mpfb2 mpfb
  (cd mpfb && git sparse-checkout set --skip-checks src/mpfb/data/3dobjs src/mpfb/data/mesh_metadata src/mpfb/data/rigs/standard src/mpfb/data/targets/macrodetails LICENSE.ASSETS.md)
fi
if [ ! -d cmu ]; then
  git clone -q --depth 1 --filter=blob:none --sparse https://github.com/una-dinosauria/cmu-mocap cmu
  (cd cmu && git sparse-checkout set --skip-checks data/002 data/008 data/009 data/010 data/011 data/013 data/016 data/035 README.md READMEFIRST.txt)
fi
echo "Quellen in $OUT"
