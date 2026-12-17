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
| Finte: Trick-Taste halten + Schuss bzw. Pass/Flanke/langer Ball (Stick = Richtung) | LT + X / A | F + K / J | |
| Pause | Start | Esc | Rücktaste |

- **Finten:** Trick-Taste halten und Schuss (oder Pass, Flanke, langer Ball) drücken: Der Spieler holt mit der echten GF-Bewegung aus und bricht kurz vor dem Ballkontakt ab, der Ball bleibt am Fuß. Computer-Verteidiger werfen sich manchmal in die vermeintliche Schuss-/Passbahn (Grätsche) – gute Verteidiger und hohe Schwierigkeit seltener, gegen gute Dribbler öfter.
- **Torwart selbst steuern:** Ist der Ball in der Nähe des eigenen Tors (30 m), wählt die Wechsel-Taste den Torwart. Dann läufst du mit ihm raus und verkürzt den Winkel; solange der Gegner das Tor bedroht, wechselt das Spiel nicht von selbst weg. Paraden macht der Torwart weiter selbst (wie in GF). Hält er den Ball in der Hand, bekommst du ihn automatisch: Pass = Abwurf, Flanke/langer Ball = Abschlag, Richtung mit dem Stick.
- **Steuerung wie in GF:** Der Stick wirkt erst ab drei Viertel Ausschlag (sonst stehen); ohne Taste läuft man, mit Sprint sprintet man, mit Dribbeln geht man langsam mit dem Ball. Dieselbe Taste macht je nach Lage Angriff oder Abwehr: Hat die eigene Mannschaft den Ball (eher), spielst du, sonst verteidigst du. Die Auswahl springt wie in GF automatisch auf den Spieler, der am ehesten an den Ball kommt; die Wechsel-Taste wählt selbst.
- **Standards (Einwurf, Freistoß, Ecke, Elfmeter):** Du bekommst den Schützen; die Kamera springt hinter ihn – tief bei Einwurf, Elfmeter und Freistößen bis 35 m vor dem Tor, sonst hoch mit Überblick; die Dribbel-Taste (LT / F) wechselt die Ansicht. Gedreht wird relativ zur Kamera: Stick bzw. A/D nach links/rechts drehen ihn, solange gehalten wird (beim Einwurf nur ins Feld). Abstoß macht wie in GF der Torwart selbst; den Abwurf aus der Hand steuerst du (siehe oben).
- **Hohe Bälle:** Ein gelber Ring markiert, wo der Ball aufkommt.
- **Torwart am Fuß:** Ein Rückpass zum Torwart wird vom Menschen weitergespielt; danach springt die Steuerung zurück auf den Feldspieler.
- **Fouls:** Ein Hinweis nennt den Grund (z. B. „von hinten in die Beine“, „Grätsche – Ball verfehlt“, „Rempler“). Ein Tackling, das den Ball erreichen kann, ist nie ein Foul.
- **Tastatur 2** funktioniert ohne Ziffernblock (Laptop); hat die Tastatur einen, gehen dessen Tasten zusätzlich.
- **Spieler hinzufügen:** auf dem Seiten-Bildschirm unter „Spieler hinzufügen“ – Controller per USB/Bluetooth verbinden und Bestätigen (A / ✕) drücken, oder Tastatur 2 per Knopf dazunehmen. Versehentliche Tasten fügen niemanden hinzu.
- **Reihenfolge / Entfernen:** Nr. 1 ist der erste Controller. Nr. 1 wählt eine Zeile und schiebt sie mit LB/RB (Q/E) hoch/runter, X (K) entfernt. Mitspieler steigen mit Zurück am eigenen Gerät aus. Mit der Maus über die Pfeile/× in der Zeile. Allein spielen: eigenes Gerät auf „Heim“ lassen, Gast spielt der Computer.
- **Start-Intro:** animiertes Logo mit eigener Erkennungsmelodie (A – D – E – A über G → D), überspringbar mit jeder Taste, abschaltbar unter Einstellungen → Allgemein. Im Browser erscheint zuerst „Drücke eine Taste“, weil Ton erst nach einer Eingabe erlaubt ist.
- **Musik:** eingebaute synthetische Menü- und Intro-Musik; eigene Dateien über `web/audio/music.json`.
- **Tastenbelegung:** frei änderbar unter *Einstellungen → Tastenbelegung*.
- **Passhilfe:** je Gerät unter *Einstellungen → Controller* einstellbar (manuell, halb, voll).
- **Menüs:** komplett mit Controller oder Pfeiltasten bedienbar. Enter/A wählt aus, Esc/B geht zurück, Q/E bzw. LB/RB wechseln die Reiter.

