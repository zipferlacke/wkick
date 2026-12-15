//! Eingabegeräte (Tastatur/Controller, später Touch). Die Eingaben kommen als abstrakter
//! `Pad`-Zustand aus JavaScript; was sie im Spiel bewirken, entscheidet der GF-HumanController
//! (sim/gfm/human.rs).
use super::Match;
use glam::Vec2;

pub const B_PASS: usize = 0;
pub const B_SHOOT: usize = 1;
pub const B_LOB: usize = 2;
pub const B_THROUGH: usize = 3;
pub const B_SPRINT: usize = 4;
pub const B_SWITCH: usize = 5;
/// Zeit bis zur vollen Schuss-/Passkraft (s) – GF: Kraftanzeige füllt sich in 1 s, Aktion spätestens nach 0,5 s
pub const CHARGE_TIME: f32 = 1.0;
pub const B_FINESSE: usize = 6;
/// Trick-Taste = GF „Dribbeln“ (langsam, Ball nah; mit Sprint: Ball vorlegen)
pub const B_SKILL: usize = 7;
pub const N_BTN: usize = 8;

/// Eingabezustand eines Spielers. `presses` sind Zähler, die bei jedem
/// Drücken hochzählen – so geht im Netzwerk kein kurzer Tastendruck verloren.
#[derive(Clone, Debug, Default)]
pub struct Pad {
    pub mv: Vec2,
    pub held: u8,
    pub presses: [u8; N_BTN],
    /// rechter Stick: Richtung beim Zielen (0 = linker Stick)
    pub aim: Vec2,
}

impl Pad {
    pub fn is_held(&self, b: usize) -> bool {
        self.held & (1 << b) != 0
    }
    pub fn from_slice(v: &[f32]) -> Pad {
        let mut p = Pad::default();
        if v.len() >= 3 + N_BTN {
            p.mv = Vec2::new(v[0], v[1]);
            if p.mv.length() > 1.0 {
                p.mv = p.mv.normalize();
            }
            p.held = v[2] as u8;
            for b in 0..N_BTN {
                p.presses[b] = v[3 + b] as u8;
            }
            if v.len() >= 5 + N_BTN {
                p.aim = Vec2::new(v[3 + N_BTN], v[4 + N_BTN]);
                if p.aim.length() > 1.0 {
                    p.aim = p.aim.normalize();
                }
            }
        }
        p
    }
}

#[derive(Clone, Debug)]
pub struct HumanCtl {
    pub slot: u8,
    pub team: u8,
    pub active: Option<usize>,
    pub pad: Pad,
    /// GF-Tastenfunktionen dieses und des vorherigen 10-ms-Schritts (sim/gfm/human.rs)
    pub gf_held: u16,
    pub gf_prev: u16,
    pub gf_presses: [u8; N_BTN],
    /// Kraftanzeige (0..1), negativ = zuletzt gespielte Kraft (Anzeige klingt ab)
    pub charge: f32,
    pub charging: Option<usize>,
    remote_power: Option<f32>,
    /// Passhilfe: 0 = manuell, 1 = halb (GF-Standard), 2 = voll
    pub assist: u8,
    /// frühere Ball-Modi (GF kennt sie nicht; bleiben für Menü/Netzwerk erhalten)
    pub hold_ball: bool,
    pub leave_mode: bool,
}

impl HumanCtl {
    pub fn new(slot: u8, team: u8) -> Self {
        HumanCtl {
            slot,
            team,
            active: None,
            pad: Pad::default(),
            gf_held: 0,
            gf_prev: 0,
            gf_presses: [0; N_BTN],
            charge: 0.0,
            charging: None,
            remote_power: None,
            assist: 1,
            hold_ball: false,
            leave_mode: false,
        }
    }

    pub fn set_remote_power(&mut self, p: f32) {
        self.remote_power = Some(p);
    }

    /// Eingaben als verarbeitet markieren
    pub fn consume_input(&mut self) {
        self.gf_presses = self.pad.presses;
        self.charging = None;
    }

    /// lädt gerade auf (Pass/Schuss/Flanke/Steil)?
    pub fn charging_button(&self) -> Option<usize> {
        self.charging
    }

    pub fn charge_display(&self) -> f32 {
        if let Some(p) = self.remote_power {
            return p;
        }
        self.charge
    }
}

impl Match {
    pub fn set_pad(&mut self, slot: u8, pad: Pad) {
        let set_piece = matches!(self.phase, super::Phase::SetPiece { .. });
        let mut toggle = false;
        for c in &mut self.controllers {
            if c.slot == slot {
                // Standard: Dribbel-Taste wechselt die Kameraansicht (tief/hoch)
                toggle |= set_piece && pad.presses[B_SKILL] != c.pad.presses[B_SKILL];
                c.pad = pad.clone();
            }
        }
        if toggle {
            self.sp_view_alt = !self.sp_view_alt;
        }
    }

    /// Kraftanzeige aus dem GF-HumanController (gauge_ms)
    pub(crate) fn update_charge_display(&mut self, dt: f32) {
        for ci in 0..self.controllers.len() {
            let a = self.controllers[ci].active;
            let (mode, gauge, button) = match a.and_then(|p| self.gfm.pl.get(p)) {
                Some(p) => (p.hc.action_mode, p.hc.gauge_ms, p.hc.action_button),
                None => (0, 0, 0),
            };
            let c = &mut self.controllers[ci];
            if mode == 2 {
                c.charging = Some(match button {
                    super::gfm::human::H_SHORT => B_PASS,
                    super::gfm::human::H_SHOT => B_SHOOT,
                    super::gfm::human::H_HIGH => B_LOB,
                    _ => B_THROUGH,
                });
                c.charge = (gauge as f32 / 1000.0).clamp(0.0, 1.0);
            } else {
                if c.charging.is_some() {
                    c.charge = -c.charge.abs();
                }
                c.charging = None;
                if c.charge < 0.0 {
                    c.charge = (c.charge + dt * 0.8).min(0.0);
                }
            }
        }
    }
}

/// Drehen bei Standards: Die Kamera steht dann hinter dem Spieler, also lenken links/rechts
/// (A/D bzw. Stick seitlich) relativ – solange gehalten wird, dreht er sich weiter.
pub fn turn_relative(facing: &mut f32, pad: &Pad, rate: f32, dt: f32) {
    let x = if pad.aim.length() > 0.35 { pad.aim.x } else { pad.mv.x };
    if x.abs() > 0.15 {
        *facing = crate::sim::util::wrap_angle(*facing - x.clamp(-1.0, 1.0) * rate * dt);
    }
}

/// Blickrichtung gleichmäßig zur Wunschrichtung drehen (höchstens `step` rad).
pub fn turn_towards(facing: &mut f32, want: f32, step: f32) {
    let mut d = want - *facing;
    while d > std::f32::consts::PI {
        d -= std::f32::consts::TAU;
    }
    while d < -std::f32::consts::PI {
        d += std::f32::consts::TAU;
    }
    *facing += d.clamp(-step, step);
}
