//! Standards und Torwart mit Tastatur/Controller: Einwurf drehen, Abstoß zielen,
//! Torwart abwerfen, Torwart rauslaufen, Zweikämpfe ohne wegfliegenden Ball.
use glam::Vec2;
use wkick::data::*;
use wkick::sim::control::*;
use wkick::sim::player::PState;
use wkick::sim::*;
use wkick::sim::env::HALF_L;
#[path = "sim_test.rs"]
mod common;

struct T {
    m: Match,
    pr: [u8; N_BTN],
}
impl T {
    fn new() -> T {
        let cfg = MatchConfig {
            home: common::team_pub("Heim", 80),
            away: common::team_pub("Gast", 75),
            rules: Rules::default(),
            weather: WeatherConfig::default(),
            seed: 11,
            difficulty: 0.5,
            controllers: vec![ControllerAssign { slot: 0, team: 0, assist: Some("semi".into()), hold_ball: None, ball_mode: Some("leave".into()) }],
        };
        let mut m = Match::new(cfg);
        m.phase = Phase::Play;
        T { m, pr: [0; N_BTN] }
    }
    fn step(&mut self, mv: Vec2, held: u8) {
        self.m.set_pad(0, Pad { mv, held, presses: self.pr, aim: Vec2::ZERO });
        self.m.step(DT);
    }
    fn run(&mut self, secs: f32, mv: Vec2) {
        for _ in 0..(secs / DT) as usize {
            self.step(mv, 0);
        }
    }
    fn press(&mut self, b: usize, secs: f32, mv: Vec2) {
        self.pr[b] = self.pr[b].wrapping_add(1);
        for _ in 0..((secs / DT) as usize).max(1) {
            self.step(mv, 1 << b);
        }
    }
    fn taker(&self) -> usize {
        let Phase::SetPiece { taker: Some(tk), .. } = self.m.phase.clone() else { panic!("kein Standard: {:?}", self.m.phase.code()) };
        tk
    }
    fn wait_ready(&mut self) {
        // Stick loslassen, bis der Schütze am Ball steht und der Standard freigegeben ist
        for _ in 0..600 {
            self.step(Vec2::ZERO, 0);
            if let Phase::SetPiece { t, .. } = self.m.phase {
                if self.m.sp_aimed && t > 3.2 {
                    break;
                }
            }
        }
    }
}

fn ang(v: Vec2) -> f32 {
    v.y.atan2(v.x)
}

