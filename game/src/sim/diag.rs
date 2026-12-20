//! Test-Protokoll: schreibt beim Spielen auffällige Dinge als JSON-Zeilen mit (nur wenn in den
//! Einstellungen eingeschaltet). Damit lässt sich eine Testsitzung hinterher auswerten:
//! Ruckler, springende Spieler/Ball, Regelverstöße der KI, Wechsel der Steuerung, Ereignisse.
//!
//! Jede Zeile: {"s": Sekunden seit Anpfiff (echte Zeit), "clock": Spieluhr, "tick": Schritt, "k": Art, ...}. Arten:
//!   frame_hitch  Bild dauerte lange (ms), sim_lag  Simulation kam nicht hinterher
//!   jump         Spieler versetzt sich in einem Schritt (m)
//!   ball_jump    Ball versetzt sich in einem Schritt (m), ball_bad  Ball NaN/außerhalb der Welt
//!   slip         Füße rutschen deutlich (Körper ≠ Bewegung)
//!   phase        Spielphase wechselt, select  Controller steuert anderen Spieler
//!   hold         Torwart nimmt den Ball auf / gibt ihn ab, backpass_hold  Rückpass aufgenommen (Fehler)
//!   event        Spielereignis (Tor, Foul, Karte, …), summary  alle 5 s Zustand
use super::*;
use glam::Vec2;

fn gv(v: crate::gf::math::Vector3) -> glam::Vec3 {
    glam::Vec3::new(v.c[0], v.c[1], v.c[2])
}
use serde_json::json;

#[derive(Default)]
pub struct Diag {
    prev_pos: Vec<Vec2>,
    prev_ball: Option<Vec3>,
    prev_phase: u8,
    prev_cut: u32,
    prev_active: Vec<Option<usize>>,
    prev_retainer: Option<usize>,
    next_summary: f32,
    /// pro Art: (Sekunde, Anzahl) – höchstens 20 Zeilen je Art und Sekunde
    budget: std::collections::HashMap<&'static str, (i64, u32)>,
    frame_ms: Vec<f32>,
    pub lines: Vec<String>,
}

impl Diag {
    fn push(&mut self, m: &Match, k: &'static str, mut v: serde_json::Value) {
        let sec = (m.tick as f32 * DT) as i64;
        let e = self.budget.entry(k).or_insert((sec, 0));
        if e.0 != sec {
            *e = (sec, 0);
        }
        e.1 += 1;
        if e.1 > 20 {
            return;
        }
        if let Some(o) = v.as_object_mut() {
            o.insert("s".into(), json!(((m.tick as f32 * DT) * 100.0).round() / 100.0));
            o.insert("clock".into(), json!(format!("{}:{:02}", (m.clock / 60.0) as u32, (m.clock % 60.0) as u32)));
            o.insert("tick".into(), json!(m.tick));
            o.insert("k".into(), json!(k));
        }
        if self.lines.len() < 20000 {
            self.lines.push(v.to_string());
        }
    }

    fn who(m: &Match, i: usize) -> serde_json::Value {
        let p = &m.players[i];
        json!({"i": i, "team": p.team, "nr": p.number, "name": p.name})
    }

