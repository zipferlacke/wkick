//! `Match::CheckHumanoidCollisions` / `CheckBallCollisions` 1:1. Die Körperteile der GF-Figur
//! (Geometrien des Spielermodells) werden als Quader um die Gelenkstrecken nachgebildet.
use super::*;
use crate::gf::animation::BodyPart;

#[derive(Clone, Copy, Debug)]
pub struct Aabb {
    pub min: Vector3,
    pub max: Vector3,
    pub name: &'static str,
}

impl Aabb {
    fn from_seg(a: Vector3, b: Vector3, r: f32, name: &'static str) -> Self {
        let min = v3(a.c[0].min(b.c[0]) - r, a.c[1].min(b.c[1]) - r, a.c[2].min(b.c[2]) - r);
        let max = v3(a.c[0].max(b.c[0]) + r, a.c[1].max(b.c[1]) + r, a.c[2].max(b.c[2]) + r);
        Aabb { min, max, name }
    }
    /// GF: AABB minxyz += d, maxxyz -= d – die Quader hier sind schlanker als die Modellgeometrie,
    /// darum höchstens bis auf die Mittellinie verkleinern
    fn shrink(&self, d: f32) -> Self {
        let mut a = *self;
        for k in 0..3 {
            let (lo, hi) = (self.min.c[k] + d, self.max.c[k] - d);
            if lo > hi {
                let c = (self.min.c[k] + self.max.c[k]) * 0.5;
                a.min.c[k] = c;
                a.max.c[k] = c;
            } else {
                a.min.c[k] = lo;
                a.max.c[k] = hi;
            }
        }
        a
    }
    pub fn intersects(&self, o: &Aabb) -> bool {
        (0..3).all(|k| self.min.c[k] <= o.max.c[k] && self.max.c[k] >= o.min.c[k])
    }
    pub fn intersects_sphere(&self, c: &Vector3, r: f32) -> bool {
        let mut d2 = 0.0;
        for k in 0..3 {
            let v = c.c[k];
            if v < self.min.c[k] {
                d2 += (self.min.c[k] - v).powi(2);
            } else if v > self.max.c[k] {
                d2 += (v - self.max.c[k]).powi(2);
            }
        }
        d2 <= r * r
    }
    pub fn center(&self) -> Vector3 {
        (self.min + self.max) * 0.5
    }
    pub fn radius(&self) -> f32 {
        (self.max - self.min).length() * 0.5
    }
}

/// Körperteile einer Figur als Quader (Weltkoordinaten)
pub fn body_parts(h: &crate::gf::humanoid::Humanoid) -> Vec<Aabb> {
    let p = |b: BodyPart| h.skel.derived_position(b);
    let dir = h.body_direction_vec();
    let mut v = Vec::with_capacity(13);
    let (mid, neck, body) = (p(BodyPart::Middle), p(BodyPart::Neck), p(BodyPart::Body));
    v.push(Aabb::from_seg(body, neck, 0.16, "body"));
    v.push(Aabb::from_seg(neck, neck + v3(0.0, 0.0, 0.25), 0.11, "head"));
    v.push(Aabb::from_seg(mid, body, 0.15, "middle"));
    for (thigh, knee, ankle, sh, el, side) in [
        (BodyPart::LeftThigh, BodyPart::LeftKnee, BodyPart::LeftAnkle, BodyPart::LeftShoulder, BodyPart::LeftElbow, "left"),
        (BodyPart::RightThigh, BodyPart::RightKnee, BodyPart::RightAnkle, BodyPart::RightShoulder, BodyPart::RightElbow, "right"),
    ] {
        let (t, k, a, s, e) = (p(thigh), p(knee), p(ankle), p(sh), p(el));
        let up = if side == "left" { "left_upperleg" } else { "right_upperleg" };
        let lo = if side == "left" { "left_lowerleg" } else { "right_lowerleg" };
        let ft = if side == "left" { "left_foot" } else { "right_foot" };
        let ua = if side == "left" { "left_upperarm" } else { "right_upperarm" };
        let la = if side == "left" { "left_lowerarm" } else { "right_lowerarm" };
        v.push(Aabb::from_seg(t, k, 0.08, up));
        v.push(Aabb::from_seg(k, a, 0.06, lo));
        let toe = a + dir * 0.16 + v3(0.0, 0.0, -(a.c[2] - 0.04).max(0.0) * 0.6);
        v.push(Aabb::from_seg(a, toe, 0.05, ft));
        v.push(Aabb::from_seg(s, e, 0.05, ua));
        let hand = e + (e - s) * 0.9;
        v.push(Aabb::from_seg(e, hand, 0.045, la));
    }
    v
}

