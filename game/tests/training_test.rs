//! Training: Aufbau, Zähler, Torwand, Neuaufbau – mit einfachen Eingaben wie am Pad.
use glam::Vec2;
use wkick::sim::control::{Pad, B_SHOOT, B_SPRINT};
use wkick::sim::env::{wall_blocks, GOAL_H, GOAL_HALF_W, HALF_L};
use wkick::sim::scenes::config_n;
use wkick::sim::*;

fn training(kind: &str, humans: u8) -> Match {
    let mut cfg = config_n(7, humans);
    for c in cfg.controllers.iter_mut() {
        c.team = 0; // im Training alle auf der eigenen Seite
    }
    cfg.training = Some(kind.into());
    Match::new(cfg)
}

/// Tasten wie ein Mensch: Stick, gehaltene Knöpfe, Drücken zählt hoch
struct Bot {
    presses: [u8; 8],
}
impl Bot {
    fn pad(&mut self, mv: Vec2, held: u8, press: Option<usize>) -> Pad {
        if let Some(b) = press {
            self.presses[b] = self.presses[b].wrapping_add(1);
        }
        Pad { mv, held, presses: self.presses, aim: Vec2::ZERO }
    }
}

fn on_pitch(m: &Match, team: u8) -> usize {
    m.players.iter().filter(|p| p.on_pitch && p.team == team).count()
}

#[test]
fn wall_geometry() {
    // Mitte und Ränder zu, die vier Ecken frei
    assert!(wall_blocks(0.0, 1.2));
    assert!(wall_blocks(GOAL_HALF_W - 0.5, 1.2));
    assert!(wall_blocks(0.0, 0.3));
    assert!(!wall_blocks(GOAL_HALF_W - 0.4, 0.3));
    assert!(!wall_blocks(-(GOAL_HALF_W - 0.4), GOAL_H - 0.3));
    assert!(!wall_blocks(0.0, GOAL_H + 0.5));
}

#[test]
fn wall_drill() {
    let mut m = training("wall", 1);
    assert_eq!(on_pitch(&m, 0), 1, "nur der Schütze");
    assert_eq!(on_pitch(&m, 1), 0, "kein Torwart, keine Gegner");
    assert!(m.env.goal_wall.is_some());
    let dir = m.teams[0].dir;
    let mut bot = Bot { presses: [0; 8] };
    let mut resets = 0;
    let mut prev_t = 0.0f32;
    let mut goals_mid = 0;
    for n in 0..(40.0 / DT) as usize {
        let me = m.controllers[0].active.map(|i| m.players[i].pos).unwrap_or(Vec2::ZERO);
        let to = (Vec2::new(dir * HALF_L, 0.0) - me).normalize_or_zero();
        // alle 3 s ein Schuss in die Mitte (prallt an der Wand ab)
        let t = n as f32 * DT;
        let press = (t % 3.0 < prev_t % 3.0 && t > 0.5).then_some(B_SHOOT);
        prev_t = t;
        let held = if (t % 3.0) < 0.25 && t > 0.5 { 1 << B_SHOOT } else { 0 };
        let p = bot.pad(to * 0.3, held, press);
        m.set_pad(0, p);
        let before = m.training.as_ref().unwrap().attempts;
        m.step(DT);
        for e in &m.events {
            if let wkick::sim::events::GameEvent::Goal { .. } = e {
                goals_mid += 1;
            }
        }
        m.events.clear();
        let tr = m.training.as_ref().unwrap();
        if tr.attempts != before {
            resets += 1;
        }
    }
    let tr = m.training.as_ref().unwrap();
    println!("Torwand: {} Schüsse, {} Treffer, Tore-Ereignisse {goals_mid}", tr.attempts, tr.hits);
    assert!(tr.attempts >= 5, "Schüsse gezählt: {}", tr.attempts);
    assert!(tr.hits < tr.attempts, "Mittige Schüsse prallen an der Wand ab");
    assert!(resets > 0);
    assert_eq!(on_pitch(&m, 1), 0);
}

#[test]
fn two_vs_three_setup() {
    let mut m = training("two_vs_three", 1);
    assert_eq!(on_pitch(&m, 0), 2);
    assert_eq!(on_pitch(&m, 1), 4, "drei Verteidiger + Torwart");
    let a = m.training.as_ref().unwrap().cast[0];
    for _ in 0..(10.0 / DT) as usize {
        m.step(DT);
        m.events.clear();
    }
    // Ball ins Seitenaus → neuer Aufbau beim Angreifer
    m.ball.place(Vec2::new(0.0, wkick::sim::env::HALF_W + 3.0));
    let mut back = false;
    for _ in 0..(6.0 / DT) as usize {
        m.step(DT);
        m.events.clear();
        if m.ball.xy().distance(m.players[a].pos) < 1.5 && m.ball.xy().y.abs() < 20.0 {
            back = true;
        }
    }
    assert!(back, "nach dem Aus neuer Aufbau beim Angreifer");
    assert!(m.clock < 1.0, "Uhr steht");
}

#[test]
fn basics_steps() {
    let mut m = training("basics", 1);
    assert_eq!(on_pitch(&m, 0), 2);
    assert_eq!(on_pitch(&m, 1), 1, "nur der Torwart");
    let mut bot = Bot { presses: [0; 8] };
    let dir = m.teams[0].dir;
    // laufen und sprinten Richtung Tor
    for n in 0..(8.0 / DT) as usize {
        let sprint = if n as f32 * DT > 3.0 { 1 << B_SPRINT } else { 0 };
        let p = bot.pad(Vec2::new(dir, 0.0), sprint, None);
        m.set_pad(0, p);
        m.step(DT);
        m.events.clear();
    }
    let tr = m.training.as_ref().unwrap();
    println!("Grundlagen: Schritt {} ({:?})", tr.step, wkick::sim::training::BASIC_STEPS.get(tr.step));
    assert!(tr.step >= 2, "Laufen und Sprint erledigt (Schritt {})", tr.step);
}


/// Wer mit dem Ball nur herumsteht, wird irgendwann angelaufen (auch von schwacher KI)
#[test]
fn idle_carrier_gets_pressed() {
    for diff in [0.15f32, 0.95] {
        let mut cfg = config_n(3, 1);
        cfg.training = Some("two_vs_three".into());
        cfg.difficulty = diff;
        let mut m = Match::new(cfg);
        let mut lost_at = None;
        for n in 0..(20.0 / DT) as usize {
            m.step(DT);
            m.events.clear();
            if m.ball.owner.map(|o| m.players[o].team == 1).unwrap_or(false) {
                lost_at = Some(n as f32 * DT);
                break;
            }
        }
        println!("Stärke {diff}: Ball verloren nach {lost_at:?} s");
        assert!(lost_at.is_some(), "Verteidiger kommen (Stärke {diff})");
    }
}
