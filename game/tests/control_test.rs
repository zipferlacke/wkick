//! Steuerung: Passstärke über Drückdauer, Zielsuche im Stick-Bereich, Pass ins Leere,
//! Steilpass-Kraft, Finten.
use glam::Vec2;
use wkick::data::*;
use wkick::sim::control::*;
use wkick::sim::*;
#[path = "sim_test.rs"]
mod common;

pub fn setup_pub() -> (Match, usize, usize) { setup() }
fn setup() -> (Match, usize, usize) {
    let cfg = MatchConfig { home: common::team_pub("Heim", 80), away: common::team_pub("Gast", 70), rules: Rules::default(),
        weather: WeatherConfig::default(), seed: 5, difficulty: 0.5, controllers: vec![ControllerAssign { slot: 0, team: 0, assist: Some("semi".into()), hold_ball: None,
            ball_mode: None }] };
    let mut m = Match::new(cfg);
    m.phase = Phase::Play;
    // alle Spieler weit weg, nur Ballführer + ein Mitspieler 15 m rechts
    for i in m.all_on_pitch() { m.players[i].pos = Vec2::new(-40.0 + (i % 11) as f32, 30.0); m.players[i].vel = Vec2::ZERO; }
    let a = m.teams[0].lineup[6].unwrap();
    let mate = m.teams[0].lineup[9].unwrap();
    m.players[a].pos = Vec2::new(0.0, 0.0);
    m.players[a].facing = 0.0;
    m.players[mate].pos = Vec2::new(15.0, 2.0);
    m.ball.place(m.players[a].foot_point());
    m.ball.last_touch = Some(a);
    m.ball.last_touch_team = 0;
    m.controllers[0].active = Some(a);
    (m, a, mate)
}

/// Taste b für `secs` Sekunden halten, dann loslassen; Stick nach `aim`
fn press(m: &mut Match, b: usize, secs: f32, aim: Vec2, presses: &mut [u8; N_BTN]) {
    presses[b] = presses[b].wrapping_add(1);
    let n = (secs / DT).max(1.0) as usize;
    for _ in 0..n {
        let pad = Pad { mv: Vec2::ZERO, held: 1 << b, presses: *presses, aim };
        m.set_pad(0, pad);
        m.step(DT);
    }
    let pad = Pad { mv: Vec2::ZERO, held: 0, presses: *presses, aim };
    m.set_pad(0, pad);
    // die GF-Bewegung spielt den Ball im Trefferbild (bis ~0,6 s nach dem Loslassen): bis zum Schuss
    // warten, danach kurz rollen lassen
    let kicks = |m: &Match| m.events.iter().filter(|e| matches!(e, wkick::sim::events::GameEvent::Kick { .. })).count();
    let k0 = kicks(m);
    for _ in 0..90 {
        m.step(DT);
        if kicks(m) > k0 {
            break;
        }
    }
    for _ in 0..3 { m.step(DT); }
}

#[test]
fn tap_is_weak_long_is_strong() {
    let (mut m, _, mate) = setup();
    let mut pr = [0u8; N_BTN];
    press(&mut m, B_PASS, 0.03, Vec2::X, &mut pr);
    let weak = m.ball.vel.length();
    let tgt_weak = m.pass_target;
    let (mut m2, _, _) = setup();
    let mut pr2 = [0u8; N_BTN];
    press(&mut m2, B_PASS, 0.8, Vec2::X, &mut pr2);
    let strong = m2.ball.vel.length();
    println!("Tippen: {weak:.1} m/s (Ziel {tgt_weak:?}), lang: {strong:.1} m/s (Ziel {:?}), Mitspieler {mate}", m2.pass_target);
    assert!(weak < 7.0, "getippt muss schwach sein: {weak}");
    assert!(strong > weak + 5.0);
    assert_eq!(m2.pass_target, Some(mate), "Pass sucht den Mitspieler im Bereich");
}

#[test]
fn no_mate_in_direction_goes_into_space() {
    let (mut m, a, _) = setup();
    let mut pr = [0u8; N_BTN];
    press(&mut m, B_PASS, 0.4, Vec2::new(0.0, -1.0), &mut pr); // nach unten, dort steht keiner
    let v = m.ball.vel.truncate().normalize();
    println!("Pass ins Leere: Richtung {v:?}, Ziel {:?}", m.pass_target);
    assert!(m.pass_target.is_none());
    assert!(v.y < -0.9, "Ball geht in Stick-Richtung");
    let _ = a;
}

#[test]
fn through_ball_power_is_manual() {
    let (mut m, _, _) = setup();
    let mut pr = [0u8; N_BTN];
    press(&mut m, B_THROUGH, 0.06, Vec2::X, &mut pr);
    let soft = m.ball.vel.length();
    let (mut m2, _, _) = setup();
    let mut pr2 = [0u8; N_BTN];
    press(&mut m2, B_THROUGH, 0.95, Vec2::X, &mut pr2);
    let hard = m2.ball.vel.length();
    println!("Steilpass kurz {soft:.1} / lang {hard:.1} m/s");
    assert!(hard > soft * 1.8);
}

#[test]
fn right_stick_aims_independently() {
    let (mut m, _, _) = setup();
    let mut pr = [0u8; N_BTN];
    // linker Stick neutral, rechter Stick nach links: Pass geht nach links, nicht in Blickrichtung
    press(&mut m, B_PASS, 0.5, Vec2::new(-1.0, 0.0), &mut pr);
    assert!(m.ball.vel.x < -1.0, "rechter Stick bestimmt die Richtung: {:?}", m.ball.vel);
}

