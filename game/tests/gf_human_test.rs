//! Mensch-Steuerung wie in Gameplay Football (HumanController): Pass, Kraft über die Drückdauer,
//! Schuss, Sprint-Dribbling, Wechseln, Standards ausführen, Unterbrechung, Landepunkt.
use glam::Vec2;
use wkick::sim::control::*;
use wkick::sim::events::GameEvent;
use wkick::sim::*;

struct T {
    m: Match,
    pr: [u8; N_BTN],
}

impl T {
    /// Ein Mensch (Heim), Spiel läuft; `me` hat den Ball am Fuß
    fn new() -> (T, usize, usize) {
        let mut m = scenes::new_match(7, true);
        for _ in 0..30 {
            m.step(DT);
        }
        m.gf_play_now();
        let dir = m.teams[0].dir;
        let me = m.teams[0].lineup[6].unwrap();
        let mate = m.teams[0].lineup[9].unwrap();
        // alle weit weg, nur ich und ein Mitspieler im Spiel
        for i in m.all_on_pitch() {
            let t = m.players[i].team;
            let k = i as f32;
            m.players[i].pos = if t == 0 { Vec2::new(-dir * 35.0, (k % 11.0 - 5.0) * 5.5) } else { Vec2::new(dir * 40.0, (k % 11.0 - 5.0) * 5.5) };
        }
        if let Some(k) = m.keeper(1) {
            m.players[k].pos = Vec2::new(dir * 51.0, 0.0);
        }
        m.players[me].pos = Vec2::new(-dir * 5.0, 0.0);
        m.players[me].facing = if dir > 0.0 { 0.0 } else { std::f32::consts::PI };
        m.players[mate].pos = Vec2::new(dir * 8.0, 6.0);
        m.ball.place(m.players[me].pos + Vec2::new(dir * 0.5, 0.0));
        m.ball.last_touch = Some(me);
        m.ball.last_touch_team = 0;
        m.controllers[0].active = Some(me);
        m.lock_selection = true;
        let mut t = T { m, pr: [0; N_BTN] };
        t.run(0.6, Vec2::ZERO, 0);
        (t, me, mate)
    }
    fn pad(&self, mv: Vec2, held: u8) -> Pad {
        Pad { mv, held, presses: self.pr, aim: Vec2::ZERO }
    }
    fn step(&mut self, mv: Vec2, held: u8) {
        let p = self.pad(mv, held);
        self.m.set_pad(0, p);
        self.m.step(DT);
    }
    fn run(&mut self, secs: f32, mv: Vec2, held: u8) {
        for _ in 0..(secs / DT) as usize {
            self.step(mv, held);
        }
    }
    /// Taste drücken und `secs` halten
    fn press(&mut self, b: usize, secs: f32, mv: Vec2) {
        self.pr[b] = self.pr[b].wrapping_add(1);
        let n = ((secs / DT) as usize).max(1);
        for _ in 0..n {
            self.step(mv, 1 << b);
        }
    }
    fn fwd(&self) -> Vec2 {
        Vec2::new(self.m.teams[0].dir, 0.0)
    }
    fn kicks(&self, kind: &str) -> usize {
        self.m.events.iter().filter(|e| matches!(e, GameEvent::Kick { kind: k, team: 0, .. } if *k == kind)).count()
    }
}

#[test]
fn pass_reaches_teammate() {
    let (mut t, me, mate) = T::new();
    let to = (t.m.players[mate].pos - t.m.players[me].pos).normalize();
    t.press(B_PASS, 0.15, to);
    t.run(3.0, Vec2::ZERO, 0);
    let s = &t.m.teams[0].stats;
    println!("Pässe {} angekommen {} letzter Kontakt {:?}", s.passes, s.passes_ok, t.m.ball.last_touch);
    assert!(t.kicks("pass") >= 1, "Pass gespielt");
    assert!(s.passes_ok >= 1, "Pass kommt an");
}

#[test]
fn longer_press_is_stronger() {
    let mut speeds = vec![];
    for hold in [0.08, 0.7] {
        let (mut t, _, _) = T::new();
        let f = t.fwd();
        t.press(B_LOB, hold, f);
        let mut vmax: f32 = 0.0;
        for _ in 0..90 {
            t.step(Vec2::ZERO, 0);
            vmax = vmax.max(t.m.ball.vel.length());
        }
        speeds.push(vmax);
    }
    println!("Balltempo kurz {:.1} / lang {:.1}", speeds[0], speeds[1]);
    assert!(speeds[1] > speeds[0] * 1.2, "länger drücken = weiter");
}

