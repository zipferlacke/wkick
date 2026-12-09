//! Bewegungsdatenbank (aus Gameplay Football, gemeinfrei – siehe scripts/assets/gf_anims.py).
//!
//! Jede Bewegung kennt ihren Laufweg (vorn/links in m, relativ zur Startausrichtung), ihre
//! Drehung, das Tempo vorher/nachher und – bei Ballaktionen – den Kontaktzeitpunkt, wo der Ball
//! dabei liegt und wohin er danach geht. Die Simulation sucht für jede Situation die passendste
//! Bewegung aus und lässt den Spieler ihr folgen (wie in PES/Gameplay Football): Laufweg, Drehung
//! und Ballkontakt passen dadurch immer zur Animation.
use glam::Vec2;
use serde::Deserialize;
use std::sync::OnceLock;

/// Abstand der Stützstellen von Laufweg/Drehung (s)
pub const STEP: f32 = 0.04;

#[derive(Deserialize, Clone, Debug)]
pub struct AnimInfo {
    #[serde(skip)]
    pub name: String,
    pub dur: f32,
    pub fwd: Vec<f32>,
    pub left: Vec<f32>,
    pub yaw: Vec<f32>,
    pub vin: [f32; 2],
    pub vout: [f32; 2],
    #[serde(rename = "type")]
    pub kind: String,
    pub cat: String,
    pub vel: String,
    pub touch_t: Option<f32>,
    /// Ballposition beim Kontakt: vorn, links, Höhe
    pub ball: Option<[f32; 3]>,
    pub ballout: Option<[f32; 3]>,
    pub ballin: Option<[f32; 3]>,
    pub triptype: Option<String>,
    pub lastditch: Option<String>,
    pub outgoing_special_state: Option<String>,
    pub incoming_special_state: Option<String>,
    pub bump: Option<[f32; 2]>,
}

impl AnimInfo {
    fn sample(v: &[f32], t: f32) -> f32 {
        if v.is_empty() {
            return 0.0;
        }
        let x = (t / STEP).max(0.0);
        let i = (x as usize).min(v.len() - 1);
        let j = (i + 1).min(v.len() - 1);
        let f = (x - i as f32).clamp(0.0, 1.0);
        v[i] + (v[j] - v[i]) * f
    }
    /// Laufweg seit Beginn (vorn, links)
    pub fn root(&self, t: f32) -> Vec2 {
        Vec2::new(Self::sample(&self.fwd, t), Self::sample(&self.left, t))
    }
    pub fn yaw_at(&self, t: f32) -> f32 {
        Self::sample(&self.yaw, t)
    }
    pub fn yaw_end(&self) -> f32 {
        *self.yaw.last().unwrap_or(&0.0)
    }
    pub fn speed_in(&self) -> f32 {
        Vec2::from(self.vin).length()
    }
    pub fn speed_out(&self) -> f32 {
        Vec2::from(self.vout).length()
    }
    /// Laufrichtung am Ende relativ zur Startausrichtung (rad, + = links)
    pub fn out_angle(&self) -> f32 {
        let v = Vec2::from(self.vout);
        if v.length() < 0.3 {
            self.yaw_end()
        } else {
            v.y.atan2(v.x)
        }
    }
    pub fn in_angle(&self) -> f32 {
        let v = Vec2::from(self.vin);
        if v.length() < 0.3 {
            0.0
        } else {
            v.y.atan2(v.x)
        }
    }
    /// Ballrichtung nach dem Kontakt relativ zur Startausrichtung
    pub fn ball_out_angle(&self) -> Option<f32> {
        self.ballout.map(|b| b[1].atan2(b[0]))
    }
    pub fn ball_in_angle(&self) -> Option<f32> {
        // Richtung, AUS der der Ball kommt (Gegenrichtung seiner Bewegung)
        self.ballin.map(|b| (-b[1]).atan2(-b[0]))
    }
}

pub struct AnimDb {
    pub list: Vec<AnimInfo>,
}

static DB: OnceLock<AnimDb> = OnceLock::new();

pub fn db() -> &'static AnimDb {
    DB.get_or_init(|| {
        let raw: std::collections::BTreeMap<String, AnimInfo> =
            serde_json::from_str(include_str!("anims.json")).expect("anims.json");
        let list = raw
            .into_iter()
            .map(|(k, mut v)| {
                v.name = k;
                v
            })
            .collect();
        AnimDb { list }
    })
}

/// Tempoklasse wie in GF: Stand, Dribbeln (~3,5 m/s), Gehen/Traben (~5), Sprint (~7)
pub fn vel_class(speed: f32) -> &'static str {
    if speed < 1.6 {
        "idle"
    } else if speed < 4.0 {
        "dribble"
    } else if speed < 6.0 {
        "walk"
    } else {
        "sprint"
    }
}

fn class_dist(a: &str, b: &str) -> f32 {
    let r = |s: &str| -> f32 { match s {
        "idle" => 0.0,
        "dribble" => 1.0,
        "walk" => 2.0,
        _ => 3.0,
    } };
    (r(a) - r(b)).abs()
}

pub fn wrap(a: f32) -> f32 {
    let mut a = a;
    while a > std::f32::consts::PI {
        a -= std::f32::consts::TAU;
    }
    while a < -std::f32::consts::PI {
        a += std::f32::consts::TAU;
    }
    a
}

