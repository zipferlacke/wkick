//! Ball = GF `ball.cpp` 1:1 (Schwerkraft, Luftwiderstand, Rasen mit Grashöhe, Aufsprung,
//! Pfosten/Latte, weiches Tornetz, Drall aus dem Rasenkontakt, Effet, Vorhersage über 3 s).
//! Ergänzungen von WKick: Wetter (nasser/verschneiter Rasen, Pfützen, Wind, Luftdichte) wirkt als
//! Faktor auf die GF-Werte, Ereignisse (Aufsprung, Pfosten, Latte, Netz, Spritzer) für Ton und
//! Kommentar, echte Torgröße (7,32 × 2,44 m).
use super::env::*;
use super::util::*;
use crate::gf::math::{clamp, normalized_clamp, sign_side, Quaternion, Vector3, PI, QUATERNION_IDENTITY};

// ball.cpp
const BOUNCE: f32 = 0.62;
const LINEAR_BOUNCE: f32 = 0.06;
const DRAG: f32 = 0.015;
const FRICTION: f32 = 0.04;
const LINEAR_FRICTION: f32 = 1.6;
const GRAV: f32 = -9.81;
const GRASS_HEIGHT: f32 = 0.025;
const TIME_STEP: f32 = 0.01;
/// gamedefines: ballPredictionSize_ms
pub const PREDICTION_MS: usize = 3000;
const HISTORY: usize = 401;

/// trockener Rasen der Umgebung (Bezug für die Wetter-Faktoren)
const DRY_ROLL_DECEL: f32 = 0.85;
const DRY_ROLL_QUAD: f32 = 0.012;
const DRY_RESTITUTION: f32 = 0.62;

#[derive(Clone, Debug)]
pub struct Ball {
    /// GF positionBuffer
    pub pos: Vec3,
    /// GF momentum
    pub vel: Vec3,
    /// Drall (Winkel je Sekunde, aus GF rotation_ms) – für Darstellung/Ton
    pub spin: Vec3,
    /// Spieler, der den Ball am Fuß führt (Darstellung, Statistik)
    pub owner: Option<usize>,
    pub last_touch: Option<usize>,
    pub last_touch_team: u8,
    /// Ball ist im Netz (Tor-Darstellung)
    pub in_net: bool,
    /// Torwart hält den Ball (GF ballRetainer)
    pub held: bool,
    /// Seite des Tores, in das der Ball durch den Rahmen eingetreten ist (0 = keines)
    pub goal_side: f32,
    /// GF rotation_ms (Drehung je Millisekunde) und orientationBuffer
    pub rot_ms: Quaternion,
    pub orient: Quaternion,
    /// Vorhersage (10-ms-Schritte, [0] = jetzt)
    predictions: Vec<Vec3>,
    valid: bool,
    /// Zustand, für den die Vorhersage gilt
    pred_key: (Vec3, Vec3),
    /// GF ballPosHistory
    history: std::collections::VecDeque<Vec3>,
    was_in_water: bool,
    /// Zeitrest (s) bis zum nächsten 10-ms-Schritt
    acc: f32,
    /// zuletzt aus rot_ms abgeleiteter Drall: weicht `spin` davon ab, wurde er von außen gesetzt
    spin_seen: Vec3,
}

#[derive(Clone, Debug, PartialEq)]
pub enum BallEvent {
    Bounce(f32),
    Post,
    Bar,
    Net,
    Splash(Vec2, f32),
}

fn g(v: Vec3) -> Vector3 {
    Vector3 { c: [v.x, v.y, v.z] }
}
fn s(v: Vector3) -> Vec3 {
    Vec3::new(v.c[0], v.c[1], v.c[2])
}

/// Zustand eines Rechenschritts
#[derive(Clone, Copy)]
struct St {
    pos: Vector3,
    mom: Vector3,
    rot: Quaternion,
    orient: Quaternion,
}

