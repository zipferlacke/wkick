//! Gemeinsame Hilfen aus Gameplay Football (Tempostufen, Kraftfeld, Kurven, Ungarische Methode).
//! Das Spiel selbst steht in sim/gfm.
use super::env::*;
use super::tactics::Role;
use super::util::*;

pub const IDLE_V: f32 = 0.0;
pub const DRIBBLE_V: f32 = 3.5;
pub const WALK_V: f32 = 5.0;
pub const SPRINT_V: f32 = 8.0;
pub const IDLE_DRIBBLE_SWITCH: f32 = 1.8;
pub const DRIBBLE_WALK_SWITCH: f32 = 4.2;
pub const WALK_SPRINT_SWITCH: f32 = 6.0;
/// 4 m bis zum Ziel → 4 · 2,6 m/s
pub const DIST_TO_VEL: f32 = 2.6;

/// Kraftfeld-Punkt (anziehend/abstoßend)
#[derive(Clone, Copy)]
struct Spot {
    origin: Vec2,
    repel: bool,
    constant: bool,
    power: f32,
    scale: f32,
    exp: f32,
}

impl Spot {
    fn attract(origin: Vec2, power: f32) -> Self {
        Spot { origin, repel: false, constant: true, power, scale: 1.0, exp: 1.0 }
    }
    fn var(origin: Vec2, repel: bool, power: f32, scale: f32, exp: f32) -> Self {
        Spot { origin, repel, constant: false, power, scale, exp }
    }
}

/// AI_GetForceFieldMovement
fn force_field(field: &[Spot], cur: Vec2, damping: f32) -> Vec2 {
    let mut cum = Vec2::ZERO;
    let mut cum_f = 0.0;
    for s in field {
        let dist = s.origin.distance(cur);
        let mut intensity = if s.constant { 1.0 } else { (1.0 - dist / s.scale).clamp(0.0, 1.0) };
        if !s.constant && s.exp != 1.0 {
            intensity = intensity.powf(s.exp);
        }
        if intensity > 0.0 {
            let mut rel = (s.origin - cur).normalize_or_zero();
            if s.repel {
                rel = -rel;
            } else if dist < damping {
                rel *= dist / damping;
            }
            let f = s.power * intensity;
            cum += rel * f;
            cum_f += f;
        }
    }
    if cum_f == 0.0 {
        Vec2::ZERO
    } else {
        cum / cum_f * SPRINT_V
    }
}

pub fn norm_clamp(v: f32, lo: f32, hi: f32) -> f32 {
    if hi <= lo {
        return 0.0;
    }
    ((v - lo) / (hi - lo)).clamp(0.0, 1.0)
}

/// curve() aus dem Original: weicher S-Verlauf, `strength` 0 = linear
pub fn curve(v: f32, strength: f32) -> f32 {
    let s = -(v * std::f32::consts::PI).cos() * 0.5 + 0.5;
    v * (1.0 - strength) + s * strength
}

/// AI_GetMindSet: 0 = defensiv … 1 = offensiv
pub fn mindset(role: Role, code: &str) -> f32 {
    match role {
        Role::Gk => 0.0,
        Role::Def => {
            if code == "IV" {
                0.0
            } else {
                0.25
            }
        }
        Role::Wb | Role::Dm => 0.25,
        Role::Mid | Role::Wing => 0.5,
        Role::Am => 0.75,
        Role::Fwd => 1.0,
    }
}

/// mixup(): rollenabhängige Verschiebung der Taktikwerte
fn mixup(base: f32, var: &str, role: Role, code: &str) -> f32 {
    let lb_rb = matches!(code, "LV" | "RV") || role == Role::Wb;
    let v = match (role, var) {
        (Role::Def, "offense_width") if code == "IV" => Some(0.2),
        (_, "defense_ownhalf") if lb_rb => Some(-0.075),
        (_, "offense_width") if lb_rb => Some(0.2),
        (_, "offense_ownhalf") if lb_rb => Some(-0.1),
        (Role::Wing, "defense_ownhalf") => Some(-0.05),
        (Role::Wing, "offense_ownhalf") => Some(-0.1),
        (Role::Am, "defense_depth") | (Role::Fwd, "defense_depth") => Some(0.125),
        _ => None,
    };
    match v {
        Some(v) => (base + v).clamp(0.0, 1.0),
        None => base,
    }
}

/// Ungarische Methode (Minimalkosten-Zuordnung), n×n
pub fn hungarian(cost: &[Vec<i64>]) -> Vec<usize> {
    let n = cost.len();
    let inf = i64::MAX / 4;
    let mut u = vec![0i64; n + 1];
    let mut v = vec![0i64; n + 1];
    let mut p = vec![0usize; n + 1];
    let mut way = vec![0usize; n + 1];
    for i in 1..=n {
        p[0] = i;
        let mut j0 = 0;
        let mut minv = vec![inf; n + 1];
        let mut used = vec![false; n + 1];
        loop {
            used[j0] = true;
            let i0 = p[j0];
            let mut delta = inf;
            let mut j1 = 0;
            for j in 1..=n {
                if !used[j] {
                    let cur = cost[i0 - 1][j - 1] - u[i0] - v[j];
                    if cur < minv[j] {
                        minv[j] = cur;
                        way[j] = j0;
                    }
                    if minv[j] < delta {
                        delta = minv[j];
                        j1 = j;
                    }
                }
            }
            for j in 0..=n {
                if used[j] {
                    u[p[j]] += delta;
                    v[j] -= delta;
                } else {
                    minv[j] -= delta;
                }
            }
            j0 = j1;
            if p[j0] == 0 {
                break;
            }
        }
        loop {
            let j1 = way[j0];
            p[j0] = p[j1];
            j0 = j1;
            if j0 == 0 {
                break;
            }
        }
    }
    // Ergebnis: Zeile i → Spalte
    let mut res = vec![0; n];
    for j in 1..=n {
        if p[j] > 0 {
            res[p[j] - 1] = j - 1;
        }
    }
    res
}


pub fn range_velocity(v: f32) -> f32 {
    crate::gf::defines::range_velocity(v)
}
