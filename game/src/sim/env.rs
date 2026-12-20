//! Spielfeld, Wetter, Platzzustand (Nässe, Pfützen, Schnee) und Wind.
use super::util::*;
use crate::data::{TimeOfDay, WeatherConfig, WeatherKind};
use serde::Serialize;

pub const PITCH_L: f32 = 105.0;
pub const PITCH_W: f32 = 68.0;
pub const HALF_L: f32 = PITCH_L / 2.0;
pub const HALF_W: f32 = PITCH_W / 2.0;
pub const GOAL_HALF_W: f32 = 7.32 / 2.0;
pub const GOAL_H: f32 = 2.44;
pub const GOAL_DEPTH: f32 = 2.0;
pub const POST_R: f32 = 0.06;
pub const BOX_L: f32 = 16.5;
pub const BOX_HALF_W: f32 = 40.32 / 2.0;
pub const SIX_L: f32 = 5.5;
pub const SIX_HALF_W: f32 = 18.32 / 2.0;
pub const PEN_SPOT: f32 = 11.0;
pub const CIRCLE_R: f32 = 9.15;
pub const BALL_R: f32 = 0.11;
pub const BALL_MASS: f32 = 0.43;
pub const GRAVITY: f32 = 9.81;

/// Oberflächeneigenschaften an einer Stelle des Platzes.
#[derive(Clone, Copy, Debug)]
pub struct Surface {
    /// konstante Rollverzögerung (m/s²)
    pub roll_decel: f32,
    /// geschwindigkeitsabhängiger Rollwiderstand
    pub roll_quad: f32,
    /// Sprungkoeffizient (vertikal)
    pub restitution: f32,
    /// Anteil horizontaler Geschwindigkeit, der beim Aufprall erhalten bleibt
    pub bounce_keep: f32,
    /// Haftung der Spieler (1 = trocken)
    pub grip: f32,
    /// Wassertiefe (Pfütze) in m, 0 = keine
    pub water: f32,
}

#[derive(Clone, Debug, Serialize)]
pub struct Puddle {
    pub x: f32,
    pub y: f32,
    pub r: f32,
    pub depth: f32,
}

#[derive(Clone, Debug)]
pub struct Environment {
    pub cfg: WeatherConfig,
    /// 0 = trocken … 1 = komplett durchnässt
    pub wetness: f32,
    /// 0..1 Schneedecke
    pub snow: f32,
    pub puddles: Vec<Puddle>,
    pub wind: Vec3,
    /// Böen-Phase
    gust_t: f32,
    pub air_density: f32,
    pub puddles_changed: bool,
    /// Training „Torwand“: Wand im Tor auf dieser Seite (x-Vorzeichen), nur die vier Ecken frei
    pub goal_wall: Option<f32>,
}

/// Torwand: Lücken in den vier Ecken (Breite, Höhe in m) und Lage zur Torlinie
pub const WALL_HOLE_W: f32 = 1.05;
pub const WALL_HOLE_H: f32 = 0.8;
pub const WALL_X: f32 = -0.15; // knapp vor der Torlinie (sonst zählt der Abpraller als Tor)

/// trifft ein Punkt (y, Höhe) im Tor die Wand – oder eine der vier Lücken?
pub fn wall_blocks(y: f32, z: f32) -> bool {
    let ay = y.abs();
    if ay >= GOAL_HALF_W || z >= GOAL_H || z < 0.0 {
        return false;
    }
    let corner_y = ay > GOAL_HALF_W - WALL_HOLE_W;
    let corner_z = z < WALL_HOLE_H || z > GOAL_H - WALL_HOLE_H;
    !(corner_y && corner_z)
}

impl Environment {
    pub fn new(cfg: &WeatherConfig, rng: &mut Rng) -> Self {
        let mut e = Environment {
            cfg: cfg.clone(),
            wetness: 0.0,
            snow: 0.0,
            puddles: vec![],
            wind: Vec3::ZERO,
            gust_t: rng.range(0.0, 10.0),
            // kalte Luft ist dichter → mehr Luftwiderstand
            air_density: 1.225 * (288.15 / (273.15 + cfg.temperature)),
            puddles_changed: true,
            goal_wall: None,
        };
        let i = cfg.intensity.clamp(0.0, 1.0);
        match cfg.kind {
            WeatherKind::Rain => {
                e.wetness = 0.45 + 0.5 * i;
                // Starkregen: es stehen schon Pfützen auf dem Platz
                let n = (i * 10.0) as usize;
                for _ in 0..n {
                    e.spawn_puddle(rng, i);
                }
            }
            WeatherKind::Snow => {
                e.snow = 0.25 + 0.6 * i;
                e.wetness = 0.3;
            }
            WeatherKind::Fog | WeatherKind::Cloudy => {
                e.wetness = 0.12;
            }
            WeatherKind::Clear => {
                // Abendtau
                e.wetness = if cfg.time == TimeOfDay::Night {
                    0.15
                } else {
                    0.0
                };
            }
        }
        e.update_wind(0.0);
        e
    }

