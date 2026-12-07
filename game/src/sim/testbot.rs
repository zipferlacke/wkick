//! Entwickler-Bot: spielt wie ein Mensch nur über das Pad – einmal wie mit Tastatur
//! (8 Richtungen, volle Auslenkung, kein rechter Stick), einmal wie mit Controller (analog).
//! Wird von Tests und vom nativen Aufnahme-Modus (WKICK_REC) benutzt.
use super::control::*;
use super::env::*;
use super::player::PState;
use super::{Match, Phase, SetPieceKind};
use glam::Vec2;

pub struct Bot {
    pub keyboard: bool,
    pub slot: u8,
    pr: [u8; N_BTN],
    held: u8,
    hold_t: f32,
    hold_b: usize,
    cool: f32,
    sp_t: f32,
    /// Ereignisprotokoll für die Auswertung („was wollte der Bot“)
    pub log: Vec<String>,
}

impl Bot {
    pub fn new(keyboard: bool, slot: u8) -> Bot {
        Bot { keyboard, slot, pr: [0; N_BTN], held: 0, hold_t: 0.0, hold_b: 0, cool: 0.0, sp_t: 0.0, log: vec![] }
    }

    fn tap(&mut self, b: usize, secs: f32, why: &str, t: f32) {
        if self.hold_t > 0.0 || self.cool > 0.0 {
            return;
        }
        self.pr[b] = self.pr[b].wrapping_add(1);
        self.held |= 1 << b;
        self.hold_t = secs;
        self.hold_b = b;
        self.cool = secs + 0.5;
        self.log.push(format!("{t:6.1}s {why} ({:.2}s)", secs));
    }

    fn quant(&self, v: Vec2) -> Vec2 {
        if !self.keyboard || v.length() < 0.15 {
            return v.clamp_length_max(1.0);
        }
        let a = (v.y.atan2(v.x) / std::f32::consts::FRAC_PI_4).round() * std::f32::consts::FRAC_PI_4;
        Vec2::new(a.cos(), a.sin())
    }

    /// Ein Bild: Entscheidung treffen und das Pad liefern.
    pub fn pad(&mut self, m: &Match) -> Pad {
        let (mv, aim) = self.think(m);
        if self.hold_t > 0.0 {
            self.hold_t -= super::DT;
            if self.hold_t <= 0.0 {
                self.held &= !(1 << self.hold_b);
            }
        }
        self.cool -= super::DT;
        let held = self.held | if self.sprinting(m) { 1 << B_SPRINT } else { 0 };
        Pad { mv, held, presses: self.pr, aim: if self.keyboard { Vec2::ZERO } else { aim } }
    }

    fn sprinting(&self, m: &Match) -> bool {
        let c = m.controllers.iter().find(|c| c.slot == self.slot);
        let Some(a) = c.and_then(|c| c.active) else { return false };
        // ohne Ball zum Ball sprinten, mit Ball nur mit Platz
        let bx = m.ball.xy();
        m.ball.owner != Some(a) && m.players[a].pos.distance(bx) > 6.0
    }

