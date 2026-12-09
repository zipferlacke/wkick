//! Computer-Intelligenz: Positionsspiel, Pressing, Deckung, Laufwege,
//! Entscheidungen am Ball (Pass/Schuss/Dribbling/Flanke), Torwart-Abwurf,
//! automatische Wechsel der CPU.
use super::env::*;
use super::kick::*;
use super::player::*;
use super::tactics::*;
use super::util::*;
use super::{Command, Match, Phase};

impl Match {
    /// Freiraum eines Spielers (Abstand zum nächsten Gegner, gedeckelt)
    pub fn openness(&self, i: usize) -> f32 {
        let p = &self.players[i];
        self.on_pitch(1 - p.team)
            .iter()
            .map(|&j| self.players[j].pos.distance(p.pos))
            .fold(20.0, f32::min)
    }

    /// Zeit, bis Spieler i den Ball auf seiner vorhergesagten Bahn erreicht.
    pub fn intercept_time(&self, i: usize) -> (f32, Vec2) {
        let p = &self.players[i];
        // Sprinttempo, Beschleunigung grob über Reaktionszeit berücksichtigt
        let sp = (p.top_speed(false) / if p.sprint { 1.0 } else { 0.72 }).max(5.0);
        let reach = 0.65;
        for (n, b) in self.ball_path.iter().enumerate() {
            let t = (n + 1) as f32 * 0.1;
            let d = (p.pos.distance(b.truncate()) - reach).max(0.0);
            // Bewegung in die falsche Richtung kostet Zeit
            let dir = (b.truncate() - p.pos).normalize_or_zero();
            let turn = (1.0 - p.vel.normalize_or_zero().dot(dir)) * 0.15 * p.vel.length() / 4.0;
            let need = 0.25 + turn + d / sp;
            if b.z < 1.9 && need <= t {
                return (t, b.truncate());
            }
        }
        let last = self
            .ball_path
            .last()
            .map(|b| b.truncate())
            .unwrap_or(self.ball.xy());
        (3.0 + p.pos.distance(last) / sp, last)
    }

