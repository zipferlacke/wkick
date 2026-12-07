//! Schüsse, Pässe, Flanken. Die Ballbahn wird mit der echten Physik
//! (inkl. Wind und Effet) vorausberechnet – Spieler zielen also "richtig",
//! machen aber abhängig von Können, Druck, Müdigkeit und Wetter Fehler.
use super::ball::*;
use super::env::*;
use super::events::GameEvent;
use super::player::*;
use super::util::*;
use super::Match;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum KickKind {
    /// flacher Pass
    Pass,
    /// Steilpass in den Lauf
    Through,
    /// hoher Ball / Flanke
    Lob,
    /// Torschuss
    Shot,
    /// Befreiungsschlag
    Clear,
    /// Einwurf
    Throw,
    /// Torwart wirft ab
    GkThrow,
    /// Torwart schlägt ab
    GkPunt,
}

#[derive(Clone, Copy, Debug)]
pub struct KickReq {
    pub kind: KickKind,
    /// Zielpunkt am Boden (bei Schüssen: Punkt auf der Torlinie)
    pub target: Vec2,
    /// Zielhöhe am Zielpunkt (Schüsse/Flanken)
    pub target_z: f32,
    /// 0..1 (bei Pässen 0 = automatisch)
    pub power: f32,
    /// Schlenzer / Effet
    pub finesse: bool,
    pub receiver: Option<usize>,
    /// feste Abspielgeschwindigkeit in m/s (Mensch: aus der Drückdauer), 0 = automatisch
    pub speed: f32,
    /// angedrehter Ball (Standard): +1 = Kurve nach links, -1 = nach rechts, 0 = automatisch
    pub curl: f32,
}

impl KickReq {
    pub fn new(kind: KickKind, target: Vec2) -> Self {
        KickReq {
            kind,
            target,
            target_z: 0.0,
            power: 0.0,
            finesse: false,
            curl: 0.0,
            receiver: None,
            speed: 0.0,
        }
    }
}

/// Startgeschwindigkeit für einen flachen Pass, damit der Ball mit `arrive`
/// m/s beim Ziel ankommt (Rollwiderstand des aktuellen Platzes).
fn ground_speed(env: &Environment, from: Vec2, to: Vec2, arrive: f32) -> f32 {
    let d = from.distance(to);
    let mid = from.lerp(to, 0.5);
    let s = env.surface_at(mid);
    let mut v = (arrive * arrive + 2.0 * s.roll_decel * d).sqrt();
    // quadratischen Anteil grob nachkorrigieren
    for _ in 0..2 {
        let avg = (v + arrive) * 0.5;
        let a = s.roll_decel + s.roll_quad * avg * avg;
        v = (arrive * arrive + 2.0 * a * d).sqrt();
    }
    v
}

/// Startgeschwindigkeit, damit ein flacher Pass mit `arrive` m/s beim Ziel ankommt
pub fn pass_speed_for(env: &Environment, from: Vec2, to: Vec2, arrive: f32) -> f32 {
    ground_speed(env, from, to, arrive)
}

/// Sucht Abflugwinkel/Geschwindigkeit, damit der Ball den Zielpunkt in Zielhöhe erreicht.
/// Für Schüsse: feste Geschwindigkeit, Winkel wird gesucht.
fn solve_angle(
    env: &Environment,
    from: Vec3,
    dir: Vec2,
    speed: f32,
    spin: Vec3,
    target: Vec2,
    tz: f32,
) -> f32 {
    let (mut lo, mut hi) = (-0.15f32, 0.75f32);
    for _ in 0..14 {
        let a = (lo + hi) * 0.5;
        let v = Vec3::new(dir.x * a.cos(), dir.y * a.cos(), a.sin()) * speed;
        let (h, _, _) = simulate_to_distance(env, from, v, spin, target);
        if h < tz {
            lo = a;
        } else {
            hi = a;
        }
    }
    (lo + hi) * 0.5
}