    fn think(&mut self, m: &Match) -> (Vec2, Vec2) {
        let t = m.tick as f32 * super::DT;
        let Some(ci) = m.controllers.iter().position(|c| c.slot == self.slot) else { return (Vec2::ZERO, Vec2::ZERO) };
        let Some(a) = m.controllers[ci].active else { return (Vec2::ZERO, Vec2::ZERO) };
        let me = &m.players[a];
        let team = me.team;
        let goal = m.goal_pos(team);
        let bx = m.ball.xy();
        let opp: Vec<usize> = m.on_pitch(1 - team);
        let mates: Vec<usize> = m.on_pitch(team).into_iter().filter(|&j| j != a).collect();
        let near_opp = |p: Vec2| opp.iter().map(|&j| m.players[j].pos.distance(p)).fold(99.0, f32::min);
        let fwd = Vec2::new(m.teams[team as usize].dir, 0.0);

        // freiesten Mitspieler (vorwärts bevorzugt) in Reichweite finden
        let best_mate = |maxd: f32| -> Option<usize> {
            mates
                .iter()
                .cloned()
                .filter(|&r| !m.players[r].is_gk && m.players[r].pos.distance(me.pos) < maxd && m.players[r].pos.distance(me.pos) > 5.0)
                .max_by(|&x, &y| {
                    let f = |r: usize| {
                        let rp = &m.players[r];
                        near_opp(rp.pos).min(9.0) + (rp.pos - me.pos).dot(fwd) * 0.12 - rp.pos.distance(me.pos) * 0.05
                    };
                    f(x).partial_cmp(&f(y)).unwrap()
                })
        };

        // Standard für uns: Richtung einstellen (drehen), dann ausführen
        if let Phase::SetPiece { kind, team: st, taker: Some(tk), t: spt, .. } = m.phase.clone() {
            if st == team && tk == a {
                if spt < 3.2 || !m.sp_aimed {
                    self.sp_t = 0.0;
                    return (Vec2::ZERO, Vec2::ZERO);
                }
                self.sp_t += super::DT;
                // wie ein Mensch: erst schauen (1,5 s), dann drehen und ausführen
                if self.sp_t < 1.5 {
                    return (Vec2::ZERO, Vec2::ZERO);
                }
                let (target, b, hold) = match kind {
                    SetPieceKind::GoalKick => (me.pos + fwd * 40.0 + Vec2::new(0.0, if me.pos.y > 0.0 { 15.0 } else { -15.0 }), B_LOB, 0.35),
                    SetPieceKind::Corner => (goal - fwd * 9.0, B_LOB, 0.3),
                    SetPieceKind::Penalty => (goal + Vec2::new(0.0, 2.5), B_SHOOT, 0.25),
                    SetPieceKind::FreeKick if me.pos.distance(goal) < 28.0 => (goal + Vec2::new(0.0, -2.8), B_SHOOT, 0.3),
                    _ => {
                        let r = best_mate(25.0).map(|r| m.players[r].pos).unwrap_or(me.pos + fwd * 10.0);
                        (r, B_PASS, 0.1)
                    }
                };
                let want = (target - me.pos).normalize_or(fwd);
                let face = me.facing_dir();
                if face.dot(want) < 0.985 && self.sp_t < 5.5 {
                    // Controller: Stick genau in die Richtung. Tastatur: seitlich drücken, bis die
                    // Richtung stimmt, dann loslassen (Drehen in kleinen Schritten)
                    if self.keyboard {
                        let side = face.perp_dot(want).signum();
                        let turn = Vec2::new(-face.y, face.x) * side;
                        return (self.quant(turn), Vec2::ZERO);
                    }
                    return (want, want);
                }
                self.tap(b, hold, &format!("Standard {:?}: Aktion {b}", kind), t);
                return (Vec2::ZERO, want);
            }
            return (Vec2::ZERO, Vec2::ZERO);
        }

        // Torwart hat den Ball in der Hand
        if m.ball.held && m.ball.last_touch == Some(a) {
            if m.gk_hold_t < 1.2 {
                return (Vec2::ZERO, Vec2::ZERO);
            }
            let r = best_mate(35.0);
            let want = r.map(|r| (m.players[r].pos - me.pos).normalize()).unwrap_or(fwd);
            if me.facing_dir().dot(want) < 0.97 {
                if self.keyboard {
                    let face = me.facing_dir();
                    let side = face.perp_dot(want).signum();
                    return (self.quant(Vec2::new(-face.y, face.x) * side), Vec2::ZERO);
                }
                return (want, want);
            }
            self.tap(B_PASS, 0.12, "Torwart wirft ab", t);
            return (Vec2::ZERO, want);
        }

        if m.ball.owner == Some(a) {
            let to_goal = goal - me.pos;
            if to_goal.length() < 22.0 && to_goal.normalize().dot(fwd) > 0.5 {
                self.tap(B_SHOOT, 0.32, "Schuss", t);
                return (self.quant(to_goal.normalize()), to_goal.normalize());
            }
            let mut dir = (fwd * 0.8 + to_goal.normalize() * 0.4).normalize();
            for &j in &opp {
                let d = m.players[j].pos - me.pos;
                if d.length() < 6.0 && d.normalize().dot(dir) > 0.2 {
                    dir -= Vec2::new(-d.y, d.x).normalize() * d.normalize().perp_dot(dir).signum() * 0.9;
                }
            }
            // Seitenlinie meiden
            if me.pos.y.abs() > HALF_W - 6.0 {
                dir.y -= me.pos.y.signum() * 0.8;
            }
            if near_opp(me.pos) < 2.5 {
                if let Some(r) = best_mate(30.0) {
                    let rp = m.players[r].pos;
                    let d = rp.distance(me.pos);
                    let ahead = (rp - me.pos).dot(fwd) > 8.0 && near_opp(rp) > 4.0;
                    let v = (rp - me.pos).normalize();
                    if ahead && !self.keyboard {
                        self.tap(B_THROUGH, 0.25, "Steilpass", t);
                    } else {
                        self.tap(B_PASS, if d > 20.0 { 0.3 } else { 0.12 }, "Pass", t);
                    }
                    return (self.quant(v), v);
                }
            }
            return (self.quant(dir.normalize_or(fwd)), Vec2::ZERO);
        }

        // ohne Ball
        let to = bx - me.pos;
        if m.possession_team() == Some(team) {
            // mitlaufen nach vorn
            return (self.quant(fwd * 0.6), Vec2::ZERO);
        }
        let opp_has = m.possession_team() == Some(1 - team);
        if opp_has {
            // Torwart raus, wenn ein Gegner frei durch ist
            let k = m.keeper(team);
            if let (Some(k), Some(o)) = (k, m.ball.owner) {
                if m.players[o].pos.distance(m.players[k].pos) < 18.0 && near_opp(bx) > 0.0 {
                    let my_d = to.length();
                    if my_d > 6.0 {
                        self.held |= 1 << B_THROUGH;
                    }
                }
            } else {
                self.held &= !(1 << B_THROUGH);
            }
            if to.length() < 1.6 && matches!(me.state, PState::Normal) {
                if !self.keyboard && t as u32 % 7 == 0 {
                    self.tap(B_SHOOT, 0.05, "Grätsche", t);
                } else {
                    self.tap(B_LOB, 0.05, "Zweikampf", t);
                }
            }
        } else {
            self.held &= !(1 << B_THROUGH);
        }
        if to.length() > 25.0 {
            self.tap(B_SWITCH, 0.05, "Spielerwechsel", t);
        }
        (self.quant(to.normalize_or_zero()), Vec2::ZERO)
    }
}
