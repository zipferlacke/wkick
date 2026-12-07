//! Ballphysik: Luftwiderstand, Magnus-Effekt (Effet), Wind, Aufsprung je nach
//! Platzzustand, Pfützen, Pfosten, Latte und Netz.
use super::env::*;
use super::util::*;

#[derive(Clone, Debug)]
pub struct Ball {
    pub pos: Vec3,
    pub vel: Vec3,
    /// Winkelgeschwindigkeit (rad/s)
    pub spin: Vec3,
    /// Spieler, der den Ball am Fuß führt
    pub owner: Option<usize>,
    pub last_touch: Option<usize>,
    pub last_touch_team: u8,
    /// Ball ist im Netz (wird für Tor-Animation genutzt)
    pub in_net: bool,
    /// Torwart hält den Ball in den Händen
    pub held: bool,
    /// Seite des Tores, in das der Ball durch den Rahmen eingetreten ist (0 = keines)
    pub goal_side: f32,
    was_in_water: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum BallEvent {
    Bounce(f32),
    Post,
    Bar,
    Net,
    Splash(Vec2, f32),
}

impl Ball {
    pub fn new() -> Self {
        Ball {
            pos: Vec3::new(0.0, 0.0, BALL_R),
            vel: Vec3::ZERO,
            spin: Vec3::ZERO,
            owner: None,
            last_touch: None,
            last_touch_team: 0,
            in_net: false,
            held: false,
            goal_side: 0.0,
            was_in_water: false,
        }
    }

    pub fn place(&mut self, p: Vec2) {
        self.pos = Vec3::new(p.x, p.y, BALL_R);
        self.vel = Vec3::ZERO;
        self.spin = Vec3::ZERO;
        self.owner = None;
        self.in_net = false;
        self.held = false;
        self.goal_side = 0.0;
    }

    pub fn on_ground(&self) -> bool {
        self.pos.z <= BALL_R + 0.02 && self.vel.z.abs() < 0.6
    }

    pub fn xy(&self) -> Vec2 {
        self.pos.truncate()
    }

    /// Ein Physikschritt (mit Unterteilung bei hoher Geschwindigkeit,
    /// damit Pfosten nicht "durchtunnelt" werden).
    pub fn step(&mut self, env: &Environment, dt: f32, ev: &mut Vec<BallEvent>) {
        let speed = self.vel.length();
        let n = if speed > 12.0 {
            4
        } else if speed > 4.0 {
            2
        } else {
            1
        };
        let h = dt / n as f32;
        for _ in 0..n {
            self.substep(env, h, ev);
        }
    }

