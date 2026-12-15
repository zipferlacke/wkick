//! Ballkontakte – der Ball hat IMMER seine eigene Physik. Spieler beeinflussen
//! ihn nur, wenn er in Reichweite von Fuß, Körper oder Kopf ist:
//! Dribbling = einzelne Ballkontakte, Annahme = Ball abfedern, Schuss/Pass =
//! beim nächsten Kontakt ausgeführt (Trefferhöhe bestimmt Volley, Dropkick,
//! Schienbein …). Ballbesitz ist nur eine Auswertung ("wer hat ihn zuletzt
//! berührt und ist noch dran"), keine Anziehung.
use super::env::*;
use super::events::GameEvent;
use super::kick::*;
use super::player::*;
use super::util::*;
use super::Match;

/// Reichweite des Fußes (Abstand Ballmitte ↔ Fußpunkt)
pub const FOOT_REACH: f32 = 0.5;

impl Match {
    pub(crate) fn ball_step(&mut self, dt: f32) {
        if self.ball.held {
            if let Some(k) = self.ball.last_touch {
                let p = &self.players[k];
                let hand = p.pos + p.facing_dir() * 0.35;
                self.ball.pos = Vec3::new(hand.x, hand.y, 1.0);
                self.ball.vel = Vec3::ZERO;
            }
            self.ball.owner = None;
            self.gk_hold_t += dt;
            return;
        }
        self.close_control(dt);
        self.ball_physics(dt);
        self.body_blocks();
        self.touches();
        self.update_control(dt);
    }

    /// Ballführung: Wer den Ball am Fuß hat und ihn spielen will (Dribbeln/Annehmen), hält ihn
    /// zwischen den Kontakten in Reichweite – je besser die Technik und je weniger Druck,
    /// desto enger. Fliegt der Ball durch einen schlechten Kontakt zu weit weg, ist er frei.
    fn close_control(&mut self, dt: f32) {
        let Some(i) = self.ball.owner else { return };
        if self.in_act(i) {
            return;
        }
        let p = &self.players[i];
        if !matches!(p.state, PState::Normal) || self.ball.pos.z > 0.3 || self.pass_from.is_some() {
            return;
        }
        let (dir, ahead) = match p.intent {
            Intent::Dribble(d, push) => {
                let sp = p.vel.length();
                (d, (0.42 + push * 0.3 + sp * 0.025).min(0.8))
            }
            Intent::Trap => (p.facing_dir(), 0.4),
            _ => return,
        };
        let b = self.ball.xy();
        // Richtungswechsel: sofort nachkorrigieren statt bis zum nächsten Kontakt zu warten
        let bv = self.ball.vel.truncate();
        if bv.length() > 1.0 && bv.normalize().dot(dir) < 0.7 && self.players[i].touch_cd > 0.06 {
            self.players[i].touch_cd = 0.06;
        }
        let p = &self.players[i];
        let target = p.pos + dir * ahead;
        let off = target - b;
        if off.length() > 1.8 {
            return; // zu weit weg – muss erst wieder erlaufen werden
        }
        let tech = p.sk.dribbling * 0.6 + p.sk.control * 0.4;
        let press = self.pressure_on(i);
        let k = (5.0 + tech * 7.0) * (1.0 - press * 0.45) * (1.0 - self.env.ball_slickness() * 0.3);
        // gewünschte Ballgeschwindigkeit: mit dem Spieler mit, Abstand ausgleichen
        let corr = (off * 4.0).clamp_length_max(4.0);
        let want = p.vel + corr;
        let v = self.ball.vel.truncate();
        let nv = v.lerp(want, 1.0 - (-k * dt).exp());
        self.ball.vel = Vec3::new(nv.x, nv.y, self.ball.vel.z);
        self.ball.spin.z *= 0.8;
    }

