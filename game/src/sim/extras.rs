//! Personen auf dem Platz, die keine Spieler sind: Flitzer und Ordner.
//!
//! Ablauf Flitzer: springt an der Seitenlinie aufs Feld und läuft im Zickzack quer über den
//! Platz, schlägt Haken, wenn ein Ordner nah kommt. Zwei Ordner kommen kurz danach hinterher
//! (etwas schneller), stellen ihn, halten ihn an den Armen und führen ihn im Gehtempo zur
//! nächsten Seitenlinie ab. Das Spiel ruht so lange; die Spieler bleiben stehen, schauen zu
//! und weichen aus, wenn er auf sie zuläuft. Erst wenn alle drei vom Platz sind, geht es weiter.
use super::env::{HALF_L, HALF_W};
use super::util::*;
use super::Match;
use glam::Vec2;

#[derive(Clone, Debug)]
pub struct Extra {
    /// 0 = Flitzer, 1.. = Ordner
    pub role: u8,
    pub pos: Vec2,
    pub vel: Vec2,
    pub facing: f32,
    /// Zeit seit dem Auftauchen (Ordner starten mit Verzögerung: negative Zeit)
    pub t: f32,
    pub target: Vec2,
    pub caught: bool,
    /// vom Platz (verschwindet hinter der Bande)
    pub gone: bool,
}

const RUN: f32 = 6.3;
const STEWARD_RUN: f32 = 6.7;
const WALK: f32 = 2.0;

impl Match {
    /// Flitzer starten (Spiel ruht, bis er abgeführt ist)
    pub fn start_streaker(&mut self) {
        if self.hold > 0.0 || !self.extras.is_empty() {
            return;
        }
        let side = if self.rng.chance(0.5) { 1.0 } else { -1.0 };
        let sx = (self.rng.f32() - 0.5) * 50.0;
        let from = Vec2::new(sx, side * (HALF_W + 2.5));
        let to = Vec2::new(-sx * 0.6 + (self.rng.f32() - 0.5) * 20.0, -side * HALF_W * 0.25);
        self.extras.push(Extra { role: 0, pos: from, vel: Vec2::ZERO, facing: angle_of(to - from), t: 0.0, target: to, caught: false, gone: false });
        for k in 1..=2u8 {
            let off = Vec2::new((k as f32 - 1.5) * 8.0, side * 1.0);
            let p = from + off;
            self.extras.push(Extra { role: k, pos: p, vel: Vec2::ZERO, facing: angle_of(to - p), t: -1.6 - k as f32 * 0.3, target: to, caught: false, gone: false });
        }
        // Höchstdauer als Sicherheit – normal endet die Pause, wenn alle vom Platz sind
        self.interrupt("streaker", 60.0);
    }