    fn spawn_puddle(&mut self, rng: &mut Rng, i: f32) {
        // Pfützen bevorzugt in stark bespielten Zonen: Mittelfeld & Torräume
        let zone = rng.f32();
        let (x, y) = if zone < 0.35 {
            (rng.range(-15.0, 15.0), rng.range(-20.0, 20.0))
        } else if zone < 0.7 {
            let side = if rng.chance(0.5) { 1.0 } else { -1.0 };
            (
                side * rng.range(HALF_L - 18.0, HALF_L - 3.0),
                rng.range(-12.0, 12.0),
            )
        } else {
            (
                rng.range(-HALF_L + 5.0, HALF_L - 5.0),
                rng.range(-HALF_W + 3.0, HALF_W - 3.0),
            )
        };
        self.puddles.push(Puddle {
            x,
            y,
            r: rng.range(0.6, 1.6 + 1.4 * i),
            depth: rng.range(0.01, 0.025 + 0.02 * i),
        });
        self.puddles_changed = true;
    }

    fn update_wind(&mut self, dt: f32) {
        self.gust_t += dt;
        let base = self.cfg.wind_speed.max(0.0);
        let gust = 1.0 + 0.25 * (self.gust_t * 0.7).sin() * (self.gust_t * 0.23).cos();
        let dir = self.cfg.wind_dir.to_radians() + 0.08 * (self.gust_t * 0.31).sin();
        self.wind = Vec3::new(dir.cos(), dir.sin(), 0.0) * base * gust;
    }

    /// Wetter entwickelt sich während des Spiels (Platz wird nasser, Pfützen wachsen).
    pub fn update(&mut self, dt: f32, game_dt: f32, rng: &mut Rng) {
        self.update_wind(dt);
        let i = self.cfg.intensity.clamp(0.0, 1.0);
        match self.cfg.kind {
            WeatherKind::Rain => {
                self.wetness = (self.wetness + game_dt * 0.00006 * (0.3 + i)).min(1.0);
                // neue Pfützen bei Starkregen, max. 18
                if i > 0.45 && self.puddles.len() < 18 && rng.chance(game_dt * 0.0012 * i) {
                    self.spawn_puddle(rng, i);
                }
                for p in &mut self.puddles {
                    p.r = (p.r + game_dt * 0.00012 * i).min(3.5);
                    p.depth = (p.depth + game_dt * 0.000004 * i).min(0.06);
                }
                if i > 0.45 && rng.chance(game_dt * 0.002) {
                    self.puddles_changed = true;
                }
            }
            WeatherKind::Snow => {
                self.snow = (self.snow + game_dt * 0.00005 * i).min(1.0);
            }
            _ => {}
        }
    }

    /// Wassertiefe an einer Position (0 wenn keine Pfütze). Weicher Rand.
    pub fn water_at(&self, p: Vec2) -> f32 {
        let mut w: f32 = 0.0;
        for pd in &self.puddles {
            let d = Vec2::new(pd.x, pd.y).distance(p);
            if d < pd.r {
                let edge = clamp01((pd.r - d) / 0.35);
                w = w.max(pd.depth * edge);
            }
        }
        w
    }

    pub fn surface_at(&self, p: Vec2) -> Surface {
        let wet = self.wetness;
        let snow = self.snow;
        let water = self.water_at(p);
        // trockener Rasen: Ball rollt ~ 0.8 m/s² Verzögerung
        let mut s = Surface {
            roll_decel: lerp(0.85, 0.55, wet) + snow * 2.4,
            roll_quad: 0.012 + snow * 0.02,
            restitution: lerp(0.62, 0.5, wet) - snow * 0.25,
            // nasser Rasen: Ball "rutscht" flach weiter
            bounce_keep: lerp(0.74, 0.9, wet) - snow * 0.25,
            grip: 1.0 - wet * 0.18 - snow * 0.25,
            water,
        };
        if water > 0.002 {
            let k = clamp01(water / 0.03);
            s.roll_decel += 6.0 * k;
            s.roll_quad += 0.35 * k;
            s.restitution *= 1.0 - 0.85 * k;
            s.bounce_keep *= 1.0 - 0.6 * k;
            s.grip -= 0.15 * k;
        }
        s
    }

    /// Ausdauer-Multiplikator durch Temperatur
    pub fn heat_factor(&self) -> f32 {
        let t = self.cfg.temperature;
        if t > 24.0 {
            1.0 + (t - 24.0) * 0.035
        } else if t < 0.0 {
            1.0 + (-t) * 0.01
        } else {
            1.0
        }
    }

    /// Sichtweite (für CPU-Fehler bei Nebel/Starkregen)
    pub fn visibility(&self) -> f32 {
        match self.cfg.kind {
            WeatherKind::Fog => lerp(0.8, 0.45, self.cfg.intensity),
            WeatherKind::Rain | WeatherKind::Snow => lerp(1.0, 0.8, self.cfg.intensity),
            _ => 1.0,
        }
    }

    /// Ball wird nass/rutschig → schlechteres Fangen/Ballannahme
    pub fn ball_slickness(&self) -> f32 {
        let rain = if self.cfg.kind == WeatherKind::Rain {
            self.cfg.intensity
        } else {
            0.0
        };
        clamp01(self.wetness * 0.6 + rain * 0.4 + self.snow * 0.3)
    }
}
