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
- Gehen unter 1,8 m/s: eigene Bewegungen `wkick_walk` + Zusatzsortierung in SelectAnim;
  feste Links/Rechts-Abfolge, Hüftdrehung auf 25 % gedämpft (kein Wackeln).
- Spielfeld 105×68 statt GF 110×72.
(Weitere Abweichungen der Spiel-Engine: siehe Etappe 2.)

# Etappe 2: komplette GF-Spiel-Engine (Florian, 15.12. abends)

Auftrag: „alles übernehmen“ – Spielablauf, Schiedsrichter, Ball, Mannschafts- und Spieler-KI,
Mensch-Steuerung, Kollisionen aus GF; unsere Extras (Wechsel, Flitzer/Ordner, Wetter, Regeln-
Schalter, Karten-/Kommentar-Ereignisse, Netzwerk, Szenen, Bot) auf die neuen Strukturen umstellen.
UI/Menüs/Lobby bleiben. Standards: GF-Teleport nach 2 s, verdeckt durch Kameraschnitt/Blende.
Lieferung: EIN großer Patch (0029). Gehschritte: feste Links/Rechts-Abfolge (Wackeln beim Abgang).

Vorgehen: sim::Match bleibt Fassade (Render/UI/Netz lesen players/ball/phase/teams/events), die
Logik darunter wird durch GF ersetzt:
1. ball.rs  ← ball.cpp (CalculatePrediction: Schwerkraft, Luftwiderstand, Rasen, Pfosten/Latte,
   Netz, Drall/Effet, Vorhersage 3 s; Touch/SetRotation) + Wetter als Faktor
2. Ballkontakte direkt aus humanoid (on_touch-Hook raus), AIfunctions: AI_GetPass,
   AI_GetShotDirection, Odds, Tactical ratings
3. match.cpp: Ballbesitz (Zeit zum Ball, designated), MentalImage, Humanoid-Kollisionen
   (CheckHumanoidCollisions → Stoßen, TripNotice), Ball im Tor/aus, Spielphasen
4. referee.cpp: Aus/Tor/Abseits/Foul(+Vorteil)/Karten, Puffer stop/prepare/start,
   PrepareSetPiece (Teleport + Kameraschnitt), Anstoß, Halbzeit
5. team.cpp + teamAIcontroller.cpp: Formation, Abseitsfalle, Standardpositionen, Schützenwahl,
   Ballbesitz-Statistik
6. elizacontroller + playercontroller + strategies + humancontroller: Befehlslisten
7. Umstellen: Wechsel, Flitzer, Wetter, Karten-UI, Ereignisse/Kommentar, Szenen, Tests, Snapshot

## Stand nach Patch 0029: umgesetzt
Alle Schritte 1–7 sind drin: `sim/ball.rs` (ball.cpp), `sim/gfm/` (mod = match/team/player,
aif = AIfunctions, team_ai, eliza + Strategien, referee + refereecontroller, collide =
Humanoid-/Ballkollisionen, human = HumanController + HIDevice), `sim/flow.rs` (Brücke zu
WKick: Wechsel, Ereignisse, Statistik, Phasen, Ermüdung, Kameraschnitt). Entfernt: act.rs,
ai.rs, kick.rs, rules.rs, touch.rs und die eigene Mensch-Steuerung.

Bewusste Abweichungen (alle im Code markiert):
- Notbremse: Foul von hinten an einem allein aufs Tor Laufenden = Rot (GF-Schwere reicht nie für Rot).
- Rot: Spieler geht nach dem Zeigen der Karte 3 s Richtung Katakomben, dann Schnitt (Standard-Aufstellung), er ist weg (GF: verschwindet sofort).
- Torjubel per Taste überspringbar (ab 1 s nach dem Tor).
- Schiedsrichter/Linienrichter unter 1,8 m/s: stehen und zum Ball schauen (GF dreht sonst hin und her).
- Torjubel: Vorbereitung 6,5 s statt 2 s, damit der Jubel sichtbar bleibt.
- Abstoß von der Fünfmeterlinie (GF: 0,92 · Halbfeld).
- Wetter als Faktor auf Reibung, Aufsprung, Luftwiderstand, Wind.
- Taktikregler von WKick wirken auf die GF-Taktikwerte; Passhilfe skaliert die GF-Automatik.
- Torwart: per Wechsel-Taste wählbar, wenn der Ball nah am eigenen Tor ist; mit Ball in der Hand bekommt ihn der Mensch (Abwurf/Abschlag); Paraden bleiben automatisch (Keeper-Deflect-Befehl wie bei der KI). Abstoß: KI.
- Finte (MODIFIER_FEINT): Pass-/Schussbewegung wird zwei Bilder vor dem Ballkontakt abgebrochen; KI-Verteidiger blocken gegen Ausholbewegungen auch aus bis zu 3 m (Zufall nach Verteidigung/Dribbling/Schwierigkeit).
- Tricks (WKick, im GF-Stil): eigene .anim-Dateien (data/wkick/animations/trick, gebaut mit scripts/assets/build_wkick_tricks.py: Schlüsselbilder + IK für die Füße, Ball-Erweiterung wie in GF, Variablen trick / trick_ball / trick_fake / trick_through, gespiegelt wie alle GF-Animationen). PlayerCommand.trick wählt die Animation direkt (Humanoid::select_trick, nicht über crude_selection – Trick-Animationen sind dort ausgeschlossen); Versatz zum Ball wie bei GF über action_smuggle (max. 0,6 m, aus dem Lauf zählt der Schwung nicht mit). Im Trefferbild spielt execute_touch den Ball nach trick_ball, je nach Dribbel/Ballkontrolle ungenauer; Hackenpass zielt mit der GF-Passhilfe, Hochhalten zielt auf den anderen Fuß. World::on_trick_start / on_trick_touch: Gegner in der Nähe fallen auf trick_fake herein (bait, eliza), Beinschuss lässt den Ball 0,45 s durch die Gegner (Kollision und Ballkontakt).
- Volleys (WKick): GF hat kaum Schüsse aus der Luft (Kopfball, Fallrückzieher, ein Dropkick in Kniehöhe). data/wkick/animations/shot/volley_*.anim sind aus GF-Schüssen (shot/idle/020, walk/010_short, sprint/030) abgeleitet: gleiche Bewegung, Schussfuß per IK auf 0,35 / 0,6 / 0,85 m angehoben, Oberkörper je nach Höhe zurückgelehnt (scripts/assets/build_wkick_volleys.py). Sie stehen als normale Schüsse in der Sammlung, die GF-Auswahl nimmt sie für Bälle in der Luft. get_shot_vector: bei Ball > 0,3 m wird ease (GF-Schussgüte) zusätzlich nach Höhe und Timing verringert (World::shot_timing_error = wie lange der Spieler nach dem Loslassen auf den Ball warten musste), der GF-Wert volley dämpft das. Mensch: Schuss gehalten und Ball in der Luft → keine Ballannahme (sonst nimmt GF den Ball vorher an).
