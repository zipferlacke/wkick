//! Spielt das Spiel wie ein Mensch: Tastatur (digital, 8 Richtungen) und Controller (analog),
//! und prüft die Grundsteuerung – Ball am Fuß, Laufen, Drehen, Sprinten, Passen, Schießen,
//! Annehmen, Wechseln, Zweikampf.
use glam::Vec2;
use wkick::data::*;
use wkick::sim::control::*;
use wkick::sim::*;
#[path = "sim_test.rs"]
mod common;

struct Play {
    m: Match,
    pr: [u8; N_BTN],
    held: u8,
    me: usize,
    mate: usize,
    /// Gegner ausschalten (für reine Mechanik-Tests)
    clean: bool,
}

impl Play {
    fn new(clean: bool) -> Play {
        let cfg = MatchConfig {
            home: common::team_pub("Heim", 80),
            away: common::team_pub("Gast", 75),
            rules: Rules::default(),
            weather: WeatherConfig::default(),
            seed: 7,
            difficulty: 0.5,
            controllers: vec![ControllerAssign { slot: 0, team: 0, assist: Some("semi".into()), hold_ball: None, ball_mode: Some("leave".into()) }],
        };
        let mut m = Match::new(cfg);
        m.phase = Phase::Play;
        let me = m.teams[0].lineup[6].unwrap();
        let mate = m.teams[0].lineup[9].unwrap();
        let mut p = Play { m, pr: [0; N_BTN], held: 0, me, mate, clean };
        p.park();
        let m = &mut p.m;
        m.players[me].pos = Vec2::new(0.0, 0.0);
        m.players[me].facing = 0.0;
        m.players[me].vel = Vec2::ZERO;
        m.players[mate].pos = Vec2::new(16.0, 3.0);
        m.ball.place(m.players[me].foot_point());
        m.ball.last_touch = Some(me);
        m.ball.last_touch_team = 0;
        m.controllers[0].active = Some(me);
        p
    }
    /// alle anderen weit weg (am Rand), im „clean“-Modus jedes Bild
    fn park(&mut self) {
        let (me, mate) = (self.me, self.mate);
        for i in self.m.all_on_pitch() {
            if i == me || i == mate {
                continue;
            }
            let p = &mut self.m.players[i];
            p.pos = Vec2::new(-45.0 + (i % 22) as f32 * 4.0, -33.5);
            p.vel = Vec2::ZERO;
            p.want_vel = Vec2::ZERO;
        }
    }
    fn step(&mut self, mv: Vec2, aim: Vec2) {
        let pad = Pad { mv, held: self.held, presses: self.pr, aim };
        self.m.set_pad(0, pad);
        self.m.step(DT);
        if self.clean {
            self.park();
            // Mitspieler wartet
            let mate = self.mate;
            if self.m.ball.owner != Some(mate) && self.m.pass_target != Some(mate) {
                self.m.players[mate].want_vel = Vec2::ZERO;
            }
        }
    }
    fn run(&mut self, secs: f32, mv: Vec2) {
        for _ in 0..(secs / DT) as usize {
            self.step(mv, Vec2::ZERO);
        }
    }
    fn press(&mut self, b: usize, secs: f32, mv: Vec2) {
        self.pr[b] = self.pr[b].wrapping_add(1);
        self.held |= 1 << b;
        for _ in 0..((secs / DT) as usize).max(1) {
            self.step(mv, Vec2::ZERO);
        }
        self.held &= !(1 << b);
    }
    fn active(&self) -> usize {
        self.m.controllers[0].active.unwrap()
    }
    fn ball_dist(&self) -> f32 {
        self.m.players[self.active()].pos.distance(self.m.ball.xy())
    }
    fn has_ball(&self) -> bool {
        self.m.ball.owner == Some(self.active())
    }
}

const R: Vec2 = Vec2::X;
const U: Vec2 = Vec2::Y;

#[test]
fn standing_with_ball_keeps_it_still() {
    let mut p = Play::new(true);
    p.run(0.5, Vec2::ZERO);
    let start = p.m.ball.xy();
    let mut max_move: f32 = 0.0;
    let mut max_speed: f32 = 0.0;
    for _ in 0..180 {
        p.step(Vec2::ZERO, Vec2::ZERO);
        max_move = max_move.max(p.m.ball.xy().distance(start));
        max_speed = max_speed.max(p.m.ball.vel.length());
    }
    println!("Stehen: Ball bewegt max {max_move:.2} m, Tempo max {max_speed:.2} m/s, Abstand {:.2}", p.ball_dist());
    assert!(p.has_ball(), "Ball bleibt beim Spieler");
    assert!(max_move < 0.25, "Ball liegt ruhig am Fuß (bewegt {max_move:.2} m)");
    assert!(max_speed < 0.8, "Ball rollt nicht herum ({max_speed:.2} m/s)");
}