## Pässe und Schüsse (wie in GF)

**Stärke über die Drückdauer:** kurz tippen = schwach, lange halten = fest; spätestens nach 0,5 s wird ausgeführt, die Kraftanzeige füllt sich in 1 s. Die Richtung gibt der Stick vor, die GF-Automatik (`AI_GetPass`) sucht den Mitspieler in dieser Richtung und gleicht Richtung und Kraft teilweise an.

| Aktion | Verhalten |
|---|---|
| **Pass** | flach zum Mitspieler in Stick-Richtung (Automatik: Richtung 40 %, Kraft 70 %). |
| **Langer Ball** | flach in den Lauf, ein Stück vor den Mitspieler (Richtung 20 %, Kraft 70 %). |
| **Hoher Ball / Flanke** | hoch zum Mitspieler (Richtung 20 %, Kraft 50 %). |
| **Schuss** | aufs Tor; die Stick-Richtung bestimmt die Ecke, Kraft über die Drückdauer. |

- **Passhilfe** (je Gerät): *halb* = GF-Werte wie oben, *manuell* = Automatik auf ein Viertel, *voll* = ganz automatisch.
- Zwischen Tastendruck und Ballkontakt liegt die Ausholbewegung; ist man nicht am Ball, wartet die Aktion bis zu 2 s auf den Ball (Direktabnahme).

## Profile und eigene Belegung

Unter *Einstellungen → Steuerung* im Hauptmenü und unter *Einstellungen* im Pausenmenü stellst du pro Tastatur bzw. Controller ein:

- **Profil:**
  - *FIFA Standard*
  - *Alternativ* – Schuss auf B/○, Flanke auf X/□, Sprint auf RB
  - *Nintendo-Anordnung* – A rechts
  - *Eigene Belegung* – jede Aktion antippen, dann die gewünschte Taste drücken; Doppelbelegungen werden getauscht
- **Passhilfe.** Änderst du sie im Pausenmenü, gilt sie sofort.

Xbox und PlayStation haben die vier Aktionstasten an derselben Stelle, nur die Symbole unterscheiden sich. Die Hinweise im Menü zeigen automatisch die passenden Symbole.
Das Profil wird pro Controller-Modell gespeichert.

## Wie realistisch ist die Physik?

- **Ball** (GF `ball.cpp`): Er wird nie an Spieler „gezogen“. Schwerkraft, Luftwiderstand, Rasenreibung mit Grashöhe, Aufsprung, Drall aus dem Rasenkontakt und Effet; Pfosten, Latte, weiches Tornetz, Abpraller an Körperteilen.
- **Spieler:** Sie spielen den Ball nur im Trefferbild ihrer Bewegung, wenn er erreichbar ist; Annahme, Dribbling, Pass und Schuss hängen von Technik, Tempo und Körperausrichtung ab (GF-Rechnungen). Tackling und Grätsche spielen den Ball, wenn er erreichbar ist – sonst trifft man die Beine.
- **Wetter:** Nässe lässt den Ball flacher und weiter rollen, Pfützen bremsen und spritzen, Schnee bremst stark und dämpft den Aufsprung, Wind trägt hohe Bälle, Kälte macht die Luft dichter, Nebel nimmt Sicht.
- **Ausdauer:** wie in GF über den gelaufenen Weg und die Ausdauer; müde Spieler sind langsamer und ungenauer, faulere Laufwege fern vom Ball.
- **Fouls:** GF-Schwere (Zeitpunkt, Ballnähe, von hinten), Vorteil, Elfmeter, Gelb, Gelb-Rot, Rot bei Notbremse.
- **Wechsel:** Die Anzahl ist frei einstellbar. Wechsel werden bei der nächsten Unterbrechung ausgeführt.
- **Nachspielzeit:** hängt von Toren, Wechseln und Unterbrechungen ab.