#[test]
fn throw_in_can_be_turned_with_keys_and_reaches_mate() {
    let mut t = T::new();
    // Einwurf an der oberen Linie, Mannschaft 0 spielt nach +x?
    t.m.set_piece_direct(SetPieceKind::ThrowIn, 0, Vec2::new(-5.0, 34.0));
    let tk = t.taker();
    t.wait_ready();
    assert_eq!(t.m.controllers[0].active, Some(tk), "Mensch steuert den Einwerfer");
    // Zielrichtung (der Körper dreht mit GF-Drehbewegungen hinterher)
    let f0 = t.m.aim_angle(tk);
    // nach links drehen (A gedrückt halten) – relativ zur Blickrichtung
    t.run(0.5, Vec2::new(-1.0, 0.0));
    let f1 = t.m.aim_angle(tk);
    println!("Einwurf: Blick vorher {f0:.2}, nach links {f1:.2}");
    assert!(f1 - f0 > 0.3, "A dreht den Einwerfer nach links (gegen den Uhrzeigersinn)");
    // lange halten: höchstens 80° neben der Senkrechten, nie aus dem Feld heraus
    t.run(1.0, Vec2::new(-1.0, 0.0));
    let f2 = t.m.aim_angle(tk);
    let inward = ang(Vec2::new(0.0, -1.0));
    assert!((f2 - inward).abs() < 1.45, "Einwurf bleibt ins Feld gerichtet ({f2:.2})");
    // zurück nach rechts (D)
    t.run(0.2, Vec2::new(1.0, 0.0));
    let f1 = t.m.aim_angle(tk);
    // Körper folgt der Zielrichtung
    t.run(0.8, Vec2::ZERO);
    let body = t.m.players[tk].facing;
    println!("Einwurf: Ziel {f1:.2}, Körper {body:.2}");
    assert!(wkick::sim::util::wrap_angle(body - f1).abs() < 0.5, "Körper dreht zum Ziel");
    assert!(f1 < f2 - 0.2, "D dreht nach rechts");
    // Mitspieler 9 m entfernt in Wurfrichtung platzieren und kurz einwerfen
    let dir = Vec2::new(f1.cos(), f1.sin());
    let spot = t.m.players[tk].pos + dir * 9.0;
    // nächster Mitspieler (wer weit von seiner Standard-Position steht, wird sonst hingestellt)
    let mate = t
        .m
        .on_pitch(0)
        .into_iter()
        .filter(|&j| j != tk && !t.m.players[j].is_gk)
        .min_by(|&a, &b| t.m.players[a].pos.distance(spot).partial_cmp(&t.m.players[b].pos.distance(spot)).unwrap())
        .unwrap();
    t.m.players[mate].pos = Vec2::new(spot.x, spot.y.min(32.0));
    println!("Einwurf: Blick {f1:.2}, Mitspieler {mate} bei {:.1},{:.1}", t.m.players[mate].pos.x, t.m.players[mate].pos.y);
    t.press(B_PASS, 0.1, Vec2::ZERO);
    let mut maxd: f32 = 0.0;
    for k in 0..180 {
        t.step(Vec2::ZERO, 0);
        if k % 6 == 0 {
            println!("  {k} ball {:.1},{:.1},{:.1} v {:.1} mate {:.1},{:.1} own {:?} lt {:?} tgt {:?} mate-int {:?} st {:?}", t.m.ball.pos.x, t.m.ball.pos.y, t.m.ball.pos.z, t.m.ball.vel.length(), t.m.players[mate].pos.x, t.m.players[mate].pos.y, t.m.ball.owner, t.m.ball.last_touch, t.m.pass_target, t.m.players[mate].intent, t.m.players[mate].state);
        }
        maxd = maxd.max(t.m.ball.xy().distance(t.m.players[tk].pos));
        if t.m.ball.owner == Some(mate) {
            break;
        }
    }
    println!("Einwurf: Besitzer {:?} (Mitspieler {mate}), Ball max {maxd:.1} m weg, Phase {}", t.m.ball.owner, t.m.phase.code());
    assert_eq!(t.m.ball.owner, Some(mate), "Mitspieler nimmt den Einwurf an");
    assert!(maxd < 14.0, "Ball fliegt nicht weg");
}