struct Bounce {
    opp: usize,
    force: f32,
}

impl Match {
    /// Match::CheckHumanoidCollisions
    pub(crate) fn check_humanoid_collisions(&mut self) {
        let players = self.active_all();
        if players.len() < 2 {
            return;
        }
        let mut bounces: Vec<Vec<Bounce>> = (0..players.len()).map(|_| vec![]).collect();
        for a in 0..players.len() - 1 {
            for b in a + 1..players.len() {
                let (ba, bb) = self.check_humanoid_collision(players[a], players[b]);
                if let Some(x) = ba {
                    bounces[a].push(x);
                }
                if let Some(x) = bb {
                    bounces[b].push(x);
                }
            }
        }
        for (k, &p) in players.iter().enumerate() {
            let total: f32 = bounces[k].iter().map(|b| b.force).sum();
            if total > 0.0 {
                let mut v = Vector3::ZERO;
                for b in &bounces[k] {
                    v += (self.gmov(b.opp) - self.gmov(p)) * b.force * (b.force / total);
                }
                self.offset_player(p, v * 0.01);
            }
        }
    }

    fn offset_player(&mut self, p: usize, v: Vector3) {
        if let Some(h) = self.body.players.get_mut(p).and_then(|h| h.as_mut()) {
            h.offset_position(v);
        }
    }

    fn trip_player(&mut self, p: usize, dir: Vector3, tt: i32) {
        if let Some(mut h) = self.body.players.get_mut(p).and_then(|h| h.take()) {
            {
                let w = crate::sim::body::world(self);
                h.trip_me(dir, tt, &w);
            }
            self.body.players[p] = Some(h);
        }
    }