#[test]
fn dribbling_keyboard_straight_and_turns() {
    let mut p = Play::new(true);
    let mut lost = 0;
    let mut far: f32 = 0.0;
    let mut vmax: f32 = 0.0;
    // geradeaus, dann hoch, dann diagonal, dann zurück (180°)
    for (dir, secs) in [(R, 2.0), (U, 1.5), ((R + U).normalize(), 1.5), (-R, 2.0), (-U, 1.0)] {
        for _ in 0..(secs / DT) as usize {
            p.step(dir, Vec2::ZERO);
            if !p.has_ball() {
                lost += 1;
            }
            far = far.max(p.ball_dist());
            let v = p.m.players[p.me].vel.length();
            vmax = vmax.max(v);
        }
    }
    let speed = p.m.players[p.me].vel.length();
    println!("Dribbeln Tastatur: ohne Ball {lost} Bilder, max Abstand {far:.2} m, Tempo {speed:.1} m/s, max {vmax:.1}");
    assert!(far < 2.0, "Ball bleibt nah ({far:.2} m)");
    assert!(lost < 30, "Ball geht kaum verloren ({lost} Bilder)");
    // Tempo-Dribbling realistisch: zügig, aber nicht im Sprinttempo (GF: Dribbeln ~3,5–5 m/s)
    assert!(speed > 3.0, "läuft zügig mit Ball ({speed:.1})");
    assert!(vmax < 6.5, "Dribbling nicht zu schnell ({vmax:.1})");
}

#[test]
fn dribble_direction_follows_input() {
    let mut p = Play::new(true);
    p.run(1.5, R);
    p.run(1.0, U);
    let v = p.m.ball.vel.truncate();
    let pv = p.m.players[p.me].vel;
    println!("nach Drehung: Spieler {pv:?}, Ball {v:?}");
    assert!(pv.normalize().dot(U) > 0.9, "Spieler läuft nach oben");
    let to_ball = (p.m.ball.xy() - p.m.players[p.me].pos).normalize_or_zero();
    assert!(to_ball.dot(U) > 0.3 || p.ball_dist() < 0.6, "Ball liegt vor dem Spieler in Laufrichtung");
}

#[test]
fn sprint_dribble_keeps_ball() {
    let mut p = Play::new(true);
    p.held |= 1 << B_SPRINT;
    let mut lost = 0;
    let mut far: f32 = 0.0;
    for _ in 0..240 {
        p.step(R, Vec2::ZERO);
        if !p.has_ball() {
            lost += 1;
        }
        far = far.max(p.ball_dist());
    }
    let speed = p.m.players[p.me].vel.length();
    println!("Sprint: Tempo {speed:.1}, max Abstand {far:.2}, ohne Ball {lost}");
    assert!(speed > 6.0);
    assert!(far < 3.2);
    assert!(lost < 40);
}

#[test]
fn analog_slow_walk_keeps_ball_close() {
    let mut p = Play::new(true);
    let mut far: f32 = 0.0;
    for k in 0..240 {
        let a = k as f32 * 0.01;
        p.step(Vec2::new(a.cos(), a.sin()) * 0.4, Vec2::ZERO);
        far = far.max(p.ball_dist());
    }
    println!("langsam (Stick 40 %): max Abstand {far:.2}, Tempo {:.1}", p.m.players[p.me].vel.length());
    assert!(p.has_ball());
    assert!(far < 1.2);
}

#[test]
fn pass_reaches_teammate() {
    let mut p = Play::new(true);
    p.run(0.3, Vec2::ZERO);
    p.press(B_PASS, 0.12, R);
    p.run(3.0, Vec2::ZERO);
    println!("Pass: Besitzer {:?}, Mitspieler {}", p.m.ball.owner, p.mate);
    assert_eq!(p.m.ball.owner, Some(p.mate), "Mitspieler hat den Ball");
    assert_eq!(p.active(), p.mate, "Steuerung wechselt zum Empfänger");
}

