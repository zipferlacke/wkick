//! Computer-Intelligenz: Positionsspiel, Pressing, Deckung, Laufwege,
//! Entscheidungen am Ball (Pass/Schuss/Dribbling/Flanke), Torwart-Abwurf,
//! automatische Wechsel der CPU.
use super::env::*;
use super::kick::*;
use super::player::*;
use super::tactics::*;
use super::util::*;
use super::gf::*;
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
        // Ballbesitz, Formation, Deckung, Läufe (Gameplay-Football-KI, sim/gf.rs)
        self.gf_update(dt);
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
            let tac = self.teams[team as usize].tactics.clone();
            let diff = self.difficulty_for(team);

            // Wer geht zum Ball? Passempfänger, sonst der „designierte“ Spieler (kommt zuerst hin);
            // hat der Gegner den Ball, stellen die zwei Nächsten (wenn nah genug)
            let mut chaser = None;
            let mut chase_pt = bx;
            let mut hunters: Vec<usize> = vec![];
            if poss != Some(team) && !self.ball.held {
                if let Some(r) = self
                    .pass_target
                    .filter(|r| self.players[*r].team == team && self.players[*r].on_pitch && self.ball.owner.is_none())
                {
                    chaser = Some(r);
                    chase_pt = self.intercept_time(r).1;
                } else if let Some(d) = self
                    .gf
                    .designated
                    .filter(|&d| self.players[d].team == team && self.ball.owner.is_none())
                {
                    if !self.players[d].is_gk || self.in_own_box(d, bx) {
                        chaser = Some(d);
                        chase_pt = self.intercept_time(d).1;
                    }
                }
                if chaser.is_none() {
                    hunters = mates
                        .iter()
                        .cloned()
                        .filter(|&j| !humans.contains(&j) && self.gf_is_hunter(j))
                        .collect();
                    hunters.sort_by(|&a, &b| {
                        self.players[a].pos.distance(bx).partial_cmp(&self.players[b].pos.distance(bx)).unwrap().then(a.cmp(&b))
                    });
                    // der Nächste stellt den Ballführenden (bzw. geht zum Ball), der andere sichert ab
                    if let Some(&h) = hunters.first() {
                        if self.ball.owner.is_some() || self.players[h].pos.distance(bx) < 6.0 {
                            chaser = Some(h);
                            chase_pt = if self.ball.owner.is_some() { bx } else { self.intercept_time(h).1 };
                        }
                    }
                }
            }
            // Pressing-Anforderung (Mensch) oder hohes Pressing: zweiter Spieler läuft mit an
            let opp_has = poss == Some(1 - team) && !self.ball.held;
            let mut second = hunters.iter().cloned().find(|&h| Some(h) != chaser);
            if second.is_none() && opp_has && (tac.pressing > 0.62 || self.teams[team as usize].press_call > 0.0) {
                second = mates
                    .iter()
                    .cloned()
                    .filter(|&i| Some(i) != chaser && !self.players[i].is_gk && !humans.contains(&i))
                    .min_by(|&a, &b| self.players[a].pos.distance(bx).partial_cmp(&self.players[b].pos.distance(bx)).unwrap());
            }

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
                // Tempo nach Gameplay Football (Abstand · 2,6, „faul“ weit weg vom Geschehen)
                let mut gf_v: Option<f32> = None;
                if Some(i) == chaser {
                    target = if p.pos.distance(bx) < 4.0 { bx } else { chase_pt };
                    sprint = true;
                    urgent = true;
                    if self.ball.last_touch == Some(i) {
                        // eigener vorgelegter Ball: weiter treiben
                        let g = (self.goal_pos(team) - p.pos).normalize_or_zero();
                        self.players[i].intent = Intent::Dribble(g, 0.6);
                    } else if self.in_own_box(i, bx) && self.pressure_on(i) > 0.4 && self.ball.vel.length() > 4.0 {
                        self.players[i].intent = Intent::Clear;
                    }
                    // Pressing: ballführenden Gegner stellen
                    if let Some(o) = self.ball.owner {
                        let op = self.players[o].clone();
                        let own = self.own_goal(team);
                        let d = p.pos.distance(op.pos);
                        // Abfangpunkt auf der Linie Gegner–Tor (GetDefendPosition)
                        let fut = self.gf_defend_position(i, o, 0.0);
                        let to_own = (own - op.pos).normalize_or_zero();
                        // steht er zwischen Gegner und Tor? (dann stellen, sonst zurücksprinten)
                        let goal_side_now = (p.pos - op.pos).dot(to_own) > 1.0 && d > 1.3;
                        let op_goal_d = op.pos.distance(own);
                        let help = mates.iter().any(|&j| j != i && !self.players[j].is_gk && self.players[j].pos.distance(op.pos) < 4.5);
                        let mut engage = true;
                        if goal_side_now && d < 7.0 && op.vel.length() < 5.5 {
                            // Verzögern: Abstand halten, rückwärts mitlaufen, den Weg zum Tor zustellen –
                            // erst angreifen, wenn Hilfe da ist, er nah am Tor ist oder zögert
                            self.players[i].jockey_t += dt;
                            let jt = self.players[i].jockey_t;
                            let gap = if help || op_goal_d < 22.0 || jt > 2.5 { 1.1 } else { 2.3 - (jt * 0.3).min(0.8) };
                            target = op.pos + op.vel * 0.25 + to_own * gap;
                            sprint = op.vel.length() > 5.5 || d > 4.0;
                            engage = help || op_goal_d < 22.0 || jt > 2.5 || op.vel.length() < 1.5 || d < 1.5;
                            self.players[i].look = Some(angle_of(op.pos - p.pos));
                        } else {
                            // überlaufen: im Vollsprint auf den Abfangpunkt zwischen Gegner und Tor
                            self.players[i].jockey_t = 0.0;
                            target = if d > 2.2 { fut } else { self.ball.xy() };
                            sprint = true;
                        }
                        // Zweikampf (_InterfereCommand): nur, wenn man an den Ball kommen kann
                        let opp_between = {
                            let me_opp = (op.pos + op.vel * 0.1 - (p.pos + p.vel * 0.1)).normalize_or_zero();
                            let opp_ball = (self.gf_ball_pred(0.1) - (op.pos + op.vel * 0.1)).normalize_or_zero();
                            me_opp.dot(opp_ball)
                        };
                        let could_win = 1.0 - (opp_between * 0.5 + 0.5);
                        let in_front = (p.pos - op.pos).normalize_or_zero().dot(op.vel.normalize_or_zero()) > 0.3;
                        let rate = (0.6 + tac.pressing * 1.2 + diff * 0.8 + if in_front { 2.0 } else { 0.0 })
                            * if self.advantage.is_some() { 0.0 } else { 1.0 }
                            * if engage && could_win >= 0.2 { 1.0 } else { 0.0 };
                        if d < 1.35 && self.rng.chance(dt * rate) {
                            let wet_slide = self.env.wetness * 0.3;
                            let behind = (p.pos - op.pos).normalize_or_zero().dot(op.facing_dir()) < -0.4;
                            if !behind && could_win >= 0.7 && self.rng.chance(0.12 + wet_slide + p.sk.aggression * 0.1) && !self.in_own_box(i, op.pos) {
                                let dirv = (self.ball.xy() - p.pos).normalize_or(p.facing_dir());
                                self.start_slide(i, dirv);
                            } else {
                                self.try_tackle(i, true);
                            }
                            continue;
                        }
                    }
                } else if Some(i) == second {
                    // zweiter Mann: Abfangpunkt bzw. Passweg zum nächsten Anspielpartner
                    target = match (self.gf_hunter_target(i), self.ball.owner) {
                        (Some(h), _) => h,
                        (None, Some(o)) => self.gf_defend_position(i, o, 3.0),
                        _ => bx,
                    };
                    let d = target.distance(p.pos);
                    gf_v = Some((d * DIST_TO_VEL).min(SPRINT_V));
                } else if slot.role == Role::Gk {
                    let (t, v) = self.gf_goalie(i);
                    target = t;
                    gf_v = Some(v);
                } else {
                    let (t, v) = self.gf_strategy(i);
                    target = t;
                    gf_v = Some(v);
                }
                let pl = &mut self.players[i];
                let to = target - pl.pos;
                let d = to.length();
                let max = pl.top_speed(false) / if pl.sprint { 1.0 } else { 0.72 };
                let speed = if let Some(v) = gf_v {
                    pl.sprint = v > WALK_SPRINT_SWITCH && d > 1.5;
                    let top = pl.top_speed(false);
                    if v < 0.6 && d < 0.4 {
                        0.0
                    } else {
                        v.min(top)
                    }
                } else {
                    pl.sprint = sprint && d > 1.5;
                    // ankommen: abbremsen (beim Ballholen erst kurz vor dem Abfangpunkt)
                    if urgent {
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
                        let jog = if d < 3.0 { 1.8 + d * 0.5 } else if d < 10.0 { 4.2 } else { 5.2 };
                        (d * 1.2).min(jog).min(max)
                    }
                };
                pl.want_vel = to.normalize_or_zero() * speed;
                // wer kaum läuft, schaut zum Ball (Körper offen zum Spiel)
                if speed < 1.5 && pl.vel.length() < 1.8 {
                    pl.look = Some(angle_of(bx - pl.pos));
                }
            }
        }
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



    /// Entscheidungen des ballführenden KI-Spielers (GetOnTheBallCommands aus Gameplay Football):
    /// Dribbling per Kraftfeld (Gegnern und Linien ausweichen, zum Tor ziehen), Pass zum taktisch
    /// besser stehenden Mitspieler mit sicherer Passbahn, Befreiungsschlag, Schuss
    fn ai_carrier(&mut self, i: usize, dt: f32) {
        let team = self.players[i].team;
        let tac = self.teams[team as usize].tactics.clone();
        let diff = self.difficulty_for(team);
        let (want, mut v) = self.gf_dribble(i);
        // mit Ball: meist im Trab (enger Ballkontakt), zügiger nur mit Raum vor sich,
        // Sprint mit Ball nur in viel freiem Raum (Konter)
        {
            let (fwd_space, _, _) = self.gf_tactical_pub(i);
            let cap = if fwd_space > 0.85 && self.players[i].sprint_energy > 0.4 {
                SPRINT_V
            } else if fwd_space > 0.6 {
                WALK_V
            } else {
                DRIBBLE_V
            };
            v = v.min(cap);
        }
        let want = want.normalize_or(Vec2::new(self.teams[team as usize].dir, 0.0));
        {
            let sprint = v > WALK_SPRINT_SWITCH && self.players[i].sprint_energy > 0.15;
            // Spieler bleibt hinter dem Ball und treibt ihn mit Kontakten in Laufrichtung
            let behind = self.ball.xy() - want * 0.35;
            let to = behind - self.players[i].pos;
            let pl = &mut self.players[i];
            pl.sprint = sprint;
            let top = pl.top_speed(true).min(v.max(DRIBBLE_V));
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
        // Reaktionszeit (Schwierigkeit, Spieltempo)
        self.ai_timers[i] -= dt;
        if self.ai_timers[i] > 0.0 {
            return;
        }
        let react = lerp(0.3, 0.12, diff) * lerp(1.25, 0.85, tac.tempo);
        self.ai_timers[i] = react * self.rng.range(0.7, 1.3);
        self.gf_on_the_ball(i);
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
