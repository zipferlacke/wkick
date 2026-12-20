//! Training (Hauptmenü → Training): kleine Übungen mit eigenem Aufbau, Aufgaben und Zählern.
//!
//! - `basics`: Grundlagen Schritt für Schritt – Laufen, Sprint, Pass, Steilpass, Flanke, Schuss,
//!   Trick, Tor. Der Schritt wechselt, sobald die Aufgabe erfüllt ist.
//! - `wall`: Torwand – kein Torwart, eine Wand im Tor, nur die vier Ecken sind frei.
//! - `two_vs_three`: zwei Angreifer (Mensch + Mitspieler oder zwei Menschen) gegen drei
//!   Verteidiger und den Torwart.
//!
//! Wer nicht mitmacht, steht nicht auf dem Platz. Die Uhr bleibt stehen. Nach einem Tor, wenn der
//! Ball ins Aus geht oder die Verteidiger ihn erobert haben, wird die Übung neu aufgebaut.
use super::env::*;
use super::events::GameEvent;
use super::*;
use crate::gf::math::Vector3;
use glam::Vec2;
use serde::Serialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Basics,
    Wall,
    TwoVsThree,
}

impl Kind {
    pub fn parse(s: &str) -> Option<Kind> {
        match s {
            "basics" => Some(Kind::Basics),
            "wall" => Some(Kind::Wall),
            "two_vs_three" => Some(Kind::TwoVsThree),
            _ => None,
        }
    }
}

/// Aufgaben der Grundlagen (Texte mit Tasten baut die Oberfläche)
pub const BASIC_STEPS: &[&str] = &["move", "sprint", "pass", "through", "lob", "shot", "trick", "goal"];

#[derive(Clone, Debug)]
pub struct Training {
    pub kind: Kind,
    pub step: usize,
    pub attempts: u32,
    pub hits: u32,
    pub done: bool,
    /// Angreifer (der erste steuert der Mensch), Verteidiger, Torwart
    pub cast: Vec<usize>,
    /// Neuaufbau in … s (None = läuft)
    reset_in: Option<f32>,
    /// seit dem letzten Aufbau
    t: f32,
    seen: usize,
    dist: f32,
    sprint: f32,
    last: Option<Vec2>,
    lost_t: f32,
    idle_t: f32,
    shot_t: Option<f32>,
}

#[derive(Serialize)]
pub struct TrainingHud {
    pub kind: Kind,
    pub step: Option<&'static str>,
    pub step_index: usize,
    pub steps: usize,
    pub attempts: u32,
    pub hits: u32,
    pub done: bool,
    /// Fortschritt der aktuellen Aufgabe 0..1
    pub progress: f32,
}

impl Training {
    pub fn new(kind: Kind) -> Training {
        Training { kind, step: 0, attempts: 0, hits: 0, done: false, cast: vec![], reset_in: None, t: 0.0, seen: 0, dist: 0.0, sprint: 0.0, last: None, lost_t: 0.0, idle_t: 0.0, shot_t: None }
    }

    pub fn hud(&self) -> TrainingHud {
        let progress = match (self.kind, BASIC_STEPS.get(self.step)) {
            (Kind::Basics, Some(&"move")) => (self.dist / 8.0).min(1.0),
            (Kind::Basics, Some(&"sprint")) => (self.sprint / 10.0).min(1.0),
            _ => 0.0,
        };
        TrainingHud {
            kind: self.kind,
            step: if self.kind == Kind::Basics { BASIC_STEPS.get(self.step).copied() } else { None },
            step_index: self.step,
            steps: if self.kind == Kind::Basics { BASIC_STEPS.len() } else { 0 },
            attempts: self.attempts,
            hits: self.hits,
            done: self.done,
            progress,
        }
    }
}

impl Match {
    /// Spieler aus der Übung nehmen (steht nicht auf dem Platz, zählt nicht als Platzverweis)
    fn training_bench(&mut self, i: usize) {
        let t = self.players[i].team as usize;
        self.players[i].on_pitch = false;
        self.players[i].leaving = false;
        if let Some(s) = self.teams[t].lineup.iter().position(|&g| g == Some(i)) {
            self.teams[t].lineup[s] = None;
        }
        if self.ball.owner == Some(i) {
            self.ball.owner = None;
        }
        for c in self.controllers.iter_mut() {
            if c.active == Some(i) {
                c.active = None;
            }
        }
        // weit weg vom Platz (falls doch jemand nachsieht)
        self.players[i].pos = Vec2::new(0.0, -(HALF_W + 60.0));
    }