    fn substep(&mut self, env: &Environment, dt: f32, ev: &mut Vec<BallEvent>) {
        let rho = env.air_density;
        let area = std::f32::consts::PI * BALL_R * BALL_R;
        let airborne = self.pos.z > BALL_R + 0.005 || self.vel.z > 0.05;

        if airborne {
            // Wind wirkt mit der Höhe stärker (Grenzschicht)
            let wind = env.wind * clamp01(0.4 + self.pos.z / 8.0);
            let rel = self.vel - wind;
            let sp = rel.length();
            // vereinfachte "Drag-Crisis": schnelle Bälle haben weniger Widerstand
            let cd = lerp(0.42, 0.2, clamp01((sp - 9.0) / 14.0));
            let drag = -0.5 * rho * cd * area / BALL_MASS * sp * rel;
            // Magnus: F ~ ω × v
            let magnus = 0.5 * rho * area * BALL_R / BALL_MASS * 0.95 * self.spin.cross(rel);
            // nasser Ball ist minimal schwerer
            let g = Vec3::new(0.0, 0.0, -GRAVITY);
            self.vel += (drag + magnus + g) * dt;
            self.spin *= (-0.35 * dt).exp();
            self.pos += self.vel * dt;

            if self.pos.z < BALL_R {
                // Aufsprung
                let s = env.surface_at(self.xy());
                self.pos.z = BALL_R;
                let vz = -self.vel.z;
                if s.water > 0.004 && vz > 1.0 {
                    ev.push(BallEvent::Splash(self.xy(), vz.min(12.0)));
                }
                let implied = Vec2::new(BALL_R * self.spin.y, -BALL_R * self.spin.x);
                let vt = self.vel.truncate();
                // Spin beeinflusst Absprung (Topspin beschleunigt, Backspin bremst)
                let vt_new = vt.lerp(implied, 0.25) * s.bounce_keep;
                let vz_new = if vz > 0.8 { vz * s.restitution } else { 0.0 };
                self.vel = Vec3::new(vt_new.x, vt_new.y, vz_new);
                // Spin passt sich teilweise an Rollen an
                let roll_spin =
                    Vec3::new(-self.vel.y / BALL_R, self.vel.x / BALL_R, self.spin.z * 0.6);
                self.spin = self.spin.lerp(roll_spin, 0.6);
                if vz > 1.5 {
                    ev.push(BallEvent::Bounce(vz));
                }
            }
        } else {
            // Rollen
            self.pos.z = BALL_R;
            self.vel.z = 0.0;
            let s = env.surface_at(self.xy());
            let v = self.vel.truncate();
            let sp = v.length();
            let in_water = s.water > 0.004;
            if in_water && !self.was_in_water && sp > 2.5 {
                ev.push(BallEvent::Splash(self.xy(), sp));
            }
            self.was_in_water = in_water;
            if sp > 1e-4 {
                let dec = (s.roll_decel + s.roll_quad * sp * sp) * dt;
                let mut nv = if dec >= sp {
                    Vec2::ZERO
                } else {
                    v * ((sp - dec) / sp)
                };
                // Seitendrall lässt rollenden Ball leicht kurven
                if self.spin.z.abs() > 0.5 && sp > 2.0 {
                    let perp = Vec2::new(-nv.y, nv.x).normalize_or_zero();
                    nv += perp * self.spin.z * 0.004 * sp * dt * 60.0 * 0.05;
                }
                self.vel = Vec3::new(nv.x, nv.y, 0.0);
            }
            self.spin = Vec3::new(
                -self.vel.y / BALL_R,
                self.vel.x / BALL_R,
                // Drall um die Hochachse: rollend langsam weg, langsamer/liegender Ball dreht sich nicht weiter
                self.spin.z * (-(1.5 + 6.0 / (self.vel.length() + 0.5)) * dt).exp(),
            );
            self.pos += self.vel * dt;
        }

        self.collide_goal(ev);
    }

