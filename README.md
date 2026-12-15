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
- **Tests:** `cd game && cargo test --release` simuliert komplette Spiele bei jedem Wetter, mit zufälligen Eingaben und Netzwerk-Snapshots. `play_test` prüft die Grundsteuerung wie ein Mensch (Ball am Fuß, Drehen, Sprint, Pass, Schuss, Annahme), `bot_test` spielt je zwei Halbzeiten mit Tastatur- und Controller-Eingaben gegen die CPU. `setpiece_test` prüft Einwurf, Abstoß, Torwart mit Ball, Torwart raus und Zweikämpfe.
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

Was GF anders macht, gilt jetzt auch hier: zwischen Tastendruck und Ballkontakt vergeht die Ausholbewegung (0,3–0,6 s), aus vollem Lauf dreht man nicht auf der Stelle, Torhüter reagieren mit Reaktionszeit. Der Ballkontakt selbst (Richtung/Kraft von Annahme, Dribbeln, Pass, Schuss, Parade) läuft im GF-Trefferbild über die bisherigen Ballregeln, bis die GF-Ballphysik portiert ist.

**Spiel-KI wie in GF** (`game/src/sim/gf.rs`, portiert aus `teamAIcontroller.cpp`, `elizacontroller.cpp`, `playercontroller.cpp`, `AIfunctions.cpp`, den Feld- und Torwart-Strategien sowie dem Ballbesitz-Teil von `team.cpp`/`match.cpp`; Code von Bastiaan Konings Schuiling, gemeinfrei, weitergeführt von Google Research Football unter Apache-2.0):
- *Ballbesitz:* Zeit jedes Spielers zum Ball, daraus geglätteter Ballbesitz je Mannschaft; wer zum Ball geht, wechselt nur, wenn ein anderer deutlich schneller hinkommt (kein Hin und Her).
- *Formation:* Grundpositionen verschieben sich mit Ball, Ballbesitz und Spielfeldseite (Tiefe, Breite, Mittelfeld-Fokus, „Mikrofokus“ zum Geschehen); Spieler tauschen Positionen, wenn das kürzere Wege ergibt (ungarische Methode); die Abwehr hält eine gemeinsame Abseitsfalle.
- *Ohne Ball, eigener Besitz:* Kraftfeld aus Grundposition, Abstand zu Mitspielern und Gegnern, freiem Passweg und Nähe zum Ballführenden; einzelne Läufe in die Tiefe; nie ins Abseits. Wer weit vom Geschehen ist, läuft „faul“, nach vielen Sprints geht ihm kurz die Luft aus.
- *Gegen den Ball:* Die drei gefährlichsten Gegner werden in Manndeckung genommen (zwischen Gegner und Schusspunkt bleiben); die zwei Nächsten jagen den Ballführenden (Abfangpunkt auf seiner Linie zum Tor), der Erste stellt und verzögert.
- *Am Ball:* Pass zum taktisch besser stehenden Mitspieler (Raum nach vorn, Raum, Tornähe) mit der sichersten Passbahn (kurz, in den Lauf oder hoch), Befreiungsschlag unter Druck vor dem eigenen Tor, Schuss je nach freier Schussbahn, sonst Dribbling per Kraftfeld (Gegnern und Linien ausweichen, zum Tor ziehen).
- *Torwart:* steht auf der Winkelhalbierenden zwischen Ball und Pfosten, kommt bei Durchbrüchen bis zur Strafraumgrenze heraus (wenn kein Verteidiger rechtzeitig hinkommt), stellt sich auf Bälle ein, die aufs Tor gehen.
Eigenes ist geblieben, wo es mehr kann: Verzögern/Stellen des Ballführenden, Grätschen und Fouls, Standards, Wechsel, Flitzer, Mensch-Steuerung.