    /// Übung beginnen (nach Match::new)
    pub fn training_start(&mut self, kind: Kind) {
        self.rules.offside = false;
        self.rules.fouls = kind == Kind::TwoVsThree;
        self.rules.cards = false;
        self.rules.injuries = false;
        self.gf_play_now();
        let lu = |m: &Match, t: usize, s: usize| m.teams[t].lineup[s];
        let att: Vec<usize> = match kind {
            Kind::Wall => vec![lu(self, 0, 9)],
            _ => vec![lu(self, 0, 9), lu(self, 0, 10).or(lu(self, 0, 7))],
        }
        .into_iter()
        .flatten()
        .collect();
        let def: Vec<usize> = match kind {
            Kind::TwoVsThree => [2, 3, 4].iter().filter_map(|&s| lu(self, 1, s)).collect(),
            _ => vec![],
        };
        let keeper = if kind == Kind::Wall { None } else { self.keeper(1) };
        let mut keep = att.clone();
        keep.extend(&def);
        keep.extend(keeper);
        for i in 0..self.players.len() {
            if self.players[i].on_pitch && !keep.contains(&i) {
                self.training_bench(i);
            }
        }
        self.env.goal_wall = (kind == Kind::Wall).then_some(self.teams[0].dir);
        let mut tr = Training::new(kind);
        tr.cast = att;
        tr.cast.extend(def);
        tr.cast.extend(keeper);
        self.training = Some(tr);
        self.training_reset();
    }

    /// Übung neu aufbauen (Ballbesitz beim ersten Angreifer)
    pub fn training_reset(&mut self) {
        let Some(tr) = self.training.as_mut() else { return };
        let kind = tr.kind;
        let cast = tr.cast.clone();
        tr.reset_in = None;
        tr.t = 0.0;
        tr.last = None;
        tr.lost_t = 0.0;
        tr.idle_t = 0.0;
        tr.shot_t = None;
        tr.seen = self.events.len();
        let dir = self.teams[0].dir;
        let gx = dir * HALF_L;
        let v = |x: f32, y: f32| Vector3 { c: [x, y, 0.0] };
        let att: Vec<usize> = cast.iter().copied().filter(|&i| self.players[i].team == 0).collect();
        let def: Vec<usize> = cast.iter().copied().filter(|&i| self.players[i].team == 1 && !self.players[i].is_gk).collect();
        let spots_att: &[(f32, f32)] = match kind {
            Kind::Wall => &[(20.0, 0.0)],
            Kind::Basics => &[(36.0, -8.0), (30.0, 10.0)],
            Kind::TwoVsThree => &[(34.0, -6.0), (32.0, 8.0)],
        };
        let ball = v(gx - dir * spots_att[0].0, spots_att[0].1);
        self.gf_play_now();
        self.reset_situation(ball);
        let goal = v(gx, 0.0);
        for (k, &i) in att.iter().enumerate() {
            let (d, y) = spots_att[k.min(spots_att.len() - 1)];
            let p = v(gx - dir * (d + 0.6), y);
            self.reset_position(i, p, goal);
        }
        for (k, &i) in def.iter().enumerate() {
            let y = [-8.0, 0.0, 8.0][k.min(2)];
            self.reset_position(i, v(gx - dir * 20.0, y), ball);
        }
        if let Some(k) = self.keeper(1) {
            self.reset_position(k, v(gx - dir * 1.0, 0.0), ball);
        }
        if let Some(&a) = att.first() {
            self.ball.place(self.players[a].foot_point());
            self.ball.last_touch = Some(a);
            self.ball.last_touch_team = 0;
            // der Mensch bekommt den ersten Angreifer, ein zweiter Controller den zweiten
            let ctls: Vec<usize> = (0..self.controllers.len()).filter(|&c| self.controllers[c].team == 0).collect();
            for (n, &c) in ctls.iter().enumerate() {
                self.controllers[c].active = att.get(n).copied().or(Some(a));
            }
        }
    }