#[test]
fn feint_does_not_play_ball() {
    let (mut m, a, _) = setup();
    let opp = m.teams[1].lineup[3].unwrap();
    m.players[opp].pos = m.players[a].pos + Vec2::new(2.0, 0.0);
    m.step(DT);
    let mut pr = [0u8; N_BTN];
    // LT halten + Schuss
    pr[B_SHOOT] = pr[B_SHOOT].wrapping_add(1);
    let pad = Pad { mv: Vec2::ZERO, held: 1 << B_SKILL, presses: pr, aim: Vec2::ZERO };
    m.set_pad(0, pad);
    for _ in 0..3 { m.step(DT); }
    let msgs: Vec<String> = m.events.iter().map(|e| format!("{e:?}")).filter(|s| s.contains("finte")).collect();
    println!("{msgs:?}, Gegner-Zustand {:?} lt {:?} a {a} act {:?} bv {:?}", m.players[opp].state, m.ball.last_touch, m.players[a].act.map(|x| crate_name(x.id)), m.ball.vel);
    assert!(!msgs.is_empty(), "Schussfinte gemeldet");
    // der Spieler selbst schießt nicht (ein grätschender Gegner darf den Ball treffen)
    assert!(m.ball.vel.length() < 4.0 || m.ball.last_touch != Some(a), "Ball wurde nicht geschossen");
}

#[test]
fn hold_mode_lets_player_run_off_the_ball() {
    let (mut m, a, _) = setup();
    m.controllers[0].hold_ball = true;
    let pr = [0u8; N_BTN];
    // Ball-Taste NICHT gehalten, nach rechts laufen: Ball bleibt liegen
    for _ in 0..60 {
        m.set_pad(0, Pad { mv: Vec2::X, held: 0, presses: pr, aim: Vec2::ZERO });
        m.step(DT);
    }
    let gap = m.players[a].pos.distance(m.ball.xy());
    println!("ohne Ball-Taste: Abstand Spieler–Ball {gap:.1} m, Ball {:.2} m/s", m.ball.vel.length());
    assert!(gap > 2.0, "Spieler läuft vom Ball weg");
    // mit gehaltener Taste zurück zum Ball: er nimmt ihn mit
    let (mut m2, a2, _) = setup();
    m2.controllers[0].hold_ball = true;
    for _ in 0..60 {
        m2.set_pad(0, Pad { mv: Vec2::X, held: 1 << B_SKILL, presses: pr, aim: Vec2::ZERO });
        m2.step(DT);
    }
    let gap2 = m2.players[a2].pos.distance(m2.ball.xy());
    println!("mit Ball-Taste: Abstand {gap2:.1} m");
    assert!(gap2 < 2.5, "mit gehaltener Taste dribbelt er");
}

#[test]
fn interruption_freezes_and_can_be_skipped() {
    let (mut m, _, _) = setup();
    let ball = m.ball.pos;
    m.interrupt("pyro", 15.0);
    for _ in 0..120 { m.step(DT); }
    assert!(m.hold > 12.0 && m.hold < 14.0, "läuft herunter: {}", m.hold);
    assert_eq!(m.ball.pos, ball, "Spiel steht während der Unterbrechung");
    m.command(Command::SkipInterruption { slot: 0 }).unwrap();
    assert_eq!(m.hold, 0.0, "alle (ein) Spieler haben zugestimmt → weiter");
    assert!(m.events.iter().any(|e| matches!(e, wkick::sim::events::GameEvent::Resume { skipped: true })));
    // ohne Zustimmung endet sie nach Ablauf von selbst
    m.interrupt("streaker", 1.0);
    for _ in 0..70 { m.step(DT); }
    assert_eq!(m.hold, 0.0);
}

#[test]
fn set_piece_players_offer_and_can_be_called() {
    let (mut m, _, _) = setup();
    m.set_piece_direct(SetPieceKind::ThrowIn, 0, Vec2::new(-10.0, 34.0));
    let Phase::SetPiece { taker: Some(tk), .. } = m.phase.clone() else { panic!("kein Einwurf") };
    for _ in 0..60 { m.step(DT); }
    let mates: Vec<usize> = m.on_pitch(0).into_iter().filter(|&j| j != tk && !m.players[j].is_gk).collect();
    let before: Vec<Vec2> = mates.iter().map(|&j| m.players[j].pos).collect();
    for _ in 0..90 { m.step(DT); }
    let moved = mates.iter().zip(&before).filter(|(&j, b)| m.players[j].pos.distance(**b) > 0.6).count();
    assert!(moved >= 2, "Mitspieler bieten sich an (bewegt: {moved})");
    // Spieler rufen (Spielerwechsel-Taste) → einer läuft zum Einwerfer
    let mut arr = vec![0.0f32; 13];
    arr[1] = -1.0; // Stick ins Feld
    arr[3 + B_SWITCH] = 1.0;
    m.set_pad(0, Pad::from_slice(&arr));
    for _ in 0..3 { m.step(DT); }
    let (called, target) = m.sp_call.expect("Mitspieler gerufen");
    let d0 = m.players[called].pos.distance(target);
    for _ in 0..60 { m.step(DT); }
    if matches!(m.phase, Phase::SetPiece { .. }) {
        assert!(m.players[called].pos.distance(target) < d0.max(1.0), "läuft hin ({d0} → {})", m.players[called].pos.distance(target));
    }
}
fn crate_name(id: u16) -> String { wkick::sim::anims::get(id).name.clone() }
