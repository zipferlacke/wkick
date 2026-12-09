//! Bewegungen aus der Datenbank abspielen (wie in Gameplay Football/PES):
//! - Pass/Schuss/Flanke: passende Schussbewegung, Ball wird genau im Trefferbild gespielt
//! - Annahme: passende Annahmebewegung, so gestartet, dass Fuß und Ball sich treffen
//! - Drehungen, Antritt, Mitnahme mit Ball: echte Schritte statt Drehen auf der Stelle
//! - Zweikampf, Grätsche, Stolpern: nur Darstellung
use super::anims::{self, Want};
use super::player::Intent;
use super::env::BALL_R;
use super::kick::{KickKind, KickReq};
use super::player::{Act, ActKind, PState};
use super::util::*;
use super::{Match, Phase};
use glam::{Vec2, Vec3};

/// Ab dieser Kostenbewertung ist keine Bewegung passend genug
const MAX_SCORE: f32 = 9.0;

impl Match {
    fn rel_angle(&self, i: usize, dir: Vec2) -> f32 {
        anims::wrap(angle_of(dir) - self.players[i].facing)
    }

    fn start_act(&mut self, i: usize, id: u16, rot: f32, kind: ActKind, driven: bool, rate: f32) {
        let p = &self.players[i];
        self.players[i].act = Some(Act {
            id,
            t: 0.0,
            rate,
            base: p.pos,
            base_facing: p.facing + rot,
            offset: Vec2::ZERO,
            kind,
            touched: false,
            driven,
        });
    }

    /// Weltposition des Kontaktpunkts einer laufenden Bewegung
    fn act_ball_world(&self, a: &Act) -> Option<Vec3> {
        let info = anims::get(a.id);
        let b = info.ball?;
        let p = a.base + anims::rotate(Vec2::new(b[0], b[1]), a.base_facing) + a.offset;
        Some(Vec3::new(p.x, p.y, b[2].max(BALL_R)))
    }