    /// nach jedem Simulationsschritt
    pub fn after_step(&mut self, m: &Match) {
        let phase = m.phase.code();
        let cut = m.cut_seq();
        let same = phase == self.prev_phase && cut == self.prev_cut && !self.prev_pos.is_empty();
        if phase != self.prev_phase {
            self.push(m, "phase", json!({"from": self.prev_phase, "to": phase, "name": format!("{:?}", m.phase)}));
        }
        // Spieler: Sprünge (eine Simulation bewegt einen Spieler höchstens ~0,2 m je Schritt)
        if same {
            for i in m.all_on_pitch() {
                let p = &m.players[i];
                if !p.pos.is_finite() {
                    self.push(m, "jump", json!({"who": Self::who(m, i), "bad": "NaN"}));
                    continue;
                }
                if let Some(b) = self.prev_pos.get(i).filter(|b| b.is_finite()) {
                    let d = b.distance(p.pos);
                    if d > 0.4 {
                        self.push(m, "jump", json!({"who": Self::who(m, i), "m": (d * 100.0).round() / 100.0, "state": format!("{:?}", p.state), "anim": m.body.body(i).map(|h| h.current_anim_name()).unwrap_or_default()}));
                    }
                }
                if let Some(h) = m.body.body(i) {
                    let am = gv(h.spatial.anim_movement).truncate();
                    let pm = gv(h.spatial.physics_movement).truncate();
                    if (am - pm).length() > 4.0 + am.length().max(pm.length()) * 0.25 {
                        self.push(m, "slip", json!({"who": Self::who(m, i), "body": pm.length(), "anim_ms": am.length(), "anim": h.current_anim_name()}));
                    }
                }
            }
        }
        // Ball
        let b = m.ball.pos;
        if !b.is_finite() || b.x.abs() > env::HALF_L + 30.0 || b.y.abs() > env::HALF_W + 30.0 || b.z < -0.5 || b.z > 60.0 {
            self.push(m, "ball_bad", json!({"pos": [b.x, b.y, b.z]}));
        } else if let (true, Some(pb)) = (same, self.prev_ball) {
            let d = pb.distance(b);
            if d > 1.2 {
                self.push(m, "ball_jump", json!({"m": (d * 100.0).round() / 100.0, "from": [pb.x, pb.y, pb.z], "to": [b.x, b.y, b.z], "held": m.ball.held}));
            }
        }
        // Steuerung
        if self.prev_active.len() != m.controllers.len() {
            self.prev_active = vec![None; m.controllers.len()];
        }
        for (ci, c) in m.controllers.iter().enumerate() {
            if c.active != self.prev_active[ci] {
                let to = c.active.map(|i| Self::who(m, i));
                let from = self.prev_active[ci].map(|i| Self::who(m, i));
                self.push(m, "select", json!({"ctl": ci, "slot": c.slot, "from": from, "to": to}));
                self.prev_active[ci] = c.active;
            }
        }
        // Torwart mit Ball in der Hand
        let r = m.keeper_holding();
        if r != self.prev_retainer {
            match r {
                Some(k) => {
                    let t = m.players[k].team as usize;
                    if t < 2 && m.gfm.tm[t].backpass {
                        self.push(m, "backpass_hold", json!({"who": Self::who(m, k)}));
                    }
                    self.push(m, "hold", json!({"who": Self::who(m, k)}));
                }
                None => self.push(m, "hold", json!({"release": self.prev_retainer.map(|k| Self::who(m, k))})),
            }
            self.prev_retainer = r;
        }
        // Zusammenfassung
        let real = m.tick as f32 * DT;
        if real >= self.next_summary {
            self.next_summary = real + 5.0;
            let fps = if self.frame_ms.is_empty() { 0.0 } else { 1000.0 * self.frame_ms.len() as f32 / self.frame_ms.iter().sum::<f32>().max(1.0) };
            let worst = self.frame_ms.iter().cloned().fold(0.0f32, f32::max);
            self.frame_ms.clear();
            self.push(
                m,
                "summary",
                json!({
                    "score": [m.teams[0].score, m.teams[1].score], "half": m.half, "phase": format!("{:?}", m.phase),
                    "ball": [b.x, b.y, b.z], "owner": m.ball.owner.map(|o| Self::who(m, o)),
                    "fps": fps.round(), "worst_ms": worst.round(),
                }),
            );
        }
        self.prev_pos = m.players.iter().map(|p| if p.on_pitch { p.pos } else { Vec2::NAN }).collect();
        self.prev_ball = b.is_finite().then_some(b);
        self.prev_phase = phase;
        self.prev_cut = cut;
    }

    /// einmal je Bild: Dauer des Bilds und wie viele Simulationsschritte nötig waren
    pub fn frame(&mut self, m: &Match, dt: f32, steps: u32) {
        let ms = dt * 1000.0;
        self.frame_ms.push(ms);
        if ms > 50.0 {
            self.push(m, "frame_hitch", json!({"ms": ms.round(), "steps": steps}));
        }
        if steps >= 6 {
            self.push(m, "sim_lag", json!({"steps": steps}));
        }
    }

    /// Spielereignis (schon als JSON)
    pub fn event(&mut self, m: &Match, ev_json: &str) {
        if ev_json.contains("\"Splash\"") {
            return;
        }
        let v: serde_json::Value = serde_json::from_str(ev_json).unwrap_or(json!(ev_json));
        self.push(m, "event", json!({"ev": v}));
    }
}