/// Wetter-Faktoren an einer Stelle
struct Wx {
    friction: f32,
    lin_friction: f32,
    bounce: f32,
    drag: f32,
    wind: Vector3,
}

fn weather(env: &Environment, at: Vector3) -> Wx {
    let sf = env.surface_at(Vec2::new(at.c[0], at.c[1]));
    let wind_h = clamp(0.4 + at.c[2] / 8.0, 0.0, 1.0);
    Wx {
        friction: FRICTION * (sf.roll_quad / DRY_ROLL_QUAD).max(0.2),
        lin_friction: LINEAR_FRICTION * (sf.roll_decel / DRY_ROLL_DECEL).max(0.2),
        bounce: BOUNCE * (sf.restitution / DRY_RESTITUTION).clamp(0.0, 1.4),
        drag: DRAG * env.air_density / 1.225,
        wind: g(env.wind) * wind_h,
    }
}

impl Ball {
    pub fn new() -> Self {
        let mut b = Ball {
            pos: Vec3::new(0.0, 0.0, BALL_R),
            vel: Vec3::ZERO,
            spin: Vec3::ZERO,
            owner: None,
            last_touch: None,
            last_touch_team: 0,
            in_net: false,
            held: false,
            goal_side: 0.0,
            rot_ms: QUATERNION_IDENTITY,
            orient: QUATERNION_IDENTITY,
            predictions: vec![],
            valid: false,
            pred_key: (Vec3::ZERO, Vec3::ZERO),
            history: Default::default(),
            was_in_water: false,
            acc: 0.0,
            spin_seen: Vec3::ZERO,
        };
        b.predictions = vec![b.pos; PREDICTION_MS / 10 + 1];
        b
    }

    /// GF ResetSituation / Ball hinlegen
    pub fn place(&mut self, p: Vec2) {
        self.pos = Vec3::new(p.x, p.y, BALL_R);
        self.vel = Vec3::ZERO;
        self.spin = Vec3::ZERO;
        self.rot_ms = QUATERNION_IDENTITY;
        self.orient = QUATERNION_IDENTITY;
        self.owner = None;
        self.in_net = false;
        self.held = false;
        self.goal_side = 0.0;
        self.history.clear();
        self.valid = false;
    }

    pub fn on_ground(&self) -> bool {
        self.pos.z <= BALL_R + 0.02 && self.vel.z.abs() < 0.6
    }

    pub fn xy(&self) -> Vec2 {
        self.pos.truncate()
    }

    /// GF Ball::Touch
    pub fn touch(&mut self, v: Vec3) {
        if self.pos.z < 0.11 {
            self.pos.z = 0.11;
        }
        self.vel = v;
        self.valid = false;
    }

    /// GF Ball::SetPosition
    pub fn set_position(&mut self, p: Vec3) {
        self.pos = p;
        self.vel = Vec3::ZERO;
        self.set_rotation(0.0, 0.0, 0.0, 1.0);
        self.history.clear();
        self.valid = false;
    }

    /// GF Ball::SetRotation (Winkel je Sekunde)
    pub fn set_rotation(&mut self, x: f32, y: f32, z: f32, bias: f32) {
        let rx = Quaternion::from_angle_axis(clamp(x * 0.001, -PI * 0.49, PI * 0.49), &Vector3 { c: [-1.0, 0.0, 0.0] });
        let ry = Quaternion::from_angle_axis(clamp(y * 0.001, -PI * 0.49, PI * 0.49), &Vector3 { c: [0.0, 1.0, 0.0] });
        let rz = Quaternion::from_angle_axis(clamp(z * 0.001, -PI * 0.49, PI * 0.49), &Vector3 { c: [0.0, 0.0, 1.0] });
        let tmp = rx * ry * rz;
        self.rot_ms = self.rot_ms.slerped(bias, &tmp);
        self.update_spin();
        self.valid = false;
    }

