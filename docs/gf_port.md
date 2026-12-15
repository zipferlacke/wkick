# GF-Bewegungsengine 1:1 in Rust

Ziel (Florian, 15.12.): Bewegungsablauf von Gameplay Football 100 % in Rust – alle GF-Bewegungen,
Auswahl wie im Original. Eigene Bewegungsauswahl raus; eigene Bewegungen im GF-.anim-Format ins
selbe Set, über dieselbe Auswahl aufgerufen.

## Dateien (game/src/gf/)
- math.rs — base/math (Vector3, Quaternion, Matrix3, mt19937 + boost uniform_real)
- animation.rs — utils/animation + Fußball-Erweiterung + Skelett (player.object)
- defines.rs — gamedefines (Tempi, FunctionType, PlayerCommand, Werte)
- animcollection.rs — Laden, Auto-Übergänge, Spiegeln, PrepareAnim, CrudeSelection, Quadranten
- humanoid.rs — HumanoidBase + Humanoid + humanoid_utils (Process, SelectAnim, Physik, Lagezustand,
  Ballkontakte, Schmuggel, Haltungs-Versätze)
- mod.rs — Bewegungspaket (beim Bauen von game/build.rs erzeugt)

## Anbindung (game/src/sim/body.rs)
- `World` für Match: Ballbahn (10 ms, 3 s), MentalImage alle 100 ms (max. 2,5 m Abweichung),
  Ballbesitz (sim/gf.rs), Werte aus den Spielerfähigkeiten, letzte Ballkontakte.
- Befehlslisten wie ElizaController/PlayerController (Grätsche, Parade, Pass/Schuss, Ballführung,
  Annahme, Tackling, Laufen mit GF-Blick), Jubel (_AddCelebration), Schiedsrichter (Karte = Special 3),
  Flitzer/Ordner (Weg aus extras.rs, Figur nachgeführt).
- Versetzungen von außen (Anstoß, Standards, Kollisionen) → OffsetPosition/ResetPosition.

## Abweichungen (bewusst, markiert)
- Ballkontakt im Trefferbild über die Spielregeln (`World::on_touch`), bis ball.cpp portiert ist.
- Gehen unter 1,8 m/s: eigene Bewegungen `wkick_walk` + Zusatzsortierung in SelectAnim.
- Außerhalb des Spiels: um andere herumgehen (GF stößt nur zusammen).
- Spielfeld 105×68 statt GF 110×72.

## Offen
- ball.cpp (Ballphysik), match.cpp-Kollisionen der Figuren, Einwurf als eigene .anim (noch Arm-Überlagerung).
