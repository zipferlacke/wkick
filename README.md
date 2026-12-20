# WKick – 3D-Fußball (Rust/Bevy → WASM, Web-UI mit wuefl-libs, Tauri)

Ein realistisches Fußballspiel:

- **Gerät:** zu zweit oder zu viert an einem Gerät (Tastatur, Controller), oder online gegeneinander.
- **Online:** offene Lobby ohne Code, privat mit eigenem Code.
- **Daten:** beliebige Vereine und Nationalteams in verschiedenen Saisons, über das eigene Datenformat.
- **Spiel:** Wetter mit echter Ballphysik, Ausdauer, Verletzungen, Fouls, Karten, Wechsel und Taktik.

```
game/        Rust: Simulation (sim/), 3D-Darstellung (render/), JS-Brücke (bridge.rs)
web/         Oberfläche: index.html, css/app.css, js/ (Menüs, Eingabe, HUD, Ton, Online)
web/data/    Datenpakete (mitgeliefert: fiktive Beispielteams)
server/      PHP-Lobby (api.php) – nur Vermittlung, das Spiel läuft direkt zwischen den Rechnern
src-tauri/   Desktop-App (Tauri 2), lädt web/
docs/        datenformat.md
scripts/     build-web.sh, build-desktop.sh, serve.sh, gen_sample_data.py
```

## Bauen & starten

```bash
./scripts/build-web.sh        # Rust → web/pkg (WASM). Erstes Mal dauert's ein paar Minuten
./scripts/serve.sh            # http://localhost:8080/web/
```