    fn update_spin(&mut self) {
        let (x, y, z) = self.rot_ms.angles();
        self.spin = Vec3::new(x, y, z) * 1000.0;
        self.spin_seen = self.spin;
    }

    /// Drall (rad/s, ω) setzen – Umrechnung auf GF SetRotation (Achse x gespiegelt)
    pub fn set_spin(&mut self, w: Vec3) {
        self.rot_ms = QUATERNION_IDENTITY;
        self.set_rotation(-w.x, w.y, w.z, 1.0);
    }

    fn sync_external(&mut self) {
        if (self.spin - self.spin_seen).length_squared() > 1e-6 {
            let w = self.spin;
            self.set_spin(w);
        }
    }

    /// Darstellungsposition: zwischen zwei 10-ms-Schritten fortgeschrieben (ruckelfrei bei 60 Hz)
    pub fn visual_pos(&self) -> Vec3 {
        let mut p = self.pos + self.vel * self.acc;
        p.z = p.z.max(BALL_R * 0.98);
        p
    }

    /// Ein GF-Rechenschritt (10 ms). `first`: Pfosten/Latte und Netz (GF nur im ersten Schritt)
    fn advance(&self, st: St, env: &Environment, first: bool, ev: Option<&mut Vec<BallEvent>>) -> St {
        let mut ev = ev;
        let St { pos: mut next_pos, mom: mut mp, rot: mut rp, orient: mut next_orient } = st;
        let wx = weather(env, next_pos);
        let mut friction_factor = 0.0f32;
        mp.c[2] += GRAV * TIME_STEP;
        // Luftwiderstand (Wind: relativ zur Luft)
        let rel = mp - wx.wind;
        let rv = rel.length();
        let rvd = rv - wx.drag * rv.powf(2.0) * TIME_STEP;
        mp = rel.normalized0() * rvd + wx.wind;
        let ball_bottom = next_pos.c[2] - 0.11;
        let mut grass = clamp(1.0 - ball_bottom / GRASS_HEIGHT, 0.0, 1.0);
        grass = grass.powf(0.7);
        if next_pos.c[2] < 0.11 {
            if mp.c[2] < 0.0 {
                let impact = -mp.c[2];
                friction_factor = normalized_clamp(-mp.c[2] - 0.5, 0.0, 12.0);
                mp.c[2] = -mp.c[2] * wx.bounce;
                mp.c[2] = (mp.c[2] - LINEAR_BOUNCE).max(0.0);
                if let Some(e) = ev.as_deref_mut() {
                    if impact > 1.5 {
                        e.push(BallEvent::Bounce(impact));
                    }
                    if env.surface_at(Vec2::new(next_pos.c[0], next_pos.c[1])).water > 0.004 && impact > 1.0 {
                        e.push(BallEvent::Splash(Vec2::new(next_pos.c[0], next_pos.c[1]), impact.min(12.0)));
                    }
                }
            }
            next_pos.c[2] = 0.11;
        }
        if next_pos.c[2] < 0.11 + GRASS_HEIGHT {
            let af = wx.friction * grass;
            let mut xy = mp.get_2d();
            let velo = xy.length();
            let mut nv = velo - af * velo.powf(2.0) * TIME_STEP;
            nv = clamp(nv - wx.lin_friction * grass * TIME_STEP, 0.0, 100000.0);
            xy.normalize_or(Vector3::ZERO);
            xy = xy * nv;
            mp.c[0] = xy.c[0];
            mp.c[1] = xy.c[1];
        }
        let mut net_absorb_inv = 0.95f32;
        let pow_factor = 2.6f32;
        let power_fac = 1.8f32;
        let post_absorb_inv = 0.8f32;
        let ball_r = 0.11f32;
        let post_r = POST_R;
        net_absorb_inv = net_absorb_inv.powf(TIME_STEP * 100.0);
        // Torrahmen: Pfostenmitte außen neben der Torbreite, Lattenmitte über der Torhöhe
        let post_y = GOAL_HALF_W + POST_R;
        let bar_z = GOAL_H + POST_R;
        if first {
            if next_pos.c[2] < bar_z + ball_r + post_r {
                let a = next_pos.get_2d().absolute();
                if (a - Vector3 { c: [HALF_L, post_y, 0.0] }).length() < ball_r + post_r {
                    let sx = if next_pos.c[0] < 0.0 { -1.0 } else { 1.0 };
                    let sy = if next_pos.c[1] < 0.0 { -1.0 } else { 1.0 };
                    let center = Vector3 { c: [sx * HALF_L, sy * post_y, 0.0] };
                    let normal = (next_pos.get_2d() - center).normalized_or(Vector3 { c: [-sx, 0.0, 0.0] });
                    let z = next_pos.c[2];
                    next_pos = center + normal * (post_r + ball_r);
                    next_pos.c[2] = z;
                    mp = (mp.get_2d().normalized_or(normal) + normal * 1.1).normalized() * mp.get_2d().length() * post_absorb_inv + Vector3 { c: [0.0, 0.0, mp.c[2]] };
                    if let Some(e) = ev.as_deref_mut() {
                        e.push(BallEvent::Post);
                    }
                }
            }
            let xz = Vector3 { c: [next_pos.c[0], 0.0, next_pos.c[2]] };
            if (xz.absolute() - Vector3 { c: [HALF_L, 0.0, bar_z] }).length() < ball_r + post_r && next_pos.c[1].abs() < post_y + ball_r {
                let sx = if next_pos.c[0] < 0.0 { -1.0 } else { 1.0 };
                let center = Vector3 { c: [sx * HALF_L, 0.0, bar_z] };
                let normal = (xz - center).normalized_or(Vector3 { c: [0.0, 0.0, 1.0] });
                let y = next_pos.c[1];
                next_pos = center + normal * (post_r + ball_r);
                next_pos.c[1] = y;
                let mxz = Vector3 { c: [mp.c[0], 0.0, mp.c[2]] };
                mp = (mxz.normalized_or(normal) + normal * 1.1).normalized() * mxz.length() * post_absorb_inv + Vector3 { c: [0.0, mp.c[1], 0.0] };
                if let Some(e) = ev.as_deref_mut() {
                    e.push(BallEvent::Bar);
                }
            }
            // Netz (GF: weiche Federkräfte, nur wenn der Ball durch den Rahmen ins Tor ging)
            let in_goal = self.goal_side != 0.0;
            if in_goal {
                let ig = 1.0f32;
                let behind_backline = next_pos.c[0].abs() > HALF_L + 0.11;
                let before_goal_back = next_pos.c[0].abs() < HALF_L + GOAL_DEPTH - 0.11;
                let below_goal_height = next_pos.c[2] < GOAL_H + 0.11 - 0.22;
                let between_goal_width = next_pos.c[1].abs() < GOAL_HALF_W - 0.11;
                let mut touched = false;
                if !between_goal_width && behind_backline {
                    let net_dist = clamp((next_pos.c[1].abs() - GOAL_HALF_W).abs(), 0.0, 1.0);
                    let power = net_dist.powf(pow_factor) * -(sign_side(next_pos.c[1]) as f32) * ig;
                    let wt = clamp((mp.c[0].abs() - HALF_L) * 2.0, 0.0, 1.0);
                    let apf = power_fac + (1.0 - wt) * 3.0;
                    mp.c[1] = mp.c[1] * net_absorb_inv + power * apf * (100.0 * TIME_STEP);
                    touched = true;
                }
                if !before_goal_back && behind_backline {
                    let net_dist = clamp((next_pos.c[0].abs() - (HALF_L + GOAL_DEPTH)).abs(), 0.0, 1.0);
                    let power = net_dist.powf(pow_factor) * -(sign_side(next_pos.c[0]) as f32) * ig;
                    mp.c[0] = mp.c[0] * net_absorb_inv + power * power_fac * (100.0 * TIME_STEP);
                    touched = true;
                }
                if !below_goal_height && behind_backline {
                    let net_dist = clamp((next_pos.c[2].abs() - (GOAL_H - 0.11)).abs(), 0.0, 1.0);
                    let power = net_dist.powf(pow_factor) * -ig;
                    let wt = clamp((mp.c[0].abs() - HALF_L) * 2.0, 0.0, 1.0);
                    let apf = power_fac + (1.0 - wt) * 3.0;
                    mp.c[2] = mp.c[2] * net_absorb_inv + power * apf * (100.0 * TIME_STEP);
                    touched = true;
                }
                if touched {
                    if let Some(e) = ev.as_deref_mut() {
                        if !self.in_net {
                            e.push(BallEvent::Net);
                        }
                    }
                }
            } else if next_pos.c[0].abs() > HALF_L && next_pos.c[0].abs() < HALF_L + GOAL_DEPTH {
                // WKick: Außennetz/Netzdach von außen (GF: „zu schwer zu bauen“)
                let ay = next_pos.c[1].abs();
                if ay >= GOAL_HALF_W && ay < GOAL_HALF_W + 0.16 && next_pos.c[2] < GOAL_H {
                    let sy = sign_side(next_pos.c[1]) as f32;
                    next_pos.c[1] = sy * (GOAL_HALF_W + 0.16);
                    if mp.c[1] * sy < 0.0 {
                        mp.c[1] *= -0.15;
                        mp = mp * 0.5;
                        if let Some(e) = ev.as_deref_mut() {
                            e.push(BallEvent::Net);
                        }
                    }
                } else if ay < GOAL_HALF_W && next_pos.c[2] >= GOAL_H && next_pos.c[2] < GOAL_H + 0.16 {
                    next_pos.c[2] = GOAL_H + 0.16;
                    if mp.c[2] < 0.0 {
                        mp.c[2] *= -0.2;
                        mp = mp * 0.6;
                        if let Some(e) = ev.as_deref_mut() {
                            e.push(BallEvent::Net);
                        }
                    }
                }
            }
        }
        // Drall aus dem Rasenkontakt
        if next_pos.c[2] < 0.11 + GRASS_HEIGHT {
            let radius = 0.11f32;
            let xr = mp.c[1] / radius;
            let yr = mp.c[0] / radius;
            let rot_x = Quaternion::from_angle_axis(clamp(xr * 0.001, -PI * 0.49, PI * 0.49), &Vector3 { c: [-1.0, 0.0, 0.0] });
            let rot_y = Quaternion::from_angle_axis(clamp(yr * 0.001, -PI * 0.49, PI * 0.49), &Vector3 { c: [0.0, 1.0, 0.0] });
            let ground_rot = rot_x * rot_y;
            let mut old_to_new = rp.rotation_to(&ground_rot).normalized();
            let change_ps = old_to_new.rotation_angle(&QUATERNION_IDENTITY).abs() * 1000.0;
            let mut max_change_ps = 1.0 * PI * grass;
            if friction_factor > 0.0 {
                max_change_ps += 4.0 * PI;
            }
            let mut factor = 1.0f32;
            if change_ps > max_change_ps {
                factor = max_change_ps / change_ps;
            }
            if factor < 1.0 {
                old_to_new = old_to_new.rotation_multiplied_by(factor);
            }
            let new_rp = old_to_new * rp;
            let (mut x, y, _z) = rp.angles();
            x = -x;
            let brm = [y * radius * 1000.0, x * radius * 1000.0];
            let mut rot_bias = 0.01 * grass;
            if friction_factor > 0.0 {
                rot_bias += 0.5 * friction_factor;
            }
            rot_bias = clamp(rot_bias, 0.0, 1.0);
            mp.c[0] = mp.c[0] * (1.0 - rot_bias) + brm[0] * rot_bias;
            mp.c[1] = mp.c[1] * (1.0 - rot_bias) + brm[1] * rot_bias;
            rp = new_rp;
        }
        // Effet
        {
            let (a, b, c) = rp.angles();
            let rot_vec = Vector3 { c: [a, b, c] } * 10.0;
            let mut sw = normalized_clamp(mp.length(), 0.0, 70.0);
            sw = (sw * PI * 0.94).sin().powf(2.6);
            let am = mp.normalized0() * sw * 30.0;
            let swerve = am.cross(&(-rot_vec));
            mp += swerve * TIME_STEP;
        }
        let before = next_pos;
        next_pos += mp * TIME_STEP;
        // Training „Torwand“: Ball prallt ab, außer er fliegt durch eine der vier Ecken
        if let Some(side) = env.goal_wall {
            let wx = side * (HALF_L + WALL_X);
            let crossed = (before.c[0] - wx) * side < 0.0 && (next_pos.c[0] - wx) * side >= -0.11;
            if crossed && wall_blocks(next_pos.c[1], next_pos.c[2]) && mp.c[0] * side > 0.0 {
                next_pos.c[0] = wx - side * 0.12;
                mp.c[0] = -mp.c[0] * 0.35;
                mp.c[1] *= 0.6;
                mp.c[2] *= 0.6;
                if let Some(e) = ev.as_deref_mut() {
                    e.push(BallEvent::Bar);
                }
            }
        }
        let (a, b, c) = rp.angles();
        let scale = TIME_STEP / 0.001;
        let mut stepped = QUATERNION_IDENTITY;
        stepped.set_angles(a * scale, b * scale, c * scale);
        next_orient = stepped * next_orient;
        St { pos: next_pos, mom: mp, rot: rp, orient: next_orient }
    }