    pub fn ai_step(&mut self, dt: f32) {
        let humans: Vec<usize> = self.controllers.iter().filter_map(|c| c.active).collect();
        let poss = self.possession_team();
        let bx = self.ball.xy();

        // CPU-Wechsel prüfen (alle ~5 s)
        if self.tick % 300 == 0 {
            for t in 0..2u8 {
                if self.teams[t as usize].cpu {
                    self.cpu_substitutions(t);
                }
            }
        }

        for team in 0..2u8 {
            let mates = self.on_pitch(team);
            if mates.is_empty() {
                continue;
            }
            let dir = self.teams[team as usize].dir;
            let tac = self.teams[team as usize].tactics.clone();
            let diff = self.difficulty_for(team);

            // Wer läuft zum Ball?
            let mut chaser = None;
            let mut best = f32::MAX;
            let mut chase_pt = bx;
            if poss != Some(team) && !self.ball.held {
                // Passempfänger kommt dem Ball entgegen
                if let Some(r) = self
                    .pass_target
                    .filter(|r| self.players[*r].team == team && self.players[*r].on_pitch)
                {
                    let (t, pt) = self.intercept_time(r);
                    chaser = Some(r);
                    best = t;
                    chase_pt = pt;
                }
                for &i in &mates {
                    if chaser.is_some() && chaser == self.pass_target {
                        break;
                    }
                    if self.players[i].is_gk && !self.in_own_box(i, bx) {
                        continue;
                    }
                    let (t, pt) = self.intercept_time(i);
                    if t < best {
                        best = t;
                        chaser = Some(i);
                        chase_pt = pt;
                    }
                }
            }
            // zweiter Presser bei hohem Pressing oder Anforderung
            let mut second = None;
            let opp_has = poss == Some(1 - team) && !self.ball.held;
            if opp_has && (tac.pressing > 0.62 || self.teams[team as usize].press_call > 0.0) {
                second = mates
                    .iter()
                    .cloned()
                    .filter(|&i| Some(i) != chaser && !self.players[i].is_gk)
                    .min_by(|&a, &b| {
                        self.players[a]
                            .pos
                            .distance(bx)
                            .partial_cmp(&self.players[b].pos.distance(bx))
                            .unwrap()
                    });
            }
            // Gegner-Angreifer zum Decken
            let opp_att: Vec<usize> = self
                .on_pitch(1 - team)
                .into_iter()
                .filter(|&j| !self.players[j].is_gk)
                .collect();

            for &i in &mates {
                if humans.contains(&i)
                    && (!self.players[i].is_gk
                        || self.ball.owner == Some(i)
                        || (self.pass_target == Some(i) && self.ball.owner.is_none()))
                {
                    continue;
                }
                if !self.players[i].can_act()
                    && !matches!(self.players[i].state, PState::Kicking { .. })
                {
                    continue;
                }
                if self.ball.owner == Some(i) {
                    self.ai_carrier(i, dt);
                    continue;
                }
                if self.ball.held && self.ball.last_touch == Some(i) {
                    // Mensch steuert den Torwart mit Ball selbst (nach 12 s wirft die KI ab)
                    if humans.contains(&i) && self.gk_hold_t < 12.0 {
                        continue;
                    }
                    self.ai_keeper_hold(i, dt);
                    continue;
                }
                // Torwart raus (vom Menschen angefordert): auf den Ball zu, Winkel verkürzen
                if self.players[i].is_gk && self.gk_rush[team as usize] > 0.0 && poss != Some(team) {
                    let (_, pt) = self.intercept_time(i);
                    let tgt = if self.ball.owner.is_some() { bx } else { pt };
                    let p = &mut self.players[i];
                    p.sprint = true;
                    let to = tgt - p.pos;
                    p.want_vel = to.normalize_or_zero() * p.top_speed(false).min(to.length() * 3.0);
                    p.intent = Intent::Clear;
                    if to.length() < 1.4 && self.ball.owner.is_some() && self.rng.chance(dt * 3.0) {
                        self.try_tackle(i, true);
                    }
                    continue;
                }
                let slot = self.slot_of(i);
                self.players[i].intent = Intent::Trap;
                if Some(i) != chaser {
                    self.players[i].jockey_t = 0.0;
                }
                let p = self.players[i].clone();
                let mut target;
                let mut sprint = false;

                let mut urgent = false;
                let mut carrier_pace: Option<f32> = None;
                if Some(i) == chaser {
                    target = if p.pos.distance(bx) < 4.0 {
                        bx
                    } else {
                        chase_pt
                    };
                    sprint = true;
                    urgent = true;
                    if self.ball.last_touch == Some(i) {
                        // eigener vorgelegter Ball: weiter treiben
                        let g = (self.goal_pos(team) - p.pos).normalize_or_zero();
                        self.players[i].intent = Intent::Dribble(g, 0.6);
                    } else if self.in_own_box(i, bx)
                        && self.pressure_on(i) > 0.4
                        && self.ball.vel.length() > 4.0
                    {
                        self.players[i].intent = Intent::Clear;
                    }
                    // Pressing: ballführenden Gegner stellen
                    if let Some(o) = self.ball.owner {
                        let op = self.players[o].clone();
                        let own = self.own_goal(team);
                        let d = p.pos.distance(op.pos);
                        // dahin laufen, wo der Ballführende gleich ist (sonst läuft man ihm nur hinterher)
                        let lead = (d / 7.5).clamp(0.0, 1.4);
                        let fut = op.pos + op.vel * lead;
                        let to_own = (own - op.pos).normalize_or_zero();
                        // steht er zwischen Gegner und Tor? (dann stellen, sonst zurücksprinten)
                        let goal_side_now = (p.pos - op.pos).dot(to_own) > 1.0 && d > 1.3;
                        let op_goal_d = op.pos.distance(own);
                        // Hilfe in der Nähe? Dann wird enger gestellt und eher angegriffen
                        let help = mates.iter().any(|&j| j != i && !self.players[j].is_gk && self.players[j].pos.distance(op.pos) < 4.5);
                        let mut engage = true;
                        // Sprintet er mit Ball auf einen zu, wird nicht verzögert, sondern der Weg zugestellt
                        if goal_side_now && d < 7.0 && op.vel.length() < 5.5 {
                            // Verzögern („Jockeying“): Abstand halten, rückwärts mitlaufen, den Weg zum Tor
                            // zustellen – erst angreifen, wenn Hilfe da ist, er nah am Tor ist oder zögert
                            self.players[i].jockey_t += dt;
                            let jt = self.players[i].jockey_t;
                            let gap = if help || op_goal_d < 22.0 || jt > 2.5 { 1.1 } else { 2.3 - (jt * 0.3).min(0.8) };
                            target = op.pos + op.vel * 0.25 + to_own * gap;
                            sprint = op.vel.length() > 5.5 || d > 4.0;
                            engage = help || op_goal_d < 22.0 || jt > 2.5 || op.vel.length() < 1.5 || d < 1.5;
                            self.players[i].look = Some(angle_of(op.pos - p.pos));
                        } else {
                            // überlaufen: im Vollsprint zurück auf die Linie zwischen Ball und Tor
                            self.players[i].jockey_t = 0.0;
                            let goal_side = fut + to_own * if d > 6.0 { 3.0 } else { 1.2 };
                            target = if d > 2.2 { goal_side } else { self.ball.xy() };
                            sprint = d > 2.0 || tac.pressing > 0.5 || op.vel.length() > 5.0;
                        }
                        // Zweikampf suchen – öfter, wenn man vor ihm steht (Ball kommt auf einen zu)
                        let in_front = (p.pos - op.pos).normalize_or_zero().dot(op.vel.normalize_or_zero()) > 0.3;
                        let rate = (0.6 + tac.pressing * 1.2 + diff * 0.8 + if in_front { 2.0 } else { 0.0 })
                            * if self.advantage.is_some() { 0.0 } else { 1.0 }
                            * if engage { 1.0 } else { 0.0 };
                        if d < 1.35 && self.rng.chance(dt * rate) {
                            let wet_slide = self.env.wetness * 0.3;
                            let behind =
                                (p.pos - op.pos).normalize_or_zero().dot(op.facing_dir()) < -0.4;
                            if !behind
                                && self.rng.chance(0.12 + wet_slide + p.sk.aggression * 0.1)
                                && !self.in_own_box(i, op.pos)
                            {
                                let dirv = (self.ball.xy() - p.pos).normalize_or(p.facing_dir());
                                self.start_slide(i, dirv);
                            } else {
                                self.try_tackle(i, true);
                            }
                            continue;
                        }
                    }
                } else if Some(i) == second {
                    // Passweg zustellen
                    if let Some(o) = self.ball.owner {
                        let near = opp_att
                            .iter()
                            .cloned()
                            .filter(|&j| j != o)
                            .min_by(|&a, &b| {
                                self.players[a]
                                    .pos
                                    .distance(bx)
                                    .partial_cmp(&self.players[b].pos.distance(bx))
                                    .unwrap()
                            });
                        target = match near {
                            Some(n) => bx.lerp(self.players[n].pos, 0.45),
                            None => bx,
                        };
                    } else {
                        target = bx;
                    }
                    sprint = true;
                } else if slot.role == Role::Gk {
                    target = slot_target(&slot, bx, dir, poss == Some(team), &tac);
                } else {
                    let in_poss = poss == Some(team)
                        || (poss.is_none()
                            && self.ball.last_touch_team == team
                            && self.loose_t < 1.0);
                    // Formation richtet sich am geglätteten Ball aus – wer nah dran ist, am echten
                    let near_ball = (p.pos.distance(bx) - 8.0).clamp(0.0, 25.0) / 25.0;
                    let shape_ball = bx.lerp(self.ball_avg, near_ball * 0.8);
                    target = slot_target(&slot, shape_ball, dir, in_poss, &tac);
                    if in_poss {
                        let base = target;
                        target = self.ai_support_run(i, target, &slot, dt);
                        sprint = self.players[i].run_target.is_some();
                        if !sprint && poss == Some(team) {
                            target = self.ai_get_open(i, base, dt);
                            sprint = self.players[i].pos.distance(target) > 12.0;
                        }
                        // mit dem Ballführenden mitgehen, nicht an ihm vorbeistürmen: je nach Rolle
                        // höchstens so weit vor ihm (Läufe in die Tiefe ausgenommen)
                        if let Some(c) = self.ball.owner.filter(|&c| self.players[c].team == team) {
                            if self.players[i].run_target.is_none() {
                                let cx = self.players[c].pos.x * dir;
                                let ahead = if slot.role.attacking() { 11.0 } else if slot.role.defensive() { -6.0 } else { 4.0 };
                                if target.x * dir > cx + ahead {
                                    target.x = (cx + ahead) * dir;
                                }
                                // Tempo des Ballführenden aufnehmen (statt zu sprinten)
                                carrier_pace = Some(self.players[c].vel.length());
                            }
                        }
                    } else {
                        // Manndeckung im eigenen Bereich
                        let mark = opp_att
                            .iter()
                            .cloned()
                            .filter(|&j| {
                                (self.players[j].pos.distance(target) < 13.0
                                    // Läufer in die Tiefe verfolgen
                                    || (self.players[j].pos.distance(p.pos) < 9.0
                                        && self.players[j].vel.dot((self.own_goal(team) - self.players[j].pos).normalize_or_zero()) > 3.0))
                                    && Some(j) != self.ball.owner
                            })
                            .min_by(|&a, &b| {
                                self.players[a]
                                    .pos
                                    .distance(target)
                                    .partial_cmp(&self.players[b].pos.distance(target))
                                    .unwrap()
                            });
                        if let Some(m) = mark {
                            if slot.role.defensive() || slot.role == Role::Mid {
                                let mp = self.players[m].pos;
                                let own = self.own_goal(team);
                                let tight = 1.2 + (1.0 - p.sk.marking) * 2.0;
                                let guard = mp + (own - mp).normalize_or_zero() * tight;
                                target = target.lerp(guard, 0.55 + p.sk.marking * 0.3);
                            }
                        }
                        // Rückwärtsbewegung schnell
                        sprint = p.pos.distance(target) > 8.0;
                    }
                    // Abseitslinie halten (Stürmer)
                    if in_poss && slot.role.attacking() && self.players[i].run_target.is_none() {
                        let line = self.offside_line(team);
                        if target.x * dir > line - 0.5 {
                            target.x = (line - 0.8) * dir;
                        }
                    }
                }
                let pl = &mut self.players[i];
                let to = target - pl.pos;
                let d = to.length();
                let max = pl.top_speed(false) / if pl.sprint { 1.0 } else { 0.72 };
                pl.sprint = sprint && d > 1.5;
                // ankommen: abbremsen (beim Ballholen erst kurz vor dem Abfangpunkt)
                let speed = if urgent {
                    if d > 1.2 {
                        max
                    } else {
                        (d * 3.0).min(max)
                    }
                } else if d < 0.4 {
                    0.0
                } else if pl.sprint {
                    (d * 1.4).min(max)
                } else {
                    // wie echte Spieler: kleine Korrekturen gehen, größere traben (nicht ständig sprinten)
                    let mut jog = if d < 3.0 { 1.8 + d * 0.5 } else if d < 10.0 { 4.2 } else { 5.2 };
                    if let Some(cp) = carrier_pace {
                        // im Takt des Angriffs: so schnell wie der Ballführende (etwas mehr bei Rückstand)
                        jog = jog.min((cp + 0.6 + d * 0.08).max(2.2));
                    }
                    (d * 1.2).min(jog).min(max)
                };
                pl.want_vel = to.normalize_or_zero() * speed;
                // wer kaum läuft, schaut zum Ball (Körper offen zum Spiel)
                if speed < 1.5 && pl.vel.length() < 1.8 {
                    pl.look = Some(angle_of(bx - pl.pos));
                }
            }
        }
    }