**Verhalten außerhalb des Spiels:**
- Nach jedem Pfiff aus dem laufenden Spiel wie in GF (`Referee`-Puffer, `ElizaController` „stand still“): alle laufen aus und bleiben stehen und schauen zum Ball; bei Gelb/Rot schauen sie zum Schiedsrichter, bis er die Karte gezeigt hat. Erst danach (frühestens nach 2 s) gehen bzw. traben sie zu ihren Plätzen, der Schütze läuft zum Ball – niemand sprintet mehr, als ginge das Spiel weiter.
- Fouls: der Gefoulte fällt mit einer GF-Sturzbewegung in Stoßrichtung (vom Foulenden weg); nach einer Grätsche oder einem schweren Foul endet der Sturz im Liegen, danach steht er mit der GF-Aufstehbewegung auf.
- Jubel wie in GF (`_AddCelebration`): der Torschütze sprintet zur Ecke, Mitspieler in der Nähe laufen zu ihm, nach 2 s die GF-Jubel- bzw. Enttäuschungsbewegung. Dabei und auf dem Rückweg geht niemand durch andere hindurch, sondern um sie herum.
- Rückweg zum Anstoß: die Jubeltraube geht erst gemeinsam zurück (erst gehen, dann traben) und schwärmt nahe der eigenen Positionen aus.
- Flitzer: die Spieler bleiben, wo sie waren, und verfolgen ihn mit dem Blick, einige gehen ein paar Schritte Richtung Geschehen (keine Gruppen mehr), Torhüter gehen ins Tor, einer trinkt an der Linie.
- Kein Schattenfleck unter Spielern und Ball: nur der echte Schatten der Pose.

**Dribbeltempo wie in GF:** Mit Ball dribbelt man im GF-Dribbeltempo (≈3,5 m/s), nur mit viel freiem Raum vor sich wird es schneller (bis Lauftempo, Sprint nur bei ganz freier Bahn und genug Kraft). Spieler beschleunigen wie Menschen (je nach Schnelligkeit, mit Ball langsamer), Drehungen mit Ball haben keinen Ruck mehr über das Dribbeltempo hinaus.

**Schiedsrichter und Linienrichter wie in GF** (`game/src/sim/officials.rs`): Der Schiedsrichter läuft per Kraftfeld mit (zum geglätteten Ballort, weg von der Ballbahn und den Spielern, halbes Tempo), die Linienrichter laufen an der Seitenlinie auf Höhe der Abseitslinie. Bei einer Karte läuft der Schiedsrichter zum Spieler und zeigt sie mit der GF-Bewegung (Karte in der Hand: Modelle aus GF). Bei Rot wartet der Spieler auf die Karte und geht dann mit gesenktem Kopf zur nächsten Stadionecke in die Katakomben.

**Ordner und Flitzer** (`game/src/sim/extras.rs`): 14 Ordner stehen das ganze Spiel über zwischen Bande und Tribüne (Blick zu den Fans, schauen ab und zu aufs Feld). Ein Flitzer kommt aus dem Unterrang: steigt die Stufen herunter, klettert über die Brüstung, springt herunter und setzt über die Werbebande. Die beiden nächsten Ordner gehen an die Bande, steigen hinterher, stellen ihn, nehmen ihn zwischen sich und bringen ihn auf dem kürzesten Weg über die Bande vom Platz – das Spiel geht sofort weiter. Hinter der Bande führen sie ihn am Rand entlang in den Tunnel der nächsten Ecke und gehen danach zurück auf ihren Posten.

**Rasen wie in GF** (`scripts/assets/build_pitch.py` → `web/assets/pitch/`): Grasfoto aus GF mit dem GF-Grundgrün gemischt, großflächige Helligkeitswolken und Abdunklung zum Rand, das Mähmuster (längs und quer) steckt in einer Normal-Map – die Streifen entstehen wie im echten Stadion erst durch das Licht.

**Szenen zum Prüfen** (`game/src/sim/scenes.rs`, Tests in `game/tests/scene_test.rs`, Bewegungsprüfung in `motion_test.rs`): Abstoß mit Verschieben auf eine Seite und langem Ball (`goalkick_side`), Spielaufbau (`buildup`), Einwurf mit Freilaufen (`throwin_free`), Doppelwechsel (`substitution`), Flitzer mit Ordnern (`streaker`), Angriff mit Tor bzw. Parade (`attack_goal`, `attack_save`), Zweikämpfe sauber / Gelb / Rot (`duel_clean`, `duel_yellow`, `duel_red`). Jede Szene läuft deterministisch ab; die Tests prüfen, dass jeder eine GF-Figur hat, der Körper nicht sichtbar anders läuft als seine Bewegung, niemand beim Laufen wegkippt, nichts springt und der Ablauf stimmt. Die Engine selbst prüft `gf_engine_test.rs` (Laden, Stehen, Sprint, Drehen, Gehen, Sonderbewegungen). Ansehen: `WKICK_SOFTWARE=1 WKICK_REC=/tmp/rec/x:300 WKICK_SCENE=streaker cargo run --release` (Bilder als PNG); `WKICK_FIXCAM=x,y,höhe,zielx,ziely` feste Kamera, `WKICK_FOCUS=x,y,abstand` Kamera auf eine Stelle, `WKICK_CLOSE=4` Nahaufnahme des Ballführenden.

