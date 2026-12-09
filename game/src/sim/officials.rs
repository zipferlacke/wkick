//! Schiedsrichter und Linienrichter wie in Gameplay Football (officials.cpp, refereecontroller.cpp):
//! Der Schiri bleibt per Kraftfeld in der Nähe des Geschehens (zum mittleren Ball der letzten 2 s
//! hingezogen, vom Ball und von den Spielern weggedrückt) und schaut zum Ball; die Linienrichter
//! laufen auf ihrer Seite die Abseitslinie ihrer Hälfte mit. Bei Gelb/Rot geht der Schiri zum
//! Spieler und zeigt die Karte (GF-Bewegung „special/000_showcard“).
use super::env::*;
use super::gf::*;
use super::player::*;
use super::util::*;
use super::{Match, Phase};
use glam::Vec2;

/// Index der Offiziellen in der Darstellung (Spieler 0…, Offizielle ab hier)
pub const OFFICIAL_BASE: usize = 1000;

#[derive(Clone, Debug)]
pub struct CardShow {
    pub offender: usize,
    pub color: &'static str,
    pub t: f32,
    pub started: bool,
}

impl Match {
    /// Spieler oder Offizieller (für die Darstellung)
    pub fn person(&self, idx: usize) -> Option<&Player> {
        if idx >= OFFICIAL_BASE {
            self.officials.get(idx - OFFICIAL_BASE)
        } else {
            self.players.get(idx)
        }
    }

    fn officials_init(&mut self) {
        let Some(def) = self.cfg.home.players.first().cloned() else { return };
        for k in 0..3 {
            let mut d = def.clone();
            d.name = if k == 0 { "Schiedsrichter".into() } else { format!("Linienrichter {k}") };
            d.number = 0;
            d.height = Some(182);
            d.look = None;
            let mut p = Player::new(2, 0, &d);
            p.team = 2;
            p.on_pitch = false;
            p.is_gk = false;
            p.sk.pace = 0.55;
            p.sk.stamina = 0.8;
            p.stamina = 1.0;
            p.max_stamina = 1.0;
            p.no_fidget = false;
            p.pos = match k {
                0 => Vec2::new(-8.0, -6.0),
                1 => Vec2::new(-25.0, -(HALF_W + 0.8)),
                _ => Vec2::new(25.0, HALF_W + 0.8),
            };
            p.facing = if k == 1 { std::f32::consts::FRAC_PI_2 } else if k == 2 { -std::f32::consts::FRAC_PI_2 } else { 0.0 };
            self.officials.push(p);
        }
    }

    /// Karte zeigen lassen (aus `foul`)
    pub fn show_card(&mut self, offender: usize, color: &'static str) {
        self.card_show = Some(CardShow { offender, color, t: 0.0, started: false });
    }