#[test]
fn goal_kick_human_aims_and_kicks() {
    let mut t = T::new();
    let own_goal_x = -t.m.teams[0].dir * HALF_L;
    t.m.set_piece_direct(SetPieceKind::GoalKick, 0, Vec2::new(own_goal_x + t.m.teams[0].dir * 5.5, 6.0));
    let tk = t.taker();
    assert!(t.m.players[tk].is_gk);
    t.wait_ready();
    assert_eq!(t.m.controllers[0].active, Some(tk), "Mensch steuert den Torwart beim Abstoß");
    let f0 = t.m.players[tk].facing;
    // A halten: frei im Kreis drehen (eine volle Umdrehung in ~3 s)
    let mut total = 0.0;
    let mut last = f0;
    for _ in 0..12 {
        t.run(0.25, Vec2::new(-1.0, 0.0));
        let f = t.m.players[tk].facing;
        let mut d = f - last;
        if d > std::f32::consts::PI { d -= std::f32::consts::TAU; }
        if d < -std::f32::consts::PI { d += std::f32::consts::TAU; }
        total += d;
        last = f;
    }
    println!("Abstoß: Blick {f0:.2}, gesamt gedreht {total:.2} rad");
    assert!(total > std::f32::consts::PI * 1.5, "Torwart dreht sich frei (gedreht {total:.2})");
    // wieder in Richtung Feld drehen (D)
    let fwd = ang(Vec2::new(t.m.teams[0].dir, 0.0));
    for _ in 0..400 {
        let f = t.m.players[tk].facing;
        let mut d = fwd - f;
        while d > std::f32::consts::PI { d -= std::f32::consts::TAU; }
        while d < -std::f32::consts::PI { d += std::f32::consts::TAU; }
        if d.abs() < 0.08 { break; }
        t.step(Vec2::new(-d.signum(), 0.0), 0);
    }
    t.press(B_LOB, 0.3, Vec2::ZERO);
    t.run(0.3, Vec2::ZERO);
    assert!(t.m.ball.vel.length() > 5.0, "Abstoß ausgeführt");
    let land = t.m.landing_point();
    println!("Abstoß: Landepunkt {land:?}");
    assert!(land.is_some(), "Landepunkt bekannt (für Markierung)");
}

#[test]
fn keeper_with_ball_in_hands_human_throws() {
    let mut t = T::new();
    let k = t.m.keeper(0).unwrap();
    t.m.players[k].pos = Vec2::new(-t.m.teams[0].dir * 48.0, 0.0);
    t.m.ball.place(t.m.players[k].pos);
    t.m.ball.held = true;
    t.m.ball.last_touch = Some(k);
    t.m.ball.last_touch_team = 0;
    t.m.gk_hold_t = 0.0;
    t.run(0.5, Vec2::ZERO);
    assert!(t.m.ball.held, "Torwart hält den Ball");
    assert_eq!(t.m.controllers[0].active, Some(k), "Mensch steuert den Torwart mit Ball");
    let f0 = t.m.players[k].facing;
    t.run(0.8, Vec2::new(1.0, 0.0));
    let f1 = t.m.players[k].facing;
    println!("Torwart: Blick {f0:.2} → {f1:.2}");
    assert!((f1 - f0).abs() > 0.3);
    t.press(B_PASS, 0.1, Vec2::new(0.0, -1.0));
    t.run(0.3, Vec2::ZERO);
    assert!(!t.m.ball.held, "abgeworfen");
    let v = t.m.ball.vel.truncate();
    println!("Abwurf Richtung {:?}", v.normalize_or_zero());
    assert!(v.length() > 3.0 && v.normalize().dot(Vec2::new(f1.cos(), f1.sin())) > 0.5);
}

#[test]
fn y_without_ball_brings_keeper_out() {
    let mut t = T::new();
    let k = t.m.keeper(0).unwrap();
    let dir = t.m.teams[0].dir;
    t.m.players[k].pos = Vec2::new(-dir * 51.0, 0.0);
    // Gegner läuft mit Ball allein aufs Tor zu
    let opp = t.m.teams[1].lineup[10].unwrap();
    t.m.players[opp].pos = Vec2::new(-dir * 30.0, 2.0);
    t.m.ball.place(t.m.players[opp].pos + Vec2::new(-dir * 0.4, 0.0));
    t.m.ball.last_touch = Some(opp);
    t.m.ball.last_touch_team = 1;
    let before = t.m.players[k].pos;
    t.pr[B_THROUGH] = t.pr[B_THROUGH].wrapping_add(1);
    for k in 0..90 {
        t.step(Vec2::ZERO, 1 << B_THROUGH);
        if k % 10 == 0 {
            let p = &t.m.players[t.m.keeper(0).unwrap()];
            println!("  rush {:?} gk {:.1},{:.1} v {:.1} want {:.1} st {:?} poss {:?} act {:?}", t.m.gk_rush, p.pos.x, p.pos.y, p.vel.length(), p.want_vel.length(), p.state, t.m.possession_team(), t.m.controllers[0].active);
        }
    }
    let moved = t.m.players[k].pos.distance(before);
    println!("Torwart raus: {moved:.1} m");
    // kommt raus, bis der Gegner schießt (dann Hechtsprung)
    assert!(moved > 3.0, "Torwart kommt raus");
}

