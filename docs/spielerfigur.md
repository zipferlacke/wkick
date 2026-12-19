# Spielerfigur: wie sie gebaut wird

Die Figur entsteht komplett aus Skripten (`scripts/assets/`), alle Quellen sind frei
(MakeHuman/MPFB2 und MakeHuman System Assets CC0, Gameplay Football gemeinfrei, CMU Motion
Capture). Neu bauen:

```bash
./scripts/assets/fetch_sources.sh          # Quellen nach .assets-src (einmal)
python3 scripts/assets/build_player_mh.py  # → web/assets/players/player.glb + game/data/players/kitmap.png
```

## 1. Körper auf dem GF-Skelett (`build_player_mh.py`)

- **Körper**: MakeHuman-Grundmodell mit Körperformen als Morphs (african, asian, muscle, slim, heavy).
  Daraus baut `build_players.py` auch Trikot, Hose, Stutzen, Schuhe (als Hüllen über der Haut),
  Bärte und Augen.
- **Körperbau** (`PlayerDef::physique()` in `game/src/data.rs`): Größe, Gewicht, Muskeln und
  „Wucht“ kommen aus `look.height/weight/build` bzw. `height`, sonst aus Kraft, Gewandtheit und
  Position (Innenverteidiger/Torwart größer, Flügelspieler kleiner und leichter). Dieselben Werte
  nutzt das Aussehen (Morphs muscle/slim/heavy, Größe) und das Spiel: Wer schwerer/kräftiger ist,
  schiebt im Körperkontakt weg und fällt seltener (`collide.rs`, `player.rs`), eine Grätsche eines
  schweren Spielers gegen einen leichten wird eher mit Karte bestraft (`referee.rs`).
- **Skelett**: Die Bewegungen kommen aus der GF-Engine (13 Gelenke). Damit sie unverändert laufen,
  wird der MakeHuman-Körper einmal in die **GF-Ruhelage** gebracht (alle Gelenkdrehungen 0:
  aufrecht, Arme hängen, Beine senkrecht): jeder MakeHuman-Knochen wird gedreht bzw. gestreckt
  (`seg()`), die Haut folgt über die MakeHuman-Gewichte (Linear Blend Skinning).
- **Gewichte**: MakeHuman-Knochen werden den GF-Gelenken zugeordnet (`gf_joint()`): Hüfte → body,
  Wirbelsäule → middle, Hals/Kopf → neck, Oberarm → shoulder, Unterarm+Hand → elbow, Beine.
- **Gelenkpositionen**: Beine genau wie GF (der Fuß trifft den Ball da, wo die Simulation es
  rechnet), Oberkörper/Arme vom MakeHuman-Körper.

## 2. MakeHuman-Zubehör (`build_mh_proxies.py`)

Fertige CC0-Teile aus den MakeHuman System Assets, als „Proxy“ auf den Körper gesetzt (jeder Punkt
hängt an drei Punkten des Grundmodells + Versatz, folgt also auch den Körperformen):

- **Hauttexturen** (Fotos): hell, mittel, dunkel. Das Spiel nimmt je Spieler die passende und
  färbt sie auf den genauen Hautton (`skin_light/medium/dark` als Materialien im glb).
- **Frisuren**: short01–04, bob, long, ponytail, braid, afro; daraus umgeformt: großer Afro,
  Irokese (Kamm aus Kurzhaar, Seiten geschoren). Zuordnung Frisur → Modell: `hair_mesh()` in
  humans.rs. Dreads und die geschorene Kappe kommen weiter aus `build_hair.py` (Dreads als Röhren).
- **Augenbrauen, Wimpern, Augen** (Foto-Iris, sehr glatt → Glanzlicht), **Schuh** (Sportschuh,
  weiß → das Spiel färbt in der Schuhfarbe).

## 3. Texturen (`build_textures.py`)

Jeder Bildpunkt der Textur gehört zu einer Stelle am Körper (Dreiecke im UV-Raum rastern, 3D-Position
interpolieren). So wird „auf den Körper gemalt“:

- `skin_albedo`: hell und neutral (das Spiel färbt mit dem Hautton), Augenbrauen, rötere Lippen,
  Wangen, Nase, Ohren, Schatten in den Augenhöhlen, leichter Bartschatten, Flecken/Poren als Rauschen
- `skin_normal`: Poren (vor allem im Gesicht), feine Stirn- und Lippenfalten
- `cloth_normal`, `sock_normal`: Strickmuster, Rippen der Stutzen
- `kitmap.png`: für jeden Bildpunkt die Trikot-Zone (Rumpf, Kragen, Ärmel, Hose, Stutzen) und wo er
  am Körper liegt (Winkel um den Körper, Höhe). Das Spiel rechnet daraus je Spieler die
  Trikot-Textur (`game/src/render/kit.rs`): Farben, Muster (Streifen/Ringel/zweigeteilt),
  Rückennummer und Name (eigene Strich-Schrift), kleine Nummer auf Brust und Hose.

## 4. Eigene Strähnen (`build_hair.py`)

Wie in fast allen Spielen: viele schmale Flächen („Hair Cards“) mit einer Textur aus einzelnen
Haaren (Rest durchsichtig, `alphaMode: MASK`), darunter eine Kappe in Haarfarbe.

- Jede Strähne wächst von einer Stelle der Kopfhaut aus, in die Richtung der Frisur (`_flow`),
  legt sich an den Kopf an (Ellipsoid um den Kopf), biegt sich unter der Schwerkraft und weicht
  Rücken/Schultern aus.
- Frisuren: `HAIR_STYLES` (Länge, Anzahl, Breite, Steifigkeit, Locken, Zopf, Dutt …). Eine neue
  Frisur = ein Eintrag dort (oder ein MakeHuman-Modell) + Name in `web/js/screens/editor.js`,
  `mh_hair_style()` und `hair_mesh()` (humans.rs).
- Bewegung: Jede Strähne hängt zur Spitze hin an einem von vier Haar-Knochen (hinten, links,
  rechts, oben). Im Spiel (`hair_physics` in humans.rs) sind das Federn: Schwerkraft im
  Kopf-Koordinatensystem, Fahrtwind und Trägheit lenken sie aus. Wie stark, steht je Frisur in
  `hair_swing()` – lange Haare/Zopf/Dreads schwingen stark, kurze kaum.

Zum Ausprobieren ohne Spiel: `WKICK_PREVIEW=figur.json` zeigt nur die Editor-Figur,
`WKICK_FIXCAM=x,y,höhe,zielx,ziely,zielhöhe` stellt die Kamera, `WKICK_HAIR=long` gibt beim
Aufnehmen allen Spielern diese Frisur (auch direkt ein Modell, z. B. `WKICK_HAIR=mhshort01`).