#[test]
fn pass_while_running() {
    let mut p = Play::new(true);
    p.run(1.0, R);
    let mate = p.mate;
    p.m.players[mate].pos = p.m.players[p.me].pos + Vec2::new(14.0, 6.0);
    p.press(B_PASS, 0.15, (R + U * 0.4).normalize());
    p.run(3.0, Vec2::ZERO);
    println!("Pass im Lauf: Besitzer {:?}", p.m.ball.owner);
    assert_eq!(p.m.ball.owner, Some(mate));
}

#[test]
fn shot_goes_on_goal() {
    let mut p = Play::new(true);
    // Richtung Gegnertor
    let goal = p.m.goal_pos(0);
    let me = p.me;
    p.m.players[me].pos = Vec2::new(goal.x - goal.x.signum() * 18.0, 2.0);
    p.m.players[me].facing = if goal.x > 0.0 { 0.0 } else { std::f32::consts::PI };
    p.m.ball.place(p.m.players[me].foot_point());
    let dir = Vec2::new(goal.x.signum(), 0.0);
    p.run(0.3, Vec2::ZERO);
    p.press(B_SHOOT, 0.35, dir);
    let mut crossed = None;
    for _ in 0..150 {
        p.step(Vec2::ZERO, Vec2::ZERO);
        let b = p.m.ball.pos;
        if b.x.abs() > goal.x.abs() - 0.2 && crossed.is_none() {
            crossed = Some(b);
        }
    }
    println!("Schuss: Ball an der Linie bei {crossed:?}, Tore {}:{}", p.m.teams[0].score, p.m.teams[1].score);
    let b = crossed.expect("Ball erreicht das Tor");
    assert!(b.y.abs() < 6.0 && b.z < 3.5, "aufs Tor ({b:?})");
}

#[test]
fn receive_and_control_pass() {
    // Mitspieler spielt mir zu, ich stehe und nehme an
    let mut p = Play::new(true);
    let (me, mate) = (p.me, p.mate);
    p.m.ball.place(p.m.players[mate].foot_point());
    p.m.ball.last_touch = Some(mate);
    p.m.controllers[0].active = Some(me);
    let mut req = wkick::sim::kick::KickReq::new(wkick::sim::kick::KickKind::Pass, p.m.players[me].pos);
    req.receiver = Some(me);
    req.power = 0.5;
    p.m.kick(mate, req);
    p.run(2.5, Vec2::ZERO);
    println!("Annahme: Besitzer {:?}, Abstand {:.2}, Balltempo {:.2}", p.m.ball.owner, p.ball_dist(), p.m.ball.vel.length());
    assert_eq!(p.m.ball.owner, Some(me));
    assert!(p.m.ball.vel.length() < 1.5, "Ball angenommen, nicht durchgerutscht");
}

#[test]
fn leave_mode_runs_past_ball() {
    let mut p = Play::new(true);
    p.run(0.3, Vec2::ZERO);
    p.held |= 1 << B_SKILL;
    p.run(1.2, R);
    p.held &= !(1 << B_SKILL);
    let d = p.ball_dist();
    println!("Ball liegen lassen: Abstand {d:.2}");
    assert!(d > 2.5, "Spieler ist am Ball vorbeigelaufen");
}

#[test]
fn realistic_match_controls_work() {
    // mit Gegnern: 20 s dribbeln, passen, schießen – nichts darf hängen
    let mut p = Play::new(false);
    let mut touches = 0;
    let mut last = p.m.ball.last_touch;
    for k in 0..1200 {
        let t = k as f32 * DT;
        let mv = Vec2::new((t * 0.7).cos(), (t * 0.5).sin());
        if k % 180 == 90 {
            p.pr[B_PASS] = p.pr[B_PASS].wrapping_add(1);
            p.held |= 1 << B_PASS;
        }
        if k % 180 == 98 {
            p.held &= !(1 << B_PASS);
        }
        p.step(mv, Vec2::ZERO);
        if std::env::var("TR2").is_ok() && k % 30 == 0 {
            let a = p.active();
            println!("{k} phase {} aktiv {a} pos {:?} ball {:?} own {:?} lt {:?} act {:?} st {:?}", p.m.phase.code(), p.m.players[a].pos, p.m.ball.pos, p.m.ball.owner, p.m.ball.last_touch, p.m.players[a].act.map(|x| wkick::sim::anims::get(x.id).name.clone()), p.m.players[a].state);
        }
        if p.m.ball.last_touch != last {
            touches += 1;
            last = p.m.ball.last_touch;
        }
    }
    println!("Mit Gegnern 20 s: Ballkontakt-Wechsel {touches}, Phase {:?}", p.m.phase.code());
    assert!(touches >= 3);
}