    /// Abstand eines Punktes zum nächsten Gegner von `team`
    fn space_at(&self, team: u8, pt: Vec2) -> f32 {
        self.on_pitch(1 - team).iter().map(|&j| self.players[j].pos.distance(pt)).fold(12.0, f32::min)
    }

    /// Freilaufen: besten Punkt um `base` suchen (Raum, freie Passlinie zum Ballführenden, nicht im Abseits).
    /// Unter Druck kommen die zwei nächsten Mitspieler dem Ballführenden entgegen.
    fn ai_get_open(&mut self, i: usize, base: Vec2, dt: f32) -> Vec2 {
        if self.ai_spot.len() < self.players.len() {
            self.ai_spot.resize(self.players.len(), (Vec2::ZERO, 0.0));
        }
        let (spot, t) = self.ai_spot[i];
        if t > 0.0 && spot != Vec2::ZERO {
            self.ai_spot[i].1 -= dt;
            // Grundposition hat sich stark verschoben → neu wählen
            if spot.distance(base) < 14.0 {
                return spot;
            }
        }
        let team = self.players[i].team;
        let dir = self.teams[team as usize].dir;
        let carrier = self.ball.owner.filter(|&c| self.players[c].team == team);
        let cp = carrier.map(|c| self.players[c].pos).unwrap_or(self.ball.xy());
        let line = self.offside_line(team);
        // entgegenkommen, wenn der Ballführende bedrängt ist und ich zu den zwei Nächsten gehöre
        let mut center = base;
        let mut radii = [0.0f32, 5.0, 9.0];
        if let Some(c) = carrier {
            if self.pressure_on(c) > 0.35 {
                let mut near: Vec<usize> = self
                    .on_pitch(team)
                    .into_iter()
                    .filter(|&j| j != c && !self.players[j].is_gk)
                    .collect();
                near.sort_by(|&a, &b| self.players[a].pos.distance(cp).partial_cmp(&self.players[b].pos.distance(cp)).unwrap());
                if near.iter().take(2).any(|&j| j == i) {
                    center = cp;
                    radii = [9.0, 11.5, 14.0];
                }
            }
        }
        let mut best = base;
        let mut best_s = f32::MIN;
        for (ri, r) in radii.iter().enumerate() {
            let n = if *r == 0.0 { 1 } else { 10 };
            for k in 0..n {
                let a = k as f32 / n as f32 * std::f32::consts::TAU + ri as f32 * 0.3;
                let pt = center + Vec2::new(a.cos(), a.sin()) * *r;
                if pt.x.abs() > HALF_L - 2.0 || pt.y.abs() > HALF_W - 2.0 {
                    continue;
                }
                let mut sc = self.space_at(team, pt).min(10.0);
                if carrier.is_some() && pt.distance(cp) > 3.0 {
                    sc += 4.0 * (-self.lane_blocked(cp, pt, team, 2.2)).exp();
                    let dcp = pt.distance(cp);
                    if dcp < 6.0 {
                        sc -= (6.0 - dcp) * 0.8; // nicht auf den Ballführenden draufstellen
                    }
                }
                sc -= pt.distance(base) * if center == base { 0.22 } else { 0.05 };
                sc += (pt.x - base.x) * dir * 0.06;
                if pt.x * dir > line - 0.3 && pt.x * dir > 0.0 {
                    sc -= 8.0;
                }
                // Abstand zu Mitspielern halten
                for j in self.on_pitch(team) {
                    if j != i {
                        let d = self.players[j].pos.distance(pt);
                        if d < 5.0 {
                            sc -= (5.0 - d) * 0.6;
                        }
                    }
                }
                if sc > best_s {
                    best_s = sc;
                    best = pt;
                }
            }
        }
        let hold = 0.6 + self.rng.f32() * 0.6;
        self.ai_spot[i] = (best, hold);
        best
    }