## Echte Ligen (Bundesliga, La Liga, Premier League 2015/16–2024/25)

```bash
pip install pandas numpy pyreadr
python3 scripts/data/build_leagues.py                       # nur echte Statistik
python3 scripts/data/build_leagues.py --fifa male_players.csv   # zusätzlich FIFA/EA-FC-Werte (Kaggle)
```

Das Skript lädt die freien Daten aus [worldfootballR_data](https://github.com/JaseZiv/worldfootballR_data) (FBref-Saisonstatistik jedes Spielers, Transfermarkt-Kader) und baut je Liga ein Paket mit allen Vereinen und Saisons: 94 Vereine, 580 Mannschafts-Saisons, gut 14 800 Spieler-Saisons. Die Pakete landen in `web/data/teams/real/` und werden über `web/data/index.local.json` geladen – beides ist nicht im Repo (echte Namen, nur privat).

- **Stärke:** Marktwert (altersbereinigt, im Vergleich zur Liga und Saison) und Leistung: Spielanteil, Tabellenplatz der Mannschaft, Werte pro 90 Minuten in der Positionsgruppe. Spieler mit wenig Minuten erben einen Teil aus ihren anderen Saisons.
- **Einzelwerte** aus der Statistik: Schuss (Tore, xG, Schüsse aufs Tor), Pass (Quote, progressive und lange Pässe, Schlüsselpässe), Übersicht (Schlüsselpässe, xA), Dribbeln (erfolgreiche Dribblings, Ballführung), Zweikampf und Deckung (Tacklings, Zweikampfquote, Abfangen, Blocks), Kopfball und Kraft (Kopfballduelle, Größe), Aggressivität (Fouls, Karten), Ausdauer (Spielanteil, Balleroberungen), Torwart (Paradenquote, Zu-null-Spiele). Tempo schätzt das Skript aus Dribblings und Ballführung, Alter und Größe – genauer wird es mit FIFA-Werten.
- **Mit FIFA-CSV** (z. B. Kaggle „EA Sports FC 24 complete player dataset“, FIFA 15–FC 24): FIFA zählt 55 %, die echte Statistik 45 %. So rücken Spieler, die FIFA unterschätzt hat, nach oben, und Stars, die nachgelassen haben, nach unten.
- **Dazu:** Rückennummer, Position, Größe, starker Fuß (Transfermarkt), Formation aus den Stammspielern, Taktik (Mentalität aus den Toren, Pressing aus den Balleroberungen), Vereinsfarben (`scripts/data/clubs.py`), Saisonstatistik je Spieler (`stats`).

## Noch offen / Ideen für die nächsten Schritte

- Touch-Steuerung: Die Eingabe-Schicht ist schon darauf vorbereitet (`input.js`).
- Wiederholungen, Elfmeterschießen, Verlängerung, Turniere und Ligen.
- Bessere Spielermodelle (glTF mit Skelett-Animationen statt Grundkörpern) und Rückennummern.
- Online-Vorhersage für den Gast. Bisher hat er die Verzögerung „Hinweg + Rückweg“; im selben Land ist das gut spielbar.
- Importer, der Kader aus eigenen Tabellen, z. B. von Wikidata, ins Paketformat umwandelt.

## Pause & Highlights

- **Pausenmenü (gemeinsam):** Jeder zugeordnete Controller kann es bedienen – Fortsetzen, Mannschaft, Einstellungen & Steuerung, Highlights, Statistik, Spiel beenden.
- **Mannschaft / Einstellungen** öffnen die geteilte Ansicht. Zurück ins Pausenmenü geht es erst, wenn **alle Seiten „Fertig“** gedrückt haben (online sofort, man ist allein am Bildschirm).
- **Lokal darf jeder Controller eines Teams eingeben** (Menüs, Aufstellung, Taktik) – nicht nur der erste. Die Computer-Seite bedient der erste Controller.
- **Highlights:** Die letzten 3 Minuten werden mit 30 Bildern/s aufgezeichnet; Tore, Pfosten/Latte, Paraden, Elfmeter und Platzverweise werden markiert. Abspielen: Bestätigen = Pause, links/rechts = 2 s spulen, oben/unten = Zeitlupe, Zurück = Ende.
- Engine-Funktionen: `replay_start()`, `replay_frame(snapshot)`, `replay_stop()` – die Anzeige läuft dabei über eine eigene Anzeige-Simulation, das Spiel bleibt unangetastet.

## Desktop-App (Tauri) – Kurzfassung

```bash
cd src-tauri
cargo tauri build   # baut vorher automatisch das Spiel nach WebAssembly (scripts/build-web.sh)
cargo tauri dev     # Entwicklung, schnellerer Debug-Build
```
Die fertigen Pakete (.rpm/.deb/AppImage) liegen unter `src-tauri/target/release/bundle/`.

## Spielerfiguren

- Spielerfigur aus **Gameplay Football** (gemeinfrei): Körper (`fullbody.ase`) mit dem GF-Skelett (13 Gelenke) und den Gewichten aus der Datei, 6 Frisuren, Trikot/Hose/Stutzen als eine Textur im GF-UV-Layout (`gf_kit_image`: Grundfarben, Streifen/Ringel/Hälften, Ärmel), Normal-Maps für Arme und Knie, 4 Hauttöne. Schiedsrichter und Ordner nutzen dieselbe Figur, Karten aus GF.
- Größe und Körperbau je Spieler (Spieler-Editor, Format in `docs/datenformat.md`); ältere Frisurnamen werden zugeordnet, Bärte/Sommersprossen der alten Figur gibt es nicht mehr.
- Modell neu bauen: `python3 scripts/assets/build_gf_player.py` (liest die GF-Daten aus `.assets-src/gf`) → `web/assets/players/player.glb`.
- Entwickler (nativ): `WKICK_CPU=1` Computer gegen Computer, `WKICK_CLOSEUP=<Spieler>` Kamera nah am Spieler, `WKICK_PREVIEW=datei.json` Editor-Vorschau, `WKICK_SHOT=bild.png:10` Bildschirmfoto nach 10 s.

## Tastenhilfe am Spieler & Auflösung

- Unten links steht dauerhaft die volle Belegung je Spieler (fast durchsichtig) – Tastatur als echte Tastenanordnung (WASD-Pyramide, J/K/L/I usw., auch eigene Belegungen), Controller als Knopf-Raute mit Schultertasten im Stil des Geräts.
- Klein über dem gesteuerten Spieler: Pass/Schuss/Flanke/Steil (oder alle Tasten). Beides je Gerät einstellbar (Einstellungen → Steuerung bzw. Pause → Einstellungen).
- Die Beschriftung wechselt mit/gegen den Ball (z. B. Schuss ↔ Grätsche).
- Einstellungen → Allgemein → Auflösung: 100 … 50 % Render-Auflösung für mehr Leistung.

## Kommentar, Publikum, Stimmung, Schnellwechsel

- **Kommentator** auf Deutsch über die Sprachausgabe des Systems (Web Speech API) mit Untertiteln: Begrüßung, Schüsse, Paraden, Tore mit Spielstand/Ausgleich/Doppelpack, Fouls, Karten, Ecken, Wechsel, Halbzeit, Abpfiff, Füllsätze zu Ballbesitz/Wetter. Einstellungen → Allgemein: Sprache + Untertitel / nur Untertitel / aus, Stimme, Lautstärke. Unter Linux braucht WebKitGTK dafür eine installierte Sprachausgabe (z. B. speech-dispatcher mit deutscher Stimme); sonst erscheinen nur die Untertitel.
- **Publikum:** Raunen bei Chancen, Pfiffe/Buhrufe bei Fouls der Gäste, Applaus, Gesänge mit Klatschen nach Toren und zwischendurch.
- **Stimmung (zufällig je Spiel):** Choreografie in Vereinsfarben hinter dem Tor, Pyrotechnik im Fanblock (Anpfiff, nach Toren, zwischendurch – öfter). Selten und höchstens einmal je Spiel, gegen Ende der 1. oder in der 2. Halbzeit: eine Fackel fliegt auf den Platz (ca. jedes 8. Spiel) oder ein Flitzer (ca. jedes 20. Spiel). Entwickler: `WKICK_ATMOS=all`.
- **Kamera-Regie (TV-Kamera):** ruhig wie im Fernsehen (weiche Feder mit begrenztem Schwenktempo), fährt nie in die Tribüne. Vorausschau in Ballrichtung, zoomt bei langen Bällen auf, Torschütze nah beim Jubel, Elfmeter hinter dem Schützen, Ecke mit Strafraum, Einwurf/Abstoß passend; zeigt Flug und Landung der Fackel und folgt dem Flitzer.
- **Spielunterbrechung** (Flitzer oder Fackel auf dem Platz): Der Flitzer klettert aus der Tribüne über die Werbebande, läuft im Zickzack übers Feld, schlägt Haken; Ordner kommen vom Spielfeldrand, fangen ihn und führen ihn ab. Die Spieler stehen in kleinen Gruppen zusammen und reden, einzelne holen sich am Rand etwas zu trinken, die Torhüter gehen in ihr Tor; alle schauen immer wieder zum Geschehen und weichen aus. Weiter geht es mit einem Freistoß für die Mannschaft am Ball, wenn alle vom Platz sind (Fackel: ca. 15 s). unten steht „Überspringen“ mit dem Bestätigen-Knopf jedes Spielers (= Pass-Taste: A/✕, J, . …). Haben alle gedrückt, geht es sofort weiter (online zählen beide Seiten).
- **Schnellwechsel:** Bei Ecke, Einwurf, Abstoß, Freistoß oder Foul schiebt sich je eigenem Team ein Vorschlag herein (Heim links, Gast rechts) – immer nur eine Personalie (verletzt, müde, Gelb-Rot-Gefahr). Annehmen: View/Share/− bzw. Tastatur 1: `1`, Tastatur 2: Enter. Ablehnen: rechten Stick drücken (R3) bzw. `2` / `+`. Ohne offenen Vorschlag fordert die Annehmen-Taste selbst einen an.
- **Radar** unten rechts mit allen Spielern (eigene Spieler mit Farbring), ein-/ausblendbar im Pausenmenü und unter Einstellungen.

## Standards ausführen (Einwurf, Ecke, Freistoß, Elfmeter)

- **Ablauf wie in GF:** Pfiff → 2 s auslaufen → Schnitt, alle stehen auf ihren Plätzen → 2 s → Ausführung. Die CPU führt sofort aus, du drückst, wann du willst.
- **Zielen:** Stick seitlich oder A/D bzw. Pfeil links/rechts drehen die Richtung gleichmäßig nach links/rechts.
- **Kraft:** Pass/Schuss/Flanke halten – wie im Spiel.
- Abstoß macht der Torwart selbst (wie in GF), den Abwurf aus der Hand steuerst du.

## Mitspieler im Spiel

- Bei eigenem Ballbesitz laufen sich die Mitspieler frei (Kraftfeld wie in Gameplay Football, siehe oben): Raum mit freier Passlinie, Abstand zueinander, nie im Abseits, einzelne Läufe in die Tiefe.
- Gegen den Ball decken sie die gefährlichsten Gegner, die zwei Nächsten jagen den Ballführenden; stehende Spieler drehen sich zum Ball.
