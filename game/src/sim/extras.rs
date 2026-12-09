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
    /// Höhe (Flitzer: steht in der ersten Reihe, springt über die Bande)
    pub z: f32,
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
/// Bande und erste Reihe (Abstand zur Seitenlinie) – wie im Stadionmodell
const BOARD: f32 = 4.5;
const STAND_Z: f32 = 0.45;

impl Match {
    /// Flitzer starten (Spiel ruht, bis er abgeführt ist)
    pub fn start_streaker(&mut self) {
        if self.hold > 0.0 || !self.extras.is_empty() {
            return;
        }
        let side = if self.rng.chance(0.5) { 1.0 } else { -1.0 };
        let sx = (self.rng.f32() - 0.5) * 50.0;
        // kommt aus der ersten Reihe der Tribüne, springt über die Bande
        let from = Vec2::new(sx, side * (HALF_W + 7.0));
        let to = Vec2::new(-sx * 0.6 + (self.rng.f32() - 0.5) * 20.0, -side * HALF_W * 0.25);
        self.extras.push(Extra { role: 0, pos: from, z: STAND_Z, vel: Vec2::ZERO, facing: angle_of(to - from), t: 0.0, target: to, caught: false, gone: false });
        // Ordner stehen hinter der Bande Richtung Feld (mit dem Rücken zum Spiel) und laufen los
        for k in 1..=2u8 {
            let p = Vec2::new(sx + (k as f32 - 1.5) * 18.0, side * (HALF_W + 3.0));
            self.extras.push(Extra { role: k, pos: p, z: 0.0, vel: Vec2::ZERO, facing: angle_of(Vec2::new(0.0, side)), t: -1.2 - k as f32 * 0.4, target: to, caught: false, gone: false });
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
                    if e.pos.y.abs() > HALF_W - 2.0 && e.t < 6.0 {
                        // erst gerade über Bande und Linie aufs Feld
                        d = Vec2::new(d.x * 0.15, -e.pos.y.signum() * 6.0);
                    }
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
            // Flitzer über die Bande: auf der Tribünenkante stehen, hochspringen, im Feld landen
            if e.role == 0 && !e.caught {
                let off = e.pos.y.abs() - HALF_W;
                if off > BOARD - 1.0 {
                    want = want.clamp_length_max(3.6);
                    if off > BOARD + 0.9 {
                        e.z = STAND_Z;
                    } else {
                        let u = (off - (BOARD - 1.0)) / 1.9; // 0 = Landung, 1 = Absprung
                        e.z = (u * STAND_Z) + (u * (1.0 - u) * 4.0) * 0.9;
                    }
                } else {
                    e.z = 0.0;
                }
            } else if e.role == 0 {
                e.z = 0.0;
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
            if e.pos.y.abs() > HALF_W + 3.2 && caught {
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

    /// Spieler während einer Unterbrechung: Sie gehen in kleinen Gruppen zusammen und reden,
    /// manche holen sich an der Seitenlinie etwas zu trinken, Torhüter gehen zu ihrer Flasche am
    /// Tor. Wer in der Nähe des Flitzers ist, schaut zu und weicht aus.
    pub(crate) fn hold_players_step(&mut self, dt: f32) {
        self.show_step(dt);
        let focus = self.extras.iter().find(|e| e.role == 0 && !e.gone).map(|e| e.pos);
        let movers: Vec<(Vec2, Vec2)> = self.extras.iter().filter(|e| !e.gone).map(|e| (e.pos, e.vel)).collect();
        let on = self.all_on_pitch();
        // Pläne verteilen (einmal je Unterbrechung)
        if on.iter().any(|&i| self.players[i].hold_plan == 0) {
            for team in 0..2u8 {
                let mut free: Vec<usize> = on.iter().copied().filter(|&i| self.players[i].team == team && self.players[i].hold_plan == 0).collect();
                // Torhüter: zum eigenen Tor (Trinkflasche im Netz)
                for &i in &free {
                    if self.players[i].is_gk {
                        let g = self.own_goal(team);
                        let p = &mut self.players[i];
                        p.hold_plan = 3;
                        p.hold_spot = g + Vec2::new(-g.x.signum() * 0.8, if p.pos.y >= 0.0 { 3.0 } else { -3.0 });
                    }
                }
                free.retain(|&i| self.players[i].hold_plan == 0);
                // ein, zwei holen sich was zu trinken (nächste Seitenlinie)
                let n_drink = 1 + (self.rng.f32() * 2.0) as usize;
                free.sort_by(|&a, &b| {
                    let da = HALF_W - self.players[a].pos.y.abs();
                    let db = HALF_W - self.players[b].pos.y.abs();
                    da.partial_cmp(&db).unwrap()
                });
                for &i in free.iter().take(n_drink) {
                    let p = &mut self.players[i];
                    p.hold_plan = 2;
                    p.hold_spot = Vec2::new(p.pos.x, p.pos.y.signum() * (HALF_W + 0.8));
                    p.hold_t = 0.0;
                }
                free.retain(|&i| self.players[i].hold_plan == 0);
                // der Rest: Gruppen von 2–4 mit den nächsten Mitspielern
                while let Some(&first) = free.first() {
                    let fp = self.players[first].pos;
                    let mut group: Vec<usize> = free.clone();
                    group.sort_by(|&a, &b| self.players[a].pos.distance(fp).partial_cmp(&self.players[b].pos.distance(fp)).unwrap());
                    let size = 2 + (self.rng.f32() * 3.0) as usize;
                    group.retain(|&j| self.players[j].pos.distance(fp) < 16.0);
                    group.truncate(size.max(1));
                    let c = group.iter().map(|&j| self.players[j].pos).fold(Vec2::ZERO, |a, b| a + b) / group.len() as f32;
                    let n = group.len() as f32;
                    for (k, &j) in group.iter().enumerate() {
                        // im Kreis um die Mitte, etwa 0,8–1,1 m Abstand
                        let a = k as f32 / n * std::f32::consts::TAU + self.rng.range(-0.3, 0.3);
                        let r = if n < 2.5 { 0.6 } else { 0.95 };
                        let p = &mut self.players[j];
                        p.hold_plan = 1;
                        p.hold_spot = c + Vec2::new(a.cos(), a.sin()) * r;
                    }
                    free.retain(|j| !group.contains(j));
                }
            }
        }
        for &i in &on {
            let p = &mut self.players[i];
            let target = p.hold_spot;
            if p.hold_plan == 2 {
                // trinken: an der Linie kurz stehen, dann zurück zu den anderen
                if p.pos.distance(target) < 0.6 {
                    p.hold_t += dt;
                    if p.hold_t > 6.0 {
                        p.hold_plan = 1;
                        p.hold_spot = Vec2::new(p.pos.x * 0.95, p.pos.y.signum() * (HALF_W - 6.0));
                    }
                }
            }
            // wer im Weg des Flitzers/der Ordner ist, geht zur Seite
            let mut dodge = Vec2::ZERO;
            for (ep, ev) in &movers {
                let d = p.pos - *ep;
                if d.length() < 3.5 && ev.length() > 2.0 && ev.normalize().dot(-d.normalize_or_zero()) > 0.6 {
                    let side = Vec2::new(-ev.y, ev.x).normalize_or_zero();
                    dodge += if side.dot(d) >= 0.0 { side } else { -side } * 2.5;
                }
            }
            let to = target - p.pos;
            // angekommen: ab jetzt nur noch kleine Schritte um den Platz (siehe Player::update)
            if to.length() < 0.4 {
                p.hold_t = p.hold_t.max(0.0) + 0.0001;
            }
            let arrived = p.hold_t > 0.0 && p.hold_plan == 1;
            let walk = if to.length() > 0.3 && !(arrived && to.length() < 2.0) {
                to.normalize() * (to.length() * 1.2).min(1.5)
            } else {
                Vec2::ZERO
            };
            p.want_vel = walk + dodge;
            p.sprint = false;
            // Blick: zum Flitzer, wenn er nah ist; sonst in die Gruppe (reden)
            let near_focus = focus.filter(|f| f.distance(p.pos) < 18.0);
            if let Some(f) = near_focus {
                p.look = Some(angle_of(f - p.pos));
            }
        }
        // in der Gruppe: zueinander schauen (Mitte aus den Plätzen der Gruppe)
        for &i in &on {
            if self.players[i].hold_plan != 1 || focus.map(|f| f.distance(self.players[i].pos) < 18.0).unwrap_or(false) {
                continue;
            }
            let me = self.players[i].hold_spot;
            let mates: Vec<Vec2> = on.iter().filter(|&&j| j != i && self.players[j].hold_plan == 1 && self.players[j].hold_spot.distance(me) < 2.5).map(|&j| self.players[j].hold_spot).collect();
            if !mates.is_empty() {
                let c = mates.iter().fold(Vec2::ZERO, |a, b| a + *b) / mates.len() as f32;
                self.players[i].look = Some(angle_of(c - self.players[i].pos));
            }
        }
        let Match { players, env, rng, .. } = self;
        for i in on {
            let _ = players[i].update(env, dt, 0.0, false, rng);
        }
        let _ = super::player::resolve_collisions(&mut self.players);
    }
}