    /// x-Koordinate (teamrelativ) des vorletzten Gegenspielers
    pub fn offside_line(&self, team: u8) -> f32 {
        let dir = self.teams[team as usize].dir;
        let mut xs: Vec<f32> = self
            .on_pitch(1 - team)
            .iter()
            .map(|&j| self.players[j].pos.x * dir)
            .collect();
        xs.sort_by(|a, b| b.partial_cmp(a).unwrap());
        let ball_x = self.ball.pos.x * dir;
        xs.get(1).cloned().unwrap_or(HALF_L).max(ball_x).max(0.0)
    }

    /// Laufwege in die Tiefe für Angreifer
    fn ai_support_run(&mut self, i: usize, base: Vec2, slot: &Slot, dt: f32) -> Vec2 {
        let team = self.players[i].team;
        let dir = self.teams[team as usize].dir;
        let ment = self.teams[team as usize].tactics.mentality;
        {
            let p = &mut self.players[i];
            if p.run_t > 0.0 {
                p.run_t -= dt;
                if p.run_t <= 0.0 {
                    p.run_target = None;
                }
            }
        }
        if let Some(t) = self.players[i].run_target {
            return t;
        }
        let Some(c) = self.ball.owner else {
            return base;
        };
        if !slot.role.attacking() && !(slot.role == Role::Wb && ment > 0.6) {
            return base;
        }
        let cp = self.players[c].pos;
        let p = self.players[i].pos;
        if self.players[i].run_cd > 0.0 {
            self.players[i].run_cd -= dt;
            return base;
        }
        // schon jemand unterwegs? Dann nicht auch noch (ein Lauf zur Zeit, gut getimt)
        let running = self.on_pitch(team).into_iter().any(|j| j != i && self.players[j].run_target.is_some());
        let carrier_ok = self.pressure_on(c) < 0.5 && self.players[c].facing_dir().x * dir > 0.2;
        // Startet einen Lauf, wenn der Ballführende im Mittelfeld ist und nach vorne schauen kann
        if !running
            && carrier_ok
            && self.players[i].sprint_energy > 0.45
            && (cp.x * dir) > -20.0
            && self.rng.chance(dt * (0.1 + ment * 0.15))
        {
            let line = self.offside_line(team);
            if (p.x * dir) > line - 6.0 {
                let ahead = Vec2::new(
                    dir * (line + self.rng.range(8.0, 18.0)).min(HALF_L - 6.0) * 1.0,
                    p.y * 0.7 + self.rng.range(-6.0, 6.0),
                );
                let ahead = Vec2::new(
                    ahead.x.clamp(-HALF_L + 5.0, HALF_L - 5.0),
                    ahead.y.clamp(-HALF_W + 3.0, HALF_W - 3.0),
                );
                self.players[i].run_target = Some(ahead);
                self.players[i].run_t = 2.5;
                self.players[i].run_cd = 7.0;
                return ahead;
            }
        }
        base
    }