## Online (PHP-Lobby)

1. Den Ordner `server/` auf einen PHP-Webspace laden (PHP ≥ 7.4 mit `pdo_sqlite`). Der Ordner `server/data/` muss beschreibbar sein.
2. Im Spiel unter *Einstellungen → Lobby-Server* die URL zu `api.php` eintragen.
3. Spiele finden:
   - **Spiel eröffnen** mit „In der Liste anzeigen“: Jeder sieht es unter *Offene Spiele* und tritt ohne Code bei.
   - **Eigener Code** (z. B. `florian`): Der Gegner gibt ihn unter *Mit Code beitreten* ein.
4. Danach verbinden sich die Rechner direkt per WebRTC. Der Host simuliert, der Gast schickt nur seine Eingaben.
5. **Einstellungen ändern:** Ändert einer Wechselanzahl, Wetter oder Halbzeitlänge, muss der andere bestätigen. Das gilt vor dem Spiel und im Pausenmenü. Lokal ändert man sie einfach.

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
| Pass (halten = weiter) | A | J | . (oder Num 1) |
| Schuss (halten = Kraft) | X | K | - (oder Num 2) |
| Flanke / Lupfer | B | L | Ö (oder Num 3) |
| Steilpass | Y | I | Ä (oder Num 5) |
| Sprint (Ball weiter vorlegen) | RT | Shift | Shift rechts (oder Num 0) |
| Spielerwechsel | LB | Q | , (oder Num 4) |
| Effet (Schlenzer, angeschnittene Pässe) | RB | E | Ü (oder Num 6) |
| Trick: Stick zurück = Ball zurückziehen, ohne Stick = hochhalten | LT | F | # (oder Num 8) |
| Abwehr: Tackling / Grätsche / Torwart raus (halten) / Mitspieler presst | B / X / Y / RB | L / K / I / E | |
| Pause | Start | Esc | Rücktaste |

- **Standards (Einwurf, Freistoß, Ecke, Abstoß, Elfmeter):** Die Kamera springt hinter den Schützen – tief bei Einwurf, Elfmeter und Freistößen bis 35 m vor dem Tor, sonst hoch mit Überblick. Die Trick-Taste (LT / F) wechselt die Ansicht. Gedreht wird relativ zur Kamera hinter dem Schützen: A/D bzw. Stick nach links/rechts drehen ihn, solange gehalten wird – frei im Kreis (beim Einwurf nur ins Feld). Loslassen = Richtung bleibt. Die Kamera bleibt dabei immer vor den Tribünen. Spielerwechsel-Taste ruft einen Mitspieler zum Ball.
- **Torwart mit Ball in der Hand:** Du steuerst ihn selbst – drehen wie beim Standard, Pass = Abwurf zum Mitspieler in Blickrichtung, Flanke/Schuss = Abschlag (Weite über die Drückdauer). Nach 12 s wirft er von allein ab.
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

## Pässe, Schüsse, Finten

**Stärke über die Drückdauer:** Kurz tippen ergibt einen ganz schwachen Ball, lange halten einen festen. Volle Kraft erreichst du nach etwa 1 s.

| Aktion | Verhalten |
|---|---|
| **Pass** | Die Richtung gibst du grob mit dem Stick vor. Gespielt wird zu einem Mitspieler in diesem Bereich; steht dort keiner nah genug, geht der Pass ins Leere. Die Passhilfe gleicht die Stärke teilweise aus: manuell 20 %, halb 50 %, voll 85 %. |
| **Steilpass** | Die Kraft steuerst du komplett selbst, wie beim Schuss. Der Ball geht in den Lauf des Mitspielers. |
| **Flanke / hoher Ball** | Die Weite steuerst du komplett selbst; die Richtung rastet auf einen Mitspieler ein. |
| **Schuss** | Zu viel Kraft heißt: Der Ball geht oft drüber. |