    /// Match::CheckHumanoidCollision → (Rückstoß für p1, für p2)
    fn check_humanoid_collision(&mut self, p1: usize, p2: usize) -> (Option<Bounce>, Option<Bounce>) {
        let df = 0.72;
        let br = 0.5 * df;
        let sr = 0.8 * df;
        let sexp = 0.2;
        let sff = 0.25;
        let (p1p, p2p) = (self.gpos(p1), self.gpos(p2));
        let distance = (p1p - p2p).length();
        let (p1m, p2m) = (self.gmov(p1), self.gmov(p2));
        let mut out = (None, None);
        let bounce_vec;
        let p1bf;
        let p2bf;
        let des = self.designated();
        let b10 = self.bp(10).get_2d();
        let bal = |m: &Match, p: usize| m.gstat(p, |s| s.balance);
        // Körperbau: wer schwerer/wuchtiger ist, setzt sich im Körperkontakt eher durch und fällt seltener
        let bulk = |m: &Match, p: usize| m.players.get(p).map(|q| q.bulk).unwrap_or(0.4);
        let dbulk = bulk(self, p1) - bulk(self, p2);
        if distance < br * 2.0 || distance < (br + sr) * 2.0 {
            bounce_vec = (p1p - p2p).normalized_or(v3(0.0, -1.0, 0.0));
            let f1 = self.gdir(p1).rotated2d(self.rel_body_angle(p1) * 0.7);
            let f2 = self.gdir(p2).rotated2d(self.rel_body_angle(p2) * 0.7);
            p1bf = (f1.dot(&bounce_vec) * 0.5 + 0.5).clamp(0.0, 1.0);
            p2bf = (f2.dot(&-bounce_vec) * 0.5 + 0.5).clamp(0.0, 1.0);
            let (v1, v2) = (self.gfvel(p1), self.gfvel(p2));
            let d1 = self.designated_team(self.players[p1].team);
            let d2 = self.designated_team(self.players[p2].team);
            let ball_duel = |m: &Match| {
                if p1 == d1 && p2 == d2 {
                    let a = (b10 - m.gpos(p1)).length();
                    let b = (b10 - m.gpos(p2)).length();
                    (b.min(1.2) - a.min(1.2)).clamp(-0.6, 0.6)
                } else {
                    0.0
                }
            };
            if distance < br * 2.0 {
                let mut bias = p1bf * 0.8 - p2bf * 0.8;
                bias -= (((v1 - v2) / SPRINT_VELOCITY) * 0.2).clamp(-0.2, 0.2);
                let tp = |m: &Match, p: usize| m.touch_pending(p);
                if tp(self, p1) && self.gft(p1) == FunctionType::Interfere {
                    bias += 0.1 + 0.4 * self.gstat(p1, |s| s.standingtackle);
                }
                if tp(self, p1) && self.gft(p1) == FunctionType::Sliding {
                    bias += 0.1 + 0.4 * self.gstat(p1, |s| s.slidingtackle);
                }
                if tp(self, p2) && self.gft(p2) == FunctionType::Interfere {
                    bias -= 0.1 + 0.4 * self.gstat(p2, |s| s.standingtackle);
                }
                if tp(self, p2) && self.gft(p2) == FunctionType::Sliding {
                    bias -= 0.1 + 0.4 * self.gstat(p2, |s| s.slidingtackle);
                }
                if p1 == des {
                    bias += 0.4;
                }
                if p2 == des {
                    bias -= 0.4;
                }
                bias += ball_duel(self);
                bias += bal(self, p1) - bal(self, p2);
                bias += dbulk * 0.35;
                bias = bias.clamp(-1.0, 1.0) * 0.5;
                let b01 = bias * 0.5 + 0.5;
                let mut o1 = (p1p - p2p).normalized0() * (br - distance * 0.5) * (1.0 - b01) * 2.0;
                let mut o2 = (p2p - p1p).normalized0() * (br - distance * 0.5) * b01 * 2.0;
                if des == p2 && self.gfm.pl[p2].has_possession {
                    let l = p2p + self.gdir(p2).rotated2d(0.3 * PI) * br * 2.0;
                    let r = p2p + self.gdir(p2).rotated2d(-0.3 * PI) * br * 2.0;
                    let s = if (p1p - l).length() < (p1p - r).length() { l } else { r };
                    o1 += (s - p1p).normalized_max(0.01) * bal(self, p1) * 0.3;
                } else if des == p1 && self.gfm.pl[p1].has_possession {
                    let l = p1p + self.gdir(p1).rotated2d(0.3 * PI) * br * 2.0;
                    let r = p1p + self.gdir(p1).rotated2d(-0.3 * PI) * br * 2.0;
                    let s = if (p2p - l).length() < (p2p - r).length() { l } else { r };
                    o2 += (s - p2p).normalized_max(0.01) * bal(self, p2) * 0.3;
                }
                o1.normalize_max(SPRINT_VELOCITY * 0.01);
                o2.normalize_max(SPRINT_VELOCITY * 0.01);
                self.offset_player(p1, o1);
                self.offset_player(p2, o2);
            }
            if sff > 0.0 && distance < (br + sr) * 2.0 {
                let shell = (distance - br * 2.0).max(0.0);
                let mut sb = p1bf * 0.8 - p2bf * 0.8;
                sb -= (((v1 - v2) / SPRINT_VELOCITY) * 0.2).clamp(-0.2, 0.2);
                if p1 == des {
                    sb += 0.6;
                }
                if p2 == des {
                    sb -= 0.6;
                }
                sb += ball_duel(self);
                sb += bal(self, p1) - bal(self, p2);
                sb += dbulk * 0.35;
                sb = sb.clamp(-1.0, 1.0) * 0.9;
                let mut sf = (1.0 - shell / (sr * 2.0)).clamp(0.0, 1.0);
                sf = sf.powf(sexp) * sff;
                let s01 = sb * 0.5 + 0.5;
                out.0 = Some(Bounce { opp: p2, force: sf * (1.0 - s01) });
                out.1 = Some(Bounce { opp: p1, force: sf * s01 });
            }
            if distance < br * 2.0 {
                let mut s1 = (1.0 - p1bf) * 1.0;
                let mut s2 = (1.0 - p2bf) * 1.0;
                s1 += normalized_clamp(v1, IDLE_VELOCITY, SPRINT_VELOCITY);
                s2 += normalized_clamp(v2, IDLE_VELOCITY, SPRINT_VELOCITY);
                if self.gfm.pl[p1].has_best {
                    s1 += 1.0;
                }
                if self.gfm.pl[p2].has_best {
                    s2 += 1.0;
                }
                let bw = 3.0;
                s1 += (1.0 - bal(self, p1)) * bw;
                s2 += (1.0 - bal(self, p2)) * bw;
                // leichter Spieler gegen schweren: kommt eher zu Fall
                s1 += (-dbulk).max(0.0) * 1.2;
                s2 += dbulk.max(0.0) * 1.2;
                s1 += (self.decaying_offset(p1) * 10.0).clamp(0.0, 1.0);
                s2 += (self.decaying_offset(p2) * 10.0).clamp(0.0, 1.0);
                let pw = 6.0;
                let pen = ((p1p + p1m * 0.03) - (p2p + p2m * 0.03)).length();
                let pv = (1.0 - normalized_clamp(pen, 0.0, br * 2.0)).powf(0.4) * pw;
                s1 += pv;
                s2 += pv;
                s1 += 1.0 - normalized_clamp((b10 - p1p).length(), 0.0, 0.7);
                s2 += 1.0 - normalized_clamp((b10 - p2p).length(), 0.0, 0.7);
                s1 /= 5.0 + bw + pw;
                s2 /= 5.0 + bw + pw;
                let tt = |s: f32| if s > 0.58 { 2 } else if s > 0.48 { 1 } else { 0 };
                if s1 > 0.38 && tt(s1) > 0 {
                    let d = (p1m * 0.1 + p2m * 0.06 + bounce_vec).normalized_or(bounce_vec);
                    self.trip_player(p1, d, tt(s1));
                    self.trip_notice(p1, p2, tt(s1));
                }
                if s2 > 0.38 && tt(s2) > 0 {
                    let d = (p2m * 0.1 + p1m * 0.06 - bounce_vec).normalized_or(-bounce_vec);
                    self.trip_player(p2, d, tt(s2));
                    self.trip_notice(p2, p1, tt(s2));
                }
            }
        }
        // Tackling trifft Fuß/Unterschenkel
        let tackling = |m: &Match, p: usize| matches!(m.gft(p), FunctionType::Sliding | FunctionType::Interfere) && m.frame_num(p) > 5 && m.frame_num(p) < 28;
        let mut tackle = 0;
        if tackling(self, p1) {
            tackle += 1;
        }
        if tackling(self, p2) {
            tackle += 2;
        }
        if distance < 2.0 && tackle > 0 && tackle < 3 {
            let (tk, vi) = if tackle == 1 { (p1, p2) } else { (p2, p1) };
            let (Some(ht), Some(hv)) = (self.hum(tk), self.hum(vi)) else { return out };
            let tparts = body_parts(ht);
            let vparts = body_parts(hv);
            'outer: for t in &tparts {
                let ta = t.shrink(0.1);
                for v in &vparts {
                    if matches!(v.name, "left_foot" | "right_foot" | "left_lowerleg" | "right_lowerleg") && ta.intersects(v) {
                        if self.frame_num(tk) > 10 && self.frame_num(tk) < self.frame_count(tk) - 6 {
                            let dir = self.gdir(vi);
                            let tt = if self.gft(tk) == FunctionType::Interfere { 1 } else { 3 };
                            self.trip_player(vi, dir, tt);
                            self.trip_notice(vi, tk, tt);
                        }
                        break 'outer;
                    }
                }
            }
        }
        out
    }

    /// Match::CheckBallCollisions (abgefälschte Bälle, geblockte Schüsse)
    pub(crate) fn check_ball_collisions(&mut self) {
        let now = self.body.time_ms;
        if now <= self.gfm.last_body_ball_ms + 150 {
            return;
        }
        let players = self.active_all();
        let mut bounce = Vector3::ZERO;
        let mut bias = 0.0;
        let mut count = 0;
        let ball = self.bp(0);
        for &p in &players {
            let team = self.players[p].team;
            // WKick: Beinschuss – flacher Ball geht durch die Beine der Gegner
            if let Some((until, t)) = self.gfm.nutmeg {
                if now < until && team == t && ball.c[2] < 0.6 {
                    continue;
                }
            }
            let opp_ltb = self.team_last_touch_bias(1 - team, 200);
            let ltb = self.player_last_touch_bias(p, 200, None);
            if !(ltb <= 0.01 && opp_ltb > 0.01) {
                continue;
            }
            let ft = self.gft(p);
            let coll_anim = matches!(ft, FunctionType::Movement | FunctionType::Trip | FunctionType::Sliding | FunctionType::Interfere | FunctionType::Deflect);
            let only_unexpected = matches!(ft, FunctionType::Interfere | FunctionType::Deflect);
            let mut unexpected = false;
            if only_unexpected {
                let img = self.image_index(self.controller_reaction_time_ms(p) + self.frame_num(p) * 10);
                let ud = (self.mi_ball(img, 1000) - self.bp(1000)).length();
                unexpected = ud > 0.5;
            }
            if !(coll_anim && !self.gfm.pl[p].has_unique && only_unexpected == unexpected) {
                continue;
            }
            let mut off: f32 = -0.1;
            off += if !self.gfm.pl[p].has_possession { 0.03 } else { -0.03 };
            if matches!(ft, FunctionType::Sliding | FunctionType::Interfere) {
                off += 0.1;
            }
            if ft == FunctionType::Deflect {
                off += 0.2;
            }
            if ((self.gpos(p) + v3(0.0, 0.0, 0.8)) - ball).length() >= 2.5 {
                continue;
            }
            let Some(h) = self.hum(p) else { continue };
            let parts = body_parts(h);
            let br = 0.11 + off;
            for part in &parts {
                if part.intersects_sphere(&ball, br.max(0.01)) {
                    if p == self.designated_team(team) && self.match_last_touch_bias(200) < 0.01 {
                        self.gfm.pl[p].trigger_controlled = true;
                    } else {
                        let mb = opp_ltb * 0.8 + 0.2;
                        bounce += (ball - part.center()).normalized0() * mb + self.gmov(p) * (1.0 - mb);
                        count += 1;
                        self.set_last_touch_player(p, TouchType::Accidental);
                        bias += (1.0 - (((ball - part.center()).length() - br) / part.radius()).clamp(0.0, 1.0)) * 0.9 + 0.1;
                    }
                }
            }
        }
        if bias > 0.0 && count > 0 {
            bounce = bounce / count as f32;
            bounce.c[2] *= 0.6;
            bounce.normalize();
            let cur = self.ball_mov();
            let full = bounce * 6.0 + bounce * cur.length() * 0.6 + cur * -0.2;
            let b = bias.clamp(0.0, 1.0) * 0.5 + 0.5;
            let mut res = full * b + cur * (1.0 - b);
            if res.length() > cur.length() {
                res = res.normalized0() * cur.length();
            }
            res = res * 0.7;
            self.ball.touch(glam::Vec3::new(res.c[0], res.c[1], res.c[2]));
            let (x, y, z) = (self.grand(-30.0, 30.0), self.grand(-30.0, 30.0), self.grand(-30.0, 30.0));
            self.ball.set_rotation(x, y, z, 0.5 * b);
            self.ball.refresh(&self.env);
            self.gfm.last_body_ball_ms = now;
        }
    }
}