    /// "Am Ball" = letzter Berührer, noch in der Nähe und Ball nicht davon.
    fn update_control(&mut self, dt: f32) {
        let prev = self.ball.owner;
        self.ball.owner = None;
        if let Some(i) = self.ball.last_touch {
            let p = &self.players[i];
            let d = p.pos.distance(self.ball.xy());
            let rel = (self.ball.vel.truncate() - p.vel).length();
            let ok_state = matches!(
                p.state,
                PState::Normal | PState::Kicking { .. } | PState::Jump { .. }
            );
            if p.on_pitch
                && ok_state
                && d < 2.4
                // nah am Fuß bleibt der Ball auch bei Richtungswechsel unter Kontrolle
                && (rel < 5.0 || (d < 1.3 && rel < 9.0))
                && self.ball.pos.z < 1.0
                && self.pass_from.is_none()
            {
                self.ball.owner = Some(i);
            }
        }
        if self.ball.owner.is_some() {
            self.loose_t = 0.0;
        } else {
            self.loose_t += dt;
        }
        // neuer Ballbesitzer: KI denkt kurz nach, Mensch übernimmt Spieler
        if let Some(o) = self.ball.owner {
            if prev != Some(o) {
                self.ai_timers[o] = self.rng.range(0.45, 1.0) * (1.0 - self.pressure_on(o) * 0.6);
                let team = self.players[o].team;
                // auch der Torwart mit Ball am Fuß (Rückpass) wird vom Menschen gespielt
                {
                    for c in &mut self.controllers {
                        if c.team == team {
                            c.active = Some(o);
                        }
                    }
                }
            }
        }
    }

    /// Ball prallt an Körpern ab (geblockte Schüsse, angeschossene Spieler).
    fn body_blocks(&mut self) {
        let b = self.ball.pos;
        let v = self.ball.vel;
        if v.length() < 3.0 {
            return;
        }
        for i in self.all_on_pitch() {
            let p = &self.players[i];
            if p.touch_cd > 0.0 || matches!(p.state, PState::Fallen { .. }) || self.ball.owner == Some(i) {
                continue;
            }
            let lying = matches!(p.state, PState::Slide { .. } | PState::Dive { .. });
            let top = if lying { 0.5 } else { p.height };
            if b.z > top + 0.05 {
                continue;
            }
            let d = p.pos.distance(b.truncate());
            let r = if lying { 0.55 } else { 0.28 };
            if d < r + BALL_R {
                // Ball kommt auf den Körper zu?
                let n = (b.truncate() - p.pos).normalize_or(-v.truncate().normalize_or_zero());
                let vn = (v.truncate() - p.vel).dot(n);
                if vn < 0.0 {
                    // Spieler mit Absicht am Ball → normale Ballberührung entscheidet
                    if p.foot_point().distance(b.truncate()) < FOOT_REACH && b.z < 0.9 {
                        continue;
                    }
                    let soft = 0.35 + self.rng.f32() * 0.2;
                    let nv = v.truncate() - n * vn * (1.0 + soft);
                    let nv = rotate(nv, self.rng.range(-0.25, 0.25)) * 0.55;
                    self.ball.vel = Vec3::new(
                        nv.x + p.vel.x * 0.5,
                        nv.y + p.vel.y * 0.5,
                        v.z * 0.5 + self.rng.range(0.0, 1.5),
                    );
                    self.ball.pos = Vec3::new(
                        p.pos.x + n.x * (r + BALL_R + 0.01),
                        p.pos.y + n.y * (r + BALL_R + 0.01),
                        b.z.max(BALL_R),
                    );
                    self.players[i].touch_cd = 0.12;
                    self.touch_by(i);
                    self.event(GameEvent::Bounce {
                        v: v.length() * 0.5,
                    });
                    return;
                }
            }
        }
    }