    fn state(&self) -> St {
        St { pos: g(self.pos), mom: g(self.vel), rot: self.rot_ms, orient: self.orient }
    }

    /// Vorhersage neu berechnen (GF CalculatePrediction ohne Rahmen nach dem ersten Schritt)
    fn recompute(&mut self, env: &Environment) {
        let mut st = self.state();
        self.predictions.clear();
        self.predictions.push(self.pos);
        for k in 0..PREDICTION_MS / 10 {
            st = self.advance(st, env, k == 0, None);
            self.predictions.push(s(st.pos));
        }
        self.valid = true;
        self.pred_key = (self.pos, self.vel);
    }

    /// GF Ball::Process – ein 10-ms-Schritt
    pub fn process(&mut self, env: &Environment, ev: &mut Vec<BallEvent>) {
        self.sync_external();
        let st = self.advance(self.state(), env, true, Some(ev));
        // Tor: durch den Rahmen über die Linie
        let side = if st.pos.c[0] > 0.0 { 1.0 } else { -1.0 };
        let inside_x = (st.pos.c[0] - side * HALF_L) * side;
        let prev_x = (self.pos.x - side * HALF_L) * side;
        if self.goal_side == 0.0 && inside_x > 0.0 && prev_x <= 0.05 && st.pos.c[1].abs() < GOAL_HALF_W && st.pos.c[2] < GOAL_H {
            self.goal_side = side;
        }
        if self.goal_side != 0.0 && st.pos.c[0].abs() > HALF_L + 0.3 {
            self.in_net = true;
        }
        // Pfützen: Spritzer beim Hineinrollen
        let sf = env.surface_at(Vec2::new(st.pos.c[0], st.pos.c[1]));
        let in_water = sf.water > 0.004 && st.pos.c[2] < 0.15;
        let sp = st.mom.get_2d().length();
        if in_water && !self.was_in_water && sp > 2.5 {
            ev.push(BallEvent::Splash(Vec2::new(st.pos.c[0], st.pos.c[1]), sp));
        }
        self.was_in_water = in_water;
        // Vorhersage weiterschieben, wenn der Schritt ihr entspricht (GF valid_predictions)
        let shifted = self.fresh() && self.predictions.len() > 2 && (self.predictions[1] - s(st.pos)).length() < 1e-5;
        self.pos = s(st.pos);
        self.vel = s(st.mom);
        self.rot_ms = st.rot;
        self.orient = st.orient;
        self.update_spin();
        self.history.push_back(self.pos);
        if self.history.len() > HISTORY {
            self.history.pop_front();
        }
        let _ = shifted;
        self.recompute(env);
    }

