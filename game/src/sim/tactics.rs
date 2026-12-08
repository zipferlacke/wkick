//! Formationen und taktische Positionierung.
use super::env::*;
use super::util::*;
use crate::data::Tactics;

/// Slot einer Formation: u = Tiefe (0 eigenes Tor … 1 gegnerisches Tor),
/// v = Breite (-1 links … +1 rechts, aus Sicht der angreifenden Mannschaft).
#[derive(Clone, Copy, Debug)]
pub struct Slot {
    pub u: f32,
    pub v: f32,
    pub role: Role,
    pub code: &'static str,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Gk,
    Def,
    Wb,
    Dm,
    Mid,
    Am,
    Wing,
    Fwd,
}

impl Role {
    pub fn attacking(&self) -> bool {
        matches!(self, Role::Am | Role::Wing | Role::Fwd)
    }
    pub fn defensive(&self) -> bool {
        matches!(self, Role::Def | Role::Wb | Role::Dm)
    }
}

macro_rules! s {
    ($u:expr, $v:expr, $r:ident, $c:expr) => {
        Slot {
            u: $u,
            v: $v,
            role: Role::$r,
            code: $c,
        }
    };
}

pub const FORMATIONS: &[&str] = &[
    "4-4-2", "4-3-3", "4-2-3-1", "4-1-4-1", "4-5-1", "3-5-2", "3-4-3", "5-3-2", "5-4-1",
];

pub fn formation(name: &str) -> Vec<Slot> {
    let gk = s!(0.03, 0.0, Gk, "TW");
    let back4 = [
        s!(0.2, -0.78, Def, "LV"),
        s!(0.17, -0.27, Def, "IV"),
        s!(0.17, 0.27, Def, "IV"),
        s!(0.2, 0.78, Def, "RV"),
    ];
    let back3 = [
        s!(0.17, -0.5, Def, "IV"),
        s!(0.16, 0.0, Def, "IV"),
        s!(0.17, 0.5, Def, "IV"),
    ];
    let back5 = [
        s!(0.24, -0.85, Wb, "LWB"),
        s!(0.17, -0.42, Def, "IV"),
        s!(0.16, 0.0, Def, "IV"),
        s!(0.17, 0.42, Def, "IV"),
        s!(0.24, 0.85, Wb, "RWB"),
    ];
    let mut v = vec![gk];
    match name {
        "4-3-3" => {
            v.extend(back4);
            v.extend([
                s!(0.36, 0.0, Dm, "ZDM"),
                s!(0.45, -0.42, Mid, "ZM"),
                s!(0.45, 0.42, Mid, "ZM"),
            ]);
            v.extend([
                s!(0.7, -0.75, Wing, "LA"),
                s!(0.75, 0.0, Fwd, "ST"),
                s!(0.7, 0.75, Wing, "RA"),
            ]);
        }
        "4-2-3-1" => {
            v.extend(back4);
            v.extend([s!(0.35, -0.25, Dm, "ZDM"), s!(0.35, 0.25, Dm, "ZDM")]);
            v.extend([
                s!(0.58, -0.72, Wing, "LM"),
                s!(0.58, 0.0, Am, "ZOM"),
                s!(0.58, 0.72, Wing, "RM"),
            ]);
            v.push(s!(0.76, 0.0, Fwd, "ST"));
        }
        "4-1-4-1" => {
            v.extend(back4);
            v.push(s!(0.33, 0.0, Dm, "ZDM"));
            v.extend([
                s!(0.5, -0.75, Wing, "LM"),
                s!(0.47, -0.26, Mid, "ZM"),
                s!(0.47, 0.26, Mid, "ZM"),
                s!(0.5, 0.75, Wing, "RM"),
            ]);
            v.push(s!(0.74, 0.0, Fwd, "ST"));
        }
        "4-5-1" => {
            v.extend(back4);
            v.extend([
                s!(0.45, -0.78, Wing, "LM"),
                s!(0.4, -0.35, Mid, "ZM"),
                s!(0.45, 0.0, Am, "ZOM"),
                s!(0.4, 0.35, Mid, "ZM"),
                s!(0.45, 0.78, Wing, "RM"),
            ]);
            v.push(s!(0.72, 0.0, Fwd, "ST"));
        }
        "3-5-2" => {
            v.extend(back3);
            v.extend([
                s!(0.42, -0.85, Wb, "LWB"),
                s!(0.36, 0.0, Dm, "ZDM"),
                s!(0.46, -0.35, Mid, "ZM"),
                s!(0.46, 0.35, Mid, "ZM"),
                s!(0.42, 0.85, Wb, "RWB"),
            ]);
            v.extend([s!(0.74, -0.22, Fwd, "ST"), s!(0.74, 0.22, Fwd, "ST")]);
        }
        "3-4-3" => {
            v.extend(back3);
            v.extend([
                s!(0.44, -0.82, Wb, "LM"),
                s!(0.4, -0.25, Mid, "ZM"),
                s!(0.4, 0.25, Mid, "ZM"),
                s!(0.44, 0.82, Wb, "RM"),
            ]);
            v.extend([
                s!(0.7, -0.68, Wing, "LA"),
                s!(0.76, 0.0, Fwd, "ST"),
                s!(0.7, 0.68, Wing, "RA"),
            ]);
        }
        "5-3-2" => {
            v.extend(back5);
            v.extend([
                s!(0.42, -0.45, Mid, "ZM"),
                s!(0.4, 0.0, Dm, "ZDM"),
                s!(0.42, 0.45, Mid, "ZM"),
            ]);
            v.extend([s!(0.72, -0.22, Fwd, "ST"), s!(0.72, 0.22, Fwd, "ST")]);
        }
        "5-4-1" => {
            v.extend(back5);
            v.extend([
                s!(0.44, -0.7, Wing, "LM"),
                s!(0.4, -0.24, Mid, "ZM"),
                s!(0.4, 0.24, Mid, "ZM"),
                s!(0.44, 0.7, Wing, "RM"),
            ]);
            v.push(s!(0.7, 0.0, Fwd, "ST"));
        }
        _ => {
            // 4-4-2
            v.extend(back4);
            v.extend([
                s!(0.46, -0.76, Wing, "LM"),
                s!(0.42, -0.26, Mid, "ZM"),
                s!(0.42, 0.26, Mid, "ZM"),
                s!(0.46, 0.76, Wing, "RM"),
            ]);
            v.extend([s!(0.72, -0.2, Fwd, "ST"), s!(0.72, 0.2, Fwd, "ST")]);
        }
    }
    v
}

