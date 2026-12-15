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

## Unterbrechungen (sim/rules.rs, sim/body.rs)
- Pfiff aus dem Spiel: GF-„stand still“ (Tempo ×0,95 − Zufall 0…3,2 je Entscheidung, Blick zum Ball),
  bei Karte Blick zum Schiedsrichter (GF ab 1 s), Vorbereitung frühestens nach 2 s bzw. nach der Karte.
- Fouls: TripMe mit Stoßrichtung Foulender→Gefoulter, Grätsche = Typ 3. WKick-Ergänzung: bei Typ 3
  Stürze mit Liegen bevorzugt (GF hat für Steh-/Dribbeltempo nur Typ-2-Stürze).
- Noch eigen: Laufen auf die Standard-Plätze (GF stellt die Spieler dort hin).

## Offen
- ball.cpp (Ballphysik), referee.cpp vollständig (Vorteil, Fouls aus Körperkontakt), match.cpp-Kollisionen
  der Figuren, Einwurf als eigene .anim (noch Arm-Überlagerung).