    /// Simulationsschritt beliebiger Länge (in 10-ms-GF-Schritten)
    pub fn step(&mut self, env: &Environment, dt: f32, ev: &mut Vec<BallEvent>) {
        self.acc += dt;
        while self.acc >= TIME_STEP - 1e-5 {
            self.acc -= TIME_STEP;
            self.process(env, ev);
        }
        self.acc = self.acc.max(0.0);
    }

    /// GF Ball::Predict(ms)
    fn fresh(&self) -> bool {
        self.valid && self.pred_key == (self.pos, self.vel) && (self.spin - self.spin_seen).length_squared() <= 1e-6
    }

    pub fn predict_ms(&self, ms: i32) -> Vec3 {
        if !self.fresh() || self.predictions.is_empty() {
            return self.pos;
        }
        let k = (ms.max(0) as usize / 10).min(self.predictions.len() - 1);
        self.predictions[k]
    }

    /// Vorhersage (für KI, Torwart, Passberechnung): Positionen in festen Zeitschritten
    pub fn predict(&self, env: &Environment, seconds: f32, step: f32) -> Vec<Vec3> {
        let mut out = Vec::new();
        if self.fresh() {
            let mut t = step;
            while t <= seconds + 1e-4 {
                out.push(self.predict_ms((t * 1000.0).round() as i32));
                t += step;
            }
            return out;
        }
        let mut b = self.clone();
        b.sync_external();
        b.recompute(env);
        let mut t = step;
        while t <= seconds + 1e-4 {
            out.push(b.predict_ms((t * 1000.0).round() as i32));
            t += step;
        }
        out
    }