    /// Pass/Schuss mit passender Bewegung. Gibt false zurück, wenn keine passt (dann direkt schießen).
    pub(crate) fn start_kick_act(&mut self, i: usize, req: KickReq) -> bool {
        if !matches!(self.phase, Phase::Play) || self.ball.held || self.ball.pos.z > 0.6 {
            return false;
        }
        let cats: Vec<&'static str> = match req.kind {
            KickKind::Pass | KickKind::Through => vec!["pass"],
            KickKind::Lob => vec!["highpass", "pass"],
            KickKind::Shot => vec!["shot", "pass"],
            KickKind::Clear => vec!["highpass", "shot"],
            _ => return false,
        };
        let p = self.players[i].clone();
        if matches!(p.act, Some(Act { kind: ActKind::Kick(_), .. })) || !matches!(p.state, PState::Normal) {
            return false;
        }
        let ball = self.ball.xy();
        let to_ball = ball - p.pos;
        if to_ball.length() > 2.2 {
            return false;
        }
        let dir = (req.target - ball).normalize_or(p.facing_dir());
        let w = Want {
            cats,
            speed: p.vel.length(),
            move_angle: self.rel_angle(i, p.vel),
            ball_out: Some(self.rel_angle(i, dir)),
            ball_rel: Some(anims::rotate(to_ball, -p.facing)),
            high: Some(self.ball.pos.z > 0.45),
            ..Default::default()
        };
        let Some(pk) = anims::pick(&w, 0.6) else { return false };
        if pk.score > MAX_SCORE {
            return false;
        }
        let info = anims::get(pk.id);
        let tt = info.touch_t.unwrap_or(0.2);
        // schnell genug: Kontakt spätestens nach ~0,3 s
        let rate = (tt / 0.3).clamp(1.0, 1.7);
        self.start_act(i, pk.id, pk.rot, ActKind::Kick(req), true, rate);
        self.players[i].pending = None;
        true
    }

    /// Jedes Bild: laufende Bewegungen fortsetzen, neue (Annahme, Drehung, Antritt) auslösen.
    pub(crate) fn act_step(&mut self, dt: f32) {
        if !matches!(self.phase, Phase::Play) {
            // bei Standards/Unterbrechungen keine gesteuerten Bewegungen
            for p in &mut self.players {
                if p.act.map(|a| a.driven).unwrap_or(false) {
                    p.act = None;
                }
            }
            self.show_step(dt);
            return;
        }
        for i in 0..self.players.len() {
            if !self.players[i].on_pitch {
                continue;
            }
            if self.players[i].act.is_some() {
                self.run_act(i, dt);
            } else if matches!(self.players[i].state, PState::Normal) {
                if !self.try_trap_act(i) {
                    self.try_move_act(i);
                }
            }
        }
        self.show_step(dt);
    }

    fn run_act(&mut self, i: usize, dt: f32) {
        let Some(mut a) = self.players[i].act else { return };
        if !a.driven {
            return; // Darstellung: show_step
        }
        let info = anims::get(a.id);
        // abgebrochen (umgestoßen, Grätsche, Torwart …)
        if !matches!(self.players[i].state, PState::Normal | PState::Kicking { .. }) {
            self.players[i].act = None;
            return;
        }
        // Drehung/Antritt: neue Richtung gewünscht → abbrechen (nach dem ersten Schritt)
        if matches!(a.kind, ActKind::Move | ActKind::Carry) {
            let desired = self.players[i].want_vel;
            let out = anims::rotate(Vec2::from(info.vout), a.base_facing);
            let done_touch = a.touched || info.touch_t.is_none();
            if a.t > info.dur * 0.3
                && done_touch
                && (desired.length() < 0.8 || (out.length() > 0.5 && desired.normalize().dot(out.normalize()) < 0.4))
            {
                self.players[i].act = None;
                return;
            }
        }
        if matches!(a.kind, ActKind::Trap) && !a.touched && self.ball.owner.map(|o| o != i).unwrap_or(false) {
            self.players[i].act = None;
            return;
        }
        a.t += dt * a.rate;
        let tt = info.touch_t.unwrap_or(f32::MAX);
        // Laufweg + Drehung
        let tc = a.t.min(info.dur);
        let fade = if tt < f32::MAX { (a.t / tt).min(1.0) } else { 1.0 };
        let target = a.base + anims::rotate(info.root(tc), a.base_facing) + a.offset * fade;
        let p = &mut self.players[i];
        // Ballführung (Drehung/Antritt mit Ball): kein Ruck über Dribbeltempo hinaus
        let vmax = if matches!(a.kind, ActKind::Carry) { 6.0 } else { 11.0 };
        let v = ((target - p.pos) / dt).clamp_length_max(vmax);
        p.want_vel = v;
        p.vel = v;
        p.facing = wrap_angle(a.base_facing + info.yaw_at(tc));

        // vor dem Kontakt: Ball rollt zum Trefferpunkt (mit dem Spieler mit)
        if !a.touched && tt < f32::MAX {
            if let Some(bw) = self.act_ball_world(&a) {
                let left = ((tt - a.t) / a.rate).max(dt);
                let d = bw.truncate() - self.ball.xy();
                let mine = self.ball.owner == Some(i) || matches!(a.kind, ActKind::Kick(_) | ActKind::Carry);
                if mine && d.length() < 2.6 && self.ball.pos.z < 0.6 && self.ball.owner.map(|o| o == i).unwrap_or(true) {
                    let need = d / left;
                    let v = self.ball.vel.truncate().lerp(need, 0.35);
                    self.ball.vel = Vec3::new(v.x, v.y, self.ball.vel.z.min(0.0));
                }
            }
        }
        // Annahme: Ball schon am Fuß → sofort annehmen
        let early = matches!(a.kind, ActKind::Trap)
            && !a.touched
            && self.ball.pos.z < 0.6
            && self.players[i].foot_point().distance(self.ball.xy()) < super::touch::FOOT_REACH
            && a.t > tt * 0.5;
        // Kontakt
        if !a.touched && (a.t >= tt || early) {
            a.touched = true;
            let before = self.ball.last_touch;
            self.act_touch(i, &a);
            // verfehlt: Bewegung abbrechen, damit normale Ballkontakte wieder möglich sind
            if matches!(a.kind, ActKind::Trap | ActKind::Carry) && self.ball.last_touch == before && before != Some(i) {
                self.players[i].act = None;
                return;
            }
        }
        if a.t >= info.dur {
            self.players[i].act = None;
            return;
        }
        self.players[i].act = Some(a);
    }

    fn act_touch(&mut self, i: usize, a: &Act) {
        let info = anims::get(a.id);
        let Some(bw) = self.act_ball_world(a) else { return };
        let ball = self.ball.pos;
        let d = ball.truncate().distance(bw.truncate());
        let reach = match a.kind {
            ActKind::Kick(_) => 1.3,
            ActKind::Trap => 1.1,
            _ => 1.0,
        };
        let k = match a.kind { ActKind::Kick(_) => 0, ActKind::Trap => 2, ActKind::Carry => 4, _ => 6 };
        if d > reach || ball.z > 1.2 || self.ball.held {
            #[cfg(not(target_arch = "wasm32"))]
            if std::env::var("TRAPLOG").is_ok() && k == 2 {
                let p = &self.players[i];
                println!("Annahme verfehlt {}: d {d:.2} z {:.2} ballv {:.1} spieler {:.1},{:.1} kontakt {:.1},{:.1} ball {:.1},{:.1} t {:.2} owner {:?}",
                    info.name, ball.z, self.ball.vel.length(), p.pos.x, p.pos.y, bw.x, bw.y, ball.x, ball.y, a.t, self.ball.owner);
            }
            self.dbg[k + 1] += 1;
            return; // verfehlt
        }
        self.dbg[k] += 1;
        // Ball an den Fuß „ziehen“ (Rest der Abweichung)
        self.ball.pos = Vec3::new(bw.x, bw.y, ball.z.min(bw.z.max(BALL_R)));
        match a.kind {
            ActKind::Kick(req) => {
                self.players[i].touch_cd = 0.0;
                self.kick(i, req);
            }
            ActKind::Trap => {
                // Ball mitnehmen: läuft mit dem Spieler mit (Laufrichtung nach der Bewegung)
                let out = anims::rotate(glam::Vec2::from(info.vout), a.base_facing);
                let v = out * 0.95;
                self.ball.vel = Vec3::new(v.x, v.y, 0.0);
                self.ball.spin = Vec3::ZERO;
                self.players[i].touch_cd = 0.15;
                self.players[i].intent = Intent::Trap;
                self.touch_by(i);
            }
            ActKind::Carry => {
                let dir = info
                    .ballout
                    .map(|b| Vec2::new(b[0], b[1]))
                    .unwrap_or(Vec2::from(info.vout).normalize_or(Vec2::X));
                let dir = anims::rotate(dir.normalize_or(Vec2::X), a.base_facing);
                let sp = info.speed_out() + 1.0;
                self.ball.vel = Vec3::new(dir.x * sp, dir.y * sp, 0.0);
                self.players[i].touch_cd = 0.2;
                self.touch_by(i);
            }
            _ => {}
        }
    }

    /// Ball kommt flach auf den Spieler zu → passende Annahmebewegung so starten,
    /// dass sich Fuß und Ball im Trefferbild treffen.
    fn try_trap_act(&mut self, i: usize) -> bool {
        if self.ball.owner.is_some() || self.ball.held || self.pass_from == Some(i) {
            return false;
        }
        let p = &self.players[i];
        // Torwart: nur mit dem Fuß (Rückpass) – fangen macht keeper_contact
        let gk_hands = p.is_gk && self.in_box_of(p.team, p.pos) && self.ball.last_touch_team != p.team;
        if gk_hands || p.touch_cd > 0.0 || matches!(p.intent, Intent::Leave) {
            return false;
        }
        let b = self.ball.xy();
        let bv = self.ball.vel.truncate();
        let sp = bv.length();
        if sp < 2.0 || self.ball.pos.z > 0.5 || self.ball.vel.z > 1.5 {
            return false;
        }
        // grob: kommt der Ball überhaupt in die Nähe?
        let rel = p.pos - b;
        let t_lin = rel.dot(bv) / (sp * sp);
        if t_lin < 0.05 || t_lin > 1.2 || (b + bv * t_lin).distance(p.pos) > 2.0 {
            return false;
        }
        // genau: vorhergesagte Ballbahn (bremst ab) – nächster Punkt zum Spieler
        let path = self.ball.predict(&self.env, 1.0, 0.02);
        let (mut t_close, mut miss, mut pt) = (0.0, f32::MAX, b);
        for (k, q) in path.iter().enumerate() {
            let d = q.truncate().distance(p.pos + p.vel * (k as f32 * 0.02));
            if d < miss {
                miss = d;
                t_close = (k + 1) as f32 * 0.02;
                pt = q.truncate();
            }
        }
        // Passempfänger streckt sich weiter als ein Gegner, der nur dazwischengeht
        let target = self.pass_target == Some(i);
        let max_miss = if target { 1.4 } else { 0.75 };
        // Passempfänger, der dem Ball entgegen- oder mitläuft: Treffpunkt liegt rechnerisch später
        let max_t = if target { 0.95 } else { 0.7 };
        if t_close > max_t || t_close < 0.08 || miss > max_miss {
            return false;
        }
        // nur wer den Ball wirklich haben will: Passempfänger oder der Nächste
        let wants = self.pass_target == Some(i)
            || self.pass_target.map(|t| self.players[t].team != p.team).unwrap_or(true);
        if !wants {
            return false;
        }
        let _ = pt;
        let high_ball = path.get(((t_close / 0.02) as usize).saturating_sub(1)).map(|q| q.z > 0.45).unwrap_or(false);
        let w = Want {
            cats: vec!["trap"],
            speed: p.vel.length(),
            move_angle: self.rel_angle(i, p.vel),
            ball_in: Some(self.rel_angle(i, -bv)),
            ball_eta: Some(t_close),
            high: Some(high_ball),
            ..Default::default()
        };
        // wie GF: mehrere passende Annahmen prüfen und die nehmen, deren Kontaktpunkt am besten
        // auf der Ballbahn liegt (Spieler kann sich dabei nur wenig „hinstrecken“)
        let cands = anims::pick_n(&w, 0.8, 20);
        // erste Ballberührung möglichst Richtung gegnerisches Tor (wie ein Spieler, der sich
        // beim Annehmen schon aufdreht) – nicht mit dem Rücken zum Tor wegdrehen
        let team = self.players[i].team;
        let want_dir = super::util::angle_of(self.goal_pos(team) - self.players[i].pos);
        let mut best: Option<(super::player::Act, f32, f32, Vec2, Vec2)> = None;
        let mut best_cost = f32::MAX;
        for pk in cands {
            let info = anims::get(pk.id);
            let tt = info.touch_t.unwrap_or(0.3);
            if pk.score > MAX_SCORE || tt > t_close + 0.25 {
                continue;
            }
            self.start_act(i, pk.id, pk.rot, ActKind::Trap, true, 1.0);
            let a = self.players[i].act.unwrap();
            self.players[i].act = None;
            let Some(bw) = self.act_ball_world(&a) else { continue };
            let c = bw.truncate();
            // wann ist der Ball dem Kontaktpunkt der Bewegung am nächsten?
            let (mut tb, mut db, mut at) = (t_close, f32::MAX, c);
            for (k, q) in path.iter().enumerate() {
                let d = q.truncate().distance(c);
                if d < db {
                    db = d;
                    tb = (k + 1) as f32 * 0.02;
                    at = q.truncate();
                }
            }
            let rate = tt / tb;
            if db > max_miss || !(0.8..=1.35).contains(&rate) {
                continue;
            }
            let end_face = a.base_facing + info.yaw_end();
            let turn_away = super::util::wrap_angle(end_face - want_dir).abs();
            let cost = db * 2.0 + (rate - 1.0).abs() * 2.0 + pk.score * 0.3 + turn_away * 0.7;
            if cost < best_cost {
                best_cost = cost;
                best = Some((a, rate, db, at, c));
            }
        }
        let Some((mut a, rate, _db, at, c)) = best else {
            self.players[i].act = None;
            return false;
        };
        a.rate = rate;
        a.offset = (at - c).clamp_length_max(if target { 0.9 } else { 0.5 });
        self.players[i].act = Some(a);
        self.players[i].loco = None;
        true
    }

    /// Scharfe Richtungswechsel und Antritte mit echten Schritten (mit Ball: mit Ballkontakt).
    fn try_move_act(&mut self, i: usize) {
        let p = &self.players[i];
        if p.is_gk || p.touch_cd > 0.15 || p.pending.is_some() || p.act_cd > 0.0 {
            return;
        }
        let want = p.want_vel;
        let ws = want.length();
        let sp = p.vel.length();
        if ws < 1.5 {
            return;
        }
        // „Ball liegen lassen“ (Trick-Taste): ohne Ballkontakt am Ball vorbei
        let has = self.ball.owner == Some(i) && !matches!(p.intent, Intent::Leave);
        // ohne Ball läuft jeder ohnehin in GF-Laufbewegungen (loco.rs)
        if !has || self.ball.pos.z > 0.4 {
            return;
        }
        let turn = if sp > 0.5 { anims::wrap(angle_of(want) - angle_of(p.vel)).abs() } else { 0.0 };
        let start = sp < 0.8 && ws > 2.5;
        let sharp = sp > 2.8 && turn > if has { 1.5 } else { 1.1 };
        if !start && !sharp {
            return;
        }
        // Menschen: nur bei klarer Eingabe (keine Mikro-Korrekturen)
        let w = Want {
            cats: if has { vec!["ballcontrol"] } else { vec!["movement"] },
            speed: sp,
            move_angle: self.rel_angle(i, p.vel),
            out_angle: Some(self.rel_angle(i, want)),
            out_speed: Some(ws.min(7.0)),
            ..Default::default()
        };
        let Some(pk) = anims::pick(&w, 0.45) else { return };
        if pk.score > MAX_SCORE * 0.8 {
            return;
        }
        let info = anims::get(pk.id);
        // nur Bewegungen, die wirklich in die gewünschte Richtung gehen
        let out = anims::wrap(info.out_angle() + pk.rot - w.out_angle.unwrap());
        if out.abs() > 0.6 {
            return;
        }
        if has && info.ball.is_none() {
            return;
        }
        // muss wirklich losgehen/weiterlaufen (keine Steh-Bewegungen)
        if info.speed_out() < 1.5 || info.name.contains("idlelevel") {
            return;
        }
        let kind = if has { ActKind::Carry } else { ActKind::Move };
        self.start_act(i, pk.id, pk.rot, kind, true, 1.15);
        self.players[i].act_cd = info.dur / 1.15 + 0.5;
    }

    /// Reine Darstellungs-Bewegungen (Zweikampf, Grätsche, Stolpern) weiterlaufen lassen.
    pub(crate) fn show_step(&mut self, dt: f32) {
        for p in &mut self.players {
            if let Some(mut a) = p.act {
                if a.driven {
                    continue;
                }
                a.t += dt * a.rate;
                p.act = if a.t >= anims::get(a.id).dur { None } else { Some(a) };
            }
        }
    }

    /// Darstellung starten (Zweikampf, Grätsche, Fallen …): passende Bewegung aus einer Kategorie.
    pub(crate) fn show_act(&mut self, i: usize, cats: Vec<&'static str>, trip: Option<&'static str>) {
        let p = &self.players[i];
        let w = Want {
            cats,
            speed: p.vel.length(),
            move_angle: self.rel_angle(i, p.vel),
            trip_type: trip,
            allow_lastditch: true,
            ..Default::default()
        };
        if let Some(pk) = anims::pick(&w, 0.0) {
            self.start_act(i, pk.id, 0.0, ActKind::Show, false, 1.0);
        }
    }

    /// Darstellung mit einer bestimmten Bewegung (Name enthält `part`, links/rechts zufällig)
    pub(crate) fn show_named(&mut self, i: usize, part: &str) {
        let ids: Vec<u16> = anims::db().list.iter().enumerate().filter(|(_, a)| a.name.contains(part)).map(|(k, _)| k as u16).collect();
        if ids.is_empty() {
            return;
        }
        let id = ids[(self.rng.f32() * ids.len() as f32) as usize % ids.len()];
        self.start_act(i, id, 0.0, ActKind::Show, false, 1.0);
    }

    /// Wer gerade eine gesteuerte Bewegung ausführt, nimmt keine anderen Kommandos an
    pub fn in_act(&self, i: usize) -> bool {
        self.players[i].act.map(|a| a.driven).unwrap_or(false)
    }
}