    /// Bewertung eines Passes. Höher = besser. None = nicht spielbar.
    fn eval_pass(&self, from: usize, to: usize, through: bool) -> Option<(f32, Vec2, bool)> {
        let p = &self.players[from];
        let q = &self.players[to];
        let team = p.team;
        let dir = self.teams[team as usize].dir;
        let lead = if through {
            q.vel.normalize_or_zero() * 7.0 + Vec2::new(dir * 3.0, 0.0)
        } else {
            q.vel * 0.45
        };
        let target = q.pos + lead;
        if target.x.abs() > HALF_L - 1.0 || target.y.abs() > HALF_W - 1.0 {
            return None;
        }
        let dist = p.pos.distance(target);
        if dist < 4.0 || dist > 55.0 {
            return None;
        }
        // Abseits?
        if self.rules.offside {
            let line = self.offside_line(team);
            if q.pos.x * dir > line + 0.3 && q.pos.x * dir > 0.0 {
                return None;
            }
        }
        let lofted =
            dist > 32.0 || (dist > 15.0 && self.lane_blocked(p.pos, target, team, 1.2) > 0.8);
        let ball_speed = if lofted { 16.0 } else { 15.0 };
        let mut risk: f32 = 0.0;
        for o in self.on_pitch(1 - team) {
            let op = &self.players[o];
            let (dl, t) = point_segment(op.pos, p.pos, target);
            let tb = dist * t / ball_speed;
            let reach = op.top_speed(false) / 0.72 * (tb + 0.1) + 0.8;
            if lofted {
                // Hohe Bälle: nur nahe am Ziel abfangbar
                if t > 0.8 && dl < reach * 0.8 {
                    risk += 0.5 * (1.0 - dl / (reach + 0.01)).max(0.0);
                }
            } else if dl < reach {
                risk += (1.0 - dl / reach).max(0.0) * 1.2;
            }
        }
        // Pfützen auf dem Weg: kluge Spieler meiden flache Pässe
        if !lofted {
            let mut water = 0.0;
            for k in 1..8 {
                water += self.env.water_at(p.pos.lerp(target, k as f32 / 8.0));
            }
            risk += water * 25.0 * (0.3 + p.sk.vision);
        }
        let (u0, _) = to_rel(p.pos, dir);
        let (u1, _) = to_rel(target, dir);
        let progress = (u1 - u0) * 3.0 - (dist - 25.0).max(0.0) * 0.035;
        let open = (self.openness(to) / 8.0).min(1.0);
        let in_box = if self.in_box_of(1 - team, target) {
            0.6
        } else {
            0.0
        };
        let back_pen = if u1 < 0.25 { 0.4 } else { 0.0 };
        let len_pref = self.teams[team as usize].tactics.passing_length;
        let len_bonus = if dist > 25.0 {
            (len_pref - 0.5) * 0.6
        } else {
            (0.5 - len_pref) * 0.3
        };
        let skill = p.sk.passing * 0.6 + p.sk.vision * 0.4;
        let loft_pen = if lofted { 0.55 } else { 0.0 };
        let score =
            progress + open * 0.8 + in_box + len_bonus - back_pen - loft_pen - risk * (2.2 - skill);
        Some((score, target, lofted))
    }