    /// Vorhersage aktualisieren (nach Touch/SetPosition von außen)
    pub fn refresh(&mut self, env: &Environment) {
        self.sync_external();
        if !self.fresh() {
            self.recompute(env);
        }
    }

    /// GF Ball::GetAveragePosition
    pub fn average_position(&self, duration_ms: u32) -> Vec3 {
        let mut total = 0u32;
        let mut avg = Vec3::ZERO;
        for p in self.history.iter().rev() {
            avg += *p;
            total += 1;
            if total * 10 > duration_ms {
                break;
            }
        }
        if total > 0 {
            avg / total as f32
        } else {
            self.pos
        }
    }
}

impl Default for Ball {
    fn default() -> Self {
        Self::new()
    }
}

/// Simuliert einen Schuss/Pass mit der GF-Ballphysik, bis der Ball eine Ziel-Distanz erreicht.
/// Liefert (Höhe am Ziel, Flugzeit, horizontale Abweichung).
pub fn simulate_to_distance(env: &Environment, from: Vec3, vel: Vec3, spin: Vec3, target: Vec2) -> (f32, f32, f32) {
    let mut b = Ball::new();
    b.pos = from;
    b.vel = vel;
    b.set_spin(spin);
    let dir = (target - from.truncate()).normalize_or_zero();
    let dist = from.truncate().distance(target);
    b.recompute(env);
    let mut t = 0.0;
    for k in 1..b.predictions.len() {
        t = k as f32 * TIME_STEP;
        let p = b.predictions[k];
        let along = (p.truncate() - from.truncate()).dot(dir);
        if along >= dist {
            let lateral = (p.truncate() - from.truncate()).perp_dot(dir);
            return (p.z, t, -lateral);
        }
    }
    (-1.0, t, 0.0)
}