/// Anfrage an die Auswahl. Winkel relativ zur aktuellen Blickrichtung (+ = links).
#[derive(Clone, Debug, Default)]
pub struct Want {
    /// Kategorien in Vorzugsreihenfolge (z. B. ["pass"], ["trap"], ["movement"])
    pub cats: Vec<&'static str>,
    /// aktuelles Tempo (m/s) und Laufrichtung relativ zum Blick
    pub speed: f32,
    pub move_angle: f32,
    /// gewünschte Laufrichtung/-tempo danach (relativ)
    pub out_angle: Option<f32>,
    pub out_speed: Option<f32>,
    /// gewünschte Ballrichtung nach dem Kontakt (relativ)
    pub ball_out: Option<f32>,
    /// Richtung, aus der der Ball kommt (relativ), und Zeit bis er da ist
    pub ball_in: Option<f32>,
    pub ball_eta: Option<f32>,
    /// Ball liegt gerade relativ zum Spieler (vorn, links) – für Kontaktbewegungen
    pub ball_rel: Option<Vec2>,
    pub allow_lastditch: bool,
    pub trip_type: Option<&'static str>,
    /// Ball kommt hoch (Brust/Oberschenkel) statt flach
    pub high: Option<bool>,
}

/// Ergebnis: Bewegung + Drehung der ganzen Bewegung (Feinkorrektur, damit Ball/Laufrichtung passt)
#[derive(Clone, Copy, Debug)]
pub struct Pick {
    pub id: u16,
    pub rot: f32,
    pub score: f32,
}

/// Beste Bewegung für die Situation (kleinste Kosten). Bis `max_rot` darf die ganze Bewegung
/// gedreht werden, um genau zu passen (in GF „rotation smuggle“).
pub fn pick(w: &Want, max_rot: f32) -> Option<Pick> {
    pick_n(w, max_rot, 1).into_iter().next()
}

/// Die `n` besten Bewegungen (aufsteigende Kosten)
pub fn pick_n(w: &Want, max_rot: f32, n: usize) -> Vec<Pick> {
    let d = db();
    let mut all: Vec<Pick> = Vec::new();
    let vc = vel_class(w.speed);
    for (id, a) in d.list.iter().enumerate() {
        let Some(ci) = w.cats.iter().position(|c| *c == a.cat) else { continue };
        if a.lastditch.is_some() && !w.allow_lastditch {
            continue;
        }
        if a.name.contains("/lastditch/") && !w.allow_lastditch {
            continue;
        }
        if let Some(tt) = w.trip_type {
            if a.triptype.as_deref() != Some(tt) && !a.name.contains(&format!("trip_t{tt}")) {
                continue;
            }
        }
        if a.incoming_special_state.is_some() {
            continue;
        }
        if let Some(h) = w.high {
            let is_high = a.name.contains("highballs")
                || a.name.contains("header")
                || a.name.contains("volley")
                || a.name.contains("kneeheight")
                || a.ball.map(|b| b[2] > 0.45).unwrap_or(false);
            if is_high != h {
                continue;
            }
        }
        let mut cost = ci as f32 * 2.0;
        // Tempo vorher: Klasse + echtes Tempo
        cost += class_dist(vc, &a.vel) * 1.5 + (a.speed_in() - w.speed).abs() * 0.25;
        // Laufrichtung vorher (z. B. seitlich laufen)
        if w.speed > 1.0 && a.speed_in() > 1.0 {
            cost += wrap(a.in_angle() - w.move_angle).abs() * 1.0;
        }
        // Drehung der ganzen Bewegung, damit das Wichtigste genau passt
        let mut rot = 0.0;
        if let (Some(want), Some(have)) = (w.ball_out, a.ball_out_angle()) {
            rot = wrap(want - have);
        } else if let (Some(want), Some(have)) = (w.ball_in, a.ball_in_angle()) {
            rot = wrap(want - have);
        } else if let Some(want) = w.out_angle {
            if a.speed_out() > 0.5 || a.yaw_end().abs() > 0.3 {
                rot = wrap(want - a.out_angle());
            }
        }
        if rot.abs() > max_rot {
            cost += (rot.abs() - max_rot) * 6.0;
            rot = rot.clamp(-max_rot, max_rot);
        }
        cost += rot.abs() * 1.2;
        if let Some(os) = w.out_speed {
            cost += (a.speed_out() - os).abs() * 0.3;
        }
        // Ball kommt rechtzeitig zum Kontakt?
        if let (Some(eta), Some(tt)) = (w.ball_eta, a.touch_t) {
            cost += (eta - tt).abs() * 3.0;
        }
        // Ball liegt ungefähr da, wo die Bewegung ihn trifft (relativ zum Start)
        if let (Some(br), Some(ab)) = (w.ball_rel, a.ball) {
            let tt = a.touch_t.unwrap_or(0.0);
            // wo ist der Ball relativ zum Start bei Kontakt? (Ball rollt in der Zeit mit dem Spieler mit)
            let want_ball = Vec2::new(ab[0], ab[1]);
            let have = br + Vec2::new(w.speed * tt, 0.0);
            cost += (want_ball - rotate(have, -rot)).length() * 0.8;
        }
        // kurze Bewegungen bevorzugen (reagiert schneller)
        cost += a.touch_t.unwrap_or(a.dur * 0.5) * 0.8;
        all.push(Pick { id: id as u16, rot, score: cost });
    }
    all.sort_by(|a, b| a.score.partial_cmp(&b.score).unwrap());
    all.truncate(n);
    all
}

pub fn rotate(v: Vec2, a: f32) -> Vec2 {
    let (s, c) = a.sin_cos();
    Vec2::new(v.x * c - v.y * s, v.x * s + v.y * c)
}

pub fn get(id: u16) -> &'static AnimInfo {
    &db().list[id as usize]
}

pub fn find(name: &str) -> Option<u16> {
    db().list.iter().position(|a| a.name == name).map(|i| i as u16)
}