    fn lane_blocked(&self, a: Vec2, b: Vec2, team: u8, width: f32) -> f32 {
        let mut bl: f32 = 0.0;
        for o in self.on_pitch(1 - team) {
            let (d, t) = point_segment(self.players[o].pos, a, b);
            if t > 0.05 && t < 0.95 && d < width {
                bl += 1.0 - d / width;
            }
        }
        bl
    }

    /// Bester Pass – ausführen, wenn sinnvoll. `force` = auf jeden Fall passen.
    pub fn ai_best_pass(&mut self, i: usize, force: bool) -> bool {
        let team = self.players[i].team;
        let mut best: Option<(f32, usize, Vec2, bool, bool)> = None;
        for j in self.on_pitch(team) {
            if j == i {
                continue;
            }
            for through in [false, true] {
                if through && !self.slot_of(j).role.attacking() && self.slot_of(j).role != Role::Wb
                {
                    continue;
                }
                if let Some((s, t, lofted)) = self.eval_pass(i, j, through) {
                    // KI-Fehleinschätzung abhängig von Schwierigkeit/Sicht
                    let noise = self.rng.normal() * (1.0 - self.difficulty_for(team)) * 0.35
                        / self.env.visibility();
                    let s = s + noise;
                    if best.as_ref().map(|b| s > b.0).unwrap_or(true) {
                        best = Some((s, j, t, lofted, through));
                    }
                }
            }
        }
        let Some((score, j, target, lofted, through)) = best else {
            return false;
        };
        if !force && score < 0.15 {
            return false;
        }
        let kind = if lofted {
            KickKind::Lob
        } else if through {
            KickKind::Through
        } else {
            KickKind::Pass
        };
        let mut req = KickReq::new(kind, target);
        req.receiver = Some(j);
        req.target_z = if lofted && self.in_box_of(1 - team, target) {
            1.7
        } else {
            0.8
        };
        self.act(i, req);
        true
    }

    /// Torschuss-Bewertung (grobe Torwahrscheinlichkeit)
    fn shot_value(&self, i: usize) -> (f32, Vec2, f32) {
        let p = &self.players[i];
        let team = p.team;
        let goal = self.goal_pos(team);
        let d = p.pos.distance(goal);
        if d > 35.0 {
            return (0.0, goal, 0.0);
        }
        let to_goal = goal - p.pos;
        // sichtbarer Torwinkel
        let a1 = angle_of(Vec2::new(goal.x, GOAL_HALF_W) - p.pos);
        let a2 = angle_of(Vec2::new(goal.x, -GOAL_HALF_W) - p.pos);
        let angle = wrap_angle(a1 - a2).abs();
        // Torwart-Position: Ziel in die größere Lücke
        let k = self
            .keeper(1 - team)
            .map(|k| self.players[k].pos)
            .unwrap_or(goal);
        let ty = if k.y > 0.0 {
            -GOAL_HALF_W + 0.6
        } else {
            GOAL_HALF_W - 0.6
        };
        let target = Vec2::new(goal.x, ty * self.rng_hint(i));
        let blockers = self.lane_blocked(p.pos, target, team, 0.9);
        let xg = (angle * 1.6 * (1.0 - d / 40.0).max(0.0)).min(0.9)
            * (1.0 - blockers * 0.4).max(0.05)
            * (0.5 + p.sk.shooting * 0.6);
        let power = clamp01(0.45 + d / 45.0);
        let _ = to_goal;
        (xg, target, power)
    }

    fn rng_hint(&self, i: usize) -> f32 {
        // stabile "Laune" pro Spieler, damit nicht jede Entscheidung flackert
        if (self.tick / 60 + i as u64) % 5 == 0 {
            0.6
        } else {
            1.0
        }
    }