    fn collide_goal(&mut self, ev: &mut Vec<BallEvent>) {
        for side in [-1.0f32, 1.0] {
            let gx = side * HALF_L;
            // Pfosten (senkrechte Zylinder)
            for py in [-GOAL_HALF_W - POST_R, GOAL_HALF_W + POST_R] {
                if self.pos.z < GOAL_H + BALL_R {
                    let d = Vec2::new(self.pos.x - gx, self.pos.y - py);
                    let dist = d.length();
                    if dist < BALL_R + POST_R && dist > 1e-5 {
                        let n = d / dist;
                        let vn = self.vel.truncate().dot(n);
                        if vn < 0.0 {
                            let v2 = self.vel.truncate() - n * vn * 1.7; // e = 0.7
                            self.vel = Vec3::new(v2.x, v2.y, self.vel.z * 0.9);
                            self.spin *= 0.5;
                            ev.push(BallEvent::Post);
                        }
                        let p = Vec2::new(gx, py) + n * (BALL_R + POST_R + 0.001);
                        self.pos.x = p.x;
                        self.pos.y = p.y;
                    }
                }
            }
            // Latte (waagrechter Zylinder entlang y)
            if self.pos.y.abs() < GOAL_HALF_W + POST_R {
                let d = Vec2::new(self.pos.x - gx, self.pos.z - (GOAL_H + POST_R));
                let dist = d.length();
                if dist < BALL_R + POST_R && dist > 1e-5 {
                    let n = d / dist;
                    let vxz = Vec2::new(self.vel.x, self.vel.z);
                    let vn = vxz.dot(n);
                    if vn < 0.0 {
                        let v2 = vxz - n * vn * 1.7;
                        self.vel.x = v2.x;
                        self.vel.z = v2.y;
                        ev.push(BallEvent::Bar);
                    }
                    let p = Vec2::new(gx, GOAL_H + POST_R) + n * (BALL_R + POST_R + 0.001);
                    self.pos.x = p.x;
                    self.pos.z = p.y;
                }
            }
            // Netz
            let inside_x = (self.pos.x - gx) * side; // >0 hinter der Linie
            let prev_x = (self.pos.x - self.vel.x * 0.02 - gx) * side;
            if self.goal_side == 0.0
                && inside_x > 0.0
                && prev_x <= 0.05
                && self.pos.y.abs() < GOAL_HALF_W
                && self.pos.z < GOAL_H
            {
                // durch den Torrahmen eingetreten
                self.goal_side = side;
            }
            if self.goal_side == side && inside_x > -0.3 {
                let mut hit = false;
                if inside_x > GOAL_DEPTH - BALL_R {
                    self.pos.x = gx + side * (GOAL_DEPTH - BALL_R);
                    if self.vel.x * side > 0.0 {
                        self.vel.x *= -0.12;
                        hit = true;
                    }
                }
                if inside_x > 0.2 && self.pos.y.abs() > GOAL_HALF_W - BALL_R {
                    let sy = self.pos.y.signum();
                    self.pos.y = sy * (GOAL_HALF_W - BALL_R);
                    if self.vel.y * sy > 0.0 {
                        self.vel.y *= -0.12;
                        hit = true;
                    }
                }
                if inside_x > 0.2 && self.pos.z > GOAL_H - BALL_R {
                    self.pos.z = GOAL_H - BALL_R;
                    if self.vel.z > 0.0 {
                        self.vel.z *= -0.1;
                        hit = true;
                    }
                }
                if hit {
                    self.vel *= 0.45;
                    self.spin *= 0.2;
                    if !self.in_net {
                        ev.push(BallEvent::Net);
                    }
                    self.in_net = true;
                }
            } else if inside_x > 0.0 && inside_x < GOAL_DEPTH {
                // Außennetz (seitlich) und Tornetz-Dach von außen
                let ay = self.pos.y.abs();
                if ay >= GOAL_HALF_W && ay < GOAL_HALF_W + BALL_R + 0.05 && self.pos.z < GOAL_H {
                    let sy = self.pos.y.signum();
                    self.pos.y = sy * (GOAL_HALF_W + BALL_R + 0.05);
                    if self.vel.y * sy < 0.0 {
                        self.vel.y *= -0.15;
                        self.vel *= 0.5;
                        ev.push(BallEvent::Net);
                    }
                } else if ay < GOAL_HALF_W
                    && self.pos.z >= GOAL_H
                    && self.pos.z < GOAL_H + BALL_R + 0.05
                {
                    self.pos.z = GOAL_H + BALL_R + 0.05;
                    if self.vel.z < 0.0 {
                        self.vel.z *= -0.2;
                        self.vel *= 0.6;
                        ev.push(BallEvent::Net);
                    }
                }
            }
        }
    }

    /// Flugbahn vorausberechnen (für KI, Torwart und Passberechnung).
    /// Gibt Positionen in festen Zeitschritten zurück.
    pub fn predict(&self, env: &Environment, seconds: f32, step: f32) -> Vec<Vec3> {
        let mut b = self.clone();
        b.owner = None;
        let mut out = Vec::with_capacity((seconds / step) as usize + 1);
        let mut ev = Vec::new();
        let mut t = 0.0;
        while t < seconds {
            b.step(env, step, &mut ev);
            out.push(b.pos);
            t += step;
        }
        out
    }
}

impl Default for Ball {
    fn default() -> Self {
        Self::new()
    }
}

/// Simuliert einen Schuss/Pass, bis der Ball eine Ziel-Distanz erreicht.
/// Liefert (Höhe am Ziel, Flugzeit, horizontale Abweichung).
pub fn simulate_to_distance(
    env: &Environment,
    from: Vec3,
    vel: Vec3,
    spin: Vec3,
    target: Vec2,
) -> (f32, f32, f32) {
    let mut b = Ball::new();
    b.pos = from;
    b.vel = vel;
    b.spin = spin;
    let dir = (target - from.truncate()).normalize_or_zero();
    let dist = from.truncate().distance(target);
    let mut ev = Vec::new();
    let mut t = 0.0;
    let dt = 1.0 / 60.0;
    while t < 6.0 {
        b.step(env, dt, &mut ev);
        t += dt;
        let along = (b.xy() - from.truncate()).dot(dir);
        if along >= dist {
            let lateral = (b.xy() - from.truncate()).perp_dot(dir);
            return (b.pos.z, t, -lateral);
        }
        if b.vel.length() < 0.3 {
            break;
        }
    }
    (-1.0, t, 0.0)
}