#[test]
fn tackles_keep_ball_close() {
    let mut far = vec![];
    for seed in 0..30u64 {
        for slide in [false, true] {
            let mut t = T::new();
            t.m.rng = wkick::sim::util::Rng::new(seed);
            let dir = t.m.teams[0].dir;
            let me = t.m.teams[0].lineup[6].unwrap();
            let opp = t.m.teams[1].lineup[9].unwrap();
            for i in t.m.all_on_pitch() {
                if i != me && i != opp {
                    t.m.players[i].pos = Vec2::new(-40.0 + (i % 11) as f32, 33.0);
                }
            }
            t.m.players[opp].pos = Vec2::new(0.0, 0.0);
            t.m.players[opp].facing = if dir > 0.0 { std::f32::consts::PI } else { 0.0 };
            t.m.ball.place(t.m.players[opp].foot_point());
            t.m.ball.last_touch = Some(opp);
            t.m.ball.last_touch_team = 1;
            t.m.players[me].pos = Vec2::new(1.6 * -dir, 0.3);
            t.m.controllers[0].active = Some(me);
            // erst muss der Gegner den Ball am Fuß haben
            for _ in 0..30 {
                t.step(Vec2::ZERO, 0);
                if t.m.ball.owner == Some(opp) {
                    break;
                }
            }
            t.m.players[me].pos = t.m.players[opp].pos + (t.m.ball.xy() - t.m.players[opp].pos).normalize_or_zero() * 1.6;
            let to_ball = (t.m.ball.xy() - t.m.players[me].pos).normalize();
            t.press(if slide { B_SHOOT } else { B_LOB }, 0.05, to_ball);
            let start = t.m.ball.xy();
            let mut maxd: f32 = 0.0;
            let mut maxz: f32 = 0.0;
            for _ in 0..60 {
                t.step(Vec2::ZERO, 0);
                // nur der Zweikampf zählt – spielt der Gegner danach selbst ab, ist er vorbei
                if matches!(t.m.players[opp].state, PState::Kicking { .. }) {
                    break;
                }
                maxd = maxd.max(t.m.ball.xy().distance(start));
                maxz = maxz.max(t.m.ball.pos.z);
            }
            if maxd > 8.0 || maxz > 0.8 {
                far.push(format!("seed {seed} slide {slide}: {maxd:.1} m, Höhe {maxz:.2}"));
            }
        }
    }
    for f in &far {
        println!("{f}");
    }
    assert!(far.len() <= 3, "Ball fliegt beim Zweikampf zu oft weg ({})", far.len());
}

#[allow(dead_code)]
fn _unused(_: PState) {}

#[test]
#[ignore]
fn trace_throw_in() {
    let mut t = T::new();
    t.m.set_piece_direct(SetPieceKind::ThrowIn, 0, Vec2::new(-5.0, 34.0));
    let tk = t.taker();
    for k in 0..300 {
        let mv = if k > 200 { Vec2::new(-1.0, 0.0) } else { Vec2::ZERO };
        t.step(mv, 0);
        if k % 15 == 0 {
            let p = &t.m.players[tk];
            let pt = match t.m.phase.clone() { Phase::SetPiece { t, .. } => t, _ => -1.0 };
            println!("{k} spt {pt:.2} tk {tk} pos {:.1},{:.1} f {:.2} aimed {} active {:?} vel {:.1} ball {:?} own {:?} held {}", p.pos.x, p.pos.y, p.facing, t.m.sp_aimed, t.m.controllers[0].active, p.vel.length(), t.m.ball.pos, t.m.ball.owner, t.m.ball.held);
        }
    }
}