    /// in jedem Simulationsschritt
    pub(crate) fn training_step(&mut self, dt: f32) {
        let Some(mut tr) = self.training.take() else { return };
        // Uhr steht (keine Halbzeit)
        self.clock = 0.0;
        tr.t += dt;
        // neue Ereignisse
        if self.events.len() < tr.seen {
            tr.seen = 0;
        }
        let new: Vec<GameEvent> = self.events[tr.seen..].to_vec();
        tr.seen = self.events.len();
        let human = self.controllers.iter().find(|c| c.team == 0).and_then(|c| c.active);
        let att0 = tr.cast.first().copied();
        let mut goal = false;
        for e in &new {
            match e {
                GameEvent::Goal { team: 0, .. } => goal = true,
                GameEvent::Kick { team: 0, kind, .. } if *kind == "shot" || *kind == "volley" || *kind == "header_shot" => {
                    if tr.kind != Kind::Basics && tr.shot_t.is_none() {
                        tr.attempts += 1;
                    }
                    tr.shot_t = Some(tr.t);
                }
                _ => {}
            }
        }
        if tr.kind == Kind::Basics && !tr.done {
            let step = BASIC_STEPS[tr.step];
            let p = human.map(|i| self.players[i].pos);
            // Ball am Fuß (GF meldet Ballbesitz erst nach der ersten Berührung)
            let has_ball = p.map(|p| p.distance(self.ball.xy()) < 1.8).unwrap_or(false);
            if let (Some(p), Some(l)) = (p, tr.last) {
                let d = p.distance(l);
                if d < 2.0 {
                    if has_ball {
                        tr.dist += d;
                    }
                    if d / dt > 6.3 {
                        tr.sprint += d;
                    }
                }
            }
            tr.last = p;
            let ok = match step {
                "move" => tr.dist >= 8.0,
                "sprint" => tr.sprint >= 10.0,
                "pass" => new.iter().any(|e| matches!(e, GameEvent::Kick { team: 0, kind: "pass", .. })),
                "through" => new.iter().any(|e| matches!(e, GameEvent::Kick { team: 0, kind: "through", .. })),
                "lob" => new.iter().any(|e| matches!(e, GameEvent::Kick { team: 0, kind: "lob", .. })),
                "shot" => new.iter().any(|e| matches!(e, GameEvent::Kick { team: 0, kind: "shot" | "volley" | "header_shot", .. })),
                "trick" => new.iter().any(|e| matches!(e, GameEvent::Trick { team: 0, .. })),
                "goal" => goal,
                _ => false,
            };
            if ok {
                tr.step += 1;
                tr.dist = 0.0;
                tr.sprint = 0.0;
                if tr.step >= BASIC_STEPS.len() {
                    tr.done = true;
                    tr.step = BASIC_STEPS.len() - 1;
                }
                self.event(GameEvent::Message { text: format!("training_step:{}", tr.step) });
            }
        }
        if goal {
            tr.hits += 1;
        }
        // Neuaufbau: Tor, Ball im Aus / Standard, Ball beim Gegner, nach dem Schuss, Ball liegt herum
        if tr.reset_in.is_none() && tr.t > 1.0 {
            let stopped = !matches!(self.phase, Phase::Play);
            let opp = self.ball.owner.map(|o| self.players[o].team == 1).unwrap_or(false) || self.keeper_holding().map(|k| self.players[k].team == 1).unwrap_or(false);
            tr.lost_t = if opp { tr.lost_t + dt } else { 0.0 };
            let free = self.ball.owner.is_none() && self.ball.vel.length() < 0.5;
            tr.idle_t = if free { tr.idle_t + dt } else { 0.0 };
            let after_shot = tr.kind == Kind::Wall && tr.shot_t.map(|s| tr.t - s > 2.2).unwrap_or(false);
            let far = att0.map(|a| self.ball.xy().distance(self.players[a].pos) > 45.0).unwrap_or(false);
            if goal || stopped || tr.lost_t > 1.2 || tr.idle_t > 5.0 || after_shot || far {
                tr.reset_in = Some(if goal { 1.8 } else { 0.9 });
            }
        }
        if let Some(r) = tr.reset_in.as_mut() {
            *r -= dt;
            if *r <= 0.0 {
                self.training = Some(tr);
                self.training_reset();
                return;
            }
        }
        self.training = Some(tr);
    }
}