#[test]
fn shot_goes_towards_goal() {
    let (mut t, me, _) = T::new();
    let dir = t.m.teams[0].dir;
    // Abwehr weit weg (nur der Torwart steht im Tor)
    let gk = t.m.keeper(1);
    for i in t.m.active(1) {
        if Some(i) != gk {
            t.m.players[i].pos = Vec2::new(-dir * 45.0, (i as f32 % 11.0 - 5.0) * 5.0);
        }
    }
    // vor das Tor dribbeln
    for k in 0..600 {
        let p = t.m.players[me].pos;
        if k % 60 == 0 {
            println!("  {k}: dir {dir} pos {p:?} vel {:?} ball {:?} ft {:?} ctl {:?}", t.m.players[me].vel, t.m.ball.xy(), t.m.gft(me), t.m.controllers[0].active);
        }
        if p.x * dir > 32.0 {
            break;
        }
        let f = t.fwd();
        t.step(f, 1 << B_SPRINT);
    }
    println!("vor dem Schuss bei {:?}, Ball {:.1} m, Besitz {}", t.m.players[me].pos, t.m.players[me].pos.distance(t.m.ball.xy()), t.m.gfm.pl[me].has_possession);
    let f = t.fwd();
    t.press(B_SHOOT, 0.45, f);
    let mut best: Option<f32> = None;
    for _ in 0..150 {
        t.step(Vec2::ZERO, 0);
        let b = t.m.ball.pos;
        if (b.x - dir * 52.5).abs() < 1.0 && best.is_none() {
            best = Some(b.y);
        }
    }
    println!("Schüsse {} an der Torlinie y {:?} Tore {}", t.m.teams[0].stats.shots, best, t.m.teams[0].score);
    assert!(t.m.teams[0].stats.shots >= 1, "Schuss");
    assert!(best.map(|y| y.abs() < 8.0).unwrap_or(t.m.teams[0].score > 0), "Schuss geht aufs Tor");
}

#[test]
fn sprint_dribble_keeps_ball() {
    let (mut t, me, _) = T::new();
    let mut near = 0;
    let n = 150;
    for _ in 0..n {
        let f = t.fwd();
        t.step(f, 1 << B_SPRINT);
        if t.m.players[me].pos.distance(t.m.ball.xy()) < 2.2 {
            near += 1;
        }
    }
    let v = t.m.players[me].vel.length();
    println!("Ball nah {near}/{n}, Tempo {v:.1}");
    assert!(near as f32 > n as f32 * 0.9, "Ball bleibt am Fuß");
    assert!(v > 6.0, "sprintet");
}

#[test]
fn switch_selects_other_player_when_defending() {
    let (mut t, me, _) = T::new();
    t.m.lock_selection = false;
    // Gegner bekommt den Ball weit weg
    let o = t.m.teams[1].lineup[9].unwrap();
    let p = Vec2::new(0.0, -20.0);
    t.m.players[o].pos = p;
    t.m.ball.place(p);
    t.m.ball.last_touch = Some(o);
    t.m.ball.last_touch_team = 1;
    t.run(1.0, Vec2::ZERO, 0);
    let before = t.m.controllers[0].active;
    t.press(B_SWITCH, 0.05, Vec2::ZERO);
    t.run(0.3, Vec2::ZERO, 0);
    let after = t.m.controllers[0].active;
    println!("vorher {before:?} nachher {after:?} (ich {me})");
    assert!(after.is_some() && after != Some(me), "Wechsel zu einem anderen Spieler");
}

#[test]
fn human_takes_throw_in_and_turns() {
    let mut m = scenes::new_match(9, true);
    for _ in 0..30 {
        m.step(DT);
    }
    let dir = m.teams[0].dir;
    m.set_piece_direct(SetPieceKind::ThrowIn, 0, Vec2::new(dir * 5.0, 34.0));
    let mut t = T { m, pr: [0; N_BTN] };
    t.run(1.0, Vec2::ZERO, 0);
    let taker = t.m.controllers[0].active.expect("Mensch steuert den Werfer");
    let a0 = t.m.aim_angle(taker);
    t.run(0.5, Vec2::new(1.0, 0.0), 0);
    let a1 = t.m.aim_angle(taker);
    println!("Zielwinkel {a0:.2} → {a1:.2}");
    assert!((a1 - a0).abs() > 0.2, "dreht beim Einwurf");
    t.run(1.0, Vec2::ZERO, 0);
    t.press(B_PASS, 0.15, Vec2::ZERO);
    t.run(2.0, Vec2::ZERO, 0);
    assert!(t.kicks("throw") >= 1, "eingeworfen");
    assert_eq!(t.m.phase, Phase::Play);
}