#[test]
#[ignore]
fn trace_sprint() {
    let mut p = Play::new(true);
    p.held |= 1 << B_SPRINT;
    for k in 0..120 {
        p.step(R, Vec2::ZERO);
        let pl = &p.m.players[p.me];
        if k % 3 == 0 {
            println!("{k:3} p {:.2},{:.2} v {:.2} face {:.2} ball {:.2},{:.2} z{:.2} bv {:.2},{:.2} own {:?} lt {:?} int {:?} cd {:.2} st {:?}",
                pl.pos.x, pl.pos.y, pl.vel.length(), pl.facing, p.m.ball.pos.x, p.m.ball.pos.y, p.m.ball.pos.z, p.m.ball.vel.x, p.m.ball.vel.y,
                p.m.ball.owner, p.m.ball.last_touch, pl.intent, pl.touch_cd, pl.state);
        }
    }
}

#[test]
#[ignore]
fn trace_pass() {
    let mut p = Play::new(true);
    p.run(0.3, Vec2::ZERO);
    p.press(B_PASS, 0.12, R);
    for k in 0..180 {
        p.step(Vec2::ZERO, Vec2::ZERO);
        let pl = &p.m.players[p.mate];
        if k % 6 == 0 {
            println!("{k:3} mate {:.2},{:.2} v {:.2} ball {:.2},{:.2} z{:.2} bv {:.2},{:.2} own {:?} lt {:?} tgt {:?} from {:?} int {:?} st {:?} act {}",
                pl.pos.x, pl.pos.y, pl.vel.length(), p.m.ball.pos.x, p.m.ball.pos.y, p.m.ball.pos.z, p.m.ball.vel.x, p.m.ball.vel.y,
                p.m.ball.owner, p.m.ball.last_touch, p.m.pass_target, p.m.pass_from, pl.intent, pl.state, p.active());
        }
    }
}

#[test]
fn receive_while_running_onto_pass() {
    let mut p = Play::new(true);
    let (me, mate) = (p.me, p.mate);
    p.m.ball.place(p.m.players[mate].foot_point());
    p.m.ball.last_touch = Some(mate);
    let mut req = wkick::sim::kick::KickReq::new(wkick::sim::kick::KickKind::Pass, p.m.players[me].pos + Vec2::new(4.0, 4.0));
    req.receiver = Some(me);
    p.m.kick(mate, req);
    // ich laufe dem Ball entgegen (schräg nach oben rechts), dann weiter nach oben
    for k in 0..180 {
        let d = if k < 60 { (R + U).normalize() } else { U };
        p.step(d, Vec2::ZERO);
        if k % 6 == 0 && std::env::var("TR").is_ok() {
            let pl = &p.m.players[me];
            println!("{k} act {:?} me {:.1},{:.1} ball {:.1},{:.1} bv {:.1} own {:?} lt {:?} int {:?} cd {:.2} tgt {:?}", pl.act.map(|a| (wkick::sim::anims::get(a.id).name.clone(), a.t)), pl.pos.x, pl.pos.y, p.m.ball.pos.x, p.m.ball.pos.y, p.m.ball.vel.length(), p.m.ball.owner, p.m.ball.last_touch, pl.intent, pl.touch_cd, p.m.pass_target);
        }
    }
    println!("Annahme im Lauf: Besitzer {:?}, Abstand {:.2}", p.m.ball.owner, p.ball_dist());
    assert_eq!(p.m.ball.owner, Some(me));
    assert!(p.ball_dist() < 1.6);
}

#[test]
fn ball_at_rest_does_not_spin() {
    let mut p = Play::new(true);
    p.m.ball.spin = glam::Vec3::new(0.0, 0.0, 25.0);
    p.run(1.0, Vec2::ZERO);
    println!("Drall nach 1 s Stehen: {:?}", p.m.ball.spin);
    assert!(p.m.ball.spin.length() < 2.0);
}

