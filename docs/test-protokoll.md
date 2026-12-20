# Test-Protokoll (Fehlersuche)

Einschalten: **Einstellungen → Allgemein → Test-Protokoll: an**. Ab dann wird jede Sitzung
mitgeschrieben, bis es wieder ausgeschaltet wird.

- **Desktop-App:** eine Datei je Sitzung unter `~/.local/share/wkick/protokolle/sitzung-<Datum>.jsonl`
  (wird laufend geschrieben – auch nach einem Absturz ist alles bis kurz davor drin).
- **Browser:** im Pausenmenü „Test-Protokoll speichern“ lädt die Datei herunter.
- **Moment markieren:** Wenn etwas komisch war: **F8** drücken oder im Pausenmenü „Moment markieren“.
  Dann lässt sich die Stelle im Protokoll leicht finden.

Zum Auswerten einfach die `.jsonl`-Datei schicken.

## Was drinsteht

Jede Zeile ist ein JSON-Objekt. `ms` = Millisekunden seit dem Start der App, `k` = Art.
Zeilen aus der Engine haben zusätzlich `"src":"engine"`, `s` (Sekunden seit Anpfiff), `clock`
(Spieluhr) und `tick` (Simulationsschritt).

| Art | Bedeutung |
|---|---|
| `session`, `match_start`, `match_end`, `pause`, `screen` | Ablauf: Einstellungen, Teams, Regeln, Menüs |
| `frame_hitch`, `ui_hitch`, `sim_lag` | Ruckler: ein Bild dauerte lange, Simulation kam nicht hinterher |
| `jump`, `ball_jump`, `ball_bad` | Spieler/Ball versetzt sich in einem Schritt (Glitch), Ball ungültig |
| `slip` | Füße rutschen deutlich (Körper bewegt sich anders als die Animation) |
| `select` | ein Controller steuert jetzt einen anderen Spieler |
| `hold`, `backpass_hold` | Torwart nimmt den Ball auf / gibt ihn ab; Rückpass aufgenommen (Regelfehler) |
| `phase`, `event` | Spielphase (Anstoß, Standard, Tor …) und Ereignisse (Tor, Foul, Karte …) |
| `summary` | alle 5 s: Spielstand, Ball, Ballbesitz, Bildrate, schlechtestes Bild |
| `js_error`, `js_reject`, `console_error`, `console_warn` | Fehler der Oberfläche |
| `pad_connect`, `pad_disconnect` | Controller an/ab |
| `mark` | selbst markierter Moment |

Entwicklung ohne Oberfläche: `WKICK_DIAG=datei.jsonl` schreibt das Engine-Protokoll der nativen
Version in eine Datei.