- **Desktop-App:** `./scripts/build-desktop.sh`. Unter Linux braucht das zuerst `libwebkit2gtk-4.1-dev` und die anderen Pakete aus der Tauri-Anleitung.
- **Kommentatoren mit natürlicher Stimme (Desktop-App):** Die App richtet [Piper](https://github.com/OHF-Voice/piper1-gpl) (lokale Sprachausgabe, läuft offline) beim ersten Start auf Wunsch selbst ein – oder unter Einstellungen → Kommentatoren → „Natürliche Stimmen einrichten“. Dafür braucht es Python 3 (Fedora: `sudo dnf install python3`); Ablage `~/.local/share/wkick/piper-venv` und `~/.local/share/wkick/stimmen`. Zwei Kommentatoren: Mann & Frau (Standard: thorsten + kerstin), zwei Männer (thorsten + karlsson) oder zwei Frauen (kerstin + ramona); der eine beschreibt das Spiel, der andere liefert Hintergrund und Anekdoten. Ohne Terminal-Alternative: `./scripts/tts/install_piper.sh`. Ohne Piper spricht die System-Sprachausgabe – die klingt unter Linux oft englisch und stockt.
- **Spielerfigur neu bauen:** `python3 scripts/assets/build_player_mh.py` (Quellen vorher mit `scripts/assets/fetch_sources.sh`). Wie Körper, Texturen und Frisuren entstehen: `docs/spielerfigur.md`.
- **Ohne Browser zum Entwickeln:** `cd game && cargo run --release` startet ein Testspiel (Regen) mit Tastatur.
- **Tests:** `cd game && cargo test --release` simuliert komplette Spiele bei jedem Wetter, mit zufälligen Eingaben und Netzwerk-Snapshots. `gf_human_test` prüft die GF-Mensch-Steuerung (Pass, Kraft über die Drückdauer, Schuss, Sprint-Dribbling, Wechseln, Einwurf drehen und ausführen, alle Standards der KI, Unterbrechung, Landepunkt), `bot_test` spielt je zwei Halbzeiten mit Tastatur- und Controller-Eingaben gegen die CPU, `scene_test` die Szenen (siehe unten).
- **Aufnahme zum Prüfen:** `WKICK_SOFTWARE=1 WKICK_WEATHER=clear WKICK_REC=/tmp/rec/einwurf:300 WKICK_BOT=keyboard WKICK_SCENE=throwin cargo run --release` – ein Bot spielt wie ein Mensch (`keyboard` = 8 Richtungen, `pad` = analog), jedes Bild wird als PNG gespeichert (1/30 s Spielzeit pro Bild), dazu `log.txt` mit Eingaben und Spielzustand. Szenen: `play`, `throwin`, `goalkick`, `freekick`, `corner`, `keeper`, `defend`. Ohne Grafikkarte mit `xvfb-run -a`.

Fehlt `web/pkg`, laufen die Menüs trotzdem, nur ohne 3D.



### Stadion und Publikum
Geschlossene Unterrang-Schüssel (auch die Ecken), Oberränge auf allen vier Seiten mit Dach, LED-Band zwischen den Rängen. In den offenen Ecken des Oberrangs stehen die Flutlichtmasten, dahinter sieht man die Umgebung (Bäume, Stadt, Hügel). Das Publikum besteht aus einzelnen 3D-Fans (Low-Poly: Beine, Oberkörper im Trikot, in Vereinsfarbe oder Jacke, Kopf mit Haaren oder Mütze, manche mit Schal) – Kurven stehen, Längsseiten sitzen überwiegend, Gästeblock in der rechten Kurve. Alle Fans einer Gruppe sind ein einziges Mesh mit Vertex-Farben (schnell, auch im Browser); beim Jubeln springen sie und reißen die Arme hoch (`game/src/render/arena.rs`). GF selbst hat nur eine flache Publikums-Textur (256×64) auf den Sitzreihen – die eigenen 3D-Fans sehen besser aus und sind geblieben.

In den vier Ecken des Unterrangs liegen Durchgänge in die Katakomben (dunkle Öffnung mit Rahmen und Notausgang-Schild).
Die Stimmung richtet sich nach dem Spiel: Torgefahr und Standards vor dem Tor machen das Publikum laut (Fans springen auf, Arme hoch), lange ruhige Phasen im Mittelfeld leiser, ein Tor bringt das Stadion zum Beben; bei anhaltend guter Stimmung gibt es Gesänge. Die Choreo wird von der ersten Reihe aus hochgezogen und am Ende wieder nach unten eingerollt.

### Bewegungen (Gameplay Football)
Die Spieler bewegen sich mit der **Bewegungsengine von Gameplay Football**, 1:1 in Rust übersetzt (`game/src/gf/`; GF ist Teil von Google Research Football, Code von Bastiaan Konings Schuiling, gemeinfrei/„Unlicense“, weitergeführt unter Apache-2.0). Die 293 GF-Bewegungsdateien liegen unverändert in `game/data/gf/animations/` und werden wie im Original geladen: gespiegelt, aus den 10 Vorlagen alle erlaubten Übergänge erzeugt – zusammen gut 1450 Bewegungen.

**Bewegungsauswahl wie in GF** (`gf/humanoid.rs` = `humanoidbase.cpp` + `humanoid.cpp` + `humanoid_utils.cpp`): Jede Figur läuft mit 100 Bildern/s. Die KI sagt nur, *was* der Spieler will (Richtung, Tempo, Blick, Pass/Schuss, Annahme, Grätsche, Parade, Jubel – als GF-Befehlsliste wie in `ElizaController::RequestCommand`, `sim/body.rs`). Daraus wählt die Engine genau wie GF: Vorauswahl nach Art, Tempoklasse und Körperausrichtung, beste Richtung (Quadranten), beste Körperdrehung, dann Sortierung nach Priorität, Ruhe-Stufe, Fuß, Körperdrehung, Tempo, Stolperrichtung. Bei Ballaktionen sucht sie die Bewegung, deren Trefferbild den Ball trifft (mit den GF-Mogelgrenzen und der vorhergesagten Ballbahn, wie sie der Spieler eine Reaktionszeit vorher gesehen hat – GF „MentalImage“). Die Körperphysik (`CalculatePhysicsVector`: Trägheit, Kurvengrenze, Luftwiderstand, Wertungen), die Ausrichtung, die Glättung beim Bewegungswechsel und die Haltungs-Versätze (Beine ans echte Tempo, Oberkörper zum Ball, Arme gegen den Gegenspieler) sind die von GF. Position, Tempo und Blickrichtung der Spieler kommen ausschließlich aus der Figur; die Darstellung schreibt die 13 Gelenkdrehungen direkt auf die Knochen (keine Animationsclips, kein Überblenden).

Die frühere eigene Auswahl (`loco.rs`/`act.rs`, Tempostufen, erzeugte Übergänge, Stand-Haltungen, Arm-Überschreibungen) ist raus. Eigene Bewegungen gibt es nur noch **im GF-Format in derselben Sammlung**, aufgerufen über dieselbe Auswahl (`scripts/assets/build_wkick_anims.py` → `game/data/wkick/animations/`, beim Bauen gepackt von `game/build.rs`):
- *Gehen* (≈1,5 m/s, aus der Geh-Aufnahme, Motion Capture): GF kennt unter 1,8 m/s nur Stehen. Schritte geradeaus, mit Richtungswechsel (45–180°), Anlaufen und Anhalten; die Auswahl nimmt sie nur für Gehtempo (Wechsel, Rot, Unterbrechungen, Rückweg). Gekennzeichnet `<wkick_walk>`, als klar markierte Ergänzung in `humanoid.rs`.
- *Selfie, aufs Handy schauen, Foto* (Sonderbewegungen 10/11/12 wie die GF-Jubel-/Kartenbewegungen, Armhaltung per kleiner Inverskinematik, Handy in der Hand): der Flitzer macht auf dem Platz ein Selfie bzw. ein Foto von den Fans, Ordner schauen ab und zu aufs Handy.

Was GF anders macht, gilt jetzt auch hier: zwischen Tastendruck und Ballkontakt vergeht die Ausholbewegung (0,3–0,6 s), aus vollem Lauf dreht man nicht auf der Stelle, Torhüter reagieren mit Reaktionszeit. Den Ball spielt die Figur selbst im Trefferbild – Annahme, Dribbeln, Pass, Schuss, Kopfball, Parade, Fangen, Grätsche, Tackling mit den GF-Rechnungen (`GetTrapVector`, `GetBallControlVector`, `GetShotVector`, …).

**Das ganze Spiel wie in GF** (`game/src/sim/gfm/`, 1:1 aus `match.cpp`, `team.cpp`, `player.cpp`, `referee.cpp`, `refereecontroller.cpp`, `teamAIcontroller.cpp`, `elizacontroller.cpp`, `playercontroller.cpp`, `humancontroller.cpp`, den Feld- und Torwart-Strategien, `AIfunctions.cpp`, `mentalimage.cpp`; Ball = `ball.cpp` in `sim/ball.rs`). Alles läuft in 10-ms-Schritten wie `Match::Process`:
- *Ball:* Schwerkraft, Luftwiderstand, Rasen mit Grashöhe, Aufsprung, Drall aus dem Rasenkontakt, Effet, Pfosten/Latte, weiches Tornetz, Vorhersage über 3 s. Wetter wirkt als Faktor darauf (nasser/verschneiter Rasen, Pfützen, Wind, Luftdichte).
- *Zusammenstöße:* Körper schieben sich nach Gleichgewicht, Blickrichtung und Ballnähe weg, wer zu empfindlich steht, stolpert oder fällt; Tacklings und Grätschen treffen Füße/Unterschenkel; Bälle prallen von Körperteilen ab (geblockte Schüsse).
- *Ballbesitz:* Zeit jedes Spielers zum Ball, daraus Ballbesitz je Mannschaft und der „bestimmte“ Spieler am Ball (mit Hysterese).
- *Mannschaft:* Formation verschiebt sich mit Ball, Ballbesitz und Spielfeldseite, Positionstausch (ungarische Methode), Abseitsfalle, Manndeckung der drei gefährlichsten Gegner, Läufe in die Tiefe, Unterstützung nach vorn. Die WKick-Taktikregler (Mentalität, Abwehrlinie, Breite) wirken auf die GF-Taktikwerte.
- *Spieler:* Verteidigung/Mittelfeld/Angriff/Torwart-Strategie, Kraftfeld zum Freilaufen, „Faulheit“ fern vom Geschehen, Jagen und Stellen, am Ball Pass zum taktisch besser Stehenden mit der sichersten Passbahn, Befreiungsschlag, Schuss nach freier Schussbahn, sonst Dribbling. Stärke und Reaktionszeit hängen vom Schwierigkeitsgrad und der Ermüdung ab.
- *Schiedsrichter:* Aus, Ecke, Abstoß, Einwurf, Abseits (beim Abspiel), Fouls nach GF-Schwere mit Vorteil, Gelb/Rot, Elfmeter. Ergänzung: **Notbremse** – wer allein aufs Tor zuläuft und von hinten gefoult wird, sieht Rot (GF kann sonst nach einer Grätsche nie Rot geben).
- *Mensch:* wie im GF-HumanController (siehe Steuerung).

**Verhalten außerhalb des Spiels:**
- Nach jedem Pfiff (GF-Schiedsrichterpuffer): alle laufen aus und bleiben stehen, schauen zum Ball; bei Gelb/Rot geht der Schiedsrichter zum Spieler und zeigt die Karte, alle schauen zu ihm.
- **Standards wie in GF:** 2 s nach dem Pfiff (mit Karte: nach dem Zeigen) stehen alle per Teleport auf ihren Plätzen – verdeckt durch einen kurzen Kameraschnitt (Abblende); nach weiteren 2 s führt der Schütze aus. Kein Hinlaufen, kein Warten mehr.
- Fouls: der Gefoulte fällt mit der GF-Sturzbewegung; wer Rot sieht, geht nach dem Zeigen der Karte ein paar Schritte Richtung Katakomben – nach 3 s Schnitt, er ist weg, und der Freistoß steht.
- Tor: GF-Jubel (Torschütze zur Ecke, Mitspieler zu ihm, Jubelbewegung), nach gut 6 s Schnitt zur Anstoßaufstellung. **Überspringen:** ab 1 s nach dem Tor Pass/Schuss/Flanke/langer Ball drücken – sofort Schnitt zum Anstoß.
- Wechsel werden bei der nächsten Unterbrechung ausgeführt: der Ausgewechselte geht vom Platz, der Neue steht nach dem Schnitt auf seinem Platz.
- Flitzer: das Spiel ruht, die Spieler bleiben, verfolgen ihn mit dem Blick, einige gehen ein paar Schritte; danach geht es mit einem Freistoß für die Mannschaft am Ball weiter.
- Kein Schattenfleck unter Spielern und Ball: nur der echte Schatten der Pose.

**Tempo wie in GF:** vier Stufen – Stehen, Dribbeln (3,5 m/s), Laufen (5 m/s), Sprint (8 m/s, je nach Schnelligkeit). Ermüdung wie in GF (gelaufener Weg, Ausdauer, Spiellänge) macht langsamer und ungenauer.

**Schiedsrichter und Linienrichter wie in GF** (`game/src/sim/gfm/referee.rs`): Der Schiedsrichter läuft per Kraftfeld mit (zum geglätteten Ballort, weg von der Ballbahn und den Spielern, halbes Tempo), die Linienrichter laufen an der Seitenlinie auf Höhe der Abseitslinie. Bei einer Karte läuft der Schiedsrichter zum Spieler und zeigt sie mit der GF-Bewegung (Karte in der Hand: Modelle aus GF). Bei Rot wartet der Spieler auf die Karte und geht dann mit gesenktem Kopf zur nächsten Stadionecke in die Katakomben.

**Ordner und Flitzer** (`game/src/sim/extras.rs`): 14 Ordner stehen das ganze Spiel über zwischen Bande und Tribüne (Blick zu den Fans, schauen ab und zu aufs Feld). Ein Flitzer kommt aus dem Unterrang: steigt die Stufen herunter, klettert über die Brüstung, springt herunter und setzt über die Werbebande. Die beiden nächsten Ordner gehen an die Bande, steigen hinterher, stellen ihn, nehmen ihn zwischen sich und bringen ihn auf dem kürzesten Weg über die Bande vom Platz – das Spiel geht sofort weiter. Hinter der Bande führen sie ihn am Rand entlang in den Tunnel der nächsten Ecke und gehen danach zurück auf ihren Posten.

**Rasen wie in GF** (`scripts/assets/build_pitch.py` → `web/assets/pitch/`): Grasfoto aus GF mit dem GF-Grundgrün gemischt, großflächige Helligkeitswolken und Abdunklung zum Rand, das Mähmuster (längs und quer) steckt in einer Normal-Map – die Streifen entstehen wie im echten Stadion erst durch das Licht.

**Szenen zum Prüfen** (`game/src/sim/scenes.rs`, Tests in `game/tests/scene_test.rs`, Bewegungsprüfung in `motion_test.rs`): Abstoß (`goalkick_side`), Spielaufbau (`buildup`), Einwurf (`throwin_free`), Doppelwechsel (`substitution`), Flitzer mit Ordnern (`streaker`), Angriff mit Tor bzw. Parade (`attack_goal`, `attack_save`), Zweikämpfe sauber / Grätsche von hinten / Notbremse (`duel_clean`, `duel_yellow`, `duel_red`), Schussfinte (`feint_shot`), Torwart selbst steuern (`keeper_out`). Jede Szene läuft deterministisch ab; die Tests prüfen, dass jeder eine GF-Figur hat, der Körper nicht sichtbar anders läuft als seine Bewegung, niemand beim Laufen wegkippt, nichts außerhalb eines Kameraschnitts springt und der Ablauf stimmt (Foul gepfiffen, Gefoulter stürzt, alle bleiben stehen, Blick zum Schiedsrichter, Platzverweis). Die Engine selbst prüft `gf_engine_test.rs` (Laden, Stehen, Sprint, Drehen, Gehen, Sonderbewegungen). Ansehen: `WKICK_SOFTWARE=1 WKICK_REC=/tmp/rec/x:300 WKICK_SCENE=streaker cargo run --release` (Bilder als PNG); `WKICK_FIXCAM=x,y,höhe,zielx,ziely` feste Kamera, `WKICK_FOCUS=x,y,abstand` Kamera auf eine Stelle, `WKICK_CLOSE=4` Nahaufnahme des Ballführenden.

## Online (PHP-Lobby)

1. Den Ordner `server/` auf einen PHP-Webspace laden (PHP ≥ 7.4 mit `pdo_sqlite`). Der Ordner `server/data/` muss beschreibbar sein.
2. Im Spiel unter *Einstellungen → Lobby-Server* die URL zu `api.php` eintragen.
3. Spiele finden:
   - **Spiel eröffnen** mit „In der Liste anzeigen“: Jeder sieht es unter *Offene Spiele* und tritt ohne Code bei.
   - **Eigener Code** (z. B. `florian`): Der Gegner gibt ihn unter *Mit Code beitreten* ein.
4. Danach verbinden sich die Rechner direkt per WebRTC. Der Host simuliert, der Gast schickt nur seine Eingaben.
5. **Testen ohne Browser:** `cd server/test && npm install && npm test` startet die Lobby mit `php -S`, eröffnet ein Spiel mit Code, tritt mit dem Code bei und baut eine echte WebRTC-Verbindung zwischen zwei Clients auf (mit dem Client-Code des Spiels). Geprüft werden Code-Regeln, Befehle, Spielzustände in Spieltempo und die Laufzeit.
6. **Einstellungen ändern:** Ändert einer Wechselanzahl, Wetter oder Halbzeitlänge, muss der andere bestätigen. Das gilt vor dem Spiel und im Pausenmenü. Lokal ändert man sie einfach.

**Hinter strengen NATs** (z. B. beide im selben Wohnheim) klappt die direkte Verbindung manchmal nicht. Dann einen TURN-Server einrichten, z. B. coturn auf dem NAS, und ihn in `server/config.php` eintragen (siehe `config.example.php`).

## Spielablauf „Klassisch“ (gemeinsam an einem Gerät)

1. **Hauptmenü:** Klassisch, Online oder Solo (Solo folgt später). Wer hier bestätigt, ist der **erste Controller**.
2. **Seiten:** Jedes Gerät schiebt sich selbst nach Heim oder Gast. Eine leere Seite spielt der Computer. Weiter geht es nur über den ersten Controller.
3. **Teams:** Der Bildschirm ist geteilt, jede Seite hat ihren eigenen Cursor in eigener Farbe. Oben stehen Wappen und Name, darunter Saison, Liga und Land. Weiter geht es, wenn beide bestätigt haben. Spielen alle gemeinsam gegen den Computer, schlägt er einen passenden Gegner vor, den man ändern kann.
4. **Trikots:** Jede Seite wählt ihr Trikot, mit Bild und Name.
5. **Vor dem Anpfiff** (sieht aus wie das Pausenmenü):
   - Aufstellung: anklicken für die große Ansicht mit Ersatzbank, vor dem Spiel beliebig tauschen
   - Formation: als Kacheln mit Positions-Chips
   - Taktik: mit dem Ball, gegen den Ball und Standards (Spieler im Strafraum bei Ecken, Konterspieler, Mauer)
   - Einstellungen und Beenden
   Angepfiffen wird, wenn beide „Bereit“ drücken.
6. Danach kommen ein **kurzes Intro** und der **Ladebildschirm**. Er zeigt jeden Schritt der Engine an, z. B. Trikots erzeugen, Pfützen verteilen, Shader übersetzen.
7. **Pause:** dieselbe Übersicht. Wechsel gehen hier nur so oft, wie es eingestellt ist. Die Wechselzahl kannst du unter Einstellungen im Pausenmenü und im Hauptmenü (Einstellungen → Spielregeln) ändern.

Bei mehreren Spielern auf einer Seite bedient nur der erste Controller dieser Seite die Menüs.

**Tastenhinweise:** Unten in jedem Bildschirm (bei geteilten Bildschirmen in jeder Hälfte) steht, welche Taste was macht. Die Symbole passen zum Gerät, das die Seite bedient:
- Xbox: A B X Y
- PlayStation: ✕ ○ □ △
- Switch: B A Y X
- Tastatur: die belegte Taste

Änderst du die Tastenbelegung, ändern sich die Hinweise mit. Überall gilt dieselbe Belegung: Bestätigen = A / Pass-Taste, Zurück = B / Flanken-Taste, Reiter = LB/RB. Linker oder rechter Stick bzw. Steuerkreuz bewegen den Cursor im Raster; auf Wählfeldern blättern sie mit links und rechts.

**Pause:** Im Pausenmenü zeigt die Aufstellung für jeden Spieler Ausdauer, Karten und Verletzungen an. Darunter stehen Wechselvorschläge (verletzt, müde, Gelb-Rot-Gefahr), jeweils mit passendem Bankspieler, die sich mit einem Klick ausführen lassen. Im Spiel weist eine Einblendung auf müde Spieler hin.
Im Menü gilt pro Tastatur: Bewegungstasten = Cursor, Pass-Taste = Bestätigen, Flanken-Taste = Zurück.
Bei Controllern bewegt der Stick bzw. das Steuerkreuz den Cursor, A bestätigt, B geht zurück.

## Steuerung

| Aktion | Controller | Tastatur 1 | Tastatur 2 |
|---|---|---|---|
| Laufen | linker Stick / Steuerkreuz | WASD | Pfeiltasten |
| Pass (halten = weiter) / Abwehr: Druck machen | A | J | . (oder Num 1) |
| Schuss (halten = Kraft) / Abwehr: Grätsche | X | K | - (oder Num 2) |
| Flanke / hoher Ball / Abwehr: Druck machen | B | L | Ö (oder Num 3) |
| langer Ball in den Lauf / Abwehr: Torwart raus | Y | I | Ä (oder Num 5) |
| Sprint | RT | Shift | Shift rechts (oder Num 0) |
| Spielerwechsel (mit Ball: Mitspieler startet in die Tiefe) | LB | Q | , (oder Num 4) |
| Abwehr: Mitspieler presst | RB | E | Ü (oder Num 6) |
| Trick-Taste: halten = Dribbeln (langsam, Ball eng; im Stand zum Tor drehen; mit Sprint: Ball vorlegen) | LT | F | # (oder Num 8) |
| Finte: Trick-Taste halten + Schuss bzw. Pass (Stick = Richtung) | LT + X / A | F + K / J | |
| Tricks: Trick-Taste halten + Stick kurz antippen (siehe unten) | LT + Stick | F + WASD kurz antippen | # + Pfeiltaste kurz antippen |
| Lupfer / Beinschuss / Hackenpass: Trick-Taste + Flanke / langer Ball / Pass mit Stick zurück | LT + B / Y / A | F + L / I / J | # + Ö / Ä / . |
| Hochhalten: Trick-Taste zweimal drücken und halten (mit Stick im Gehen) | LT, LT | F, F | #, # |
| Pause | Start | Esc | Rücktaste |

- **Finten:** Trick-Taste halten und Schuss (oder Pass, Flanke, langer Ball) drücken: Der Spieler holt mit der echten GF-Bewegung aus und bricht kurz vor dem Ballkontakt ab, der Ball bleibt am Fuß. Computer-Verteidiger werfen sich manchmal in die vermeintliche Schuss-/Passbahn (Grätsche) – gute Verteidiger und hohe Schwierigkeit seltener, gegen gute Dribbler öfter.
- **Tricks:** Trick-Taste halten und den Stick kurz antippen (raus und gleich wieder loslassen; nur halten ist normales enges Dribbeln). Die Richtung zählt relativ zur Blickrichtung: nach vorn = Übersteiger (abwechselnd links/rechts), zur Seite = Körpertäuschung (rechts antäuschen, links weg bzw. umgekehrt), schräg zurück = Roulette zu der Seite, ganz zurück = Ball mit der Sohle zurückziehen und umdrehen. Mit der Trick-Taste gehalten: Flanke = Lupfer, langer Ball = Beinschuss (der Ball geht durch die Beine eines nahen Gegners, der sich erst umdrehen muss), Pass mit Stick nach hinten = Hackenpass zum Mitspieler. Trick-Taste zweimal kurz drücken und halten = Hochhalten (Ball hochholen, dann abwechselnd links/rechts; mit Stick im Gehen), loslassen beendet es. Wie sauber ein Trick gelingt, hängt am Dribbel- und Ballkontrollwert: schwache Techniker spielen den Ball ungenauer weg und verlieren ihn beim Hochhalten schneller. Computer-Verteidiger fallen bei Übersteiger, Körpertäuschung und Roulette manchmal auf die angetäuschte Richtung herein (wie bei den Finten).
- **Volley:** Fliegt der Ball (Flanke, hoher Pass, beim Hochhalten), Schuss drücken und halten (Kraft) und im richtigen Moment loslassen: Der Spieler nimmt den Ball direkt aus der Luft. Zu früh losgelassen, muss er auf den Ball warten und trifft ihn schlechter, viel zu spät, ist der Ball vorbei. Je höher der Ball, desto schwerer; der Volley-Wert des Spielers hilft. Kopfbälle gehen genauso (Schuss bei Ball in Kopfhöhe). Beim Hochhalten reicht die Schuss-Taste (auch mit gehaltener Trick-Taste – dort ist es keine Finte).
- **Kommentator:** spricht zu den Szenen und erzählt in ruhigen Phasen etwas zu den Mannschaften: Derby, Saisonbilanz (Punkte pro Spiel, Tabellenplatz aus den Teamdaten), Vereinsgeschichte, Torjäger und Vorlagengeber der Saison, junge und erfahrene Spieler, Taktik. Nach Schüssen, Toren oder Fouls kommt manchmal eine Zusatzinfo zum Spieler (Saisontore, erstes Saisontor, Kartenkonto).