/// Für hohe Bälle: fester Winkel, Geschwindigkeit wird gesucht.
fn solve_speed(
    env: &Environment,
    from: Vec3,
    dir: Vec2,
    angle: f32,
    spin: Vec3,
    target: Vec2,
    tz: f32,
) -> f32 {
    let (mut lo, mut hi) = (3.0f32, 36.0f32);
    for _ in 0..14 {
        let s = (lo + hi) * 0.5;
        let v = Vec3::new(dir.x * angle.cos(), dir.y * angle.cos(), angle.sin()) * s;
        let (h, _, _) = simulate_to_distance(env, from, v, spin, target);
        if h < tz {
            lo = s;
        } else {
            hi = s;
        }
    }
    (lo + hi) * 0.5
}

impl Match {
    /// Druck durch Gegner in der Nähe (0..1)
    pub fn pressure_on(&self, i: usize) -> f32 {
        let p = &self.players[i];
        let mut pr: f32 = 0.0;
        for j in self.on_pitch(1 - p.team) {
            let d = self.players[j].pos.distance(p.pos);
            pr += clamp01((3.5 - d) / 3.0);
        }
        pr.min(1.0)
    }

    pub fn kick(&mut self, i: usize, req: KickReq) {
        let p = self.players[i].clone();
        let team = p.team;
        let from = if matches!(req.kind, KickKind::Throw) {
            // Abwurfpunkt: über dem Kopf, leicht vor der Stirn – aber auf/innerhalb der Linie
            let rel = p.pos + p.facing_dir() * 0.25;
            self.throw_anim = Some((i, 0.45));
            Vec3::new(
                rel.x.clamp(-HALF_L + 0.05, HALF_L - 0.05),
                rel.y.clamp(-HALF_W + 0.05, HALF_W - 0.05),
                p.height + 0.15,
            )
        } else if matches!(req.kind, KickKind::GkThrow | KickKind::GkPunt) {
            Vec3::new(p.pos.x, p.pos.y, 1.0) + (p.facing_dir() * 0.4).extend(0.0)
        } else {
            self.ball.pos
        };
        let mut dir = (req.target - from.truncate()).normalize_or(p.facing_dir());
        let dist = from.truncate().distance(req.target);

        // Fehlerquellen
        let pressure = self.pressure_on(i);
        let fatigue = 1.0 - p.fatigue_factor();
        let diff = self.difficulty_for(team);
        let diff_mult = lerp(1.45, 0.75, diff);
        let slick = self.env.ball_slickness();
        // 0 = in Blickrichtung, 1 = klar nach hinten (bei Standards dreht sich der Schütze vorher)
        let facing_off = if matches!(self.phase, super::Phase::SetPiece { .. }) {
            0.0
        } else {
            clamp01((-p.facing_dir().dot(dir) - 0.2) / 0.8)
        };
        let weak = if self.rng.chance(0.2 + facing_off * 0.2) {
            1.0 + (1.0 - p.sk.weak_foot) * 0.6
        } else {
            1.0
        };
        let ball_in = self.ball.vel.truncate().length() - p.vel.length();
        let volley = if self.ball.owner != Some(i) {
            1.0 + clamp01(ball_in.abs() / 15.0) * 0.6 + clamp01((self.ball.pos.z - 0.3) / 1.0) * 0.5
        } else {
            1.0
        };
        // Treffpunkt: Ballhöhe und -bewegung im Moment des Kontakts
        let foot_kick = !matches!(
            req.kind,
            KickKind::Throw | KickKind::GkThrow | KickKind::GkPunt
        );
        let bz = self.ball.pos.z;
        let bvz = self.ball.vel.z;
        let tech = if req.kind == KickKind::Shot {
            p.sk.shooting * 0.6 + p.sk.control * 0.4
        } else {
            p.sk.passing * 0.5 + p.sk.control * 0.5
        };
        let mut quality: f32 = 1.0;
        let mut elev_bias: f32 = 0.0;
        let mut mishit = false;
        if foot_kick && self.ball.owner != Some(i) || foot_kick && bz > 0.3 {
            if bz < 0.3 {
                if bvz < -1.0 && bz < 0.22 {
                    // genau beim Aufkommen getroffen: Ball wird in den Rasen gedrückt
                    elev_bias -= 0.07;
                    quality = 0.8;
                } else if bvz > 0.8 {
                    // Dropkick / Halbvolley: steigt eher
                    elev_bias += 0.06;
                    quality = 0.9;
                }
            } else if bz < 0.8 {
                // Volley
                quality = 0.5 + tech * 0.45 - (bz - 0.3) * 0.4;
                elev_bias += (bz - 0.3) * 0.5 * (1.25 - tech) + bvz.max(0.0) * 0.02;
            } else {
                // Oberschenkel-/Seitfallzieher-Höhe
                quality = 0.25 + tech * 0.35;
                elev_bias += 0.3 * (1.2 - tech);
            }
            let rel = (self.ball.vel.truncate() - p.vel).length();
            quality -= (rel / 25.0).min(0.3) * (1.0 - tech);
            quality = quality.clamp(0.1, 1.0);
            // Schienbein / Pike
            if self.rng.chance((1.0 - quality) * 0.3) {
                mishit = true;
            }
        }
        // Technik bei Pässen in schwierigem Winkel zum Körper:
        // quer/hinter dem Standbein bzw. mit der Hacke – gute Techniker können das
        let mut pass_tech_mult = 1.0;
        let mut pass_speed_cap: f32 = 31.0;
        let ground_pass = matches!(req.kind, KickKind::Pass | KickKind::Through);
        if ground_pass && foot_kick && !matches!(self.phase, super::Phase::SetPiece { .. }) {
            let cosf = p.facing_dir().dot(dir);
            let t = p.sk.passing * 0.5 + p.sk.dribbling * 0.3 + p.sk.agility * 0.2;
            if cosf < -0.5 {
                if t > 0.7 {
                    pass_tech_mult = 1.2;
                    pass_speed_cap = 15.0;
                    let n = p.name.clone();
                    self.event(GameEvent::Message { text: format!("{n}: Hackenpass") });
                } else {
                    pass_tech_mult = 2.6;
                    pass_speed_cap = 9.0;
                }
            } else if cosf < 0.3 {
                if t > 0.72 {
                    pass_tech_mult = 1.05;
                    if cosf < 0.0 {
                        let n = p.name.clone();
                        self.event(GameEvent::Message { text: format!("{n}: Pass hinter dem Standbein") });
                    }
                } else {
                    pass_tech_mult = 1.7;
                    pass_speed_cap = 20.0;
                }
            }
        }
        let common = (1.0 + (1.0 - quality) * 2.5)
            * (1.0 + pressure * 0.7)
            * (1.0 + fatigue * 1.6)
            * (1.0 + slick * 0.25)
            * weak
            * volley
            * diff_mult
            * if ground_pass { pass_tech_mult } else { 1.0 + facing_off * 0.5 };

        let mut spin = Vec3::ZERO;
        let vel;
        let ev_power;

        match req.kind {
            KickKind::Pass | KickKind::Through | KickKind::GkThrow => {
                let skill = if req.kind == KickKind::GkThrow {
                    0.75
                } else {
                    p.sk.passing * 0.7 + p.sk.vision * 0.3
                };
                let tempo = self.teams[team as usize].tactics.tempo;
                let mut arrive = if req.kind == KickKind::Through {
                    7.0
                } else {
                    8.5 + tempo * 4.0
                };
                if req.power > 0.0 {
                    arrive += (req.power - 0.4) * 6.0;
                }
                let mut sp = if req.speed > 0.0 {
                    req.speed
                } else {
                    ground_speed(&self.env, from.truncate(), req.target, arrive.max(1.5))
                };
                if req.kind == KickKind::GkThrow {
                    sp = sp.min(20.0);
                }
                sp = sp.min(31.0).min(pass_speed_cap);
                let sigma_a = (0.014 + (1.0 - skill) * 0.05) * common * (1.0 + dist / 70.0);
                let sigma_p = 0.03 + (1.0 - skill) * 0.06;
                dir = rotate(dir, self.rng.normal() * sigma_a);
                sp *= 1.0 + self.rng.normal() * sigma_p * common.sqrt();
                let mut vz = if req.kind == KickKind::GkThrow {
                    1.0
                } else {
                    0.0
                };
                if req.finesse {
                    // Außenrist / angeschnitten: leicht gelupft, mit Kurve
                    let side = if req.curl != 0.0 { req.curl.signum() } else if self.rng.chance(0.5) { 1.0 } else { -1.0 };
                    spin = Vec3::new(0.0, 0.0, side * (8.0 + p.sk.curve * 12.0));
                    vz = 1.6;
                    if req.receiver.is_some() && dist > 1.0 {
                        let v = Vec3::new(dir.x * sp, dir.y * sp, vz);
                        let (_, _, lat) =
                            simulate_to_distance(&self.env, from, v, spin, req.target);
                        dir = rotate(dir, -(lat / dist).clamp(-0.4, 0.4));
                    }
                }
                vz += (elev_bias * sp).max(0.0);
                vel = (dir * sp).extend(vz);
                ev_power = sp / 30.0;
                self.teams[team as usize].stats.passes += 1;
            }
            KickKind::Lob | KickKind::Clear | KickKind::Throw | KickKind::GkPunt => {
                let skill = match req.kind {
                    KickKind::Lob => p.sk.passing * 0.6 + p.sk.curve * 0.2 + p.sk.vision * 0.2,
                    KickKind::Throw => 0.8,
                    KickKind::GkPunt => 0.6,
                    _ => 0.4 + p.sk.strength * 0.3,
                };
                let angle: f32 = match req.kind {
                    KickKind::Throw => 0.35,
                    KickKind::Clear => 0.6,
                    KickKind::GkPunt => 0.62,
                    _ => lerp(0.32, 0.55, clamp01((35.0 - dist) / 25.0)),
                };
                if req.finesse || req.kind == KickKind::Lob {
                    // Flanken mit leichtem Effet, der zum Tor dreht
                    let side =
                        if p.pos.y > 0.0 { 1.0 } else { -1.0 } * self.teams[team as usize].dir;
                    spin = Vec3::new(0.0, 0.0, side * 8.0 * p.sk.curve);
                }
                let tz = if req.target_z > 0.0 {
                    req.target_z
                } else {
                    0.8
                };
                let mut sp = solve_speed(&self.env, from, dir, angle, spin, req.target, tz);
                // seitliche Abweichung (Wind, Effet) ausgleichen
                let v = Vec3::new(dir.x * angle.cos(), dir.y * angle.cos(), angle.sin()) * sp;
                let (_, _, lat) = simulate_to_distance(&self.env, from, v, spin, req.target);
                if dist > 1.0 {
                    dir = rotate(dir, -(lat / dist).clamp(-0.4, 0.4) * skill);
                }
                if req.kind == KickKind::Throw {
                    sp = sp.min(17.0);
                }
                if req.kind == KickKind::Clear && req.power > 0.0 {
                    sp *= 0.85 + req.power * 0.3;
                }
                let sigma_a = (0.03 + (1.0 - skill) * 0.09) * common;
                let sigma_p = 0.04 + (1.0 - skill) * 0.09;
                dir = rotate(dir, self.rng.normal() * sigma_a);
                sp *= 1.0 + self.rng.normal() * sigma_p * common.sqrt();
                let ang = angle + elev_bias + self.rng.normal() * 0.04 * common;
                vel = Vec3::new(dir.x * ang.cos(), dir.y * ang.cos(), ang.sin()) * sp;
                // Rückwärtsdrall bei hohen Bällen
                spin += Vec3::new(dir.y, -dir.x, 0.0) * 6.0;
                ev_power = sp / 30.0;
                if req.kind == KickKind::Lob {
                    self.teams[team as usize].stats.passes += 1;
                }
            }
            KickKind::Shot => {
                let skill = p.sk.shooting * p.fatigue_factor();
                let power = req.power.clamp(0.05, 1.0);
                let mut sp = (12.0 + power * 22.0)
                    * (0.78 + p.sk.shooting * 0.3)
                    * (0.88 + 0.12 * p.stamina);
                let mut tz = req.target_z;
                if req.finesse {
                    sp *= 0.78;
                    let side = if req.curl != 0.0 { req.curl.signum() } else { (req.target.y - from.y).signum() * -self.teams[team as usize].dir };
                    spin = Vec3::new(0.0, 0.0, side * (14.0 + 20.0 * p.sk.curve));
                }
                // zu viel Kraft: Ball geht oft drüber
                if power > 0.82 {
                    tz += (power - 0.82) * 9.0 * (1.15 - p.sk.shooting) * self.rng.f32();
                }
                let mut ang = solve_angle(&self.env, from, dir, sp, spin, req.target, tz);
                // automatischer Schlenzer: Startrichtung so drehen, dass er im Ziel landet
                // (angedreht beim Standard: Spieler zielt die Startrichtung selbst)
                if req.finesse && dist > 1.0 && req.curl == 0.0 {
                    let v = Vec3::new(dir.x * ang.cos(), dir.y * ang.cos(), ang.sin()) * sp;
                    let (_, _, lat) = simulate_to_distance(&self.env, from, v, spin, req.target);
                    dir = rotate(
                        dir,
                        -(lat / dist).clamp(-0.5, 0.5) * (0.5 + 0.5 * p.sk.curve),
                    );
                }
                let fin = if req.finesse { 0.7 } else { 1.0 };
                let sigma_a = (0.03 + (1.0 - skill) * 0.07 + power * power * 0.035) * common * fin;
                let sigma_v = (0.02 + (1.0 - skill) * 0.04 + power * power * 0.03) * common * fin;
                dir = rotate(dir, self.rng.normal() * sigma_a);
                ang += elev_bias + self.rng.normal() * sigma_v;
                sp *= 1.0 + self.rng.normal() * 0.04;
                vel = Vec3::new(dir.x * ang.cos(), dir.y * ang.cos(), ang.sin()) * sp;
                // Vollspann: wenig Drall, leichtes "Flattern"
                if !req.finesse {
                    spin +=
                        Vec3::new(self.rng.normal(), self.rng.normal(), self.rng.normal()) * 2.0;
                }
                let ts = &mut self.teams[team as usize].stats;
                ts.shots += 1;
                // grobe Prüfung "aufs Tor"
                let (h, _, lat) = simulate_to_distance(&self.env, from, vel, spin, req.target);
                if h >= 0.0 && h < GOAL_H && (req.target.y + lat).abs() < GOAL_HALF_W {
                    ts.on_target += 1;
                }
                ev_power = power;
            }
        }

        let mut vel = vel;
        if mishit {
            // mit dem Schienbein / verunglückt
            let v2 = rotate(vel.truncate(), self.rng.range(-0.8, 0.8)) * self.rng.range(0.3, 0.6);
            vel = Vec3::new(v2.x, v2.y, self.rng.range(0.0, 5.0));
            spin = Vec3::new(self.rng.normal(), self.rng.normal(), self.rng.normal()) * 8.0;
            let name = p.name.clone();
            self.event(GameEvent::Message {
                text: format!("{} verunglückt der Ball", name),
            });
        }
        // Ball loslassen
        self.ball.pos = from;
        self.ball.vel = vel;
        self.ball.spin = spin;
        self.ball.owner = None;
        self.ball.held = false;
        self.ball.goal_side = 0.0;
        self.touch_by(i);
        self.last_kick_power = ev_power;
        let pl = &mut self.players[i];
        pl.touch_cd = 0.35;
        pl.state = PState::Kicking { t: 0.28 };
        pl.facing = angle_of(dir);

        // Passempfänger merken (für Auto-Wechsel und Passquote)
        if matches!(
            req.kind,
            KickKind::Pass
                | KickKind::Through
                | KickKind::Lob
                | KickKind::Throw
                | KickKind::GkThrow
                | KickKind::GkPunt
        ) {
            if matches!(req.kind, KickKind::Throw | KickKind::GkPunt) {
                self.teams[team as usize].stats.passes += 1;
            }
            self.pass_target = req.receiver;
            self.pass_from = Some(i);
            if let Some(r) = req.receiver {
                for c in &mut self.controllers {
                    if c.team == team {
                        c.active = Some(r);
                    }
                }
            }
        }
        if req.kind != KickKind::Throw {
            self.mark_offside(i);
        }
        self.ball_path = self.ball.predict(&self.env, 3.0, 0.1);
        let goal_dist = (self.goal_pos(team) - p.pos).length();
        self.event(GameEvent::Kick {
            power: ev_power,
            x: from.x,
            y: from.y,
            team,
            player: p.name.clone(),
            kind: match req.kind {
                KickKind::Pass => "pass",
                KickKind::Through => "through",
                KickKind::Lob => "lob",
                KickKind::Shot => "shot",
                KickKind::Clear => "clear",
                KickKind::Throw => "throw",
                KickKind::GkThrow | KickKind::GkPunt => "keeper",
            },
            receiver: req.receiver.map(|r| self.players[r].name.clone()),
            goal_dist,
        });
    }
}