/// Welt → teamrelativ (u: 0 eigenes Tor … 1 gegnerisches, v: -1..1)
pub fn to_rel(p: Vec2, dir: f32) -> (f32, f32) {
    let x = p.x * dir;
    let y = p.y * dir;
    ((x + HALF_L) / PITCH_L, -y / HALF_W)
}

pub fn from_rel(u: f32, v: f32, dir: f32) -> Vec2 {
    let x = u * PITCH_L - HALF_L;
    let y = -v * HALF_W;
    Vec2::new(x * dir, y * dir)
}

/// Sollposition eines Slots abhängig von Ballposition, Ballbesitz und Taktik.
pub fn slot_target(slot: &Slot, ball: Vec2, dir: f32, in_possession: bool, t: &Tactics) -> Vec2 {
    let (bu, bv) = to_rel(ball, dir);
    if slot.role == Role::Gk {
        // Torwart: auf Linie Ball–Tormitte, rückt bei Ballnähe heraus
        let goal = from_rel(0.0, 0.0, dir);
        let to_ball = ball - goal;
        let d = to_ball.length();
        let out = if in_possession {
            6.0
        } else {
            (1.2 + (40.0 - d).max(0.0) * 0.06).min(4.0)
        };
        let p = goal + to_ball.normalize_or_zero() * out.min(d * 0.5);
        return Vec2::new(p.x, p.y.clamp(-GOAL_HALF_W - 1.0, GOAL_HALF_W + 1.0));
    }
    let ment = t.mentality;
    let line = t.line_height;
    let (mut u, mut v);
    if in_possession {
        // Mannschaft schiebt nach vorne, Breite wird genutzt
        u = 0.18 + slot.u * 0.82 + (ment - 0.5) * 0.12;
        u += (bu - 0.45) * 0.38;
        if slot.role.defensive() {
            u -= (1.0 - ment) * 0.06;
        }
        v = slot.v * (0.85 + t.width * 0.25) + bv * 0.18;
    } else {
        // Gegen den Ball (wie in Gameplay Football): kompakter Block, der als Ganzes mit dem Ball
        // verschiebt – eine gemeinsame Abwehrkette, Mittelfeld dicht davor, Sturm nicht zu weit weg.
        let back = (0.13 + (line - 0.5) * 0.12 + (ment - 0.5) * 0.04 + (bu - 0.5) * 0.48)
            .min(bu - 0.07)
            .max(0.05);
        u = if slot.role.defensive() {
            // eine Linie: Außenverteidiger minimal höher
            back + (slot.v.abs() > 0.6) as i32 as f32 * 0.012
        } else {
            // Abstand zur Kette nach Formationstiefe, insgesamt höchstens ~40 m Blocklänge
            let depth = ((slot.u - 0.2).max(0.0) * 0.55).min(0.38);
            back + 0.1 + depth
        };
        // seitlich stark zur Ballseite schieben, eng zusammen
        v = slot.v * 0.55 + bv * 0.4;
    }
    // Stürmer halten sich auf Höhe der Abseitslinie, nicht weiter
    u = u.clamp(0.05, 0.93);
    v = v.clamp(-0.95, 0.95);
    from_rel(u, v, dir)
}