#[test]
fn landing_point_is_stable_during_flight() {
    let mut t = T::new();
    let me = t.m.teams[0].lineup[6].unwrap();
    t.m.players[me].pos = Vec2::new(-30.0, 0.0);
    t.m.ball.place(t.m.players[me].foot_point());
    let mut req = wkick::sim::kick::KickReq::new(wkick::sim::kick::KickKind::Lob, Vec2::new(10.0, 10.0));
    req.power = 0.8;
    t.m.kick(me, req);
    let first = t.m.landing_point().expect("Landepunkt");
    let mut maxdev: f32 = 0.0;
    for _ in 0..90 {
        t.m.step(DT);
        if let Some(l) = t.m.landing_point() {
            maxdev = maxdev.max(l.distance(first));
        }
    }
    println!("Landepunkt {first:?}, max Abweichung {maxdev:.2} m");
    assert!(maxdev < 3.0, "Markierung springt nicht");
}

#[test]
fn back_pass_to_keeper_human_plays_it() {
    let mut t = T::new();
    let dir = t.m.teams[0].dir;
    let k = t.m.keeper(0).unwrap();
    let me = t.m.teams[0].lineup[3].unwrap();
    for i in t.m.all_on_pitch() {
        if i != me && i != k {
            t.m.players[i].pos = Vec2::new(dir * 30.0 + (i % 11) as f32, 30.0);
        }
    }
    t.m.players[k].pos = Vec2::new(-dir * 50.0, 0.0);
    t.m.players[me].pos = Vec2::new(-dir * 32.0, 3.0);
    t.m.players[me].facing = if dir > 0.0 { std::f32::consts::PI } else { 0.0 };
    t.m.ball.place(t.m.players[me].foot_point());
    t.m.ball.last_touch = Some(me);
    t.m.ball.last_touch_team = 0;
    t.m.controllers[0].active = Some(me);
    t.run(0.3, Vec2::ZERO);
    // Rückpass zum Torwart (Stick zum eigenen Tor)
    t.press(B_PASS, 0.15, Vec2::new(-dir, 0.0));
    for q in 0..180 {
        t.step(Vec2::ZERO, 0);
        if std::env::var("BP").is_ok() && q % 6 == 0 {
            println!("  {q} ball {:?} v {:.1} gk {:?} me {:?} act {:?} tgt {:?}", t.m.ball.pos, t.m.ball.vel.length(), t.m.players[k].pos, t.m.players[me].pos, t.m.players[me].act.map(|a| wkick::sim::anims::get(a.id).name.clone()), t.m.pass_target);
        }
    }
    println!("Rückpass: Besitzer {:?} (Torwart {k}), aktiv {:?} ball {:?} v {:?} held {} gk {:?} lt {:?} act {:?}", t.m.ball.owner, t.m.controllers[0].active, t.m.ball.pos, t.m.ball.vel, t.m.ball.held, t.m.players[k].pos, t.m.ball.last_touch, t.m.players[k].act.map(|a| wkick::sim::anims::get(a.id).name.clone()));
    assert_eq!(t.m.ball.owner, Some(k), "Torwart nimmt den Ball an");
    assert_eq!(t.m.controllers[0].active, Some(k), "Mensch steuert den Torwart");
    // Torwart spielt selbst ab: Pass nach vorn
    let before = t.m.ball.xy();
    t.press(B_PASS, 0.3, Vec2::new(dir, 0.2));
    t.run(1.0, Vec2::ZERO);
    println!("Torwart-Pass: Ball {:?} → {:?}", before, t.m.ball.xy());
    assert!(t.m.ball.xy().distance(before) > 5.0, "Torwart spielt den Ball");
    assert_ne!(t.m.controllers[0].active, Some(k), "danach wieder Feldspieler");
}
