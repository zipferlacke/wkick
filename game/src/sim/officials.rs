//! Schiedsrichter und Linienrichter wie in Gameplay Football (officials.cpp, refereecontroller.cpp):
//! Der Schiri bleibt per Kraftfeld in der Nähe des Geschehens (zum mittleren Ball der letzten 2 s
//! hingezogen, vom Ball und von den Spielern weggedrückt) und schaut zum Ball; die Linienrichter
//! laufen auf ihrer Seite die Abseitslinie ihrer Hälfte mit. Bei Gelb/Rot geht der Schiri zum
//! Spieler und zeigt die Karte (GF-Bewegung „special/000_showcard“).
use super::env::*;
use super::player::*;
use super::Match;
use glam::Vec2;

/// Index der Offiziellen in der Darstellung (Spieler 0…, Offizielle ab hier)
pub const OFFICIAL_BASE: usize = 1000;

#[derive(Clone, Debug)]
pub struct CardShow {
    pub offender: usize,
    pub color: &'static str,
    pub t: f32,
    pub started: bool,
    /// Karte als GF-Bewegung gezeigt
    pub shown_gf: bool,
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

    pub(crate) fn officials_init(&mut self) {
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
        self.card_show = Some(CardShow { offender, color, t: 0.0, started: false, shown_gf: false });
    }

    /// Offizielle anlegen; Karten-Anzeige: läuft, solange der Schiedsrichter sie zeigt
    /// (Bewegung und Karte macht der GF-RefereeController, sim/gfm/referee.rs)
    pub fn officials_step(&mut self, dt: f32) {
        if self.officials.is_empty() {
            if self.players.is_empty() {
                return;
            }
            self.officials_init();
        }
        let special = self.body.officials.first().and_then(|b| b.as_ref()).map(|h| h.current_function_type() == crate::gf::defines::FunctionType::Special).unwrap_or(false);
        let prepared = self.gfm.referee.buffer.prepare_ms <= self.body.time_ms;
        if let Some(c) = self.card_show.as_mut() {
            c.t += dt;
            if (c.shown_gf && !special) || c.t > 14.0 || (prepared && c.t > 1.0) {
                self.card_show = None;
            }
        }
    }
}
