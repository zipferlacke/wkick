#!/usr/bin/env bash
# Natürliche Kommentator-Stimme für die WKick-Desktop-App: Piper (lokale neuronale Sprachausgabe)
# in ein eigenes Python-venv installieren und eine deutsche Stimme laden.
#
#   ./scripts/tts/install_piper.sh                 # Stimme de_DE-thorsten-high
#   ./scripts/tts/install_piper.sh de_DE-karlsson-low
#
# Ablage: ~/.local/share/wkick/piper-venv (Programm) und ~/.local/share/wkick/stimmen (*.onnx).
# Die App findet beides von selbst; ohne Piper nimmt sie die System-Sprachausgabe.
set -euo pipefail
VOICE="${1:-de_DE-thorsten-high}"
BASE="${XDG_DATA_HOME:-$HOME/.local/share}/wkick"
python3 -m venv "$BASE/piper-venv"
"$BASE/piper-venv/bin/pip" install --upgrade pip piper-tts
mkdir -p "$BASE/stimmen"
"$BASE/piper-venv/bin/python" -m piper_tts.download_voices "$VOICE" --data-dir "$BASE/stimmen" \
  || "$BASE/piper-venv/bin/python" -m piper.download_voices "$VOICE" --data-dir "$BASE/stimmen"
echo "Test:"
echo "Tor! Was für ein Treffer!" | "$BASE/piper-venv/bin/piper" -m "$BASE/stimmen/$VOICE.onnx" -f "$BASE/test.wav"
echo "fertig – Probe in $BASE/test.wav. In WKick unter Einstellungen → Kommentator „Piper“ wählen (automatisch, wenn vorhanden)."