/// Jede Aktion muss nach dem Loslassen sofort ausgeführt werden – im Stand und im Lauf.
#[test]
fn every_action_executes() {
    let mut fails = vec![];
    for (b, name) in [(B_PASS, "Pass"), (B_THROUGH, "Steil"), (B_LOB, "Flanke"), (B_SHOOT, "Schuss")] {
        for (mv, how) in [(Vec2::ZERO, "Stand"), (R, "Lauf"), (U, "quer"), ((R + U).normalize(), "diagonal")] {
            for (hold, len) in [(0.05, "tippen"), (0.3, "halten")] {
                for sprint in [false, true] {
                    let mut p = Play::new(true);
                    if sprint {
                        p.held |= 1 << B_SPRINT;
                    }
                    p.run(1.2, mv);
                    if !p.has_ball() {
                        fails.push(format!("{name} {how} {len}: Ball vorher weg"));
                        continue;
                    }
                    p.press(b, hold, mv);
                    let mut done = None;
                    for k in 0..60 {
                        p.step(mv, Vec2::ZERO);
                        if p.m.ball.last_touch != Some(p.me) || p.m.ball.vel.length() > 9.0 || p.m.ball.pos.z > 0.5 || p.m.pass_from.is_some() {
                            done = Some(k);
                            break;
                        }
                    }
                    match done {
                        // GF: die Schuss-/Passbewegung braucht bis zum Trefferbild (Ausholen) – bis 0,7 s
                        Some(k) if k < 42 => {}
                        Some(k) => fails.push(format!("{name} {how} {len} sprint={sprint}: erst nach {k} Bildern")),
                        None => fails.push(format!("{name} {how} {len} sprint={sprint}: NICHT ausgeführt")),
                    }
                }
            }
        }
    }
    for f in &fails {
        println!("{f}");
    }
    assert!(fails.is_empty(), "{} Aktionen nicht ausgeführt", fails.len());
}

/// Allein mit Sprint geradeaus aufs Tor: Die Abwehr muss das meist stoppen (nicht über den ganzen Platz).
#[test]
fn solo_sprint_gets_stopped() {
    let mut dists = vec![];
    for seed in 0..12u64 {
        let cfg = MatchConfig {
            home: common::team_pub("Heim", 78),
            away: common::team_pub("Gast", 78),
            rules: Rules::default(),
            weather: WeatherConfig::default(),
            seed,
            difficulty: 0.5,
            controllers: vec![ControllerAssign { slot: 0, team: 0, assist: Some("semi".into()), hold_ball: None, ball_mode: Some("leave".into()) }],
        };
        let mut m = Match::new(cfg);
        m.phase = Phase::Play;
        let dir = m.teams[0].dir;
        let me = m.teams[0].lineup[6].unwrap();
        // Gegner stehen in ihrer Grundordnung
        for _ in 0..30 { m.step(DT); }
        m.players[me].pos = Vec2::new(-dir * 10.0, (seed as f32 - 6.0) * 3.0);
        m.players[me].facing = if dir > 0.0 { 0.0 } else { std::f32::consts::PI };
        m.ball.place(m.players[me].foot_point());
        m.ball.last_touch = Some(me);
        m.ball.last_touch_team = 0;
        m.controllers[0].active = Some(me);
        let start = m.players[me].pos.x;
        let mut lost_at = None;
        for _ in 0..(12.0 / DT) as usize {
            let pad = Pad { mv: Vec2::new(dir, 0.0), held: 1 << B_SPRINT, presses: [0; N_BTN], aim: Vec2::ZERO };
            m.set_pad(0, pad);
            m.step(DT);
            if seed == 0 && m.tick % 15 == 0 {
                let p = &m.players[me];
                let opp: Vec<String> = m.on_pitch(1).into_iter().filter(|&j| m.players[j].pos.distance(p.pos) < 4.0).map(|j| format!("{j}:{:.1}m {:?} v{:.1}", m.players[j].pos.distance(p.pos), m.players[j].state, m.players[j].vel.length())).collect();
                println!("  x {:.1} v {:.1} ball {:.2} ahead own {:?} | {}", p.pos.x, p.vel.length(), m.ball.xy().distance(p.pos), m.ball.owner, opp.join(", "));
            }
            let gone = m.ball.last_touch.map(|l| m.players[l].team != 0).unwrap_or(false) || !matches!(m.phase, Phase::Play);
            if gone {
                if seed < 3 {
                    println!("  Ende: Phase {:?} letzte Ereignisse {:?}", m.phase.code(), m.events.iter().rev().take(4).map(|e| serde_json::to_string(e).unwrap()).collect::<Vec<_>>());
                }
                lost_at = Some((m.players[me].pos.x - start) * dir);
                break;
            }
        }
        dists.push(lost_at.unwrap_or(99.0));
    }
    let through = dists.iter().filter(|&&d| d > 55.0).count();
    println!("Solo-Sprint: Strecke bis Ballverlust {:?}, durchgekommen {through}/12", dists.iter().map(|d| *d as i32).collect::<Vec<_>>());
    assert!(through <= 3, "zu leicht durchzulaufen");
}
