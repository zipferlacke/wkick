//! Früher: eigene Auswahl von Bewegungen (Antritt, Drehung, Annahme, Schussbewegung) aus einer
//! vorverarbeiteten Liste. Das macht jetzt ausschließlich die GF-Bewegungsengine
//! (`crate::gf::humanoid`, angesteuert in sim/body.rs) – nach Tempo, Richtung, Fuß, Körper-
//! ausrichtung und Ballkontakt wie im Original. Hier bleiben nur die Einstiegspunkte, die das
//! Regelwerk aufruft.
use super::Match;

impl Match {
    /// Jedes Bild: alte Darstellungs-Bewegungen beenden (es gibt keine mehr)
    pub(crate) fn act_step(&mut self, _dt: f32) {
        for p in &mut self.players {
            p.act = None;
        }
    }

    pub(crate) fn show_step(&mut self, _dt: f32) {}

    /// Zweikampf/Grätsche/Stürzen zeigt die GF-Figur selbst (Interfere-, Sliding-, Trip-Befehl
    /// aus dem Spielerzustand, siehe sim/body.rs)
    pub(crate) fn show_act(&mut self, _i: usize, _cats: Vec<&'static str>, _trip: Option<&'static str>) {}

    /// Ballaktionen laufen über die GF-Figur, die Spielzüge sind nie gesperrt
    pub fn in_act(&self, _i: usize) -> bool {
        false
    }
}