- **Rechter Stick:** Er gibt die Richtung für Pass und Schuss vor, unabhängig von der Laufrichtung. Ist er in Ruhe, gilt die Laufrichtung.
- **Schwierige Winkel:** Für einen Pass quer oder nach hinten spielen gute Techniker hinter dem Standbein oder mit der Hacke. Schwächere Techniker werden dabei ungenau und langsam.
- **Ball-Modus** (pro Controller einstellbar):
  - *Standard:* LT halten + Aktionstaste ergibt eine Finte (Pass-, Schuss- oder Flankenfinte). LT + rechter Stick nach hinten zieht den Ball zurück, je weiter der Stick ausgelenkt ist, desto kräftiger. LT + rechter Stick zur Seite nimmt den Ball mit, LT allein hält ihn hoch. Tippst du während des Aufladens kurz LT, bricht die Aktion ab und wird zur Finte.
  - *Ball-Taste:* LT gehalten heißt normales Spiel mit dem Ball. Lässt du LT los, berührt der Spieler den Ball nicht, du kannst einfach vom Ball weglaufen, und Aktionstasten werden zu Finten.
- **Finten:** Gegner in der Nähe fallen je nach Deckungsstärke darauf herein, bei der Schussfinte werfen sie sich auch mal in den Schuss.

## Profile und eigene Belegung

Unter *Einstellungen → Steuerung* im Hauptmenü und unter *Einstellungen* im Pausenmenü stellst du pro Tastatur bzw. Controller ein:

- **Profil:**
  - *FIFA Standard*
  - *Alternativ* – Schuss auf B/○, Flanke auf X/□, Sprint auf RB
  - *Nintendo-Anordnung* – A rechts
  - *Eigene Belegung* – jede Aktion antippen, dann die gewünschte Taste drücken; Doppelbelegungen werden getauscht
- **Passhilfe** und **Ball-Modus.** Änderst du sie im Pausenmenü, gelten sie sofort.

Xbox und PlayStation haben die vier Aktionstasten an derselben Stelle, nur die Symbole unterscheiden sich. Die Hinweise im Menü zeigen automatisch die passenden Symbole.
Das Profil wird pro Controller-Modell gespeichert.

## Wie realistisch ist die Physik?

- **Ball:** Er wird nie an Spieler „gezogen“. Er hat Luftwiderstand (inkl. „Drag-Crisis“), Magnus-Effekt (Effet), Wind mit Böen und Drall. Er springt je nach Platz auf und prallt an Pfosten, Latte, Netz und Körpern ab (geblockte Schüsse).
- **Spieler:** Sie spielen den Ball nur, wenn er in Reichweite von Fuß, Körper oder Kopf ist:
  - Dribbling besteht aus einzelnen Ballkontakten. Beim Sprint legt der Spieler den Ball weiter vor, sodass ein Gegner dazwischengehen kann.
  - Die Annahme hängt von Technik und Ballgeschwindigkeit ab. Zu scharfe Bälle springen weg.
  - Ein Schuss oder Pass wird beim nächsten Ballkontakt ausgeführt. Der Treffpunkt entscheidet über das Ergebnis: Volley, Dropkick, Ball in den Rasen, verunglückt mit dem Schienbein.
  - Bei Tackling oder Grätsche wird zuerst der Ball gespielt. Wer nur den Gegner trifft, foult.
- **Wetter:**
  - Nässe: Der Ball rutscht flach weiter und Spieler rutschen aus.
  - Pfützen: Der Ball bleibt stecken oder spritzt.
  - Schnee: Der Ball springt kaum und rollt schwer, außerdem gibt es einen orangen Ball.
  - Nebel: weniger Sicht, die KI macht mehr Fehler.
  - Hitze: schnellere Ermüdung.
  - Kälte: dichtere Luft und mehr Luftwiderstand.