    pub fn officials_step(&mut self, dt: f32) {
        if self.officials.is_empty() {
            if self.players.is_empty() {
                return;
            }
            self.officials_init();
        }
        if matches!(self.phase, Phase::FullTime) {
            return;
        }
        let ball = self.ball.xy();
        let ball_avg = self.gf_ball_avg_pub(2.0);
        let ball_pred = self.gf_ball_pred(0.2);
        let look_ball = self.gf_ball_pred(0.6);
        // --- Schiedsrichter
        {
            let mut want = Vec2::ZERO;
            let mut look = Some(angle_of(look_ball - self.officials[0].pos));
            let mut card_act = false;
            if let Some(cs) = self.card_show.clone() {
                let off = self.players[cs.offender].pos;
                let me = self.officials[0].pos;
                let target = off + (me - off).normalize_or(Vec2::X) * 2.0;
                look = Some(angle_of(off - me));
                let d = target.distance(me);
                if !cs.started && d > 1.2 {
                    want = (target - me).normalize_or_zero() * range_velocity(d * 1.6).max(WALK_V);
                } else if !cs.started {
                    // Karte zeigen
                    if let Some(id) = super::anims::find("gf/special/000_showcard") {
                        let p = &mut self.officials[0];
                        p.act = Some(Act {
                            id,
                            t: 0.0,
                            rate: 1.0,
                            base: p.pos,
                            base_facing: angle_of(off - p.pos),
                            offset: Vec2::ZERO,
                            kind: ActKind::Show,
                            touched: false,
                            driven: false,
                        });
                        p.loco = None;
                    }
                    if let Some(c) = self.card_show.as_mut() {
                        c.started = true;
                    }
                    card_act = true;
                } else {
                    card_act = self.officials[0].act.is_some();
                }
                if let Some(c) = self.card_show.as_mut() {
                    c.t += dt;
                    if (c.started && !card_act) || c.t > 14.0 {
                        self.card_show = None;
                    }
                }
            } else {
                // Kraftfeld wie RefereeController::GetForceField
                let me = self.officials[0].pos;
                let mut field: Vec<(Vec2, bool, f32, f32)> = vec![(ball_avg * 0.6, false, 0.5, 0.0), (ball_pred, true, 0.5, 10.0)];
                for p in &self.players {
                    if p.on_pitch {
                        field.push((p.pos + p.vel * 0.4, true, 0.5, 10.0));
                    }
                }
                let mut cum = Vec2::ZERO;
                let mut cf = 0.0;
                for (o, repel, pw, scale) in field {
                    let dist = o.distance(me);
                    let inten = if scale == 0.0 { 1.0 } else { (1.0 - dist / scale).clamp(0.0, 1.0) };
                    if inten > 0.0 {
                        let mut dir = (o - me).normalize_or_zero();
                        if repel {
                            dir = -dir;
                        } else if dist < 7.0 {
                            dir *= dist / 7.0;
                        }
                        cum += dir * pw * inten;
                        cf += pw * inten;
                    }
                }
                let mv = if cf > 0.0 { cum / cf * SPRINT_V } else { Vec2::ZERO };
                // „wir sind der Schiri, ganz ruhig“: halbes Tempo
                let v = (mv.length() * DIST_TO_VEL * 0.5).clamp(IDLE_V, SPRINT_V);
                want = mv.normalize_or_zero() * if v < 0.6 { 0.0 } else { v };
            }
            let p = &mut self.officials[0];
            p.want_vel = want;
            p.sprint = want.length() > WALK_SPRINT_SWITCH;
            p.look = if want.length() < 2.5 { look } else { None };
        }
        // --- Linienrichter: Abseitslinie ihrer Hälfte, außerhalb der Seitenlinie
        for k in 1..3usize {
            let y = if k == 1 { -(HALF_W + 0.8) } else { HALF_W + 0.8 };
            // Linienrichter 1 beobachtet die Hälfte mit dem Tor bei +x, 2 die bei -x
            let team = (0..2u8).find(|&t| (self.teams[t as usize].dir < 0.0) == (k == 1)).unwrap_or(0);
            let line = self.gf_offside_line(team, 0.0);
            let target = Vec2::new(line, y);
            let me = self.officials[k].pos;
            let d = target.distance(me);
            let v = range_velocity(d * DIST_TO_VEL);
            let p = &mut self.officials[k];
            p.want_vel = (target - me).normalize_or_zero() * v;
            p.sprint = v > WALK_SPRINT_SWITCH;
            // seitlich laufen, Blick aufs Feld
            p.look = Some(angle_of(Vec2::new(target.x, 0.0) - me));
        }
        let _ = ball;
        // Bewegung (eigener Zufall, damit das Spiel selbst gleich bleibt)
        let Match { officials, env, officials_rng, .. } = self;
        for p in officials.iter_mut() {
            if let Some(mut a) = p.act {
                a.t += dt * a.rate;
                p.act = if a.t >= super::anims::get(a.id).dur { None } else { Some(a) };
            }
            let _ = p.update(env, dt, dt, false, officials_rng);
            p.pos.x = p.pos.x.clamp(-HALF_L - 3.0, HALF_L + 3.0);
            p.pos.y = p.pos.y.clamp(-HALF_W - 2.0, HALF_W + 2.0);
        }
    }
}