    /// Ein Schritt während der Unterbrechung: Personen bewegen, Spieler reagieren.
    pub(crate) fn extras_step(&mut self, dt: f32) {
        if self.extras.is_empty() {
            return;
        }
        let streaker = self.extras.iter().position(|e| e.role == 0);
        let runner = streaker.map(|i| self.extras[i].pos);
        let caught = streaker.map(|i| self.extras[i].caught).unwrap_or(false);
        // nächster Ordner zum Flitzer
        let mut caught_now = false;
        let stewards: Vec<Vec2> = self.extras.iter().filter(|e| e.role > 0 && e.t > 0.0).map(|e| e.pos).collect();
        // Ausgang: nächste Seitenlinie vom Fangort
        let exit_y = runner.map(|r| if r.y >= 0.0 { HALF_W + 3.5 } else { -HALF_W - 3.5 }).unwrap_or(HALF_W + 3.5);
        for e in self.extras.iter_mut() {
            e.t += dt;
            let mut want = Vec2::ZERO;
            if e.t < 0.0 || e.gone {
                e.vel = Vec2::ZERO;
                continue;
            }
            if e.role == 0 {
                if e.caught {
                    let exit = Vec2::new(e.pos.x, exit_y);
                    let d = exit - e.pos;
                    want = if d.length() > 0.3 { d.normalize() * WALK } else { Vec2::ZERO };
                } else {
                    // Zickzack zum Ziel; kommt ein Ordner nah: Haken schlagen (weg von ihm)
                    let wig = Vec2::new(0.0, (e.t * 1.6).sin() * 0.5);
                    let mut d = e.target + wig - e.pos;
                    if d.length() < 2.0 {
                        e.target = Vec2::new((-e.target.x * 0.8).clamp(-HALF_L + 8.0, HALF_L - 8.0), -e.target.y.signum() * 14.0);
                        d = e.target - e.pos;
                    }
                    let mut dir = d.normalize_or_zero();
                    if let Some(s) = stewards.iter().min_by(|a, b| a.distance(e.pos).partial_cmp(&b.distance(e.pos)).unwrap()) {
                        let away = e.pos - *s;
                        if away.length() < 4.0 {
                            dir = (dir + away.normalize_or_zero() * 1.3).normalize_or_zero();
                        }
                    }
                    // nicht über die Linien hinaus
                    if e.pos.y.abs() > HALF_W - 2.0 && dir.y * e.pos.y > 0.0 {
                        dir.y = -dir.y;
                    }
                    want = dir * RUN;
                }
            } else if let Some(rp) = runner {
                if caught {
                    // links/rechts neben dem Flitzer, gemeinsam zur Seitenlinie
                    let side = if e.role == 1 { 1.0 } else { -1.0 };
                    let exit_dir = Vec2::new(0.0, exit_y.signum());
                    let spot = rp + Vec2::new(side * 0.55, 0.0) - exit_dir * 0.1;
                    let d = spot - e.pos;
                    want = if d.length() > 0.08 { d.normalize() * (d.length() * 4.0).min(STEWARD_RUN) } else { Vec2::ZERO };
                    if d.length() < 0.6 {
                        want += exit_dir * WALK;
                    }
                } else {
                    // vorausschauend abfangen
                    let lead = rp + (rp - e.pos).normalize_or_zero() * 0.0;
                    let d = lead - e.pos;
                    if d.length() < 1.0 {
                        caught_now = true;
                    }
                    want = d.normalize_or_zero() * STEWARD_RUN;
                }
            }
            // Beschleunigen/Bremsen wie ein Mensch
            let acc = 9.0 * dt;
            e.vel += (want - e.vel).clamp_length_max(acc);
            e.pos += e.vel * dt;
            if e.vel.length() > 0.4 {
                let t = angle_of(e.vel);
                e.facing = wrap_angle(e.facing + wrap_angle(t - e.facing).clamp(-8.0 * dt, 8.0 * dt));
            } else if let Some(rp) = runner {
                if e.role > 0 {
                    e.facing = angle_of(rp - e.pos);
                }
            }
            // hinter der Bande: weg
            if e.pos.y.abs() > HALF_W + 3.2 && (e.role == 0 || caught) {
                e.gone = true;
            }
        }
        if caught_now {
            for e in self.extras.iter_mut() {
                e.caught = true;
            }
            self.event(super::events::GameEvent::Message { text: "Die Ordner haben den Flitzer gestellt.".into() });
        }
        if self.extras.iter().all(|e| e.gone) {
            self.extras.clear();
            if self.hold_kind == Some("streaker") {
                self.end_interruption(false);
            }
        }
    }

    /// Spieler während einer Unterbrechung: stehen, schauen zum Geschehen, weichen aus.
    pub(crate) fn hold_players_step(&mut self, dt: f32) {
        self.show_step(dt);
        let focus = self.extras.iter().find(|e| e.role == 0).map(|e| e.pos);
        let movers: Vec<(Vec2, Vec2)> = self.extras.iter().filter(|e| !e.gone).map(|e| (e.pos, e.vel)).collect();
        for i in self.all_on_pitch() {
            let p = &mut self.players[i];
            let mut want = Vec2::ZERO;
            for (ep, ev) in &movers {
                let d = p.pos - *ep;
                // kommt jemand direkt auf mich zu: zur Seite gehen
                if d.length() < 3.5 && ev.length() > 2.0 && ev.normalize().dot(-d.normalize_or_zero()) > 0.6 {
                    let side = Vec2::new(-ev.y, ev.x).normalize_or_zero();
                    let s = if side.dot(d) >= 0.0 { side } else { -side };
                    want += s * 2.5;
                }
            }
            p.want_vel = want;
            p.sprint = false;
            if let Some(f) = focus {
                p.look = Some(angle_of(f - p.pos));
            }
        }
        let on = self.all_on_pitch();
        let Match { players, env, rng, .. } = self;
        for i in on {
            let _ = players[i].update(env, dt, 0.0, false, rng);
        }
        let _ = super::player::resolve_collisions(&mut self.players);
    }
}