- **Ausdauer:** kurzfristig durch Sprints und langfristig über das ganze Spiel. Müde Spieler sind langsamer und ungenauer.
- **Fouls:** Vorteil, Elfmeter, Notbremse, Gelb, Gelb-Rot und Rot.
- **Verletzungen:** von „angeschlagen“ bis „muss raus“. Muskelverletzungen kommen auch ohne Foul vor.
- **Wechsel:** Die Anzahl ist frei einstellbar. Wechsel werden bei der nächsten Unterbrechung ausgeführt.
- **Nachspielzeit:** hängt von Toren, Wechseln und Verletzungen ab.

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
- **Realismus im Spiel:** Sprint kostet Kraft (Sprintreserve, erholt sich beim Traben/Gehen – nach einem langen Sprint geht erst einmal nur Tempo-Laufen), Beinbewegung passt zum Tempo, niemand steht starr (kleine Schritte, Gewicht verlagern). Mitspieler begleiten den Ballführenden im gleichen Tempo und bieten sich in freien Räumen an, statt ihn zu überholen; Steilläufe nur einzeln und mit Kraft. Verteidiger laufen im Vollsprint zurück auf die Torseite und stellen dann (Abstand halten, verzögern, erst bei Hilfe oder Tornähe attackieren).
- **Kamera-Regie (TV-Kamera):** ruhig wie im Fernsehen (weiche Feder mit begrenztem Schwenktempo), fährt nie in die Tribüne. Vorausschau in Ballrichtung, zoomt bei langen Bällen auf, Torschütze nah beim Jubel, Elfmeter hinter dem Schützen, Ecke mit Strafraum, Einwurf/Abstoß passend; zeigt Flug und Landung der Fackel und folgt dem Flitzer.
- **Standards lebendiger:** Die nächsten Mitspieler bieten sich an (kommen entgegen, lösen sich), Gegenspieler decken, alle schauen zum Ball. Beim eigenen Standard ruft die Spielerwechsel-Taste (LB / Q) den Mitspieler in Stick-Richtung zu dir.
- **Spielunterbrechung** (Flitzer oder Fackel auf dem Platz): Der Flitzer klettert aus der Tribüne über die Werbebande, läuft im Zickzack übers Feld, schlägt Haken; Ordner kommen vom Spielfeldrand, fangen ihn und führen ihn ab. Die Spieler stehen in kleinen Gruppen zusammen und reden, einzelne holen sich am Rand etwas zu trinken, die Torhüter gehen in ihr Tor; alle schauen immer wieder zum Geschehen und weichen aus. Weiter geht es, wenn alle vom Platz sind (Fackel: ca. 15 s). unten steht „Überspringen“ mit dem Bestätigen-Knopf jedes Spielers (= Pass-Taste: A/✕, J, . …). Haben alle gedrückt, geht es sofort weiter (online zählen beide Seiten).
- **Schnellwechsel:** Bei Ecke, Einwurf, Abstoß, Freistoß oder Foul schiebt sich je eigenem Team ein Vorschlag herein (Heim links, Gast rechts) – immer nur eine Personalie (verletzt, müde, Gelb-Rot-Gefahr). Annehmen: View/Share/− bzw. Tastatur 1: `1`, Tastatur 2: Enter. Ablehnen: rechten Stick drücken (R3) bzw. `2` / `+`. Ohne offenen Vorschlag fordert die Annehmen-Taste selbst einen an.
- **Radar** unten rechts mit allen Spielern (eigene Spieler mit Farbring), ein-/ausblendbar im Pausenmenü und unter Einstellungen.

## Standards ausführen (Abstoß, Einwurf, Ecke, Freistoß)

- **Zielen:** Stick seitlich oder A/D bzw. Pfeil links/rechts drehen die Richtung gleichmäßig nach links/rechts – mit Tasten also fein einstellbar. Eine Linie zeigt Richtung (gestrichelt) und beim Aufladen die Kraft (gelb, wird länger; Flanke/Ecke als Bogen).
- **Kraft:** Pass/Schuss/Flanke halten – nach ca. 0,5 s volle Kraft (überall im Spiel).
- **Andrehen:** Effet-Taste (RB / E) beim Loslassen halten → der Ball bekommt Kurve (rechter Fuß nach links, linker nach rechts); die Linie zeigt die Kurve.
- Beim ruhenden Ball gibt es keine Finten – Pass usw. führen immer aus, auch im Ball-Tasten-Modus. Jedes Gerät des Teams kann ausführen.

## Ball-Modus (je Controller einstellbar)

- **Liegen lassen (Vorgabe):** Ohne Taste dribbelt der Spieler automatisch. LT / F halten = Ball liegen lassen (vorbeilaufen, Ball durchlassen); dabei sind Pass/Schuss/Flanke/Steil Finten. LT + rechter Stick zurück = Ball zurückziehen.
- **Standard:** LT halten = enge Ballführung, Tricks und Finten.
- **Ball-Taste:** LT halten = am Ball, loslassen = liegen lassen / Finten.
- Beim ruhenden Ball (Standards) führen die Tasten immer aus.

## Mitspieler im Spiel

- Bei eigenem Ballbesitz laufen sich die Mitspieler frei (Kraftfeld wie in Gameplay Football, siehe oben): Raum mit freier Passlinie, Abstand zueinander, nie im Abseits, einzelne Läufe in die Tiefe.
- Gegen den Ball decken sie die gefährlichsten Gegner, die zwei Nächsten jagen den Ballführenden; stehende Spieler drehen sich zum Ball.
