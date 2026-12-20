#!/usr/bin/env bash
# Natürliche Kommentator-Stimme für die WKick-Desktop-App: Piper (lokale neuronale Sprachausgabe)
# in ein eigenes Python-venv installieren und eine deutsche Stimme laden.
#
#   ./scripts/tts/install_piper.sh                 # Stimmen de_DE-thorsten-high + de_DE-kerstin-medium
#   ./scripts/tts/install_piper.sh de_DE-karlsson-low de_DE-ramona-low
#
# Einfacher: die Desktop-App richtet das selbst ein (Einstellungen → Kommentatoren).
#
# Ablage: ~/.local/share/wkick/piper-venv (Programm) und ~/.local/share/wkick/stimmen (*.onnx).
# Die App findet beides von selbst; ohne Piper nimmt sie die System-Sprachausgabe.
set -euo pipefail
VOICES=("${@:-de_DE-thorsten-high de_DE-kerstin-medium}")
read -r -a VOICES <<< "${VOICES[*]}"
VOICE="${VOICES[0]}"
BASE="${XDG_DATA_HOME:-$HOME/.local/share}/wkick"
python3 -m venv "$BASE/piper-venv"
"$BASE/piper-venv/bin/pip" install --upgrade pip piper-tts
mkdir -p "$BASE/stimmen"
for V in "${VOICES[@]}"; do
  "$BASE/piper-venv/bin/python" -m piper.download_voices "$V" --download-dir "$BASE/stimmen" \
    || "$BASE/piper-venv/bin/python" -m piper_tts.download_voices "$V" --data-dir "$BASE/stimmen"
done
echo "Test:"
echo "Tor! Was für ein Treffer!" | "$BASE/piper-venv/bin/piper" -m "$BASE/stimmen/$VOICE.onnx" -f "$BASE/test.wav"
echo "fertig – Probe in $BASE/test.wav. WKick nimmt die Stimmen automatisch (Einstellungen → Kommentatoren)."