    /// Alle Spieler prüfen, die den Ball gerade berühren können.
    fn touches(&mut self) {
        let bp = self.ball.pos;
        let bxy = bp.truncate();
        let mut cands: Vec<(usize, f32)> = vec![];
        for i in self.all_on_pitch() {
            // gesteuerte Bewegung: Ballkontakt macht act_step im Trefferbild
            if self.in_act(i) {
                continue;
            }
            if self.gf_handles_touch(i) {
                continue;
            }
            let p = &self.players[i];
            // Ballführender mit vorgemerkter Aktion: sofort ausführen, nicht auf den nächsten Kontakt warten
            let owner_act = self.ball.owner == Some(i) && p.pending.is_some();
            if (p.touch_cd > 0.0 && !owner_act)
                || matches!(p.state, PState::Fallen { .. } | PState::Celebrate { .. })
            {
                continue;
            }
            // Spieler will den Ball nicht (und hat keine Aktion vorgemerkt) → läuft vorbei
            if p.intent == Intent::Leave && p.pending.is_none() && matches!(p.state, PState::Normal) {
                continue;
            }
            let foot = p.foot_point();
            let df = foot.distance(bxy);
            let d = p.pos.distance(bxy);
            let in_box = p.is_gk && self.in_own_box(i, bxy);
            match p.state {
                PState::Slide { dir, .. } => {
                    if bp.z < 0.6 && (p.pos + dir * 0.7).distance(bxy) < 0.75 {
                        cands.push((i, d));
                    }
                }
                PState::Tackle { t } if t > 0.15 => {
                    // ausgestrecktes Bein
                    if bp.z < 0.6 && (p.pos + p.facing_dir() * 0.75).distance(bxy) < 0.65 {
                        cands.push((i, d));
                    }
                }
                PState::Dive { .. } if in_box => {
                    let hands = Vec3::new(p.pos.x, p.pos.y, p.z.max(0.4));
                    if hands.distance(bp) < 1.25 {
                        cands.push((i, -1.0));
                    }
                }
                _ => {
                    if in_box && bp.z < 2.6 && d < 1.0 {
                        cands.push((i, d - 0.5));
                    } else if bp.z < 0.95 && (df < FOOT_REACH || (owner_act && d < 1.4)) {
                        cands.push((i, df));
                    } else if bp.z >= 0.95 && bp.z < p.height + 0.5 && d < 0.75 {
                        cands.push((i, d + 0.1));
                    }
                }
            }
        }
        if cands.is_empty() {
            return;
        }
        cands.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap());
        let mut winner = cands[0].0;
        // 50:50 – beide Teams dran: Stärke, Technik, Zufall
        if cands.len() > 1 {
            let a = cands[0].0;
            if let Some(&(b, db)) = cands
                .iter()
                .find(|c| self.players[c.0].team != self.players[a].team)
            {
                if db - cands[0].1 < 0.25 {
                    let air = bp.z > 0.95;
                    let s = |p: &Player| {
                        if air {
                            p.sk.heading + p.height - 1.8 + p.sk.strength * 0.3
                        } else {
                            p.sk.strength * 0.5 + p.sk.control * 0.5
                        }
                    };
                    let (sa, sb) = (s(&self.players[a]), s(&self.players[b]));
                    if self.rng.f32() * (sa + sb + 0.2) > sa + 0.1 {
                        winner = b;
                    }
                }
            }
        }
        self.contact(winner);
    }

    pub(crate) fn contact(&mut self, i: usize) {
        let bp = self.ball.pos;
        if self.check_offside_touch(i) {
            return;
        }
        let p = self.players[i].clone();
        if p.is_gk && self.in_own_box(i, bp.truncate()) && bp.z > 0.2
            || (p.is_gk && self.in_own_box(i, bp.truncate()) && self.ball.vel.length() > 5.0)
        {
            self.keeper_contact(i);
            return;
        }
        // Grätsche / Tackling: Ball wird weggespitzelt
        if let PState::Slide { dir, .. } = p.state {
            // Ball wird weggespitzelt: flach, ein paar Meter in Rutschrichtung
            let sp = p.vel.length();
            let side = Vec2::new(-dir.y, dir.x) * self.rng.range(-1.2, 1.2);
            let v = dir * ((sp * 0.5).min(4.0) + 1.5) + side;
            self.ball.vel = Vec3::new(v.x, v.y, self.rng.range(0.0, 0.4));
            self.touch_by(i);
            self.players[i].touch_cd = 0.6;
            self.slide_won.push(i);
            return;
        }
        if let PState::Tackle { .. } = p.state {
            let good = self.rng.chance(0.35 + p.sk.tackling * 0.5);
            if good {
                // Ball sauber erobert: vor die eigenen Füße
                self.trap(i, 0.6);
            } else {
                // nur angestochert: Ball springt ein Stück weg (flach)
                let v =
                    rotate(p.facing_dir(), self.rng.range(-1.2, 1.2)) * self.rng.range(2.0, 4.0);
                self.ball.vel = Vec3::new(v.x, v.y, self.rng.range(0.0, 0.2));
                self.touch_by(i);
            }
            self.players[i].state = PState::Tackle { t: 0.1 };
            self.players[i].touch_cd = 0.2;
            return;
        }
        // vorgemerkter Schuss/Pass?
        if let Some((req, _)) = self.players[i].pending.take() {
            if bp.z < 1.5 {
                self.kick(i, req);
                return;
            }
            // zu hoch für den Fuß → Kopfball mit der Absicht
            self.header(i, Some(req));
            return;
        }
        if bp.z > 1.45 {
            self.header(i, None);
            return;
        }
        match p.intent {
            Intent::Dribble(dir, push) => self.dribble_touch(i, dir, push),
            Intent::DragBack(st) => self.drag_back(i, st),
            Intent::Juggle => self.juggle(i),
            Intent::Clear => {
                let own = self.own_goal(p.team);
                let away = (p.pos - own).normalize_or_zero();
                let mut req = KickReq::new(KickKind::Clear, p.pos + away * 35.0);
                req.power = 0.8;
                self.kick(i, req);
            }
            Intent::Trap | Intent::Leave => self.trap(i, 1.0),
        }
    }

    /// Die GF-Figur führt den nächsten Ballkontakt selbst aus (Trefferbild ihrer Bewegung): eine
    /// vorgemerkte Aktion, eine laufende Ballbewegung, das Dribbeln des Ballführenden und die
    /// Annahme des angespielten Spielers. Kommt die Figur nicht zum Zug (keine Bewegung passt),
    /// greifen nach kurzer Zeit wieder die normalen Ballkontakte.
    fn gf_handles_touch(&self, i: usize) -> bool {
        let p = &self.players[i];
        if p.pose.is_none() || !matches!(p.state, PState::Normal | PState::Kicking { .. }) {
            return false;
        }
        if self.body.touch_pending(i) {
            return true;
        }
        let since = self.body.time_ms - self.body.gf_touch_ms.get(i).copied().unwrap_or(-100_000);
        if let Some((_, ttl)) = p.pending {
            return ttl > 0.3;
        }
        let owner = self.ball.owner == Some(i);
        if owner && since < 900 {
            return true;
        }
        // angespielter Spieler: Annahme über die Figur, solange der Ball nicht durch die Beine geht
        if self.gf.designated == Some(i) && !owner && self.ball.vel.truncate().length() >= 2.0 {
            return p.pos.distance(self.ball.xy()) > 0.35;
        }
        false
    }

    pub fn touch_by(&mut self, i: usize) {
        self.body_note_touch(i);
        let team = self.players[i].team;
        self.ball.last_touch = Some(i);
        self.ball.last_touch_team = team;
        if let Some(from) = self.pass_from.take() {
            let ft = self.players[from].team as usize;
            if self.players[from].team == team && from != i {
                self.teams[ft].stats.passes_ok += 1;
            }
        }
        self.pass_target = None;
        if self.offside_team.is_some() && self.offside_team != Some(team) {
            self.offside_marks.clear();
            self.offside_team = None;
        }
    }

    /// Qualität einer Ballberührung: hängt von Technik, Ballhöhe,
    /// Geschwindigkeit, Platz und Müdigkeit ab.
    fn touch_quality(&self, i: usize) -> (f32, f32) {
        let p = &self.players[i];
        let rel = (self.ball.vel.truncate() - p.vel).length() + self.ball.vel.z.abs() * 0.6;
        let slick = self.env.ball_slickness();
        let thr = (7.0 + p.sk.control * 15.0) * (1.0 - slick * 0.2) * p.fatigue_factor();
        (rel, thr)
    }

    /// Ball annehmen: Ball wird abgefedert und bleibt (mehr oder weniger) beim Spieler.
    pub fn trap(&mut self, i: usize, cushion: f32) {
        let p = self.players[i].clone();
        let (rel, thr) = self.touch_quality(i);
        let bz = self.ball.pos.z;
        if rel > thr {
            // zu scharf: Ball springt vom Fuß/Körper
            self.deflect(i, 0.5);
            return;
        }
        let q = rel / thr; // 0 = leicht, 1 = grenzwertig
        let err =
            (0.1 + (1.0 - p.sk.control) * 0.35 + q * 0.6) * (1.0 + self.env.ball_slickness() * 0.4);
        let incoming = self.ball.vel.truncate() - p.vel;
        let residual = incoming * (0.06 + q * 0.25) / cushion.max(0.3);
        let jitter = rotate(Vec2::X, self.rng.range(-3.14, 3.14)) * self.rng.f32() * err * 1.5;
        let v = p.vel * 0.95 + residual + jitter;
        // hoher Ball: Brust/Oberschenkel lässt ihn nach unten fallen
        let vz = if bz > 0.3 { -0.5 - self.rng.f32() } else { 0.0 };
        self.ball.vel = Vec3::new(v.x, v.y, vz);
        if bz < 0.3 {
            self.ball.spin = Vec3::ZERO;
        }
        self.players[i].touch_cd = 0.12;
        self.touch_by(i);
    }

    /// Ball beim Dribbeln antippen. `push` 0 = eng am Fuß, 1 = weit vorlegen (Sprint).
    /// Die Ballführung (close_control) hält ihn dazwischen in Reichweite; der Kontakt gibt
    /// den sichtbaren Rhythmus und – bei Druck/schlechter Technik – Ungenauigkeit.
    pub fn dribble_touch(&mut self, i: usize, dir: Vec2, push: f32) {
        let p = self.players[i].clone();
        let (rel, thr) = self.touch_quality(i);
        if rel > thr * 1.25 {
            self.deflect(i, 0.5);
            return;
        }
        let tech = p.sk.dribbling * 0.7 + p.sk.control * 0.3;
        // tatsächliches Tempo + was er bis zum nächsten Kontakt noch beschleunigt
        let cur = p.vel.dot(dir).max(0.0);
        let run = cur + (p.want_vel.length() - cur).clamp(0.0, 1.6);
        let pulse = 0.9 + push * 1.6;
        let mut v = dir * (run + pulse);
        let err = (0.015 + (1.0 - tech) * 0.06 + push * 0.04)
            * (1.0 + self.env.ball_slickness() * 0.6)
            * (1.0 + self.pressure_on(i) * 1.5);
        v = rotate(v, self.rng.normal() * err) * (1.0 + self.rng.normal() * err);
        self.ball.vel = Vec3::new(v.x, v.y, if self.ball.pos.z > 0.25 { -0.5 } else { 0.0 });
        self.ball.spin = Vec3::new(-v.y / BALL_R, v.x / BALL_R, 0.0);
        self.players[i].touch_cd = 0.26 + push * 0.12;
        self.touch_by(i);
    }

    /// Ball mit der Sohle zurückziehen
    fn drag_back(&mut self, i: usize, strength: f32) {
        let p = self.players[i].clone();
        let back = -p.facing_dir();
        let tech = p.sk.dribbling * 0.6 + p.sk.agility * 0.4;
        let d = rotate(back, self.rng.normal() * (0.08 + (1.0 - tech) * 0.3));
        let v = p.vel * 0.3 + d * (0.9 + 2.8 * strength.clamp(0.0, 1.0) + self.rng.f32() * 0.4);
        self.ball.vel = Vec3::new(v.x, v.y, 0.0);
        self.players[i].touch_cd = 0.25;
        self.players[i].facing = angle_of(back);
        self.touch_by(i);
    }

    /// Ball hochhalten / anlupfen
    fn juggle(&mut self, i: usize) {
        let p = self.players[i].clone();
        let tech = p.sk.control * 0.6 + p.sk.dribbling * 0.4;
        let slick = self.env.ball_slickness();
        let err = (0.15 + (1.0 - tech) * 0.9) * (1.0 + slick);
        let toward = (p.foot_point() - self.ball.xy()) * 1.2;
        let rnd = rotate(Vec2::X, self.rng.range(-3.14, 3.14)) * self.rng.f32() * err;
        let h = p.vel + toward + rnd;
        let vz = 2.6 + self.rng.f32() * 0.8;
        self.ball.vel = Vec3::new(h.x, h.y, vz);
        self.ball.spin = Vec3::new(self.rng.normal(), self.rng.normal(), 0.0) * 3.0;
        self.players[i].touch_cd = 0.18;
        self.touch_by(i);
    }

    pub fn deflect(&mut self, i: usize, keep: f32) {
        let p = &self.players[i];
        let n = (self.ball.xy() - p.pos).normalize_or(p.facing_dir());
        let v = self.ball.vel.truncate() - p.vel;
        let vn = v.dot(n);
        let refl = if vn < 0.0 { v - n * vn * 1.6 } else { v };
        let rnd = rotate(refl, self.rng.range(-0.6, 0.6)) * keep + p.vel * 0.5;
        self.ball.vel = Vec3::new(
            rnd.x,
            rnd.y,
            self.ball.vel.z.abs() * 0.3 + self.rng.range(0.0, 1.2),
        );
        self.players[i].touch_cd = 0.2;
        self.touch_by(i);
    }

    /// Ball "in Besitz nehmen" für Sonderfälle (Standards): Ball liegt vor dem Fuß.
    pub fn take_possession(&mut self, i: usize) {
        let p = &self.players[i];
        let f = p.foot_point();
        self.ball.pos = Vec3::new(f.x, f.y, BALL_R);
        self.ball.vel = Vec3::new(p.vel.x, p.vel.y, 0.0);
        self.touch_by(i);
        self.ball.owner = Some(i);
    }

    /// Schuss/Pass ausführen, wenn der Ball in Reichweite ist – sonst vormerken.
    pub fn act(&mut self, i: usize, req: KickReq) {
        // Schussbewegung der GF-Figur läuft schon: nichts Neues
        if self.body.touch_pending(i) && self.players[i].pending.is_some() {
            return;
        }
        // GF-Figur: Pass/Schuss vormerken – die Figur wählt eine Bewegung, deren Trefferbild den
        // Ball trifft, und führt den Kontakt dort aus (sim/body.rs). Nur wenn der Ball gerade
        // nicht zu erreichen ist, entscheidet die Zeit (Rückfall in touches()).
        let open_play = matches!(self.phase, super::Phase::Play) && req.kind != KickKind::Throw;
        if self.players[i].pose.is_some() && !self.ball.held && open_play {
            self.players[i].pending = Some((req, 0.9));
            return;
        }
        let p = &self.players[i];
        let owner = self.ball.owner == Some(i);
        let in_reach = (p.foot_point().distance(self.ball.xy()) < FOOT_REACH + 0.1
            || (owner && p.pos.distance(self.ball.xy()) < 1.4))
            && self.ball.pos.z < 1.4
            && (p.touch_cd <= 0.0 || owner);
        if in_reach && !self.ball.held {
            self.kick(i, req);
        } else {
            self.players[i].pending = Some((req, 0.9));
        }
    }

    pub(crate) fn header(&mut self, i: usize, intent: Option<KickReq>) {
        let team = self.players[i].team;
        let p = self.players[i].clone();
        self.players[i].state = PState::Jump { t: 0.45 };
        self.players[i].z = (self.ball.pos.z - p.height).max(0.0);
        self.touch_by(i);
        self.players[i].touch_cd = 0.4;
        let goal = self.goal_pos(team);
        let own = self.own_goal(team);
        let d_goal = p.pos.distance(goal);
        let incoming = self.ball.vel.length();
        let (target, power, is_shot) = match intent {
            Some(r) if r.kind == KickKind::Shot => (r.target, 0.8, true),
            Some(r) => (r.target, 0.55, false),
            None if d_goal < 17.0 => {
                let k = self
                    .keeper(1 - team)
                    .map(|k| self.players[k].pos.y)
                    .unwrap_or(0.0);
                let ty = if k > 0.0 {
                    -GOAL_HALF_W + 0.8
                } else {
                    GOAL_HALF_W - 0.8
                };
                (Vec2::new(goal.x, ty), 0.75, true)
            }
            None if p.pos.distance(own) < 30.0 => {
                let away = (p.pos - own).normalize_or_zero();
                (p.pos + away * 25.0, 0.9, false)
            }
            None => {
                let fwd = Vec2::new(self.teams[team as usize].dir, 0.0);
                (p.pos + fwd * 15.0, 0.55, false)
            }
        };
        let dir = (target - p.pos).normalize_or(p.facing_dir());
        let skill = p.sk.heading * p.fatigue_factor();
        let dir = rotate(dir, (0.05 + (1.0 - skill) * 0.25) * self.rng.normal());
        let speed = (6.0 + skill * 8.0 + incoming * 0.35) * power;
        // Kopfball aufs Tor: nach unten köpfen ist besser
        let up = if is_shot {
            self.rng.range(-0.3, 0.05) - (1.0 - skill) * self.rng.range(-0.2, 0.3)
        } else {
            0.35
        };
        self.ball.vel = Vec3::new(dir.x * speed, dir.y * speed, speed * up);
        self.ball.spin = Vec3::ZERO;
        if is_shot {
            self.teams[team as usize].stats.shots += 1;
            self.last_kick_power = 0.6;
        }
        self.mark_offside(i);
        self.ball_path = self.ball.predict(&self.env, 3.0, 0.1);
        let goal_dist = (self.goal_pos(team) - p.pos).length();
        self.event(GameEvent::Kick {
            power: 0.5,
            x: p.pos.x,
            y: p.pos.y,
            team,
            player: p.name.clone(),
            kind: if is_shot { "header_shot" } else { "header" },
            receiver: None,
            goal_dist,
        });
    }
}