    /// Entscheidungen des ballführenden KI-Spielers
    fn ai_carrier(&mut self, i: usize, dt: f32) {
        let team = self.players[i].team;
        let dir = self.teams[team as usize].dir;
        let tac = self.teams[team as usize].tactics.clone();
        let diff = self.difficulty_for(team);
        let p = self.players[i].clone();
        let pressure = self.pressure_on(i);

        // Laufrichtung: Richtung Tor, Gegnern ausweichen
        let goal = self.goal_pos(team);
        let slot = self.slot_of(i);
        let mut want = (goal - p.pos).normalize_or_zero();
        if slot.role == Role::Wing && (p.pos.x * dir) < HALF_L - 22.0 {
            // Flügelspieler bleiben breit
            want = Vec2::new(dir, -p.pos.y.signum() * 0.1).normalize();
        }
        for o in self.on_pitch(1 - team) {
            let d = self.players[o].pos - p.pos;
            let dist = d.length();
            if dist < 6.0 && dist > 0.01 {
                let ahead = d.normalize().dot(want);
                if ahead > -0.2 {
                    want -= d.normalize() * (6.0 - dist) / 6.0 * 1.4;
                }
            }
        }
        // Seitenlinie meiden
        if p.pos.y.abs() > HALF_W - 3.0 {
            want.y -= p.pos.y.signum() * 0.8;
        }
        let want = want.normalize_or(Vec2::new(dir, 0.0));
        let space = self
            .on_pitch(1 - team)
            .iter()
            .map(|&o| self.players[o].pos.distance(p.pos))
            .fold(30.0, f32::min);
        let sprint = space > 6.0 && p.stamina > 0.3;
        {
            // Spieler bleibt hinter dem Ball und treibt ihn mit Kontakten in Laufrichtung
            let behind = self.ball.xy() - want * 0.35;
            let to = behind - p.pos;
            let pl = &mut self.players[i];
            pl.sprint = sprint;
            let top = pl.top_speed(true);
            let ball_ahead = (self.ball.xy() - pl.pos).dot(want) > 0.1;
            pl.want_vel = if !ball_ahead || to.length() > 1.2 {
                to.normalize_or_zero() * top.max(3.0)
            } else {
                want * top
            };
            pl.intent = Intent::Dribble(want, if sprint { 0.85 } else { 0.25 });
        }
        if self.players[i].pending.is_some() {
            // Aktion vorgemerkt: zum Ball laufen
            let to = self.ball.xy() - self.players[i].pos;
            let top = self.players[i].top_speed(true);
            self.players[i].want_vel = to.normalize_or_zero() * top;
            return;
        }

        self.ai_timers[i] -= dt;
        if self.ai_timers[i] > 0.0 {
            return;
        }
        let react = lerp(0.45, 0.18, diff) * lerp(1.3, 0.8, tac.tempo);
        self.ai_timers[i] = react * self.rng.range(0.7, 1.3);

        // 1) Schuss
        let (xg, target, power) = self.shot_value(i);
        let shoot_thr = 0.1 - tac.mentality * 0.04 - if pressure > 0.6 { 0.03 } else { 0.0 };
        if xg > shoot_thr || (xg > 0.05 && p.pos.distance(goal) < 14.0) {
            let mut req = KickReq::new(KickKind::Shot, target);
            let near = p.pos.distance(goal) < 16.0;
            req.power = if near { 0.55 } else { power };
            req.target_z = self.rng.range(0.3, if near { 1.6 } else { 2.0 });
            req.finesse = near && p.sk.curve > 0.6 && self.rng.chance(0.4);
            self.act(i, req);
            return;
        }
        // 2) Klären unter Druck im eigenen Strafraum
        if self.in_own_box(i, p.pos) && pressure > 0.5 {
            let target = p.pos + Vec2::new(dir * 35.0, -p.pos.y.signum() * 15.0);
            let mut req = KickReq::new(KickKind::Clear, target);
            req.power = 0.8;
            self.act(i, req);
            return;
        }
        // 3) Flanke von außen
        let (u, _) = to_rel(p.pos, dir);
        if u > 0.78 && p.pos.y.abs() > 14.0 {
            let mates_in_box = self
                .on_pitch(team)
                .into_iter()
                .filter(|&j| j != i && self.in_box_of(1 - team, self.players[j].pos))
                .count();
            if mates_in_box >= 1 && (self.rng.chance(0.5) || pressure > 0.4 || u > 0.88) {
                let into = -goal.x.signum();
                let t = Vec2::new(
                    goal.x + into * self.rng.range(5.0, 12.0),
                    self.rng.range(-4.0, 4.0),
                );
                let r = self
                    .on_pitch(team)
                    .into_iter()
                    .filter(|&j| j != i)
                    .min_by(|&a, &b| {
                        self.players[a]
                            .pos
                            .distance(t)
                            .partial_cmp(&self.players[b].pos.distance(t))
                            .unwrap()
                    });
                let mut req = KickReq::new(KickKind::Lob, t);
                req.receiver = r;
                req.target_z = 1.7;
                req.finesse = true;
                self.act(i, req);
                return;
            }
        }
        // 4) Pass – eher bei Druck oder hohem Tempo
        let pass_urge = pressure * 0.9 + tac.tempo * 0.25 + if space < 3.0 { 0.4 } else { 0.0 };
        if self.rng.chance(0.12 + pass_urge * 0.6) {
            if self.ai_best_pass(i, pressure > 0.8) {
                return;
            }
        }
        // sonst weiter dribbeln
    }