#[test]
fn ai_takes_all_set_pieces() {
    for (kind, spot) in [
        (SetPieceKind::GoalKick, Vec2::new(-47.0, 0.0)),
        (SetPieceKind::Corner, Vec2::new(52.5, 34.0)),
        (SetPieceKind::FreeKick, Vec2::new(20.0, -6.0)),
        (SetPieceKind::Penalty, Vec2::new(41.5, 0.0)),
        (SetPieceKind::ThrowIn, Vec2::new(0.0, -34.0)),
    ] {
        let mut m = scenes::new_match(11, false);
        for _ in 0..30 {
            m.step(DT);
        }
        let dir = m.teams[0].dir;
        let spot = Vec2::new(spot.x * dir, spot.y);
        m.set_piece_direct(kind, 0, spot);
        let mut played = None;
        for k in 0..(8.0 / DT) as usize {
            m.step(DT);
            if m.phase == Phase::Play && played.is_none() {
                played = Some(k as f32 * DT);
            }
        }
        println!("{} ausgeführt nach {played:?} s", kind.name());
        assert!(played.map(|t| t > 1.5 && t < 6.0).unwrap_or(false), "{} wird ausgeführt", kind.name());
    }
}

#[test]
fn interruption_stops_and_resumes() {
    let (mut t, _, _) = T::new();
    t.m.interrupt("pyro", 3.0);
    t.run(1.5, Vec2::ZERO, 0);
    assert_ne!(t.m.phase, Phase::Play, "Spiel ruht");
    t.run(5.0, Vec2::ZERO, 0);
    assert!(t.m.hold <= 0.0);
    // danach Freistoß für die Mannschaft am Ball – der Mensch führt ihn aus
    t.press(B_PASS, 0.15, Vec2::ZERO);
    t.run(2.0, Vec2::ZERO, 0);
    assert_eq!(t.m.phase, Phase::Play, "Spiel geht weiter");
}

#[test]
fn landing_point_is_stable_during_flight() {
    let (mut t, _, _) = T::new();
    let f = t.fwd();
    t.press(B_LOB, 0.6, f);
    let mut first = None;
    let mut maxdev: f32 = 0.0;
    for _ in 0..120 {
        t.step(Vec2::ZERO, 0);
        if let Some(lp) = t.m.landing_point() {
            match first {
                None => first = Some(lp),
                Some(f) => maxdev = maxdev.max(lp.distance(f)),
            }
        }
    }
    println!("Landepunkt {first:?}, größte Abweichung {maxdev:.2} m");
    assert!(first.is_some(), "hoher Ball hat Landepunkt");
    assert!(maxdev < 1.5, "Markierung springt nicht");
}

/// Torjubel überspringen: nach 1 s drückt der Mensch Pass → sofort Schnitt zur Anstoßaufstellung,
/// der Druck zählt nicht als Anstoß
#[test]
fn celebration_can_be_skipped() {
    let (mut t, _me, _) = T::new();
    let dir = t.m.teams[0].dir;
    if let Some(k) = t.m.keeper(1) {
        t.m.players[k].pos = Vec2::new(dir * 40.0, 20.0);
    }
    t.m.ball.place(Vec2::new(dir * 48.0, 0.0));
    t.m.ball.touch(glam::Vec3::new(dir * 12.0, 0.0, 0.0));
    let mut goal_t = None;
    for k in 0..300 {
        t.step(Vec2::ZERO, 0);
        if t.m.teams[0].score > 0 {
            goal_t = Some(k);
            break;
        }
    }
    assert!(goal_t.is_some(), "Tor");
    t.run(1.2, Vec2::ZERO, 0);
    let cut0 = t.m.cut_seq();
    t.press(B_PASS, 0.1, Vec2::ZERO);
    t.run(0.2, Vec2::ZERO, 0);
    println!("Schnitt nach Druck: {} → {}", cut0, t.m.cut_seq());
    assert!(t.m.cut_seq() > cut0, "Jubel übersprungen (Schnitt)");
    let b = t.m.ball.xy();
    assert!(b.length() < 0.5, "Ball am Anstoßpunkt: {b:?}");
    t.run(1.4, Vec2::ZERO, 0);
    assert!(t.m.ball.xy().length() < 0.5, "Druck zum Überspringen hat nicht angestoßen");
}