    /// Torwart hat den Ball in der Hand
    fn ai_keeper_hold(&mut self, k: usize, dt: f32) {
        let team = self.players[k].team;
        self.players[k].want_vel = Vec2::ZERO;
        self.ai_timers[k] -= dt;
        // Mensch-Team: Abwurf per Passtaste möglich
        let human_go = self
            .controllers
            .iter()
            .any(|c| c.team == team && c.pad.held & 0b1 != 0);
        if self.ai_timers[k] > 0.0 && !human_go && self.gk_hold_t < 6.0 {
            return;
        }
        self.ball.held = false;
        let tac = self.teams[team as usize].tactics.clone();
        // kurzer Abwurf zu freiem Verteidiger?
        let short = self
            .on_pitch(team)
            .into_iter()
            .filter(|&j| {
                j != k
                    && self.players[j].pos.distance(self.players[k].pos) < 35.0
                    && self.openness(j) > 5.0
            })
            .max_by(|&a, &b| self.openness(a).partial_cmp(&self.openness(b)).unwrap());
        if let (Some(r), true) = (short, tac.passing_length < 0.65) {
            let mut req = KickReq::new(KickKind::GkThrow, self.players[r].pos);
            req.receiver = Some(r);
            self.kick(k, req);
        } else {
            let fwd = self
                .on_pitch(team)
                .into_iter()
                .filter(|&j| self.slot_of(j).role.attacking())
                .max_by(|&a, &b| self.openness(a).partial_cmp(&self.openness(b)).unwrap());
            let target = fwd.map(|f| self.players[f].pos).unwrap_or(Vec2::ZERO);
            let mut req = KickReq::new(KickKind::GkPunt, target);
            req.receiver = fwd;
            self.kick(k, req);
        }
    }

    /// CPU wechselt müde oder verletzte Spieler aus.
    pub fn cpu_substitutions(&mut self, team: u8) {
        if !matches!(self.phase, Phase::Play | Phase::SetPiece { .. }) {
            return;
        }
        let t = &self.teams[team as usize];
        let queued = self.pending_subs.iter().filter(|s| s.team == team).count() as i32;
        if self.rules.max_subs >= 0 && t.subs_used + queued >= self.rules.max_subs {
            return;
        }
        let minute = self.minute() + if self.half == 2 { 0 } else { 0 };
        let second_half = self.half == 2;
        let mut worst: Option<(usize, f32)> = None;
        for s in 0..11 {
            let Some(g) = t.lineup[s] else { continue };
            if self.pending_subs.iter().any(|p| p.off == g) {
                continue;
            }
            let p = &self.players[g];
            let mut need = 0.0;
            match p.injury {
                Injury::Serious => need = 10.0,
                Injury::Hurt => need = 2.0,
                _ => {}
            }
            if second_half && minute > 55 && p.max_stamina < 0.62 {
                need += (0.62 - p.max_stamina) * 10.0;
            }
            if p.yellow == 1 && second_half && minute > 65 && p.slot_role_defensive(self) {
                need += 0.3;
            }
            if need > 0.5 && worst.map(|w| need > w.1).unwrap_or(true) {
                worst = Some((g, need));
            }
        }
        let Some((off, _)) = worst else { return };
        let code = self.players[off].pos_code.clone();
        let is_gk = self.players[off].is_gk;
        let on = t
            .bench
            .iter()
            .cloned()
            .filter(|&b| !self.pending_subs.iter().any(|p| p.on == b))
            .filter(|&b| self.players[b].is_gk == is_gk)
            .max_by(|&a, &b| {
                let sa = if self.players[a].pos_code == code {
                    1.0
                } else {
                    0.0
                } + self.players[a].base_sk.pace * 0.2
                    + self.players[a].base_sk.passing * 0.2;
                let sb = if self.players[b].pos_code == code {
                    1.0
                } else {
                    0.0
                } + self.players[b].base_sk.pace * 0.2
                    + self.players[b].base_sk.passing * 0.2;
                sa.partial_cmp(&sb).unwrap()
            });
        if let Some(on) = on {
            let _ = self.command(Command::Substitute { team, off, on });
        }
    }
}

trait RoleHelp {
    fn slot_role_defensive(&self, m: &Match) -> bool;
}
impl RoleHelp for Player {
    fn slot_role_defensive(&self, m: &Match) -> bool {
        m.teams[self.team as usize].slots[self.slot.min(10)]
            .role
            .defensive()
    }
}
