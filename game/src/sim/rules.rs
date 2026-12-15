//! Regeln: Tor, Aus, Abseits, Zweikämpfe, Fouls, Karten, Verletzungen,
//! Standardsituationen und Torwart-Aktionen.
use super::env::*;
use super::events::GameEvent;
use super::kick::*;
use super::player::*;
use super::tactics::*;
use super::util::*;
use super::{Match, Phase, SetPieceKind};

/// Drehtempo beim Zielen am ruhenden Ball (rad/s)
const SP_TURN: f32 = 2.2;

impl Match {
    pub fn rules_step(&mut self, dt: f32) {
        // Grätschen-Merker aufräumen
        let sliding: Vec<usize> = self
            .slide_won
            .iter()
            .cloned()
            .filter(|&i| matches!(self.players[i].state, PState::Slide { .. }))
            .collect();
        self.slide_won = sliding;
        self.slide_contacts();
        self.keeper_ai(dt);

        if let Some((team, t)) = self.advantage {
            let t = t - dt;
            self.advantage = if t <= 0.0 { None } else { Some((team, t)) };
        }
        if !matches!(self.phase, Phase::Play) {
            return;
        }
        self.check_ball_out();
    }

    // ---------------------------------------------------------- Tor & Aus

    fn check_ball_out(&mut self) {
        let b = self.ball.pos;
        // Tor?
        if self.ball.goal_side != 0.0 && b.x.abs() > HALF_L + BALL_R {
            let side = self.ball.goal_side;
            let scoring = if self.teams[0].dir == side { 0u8 } else { 1u8 };
            self.goal_scored(scoring);
            return;
        }
        if self.ball.held
            || self.ball.owner.is_some() && b.x.abs() <= HALF_L + 0.3 && b.y.abs() <= HALF_W + 0.3
        {
            return;
        }
        let last = self.ball.last_touch_team;
        if b.y.abs() > HALF_W + BALL_R {
            let spot = Vec2::new(
                b.x.clamp(-HALF_L + 0.5, HALF_L - 0.5),
                b.y.signum() * HALF_W,
            );
            self.event(GameEvent::Whistle { kind: "short" });
            self.set_piece(SetPieceKind::ThrowIn, 1 - last, spot);
        } else if b.x.abs() > HALF_L + BALL_R {
            let side = b.x.signum();
            // Team, dessen Tor auf dieser Seite steht
            let defending = if self.teams[0].dir == side { 1u8 } else { 0u8 };
            self.event(GameEvent::Whistle { kind: "short" });
            if last == defending {
                let spot = Vec2::new(side * HALF_L, b.y.signum() * HALF_W);
                self.teams[(1 - defending) as usize].stats.corners += 1;
                self.set_piece(SetPieceKind::Corner, 1 - defending, spot);
            } else {
                let spot = Vec2::new(side * (HALF_L - SIX_L), b.y.signum() * (SIX_HALF_W - 1.0));
                self.set_piece(SetPieceKind::GoalKick, defending, spot);
            }
        }
    }

    fn goal_scored(&mut self, team: u8) {
        self.teams[team as usize].score += 1;
        let scorer_idx = self.ball.last_touch;
        let own = scorer_idx
            .map(|i| self.players[i].team != team)
            .unwrap_or(false);
        let name = scorer_idx
            .map(|i| self.players[i].name.clone())
            .unwrap_or_default();
        if let Some(i) = scorer_idx {
            if !own {
                self.players[i].goals += 1;
            }
        }
        let minute = self.minute();
        self.event(GameEvent::Goal {
            team,
            scorer: name,
            minute,
            own_goal: own,
        });
        self.event(GameEvent::Whistle { kind: "short" });
        self.phase = Phase::Goal { team, t: 0.0 };
        self.ball.owner = None;
        self.stoppage_counter += 0.5;
        self.execute_pending_subs(false);
    }

    // ------------------------------------------------------------ Abseits

    /// Beim Abspiel: alle Mitspieler im Abseits markieren.
    pub fn mark_offside(&mut self, kicker: usize) {
        self.offside_marks.clear();
        self.offside_team = None;
        if !self.rules.offside {
            return;
        }
        let team = self.players[kicker].team;
        let dir = self.teams[team as usize].dir;
        let ball_x = self.ball.pos.x * dir;
        // zweitletzter Verteidiger (inkl. Torwart)
        let mut defs: Vec<f32> = self
            .on_pitch(1 - team)
            .iter()
            .map(|&j| self.players[j].pos.x * dir)
            .collect();
        defs.sort_by(|a, b| b.partial_cmp(a).unwrap());
        let second_last = defs.get(1).cloned().unwrap_or(HALF_L);
        for j in self.on_pitch(team) {
            if j == kicker {
                continue;
            }
            let x = self.players[j].pos.x * dir;
            if x > 0.0 && x > ball_x + 0.2 && x > second_last + 0.2 {
                self.offside_marks.push(j);
            }
        }
        if !self.offside_marks.is_empty() {
            self.offside_team = Some(team);
        }
    }

    /// Spieler berührt den Ball – stand er beim Abspiel im Abseits?
    pub fn check_offside_touch(&mut self, i: usize) -> bool {
        if !self.offside_marks.contains(&i) || !matches!(self.phase, Phase::Play) {
            return false;
        }
        let team = self.players[i].team;
        let pos = self.players[i].pos;
        let name = self.players[i].name.clone();
        self.teams[team as usize].stats.offsides += 1;
        self.event(GameEvent::Whistle { kind: "short" });
        self.event(GameEvent::Offside { team, player: name });
        self.set_piece(SetPieceKind::IndirectFreeKick, 1 - team, pos);
        true
    }

    // ------------------------------------------------------- Zweikämpfe

    /// Stehendes Tackling: das Bein wird ausgestreckt. Trifft es den Ball,
    /// entscheidet die Ballberührung (touch.rs); trifft es nur den Gegner → Foulgefahr.
    pub fn try_tackle(&mut self, t: usize, _ai: bool) {
        let team = self.players[t].team;
        // zum Ball drehen und ein Stück hineinstellen (Ausfallschritt)
        let to_ball = self.ball.xy() - self.players[t].pos;
        if to_ball.length() < 1.8 && self.ball.pos.z < 0.6 {
            self.players[t].facing = angle_of(to_ball);
            let lunge = to_ball.normalize_or_zero() * (to_ball.length() - 0.75).clamp(0.0, 1.0) * 4.0;
            self.players[t].vel = self.players[t].vel * 0.5 + lunge;
        }
        self.players[t].state = PState::Tackle { t: 0.45 };
        self.show_act(t, vec!["interfere"], None);
        let tp = self.players[t].clone();
        let leg = tp.pos + tp.facing_dir() * 0.75;
        // Ball in Reichweite des Ausfallschritts: Kontakt entscheidet sich in touches() – kein Foul
        let ball_reach = leg.distance(self.ball.xy()) < 0.65 && self.ball.pos.z < 0.6;
        let lunge_reach = to_ball.length() < 1.8 && self.ball.pos.z < 0.6;
        if ball_reach || lunge_reach {
            return;
        }
        // Gegner im Weg, Ball nicht erreichbar → Foul möglich
        let victim = self
            .on_pitch(1 - team)
            .into_iter()
            .filter(|&o| self.players[o].pos.distance(leg) < 0.7)
            .min_by(|&a, &b| {
                self.players[a]
                    .pos
                    .distance(leg)
                    .partial_cmp(&self.players[b].pos.distance(leg))
                    .unwrap()
            });
        if let Some(o) = victim {
            let op = self.players[o].clone();
            let behind = clamp01((tp.pos - op.pos).normalize_or_zero().dot(op.facing_dir()) * -1.0);
            // nur den Gegner getroffen: von hinten fast immer Foul, von vorn/seitlich selten
            let p_foul = (0.08
                + behind * 0.55
                + tp.sk.aggression * 0.08
                + (1.0 - tp.sk.tackling) * 0.1
                + (1.0 - self.env.surface_at(tp.pos).grip) * 0.2)
                .clamp(0.03, 0.9);
            if self.rng.chance(p_foul) {
                let sev = 0.15 + behind * 0.35 + tp.sk.aggression * 0.2 + self.rng.f32() * 0.25;
                self.foul_reason = if behind > 0.5 { "von hinten in die Beine" } else { "Gegner statt Ball getroffen" };
                self.foul(t, o, sev);
            }
        }
    }

    pub fn start_slide(&mut self, i: usize, dir: Vec2) {
        // Ball in der Nähe und grob in Richtung: genau auf den Ball zielen
        let to_ball = self.ball.xy() - self.players[i].pos;
        let dir = if to_ball.length() < 5.0 && to_ball.normalize_or_zero().dot(dir) > 0.5 {
            to_ball.normalize()
        } else {
            dir
        };
        let p = &mut self.players[i];
        let sp = (p.vel.length() + 2.2).clamp(4.5, 10.0);
        p.vel = dir * sp;
        p.facing = angle_of(dir);
        p.state = PState::Slide { t: 0.75, dir };
        if self.ball.owner == Some(i) {
            self.ball.owner = None;
        }
        self.show_act(i, vec!["sliding"], None);
    }

    /// Grätschen treffen Gegner: Foul, wenn der Ball nicht zuerst gespielt wurde.
    fn slide_contacts(&mut self) {
        let sliders: Vec<usize> = self
            .all_on_pitch()
            .into_iter()
            .filter(|&i| matches!(self.players[i].state, PState::Slide { .. }))
            .collect();
        for s in sliders {
            let PState::Slide { t, dir } = self.players[s].state else {
                continue;
            };
            if t > 0.7 {
                continue;
            }
            let foot = self.players[s].pos + dir * 0.6;
            let team = self.players[s].team;
            for o in self.on_pitch(1 - team) {
                let op = &self.players[o];
                if matches!(op.state, PState::Fallen { .. })
                    || op.is_gk && matches!(op.state, PState::Dive { .. })
                {
                    continue;
                }
                if op.pos.distance(foot) < 0.75 {
                    let won = self.slide_won.contains(&s);
                    let behind = clamp01(
                        (self.players[s].pos - op.pos)
                            .normalize_or_zero()
                            .dot(op.facing_dir())
                            * -1.0,
                    );
                    let sk = &self.players[s].sk;
                    if won && behind < 0.5 && self.rng.chance(0.75 + sk.tackling * 0.2) {
                        // sauber: Gegner kommt zu Fall, kein Foul
                        self.players[o].state = PState::Fallen { t: 0.8 };
                    } else {
                        let speed = self.players[s].vel.length();
                        // rücksichtslos (von hinten, schnell) = Gelb; Rot nur bei übermäßiger Härte
                        let sev = 0.2
                            + behind * 0.35
                            + sk.aggression * 0.12
                            + speed * 0.008
                            + self.rng.f32() * 0.1
                            + if won { -0.25 } else { 0.0 };
                        self.foul_reason = if behind > 0.5 { "Grätsche von hinten" } else if won { "Grätsche – Gegner nach dem Ball getroffen" } else { "Grätsche – Ball verfehlt" };
                        self.foul(s, o, sev.clamp(0.1, 1.0));
                        // Grätsche zu Ende
                        self.players[s].state = PState::Fallen { t: 0.5 };
                    }
                    break;
                }
            }
        }
    }

    /// Körperkontakt: starke Spieler können den Ballführenden vom Ball trennen.
    pub fn handle_body_contacts(&mut self, contacts: Vec<(usize, usize, f32)>) {
        let Some(o) = self.ball.owner else { return };
        for (a, b, impact) in contacts {
            let (carrier, other) = if a == o {
                (a, b)
            } else if b == o {
                (b, a)
            } else {
                continue;
            };
            if self.players[other].team == self.players[carrier].team || impact < 1.5 {
                continue;
            }
            let sc =
                self.players[carrier].sk.strength * 0.6 + self.players[carrier].sk.dribbling * 0.4;
            let so = self.players[other].sk.strength * 0.7 + self.players[other].sk.tackling * 0.3;
            if self
                .rng
                .chance((so - sc + 0.3).clamp(0.05, 0.6) * 0.15 * impact.min(4.0))
            {
                self.ball.owner = None;
                self.players[carrier].touch_cd = 0.3;
                // Rempler kann auch Foul sein
                if self
                    .rng
                    .chance(0.08 * self.players[other].sk.aggression * impact.min(3.0))
                {
                    self.foul_reason = "Rempler";
                    self.foul(other, carrier, 0.2);
                }
            }
        }
    }

    /// Foul verarbeiten: Freistoß/Elfmeter, Vorteil, Karten, Verletzung.
    pub fn foul(&mut self, offender: usize, victim: usize, severity: f32) {
        let ot = self.players[offender].team;
        let vt = self.players[victim].team;
        self.players[victim].state = PState::Fallen { t: 1.0 + severity };
        // GF: nach einer Grätsche fällt der Gefoulte richtig (TripMe Typ 3), sonst Stolpern/Fallen (2)
        let slide = matches!(self.players[offender].state, PState::Slide { .. });
        // Stoß: vom Foulenden zum Gefoulten, dazu sein eigener Schwung
        let push = (self.players[victim].pos - self.players[offender].pos).normalize_or_zero() + self.players[victim].vel * 0.1;
        self.request_trip(victim, if slide || severity > 0.55 { 3 } else { 2 }, push);
        let was_carrier = self.ball.owner == Some(victim);
        if was_carrier {
            self.ball.owner = None;
        }
        if !self.rules.fouls {
            return;
        }
        let reason = std::mem::replace(&mut self.foul_reason, "");
        if !reason.is_empty() {
            let n = self.players[offender].name.clone();
            self.event(GameEvent::Message { text: format!("Foul {n}: {reason}") });
        }
        self.players[offender].fouls += 1;
        self.teams[ot as usize].stats.fouls += 1;
        let spot = self.players[victim].pos;
        let penalty = self.in_box_of(ot, spot);

        // Notbremse: letzter Mann, klare Torchance
        let goal = self.goal_pos(vt);
        let dist_goal = spot.distance(goal);
        let defenders_between = self
            .on_pitch(ot)
            .iter()
            .filter(|&&j| j != offender && !self.players[j].is_gk)
            .filter(|&&j| self.players[j].pos.distance(goal) < dist_goal)
            .count();
        let dogso = was_carrier && defenders_between == 0 && dist_goal < 30.0;

        // Karten
        if self.rules.cards {
            let name = self.players[offender].name.clone();
            let red =
                severity > 0.88 || (dogso && !penalty) || (dogso && penalty && severity > 0.5);
            // Grätsche/Tritt von hinten ist immer mindestens Gelb (rücksichtslos)
            let from_behind = reason.contains("von hinten");
            let yellow = !red
                && (from_behind
                    || severity > 0.55 && self.rng.chance(0.4 + severity * 0.6)
                    || (dogso && penalty)
                    || (self.players[offender].fouls >= 3 && self.rng.chance(0.4)));
            if red {
                self.send_off(offender);
                self.show_card(offender, "red");
                self.event(GameEvent::Card {
                    team: ot,
                    player: name,
                    color: "red",
                });
            } else if yellow {
                self.players[offender].yellow += 1;
                self.teams[ot as usize].stats.yellow += 1;
                if self.players[offender].yellow >= 2 {
                    self.event(GameEvent::Card {
                        team: ot,
                        player: name,
                        color: "yellow_red",
                    });
                    self.send_off(offender);
                    self.show_card(offender, "yellow");
                } else {
                    self.show_card(offender, "yellow");
                    self.event(GameEvent::Card {
                        team: ot,
                        player: name,
                        color: "yellow",
                    });
                }
            }
        }

        // Verletzung
        if self.rules.injuries {
            let prone = self.players[victim].sk.injury_prone;
            let p_inj = severity * severity * 0.45 * (0.5 + prone);
            if self.rng.chance(p_inj) {
                let r = self.rng.f32();
                let sev = if r < 0.68 {
                    Injury::Knock {
                        remaining: self.rng.range(240.0, 900.0),
                    }
                } else if r < 0.93 {
                    Injury::Hurt
                } else {
                    Injury::Serious
                };
                self.injure(victim, sev);
            }
        }

        // Vorteil: Mitspieler des Gefoulten ist am Ball und kein Gegner nah dran
        let mut advantage = false;
        if !penalty && severity < 0.85 && self.players[victim].injury != Injury::Serious {
            let bx = self.ball.xy();
            let mate_near = self
                .on_pitch(vt)
                .iter()
                .any(|&j| j != victim && self.players[j].pos.distance(bx) < 3.0);
            let opp_near = self
                .on_pitch(ot)
                .iter()
                .any(|&j| self.players[j].pos.distance(bx) < 2.5);
            let attacking_half = spot.x * self.teams[vt as usize].dir > 0.0;
            advantage = mate_near && !opp_near && attacking_half;
        }
        let (on, vn) = (
            self.players[offender].name.clone(),
            self.players[victim].name.clone(),
        );
        self.event(GameEvent::Foul {
            team: ot,
            player: on,
            victim: vn,
            penalty,
            advantage,
        });
        if advantage {
            self.advantage = Some((vt, 2.5));
            return;
        }
        self.event(GameEvent::Whistle { kind: "short" });
        if penalty {
            let gx = self.goal_pos(vt).x;
            let spot = Vec2::new(gx - gx.signum() * PEN_SPOT, 0.0);
            self.set_piece(SetPieceKind::Penalty, vt, spot);
        } else {
            self.set_piece(SetPieceKind::FreeKick, vt, spot);
        }
    }

    fn send_off(&mut self, i: usize) {
        let t = self.players[i].team as usize;
        self.players[i].red = true;
        self.players[i].on_pitch = false;
        // geht vom Platz (sichtbar), statt zu verschwinden
        self.players[i].leaving = true;
        self.teams[t].stats.red += 1;
        if let Some(s) = self.teams[t].lineup.iter().position(|&g| g == Some(i)) {
            self.teams[t].lineup[s] = None;
        }
        if self.ball.owner == Some(i) {
            self.ball.owner = None;
        }
        self.pending_subs.retain(|s| s.off != i);
        // Torwart vom Platz: ein Feldspieler geht ins Tor
        if self.players[i].is_gk {
            let gk_slot = self.teams[t]
                .slots
                .iter()
                .position(|s| s.role == Role::Gk)
                .unwrap_or(0);
            if let Some(s) = (1..11).rev().find(|&s| self.teams[t].lineup[s].is_some()) {
                let g = self.teams[t].lineup[s].unwrap();
                self.teams[t].lineup[s] = None;
                self.teams[t].lineup[gk_slot] = Some(g);
                self.players[g].slot = gk_slot;
                self.players[g].is_gk = true;
            }
        }
    }

    // ---------------------------------------------------------- Torwart

    pub fn keeper_contact(&mut self, k: usize) {
        let slick = self.env.ball_slickness();
        let p = self.players[k].clone();
        let speed = self.ball.vel.length();
        let diving = matches!(p.state, PState::Dive { .. });
        // Rückpass mit dem Fuß darf nicht gefangen werden
        let back_pass = self
            .ball
            .last_touch
            .map(|l| self.players[l].team == p.team && l != k)
            .unwrap_or(false)
            && self.pass_from.is_some();
        if back_pass {
            self.trap(k, 1.0);
            return;
        }
        let handling = p.sk.gk_handling * (1.0 - slick * 0.35);
        let p_catch =
            (handling * 1.1 - speed / 40.0 - if diving { 0.25 } else { 0.0 }).clamp(0.05, 0.97);
        let shot = self.last_kick_power > 0.3
            && self
                .ball
                .last_touch
                .map(|l| self.players[l].team != p.team)
                .unwrap_or(false);
        if self.rng.chance(p_catch) || speed < 6.0 {
            self.touch_by(k);
            self.ball.held = true;
            self.ball.owner = None;
            self.ball.vel = Vec3::ZERO;
            self.gk_hold_t = 0.0;
            self.offside_marks.clear();
            self.ai_timers[k] = self.rng.range(1.5, 3.0);
            if shot {
                self.event(GameEvent::Save {
                    team: p.team,
                    keeper: p.name.clone(),
                    caught: true,
                });
            }
        } else {
            // Abwehren / Abklatschen – schräg weg vom Tor
            let own = self.own_goal(p.team);
            let away = (self.ball.xy() - own).normalize_or(Vec2::new(-own.x.signum(), 0.0));
            let side = Vec2::new(-away.y, away.x) * self.rng.range(-1.0, 1.0);
            let v = (away + side).normalize() * speed * self.rng.range(0.25, 0.5);
            self.ball.vel = Vec3::new(v.x, v.y, self.rng.range(0.5, 4.0));
            self.ball.goal_side = 0.0;
            self.touch_by(k);
            self.players[k].touch_cd = 0.5;
            if shot {
                self.event(GameEvent::Save {
                    team: p.team,
                    keeper: p.name.clone(),
                    caught: false,
                });
            }
        }
        self.last_kick_power = 0.0;
    }

    /// Torwart erkennt Schüsse und springt.
    fn keeper_ai(&mut self, _dt: f32) {
        if self.ball.owner.is_some() || self.ball.held {
            return;
        }
        for team in 0..2u8 {
            let Some(k) = self.keeper(team) else { continue };
            if !self.players[k].can_act() {
                continue;
            }
            // Rückpass zum eigenen Torwart: mit dem Fuß annehmen, nicht hechten
            if self.pass_target == Some(k) && self.ball.last_touch_team == team {
                continue;
            }
            let own = self.own_goal(team);
            // Schuss aufs Tor: vorhergesagte Bahn kreuzt die Torlinie im Rahmen
            let toward = self.ball.vel.x * own.x.signum() > 6.0;
            if !toward {
                continue;
            }
            let kp = self.players[k].pos;
            let reflex = self.players[k].sk.gk_reflexes;
            let mut hit: Option<(Vec3, f32)> = None;
            for (n, bp) in self.ball_path.iter().enumerate() {
                // Ebene des Torwarts
                if (bp.x - kp.x) * own.x.signum() >= 0.0 {
                    hit = Some((*bp, (n + 1) as f32 * 0.1));
                    break;
                }
            }
            let Some((pt, t)) = hit else { continue };
            // fliegt der Ball überhaupt in Richtung Tor?
            let line_pt = self
                .ball_path
                .iter()
                .find(|bp| bp.x.abs() >= HALF_L)
                .cloned();
            let on_goal = line_pt
                .map(|l| l.y.abs() < GOAL_HALF_W + 0.3 && l.z < GOAL_H + 0.3)
                .unwrap_or(false);
            if !on_goal || t > 1.2 {
                continue;
            }
            let lateral = Vec2::new(pt.x, pt.y) - kp;
            let reach = 0.9 + self.players[k].sk.gk_diving * 1.9;
            // Reaktionszeit
            let react = 0.25 - reflex * 0.15 + self.env.visibility().recip() * 0.02;
            if lateral.length() > 0.7 && t > react * 0.5 {
                let dir = lateral.normalize();
                let reachable = lateral.length() < reach + (t - react).max(0.0) * 4.5;
                let tgt = if reachable { lateral } else { dir * reach };
                let sp = tgt.length() / t.max(0.25);
                self.players[k].vel = dir * sp.min(7.0);
                self.players[k].facing = angle_of(-own.normalize_or_zero());
                self.players[k].state = PState::Dive {
                    t: 0.9,
                    dir,
                    height: pt.z,
                };
                self.players[k].z = pt.z.min(1.8);
            }
        }
    }

    // ------------------------------------------------- Standardsituationen

    /// Standard ohne vorherigen Abpfiff (Szenen, Tests, Menü): keine Auslauf-Pause
    pub fn set_piece_direct(&mut self, kind: SetPieceKind, team: u8, spot: Vec2) {
        self.set_piece(kind, team, spot);
        self.sp_stopping = false;
    }

    pub fn set_piece(&mut self, kind: SetPieceKind, team: u8, spot: Vec2) {
        self.traube = None;
        self.ball.place(spot);
        self.ball.last_touch_team = 1 - team;
        self.offside_marks.clear();
        self.offside_team = None;
        self.pass_target = None;
        self.advantage = None;
        self.gk_dive = None;
        for p in &mut self.players {
            if matches!(
                p.state,
                PState::Slide { .. } | PState::Dive { .. } | PState::Tackle { .. }
            ) {
                p.state = PState::Normal;
            }
            p.z = 0.0;
        }
        let taker = self.choose_taker(kind, team, spot);
        let delay = self.rng.range(1.2, 2.4);
        // GF: nach dem Pfiff erst auslaufen und stehen (Referee: prepareTime = Pfiff + 2 s)
        // nur wenn wirklich aus dem laufenden Spiel abgepfiffen wird
        self.sp_stop_t = 0.0;
        self.sp_stopping = kind != SetPieceKind::KickOff && matches!(self.phase, Phase::Play);
        self.sp_call = None;
        self.sp_aimed = false;
        self.sp_view_alt = false;
        // Abstoß: Torwart schickt die Mannschaft auf eine Seite (dorthin geht der lange Ball)
        self.gk_side = 0.0;
        if kind == SetPieceKind::GoalKick {
            let opp_y: f32 = self.on_pitch(1 - team).iter().map(|&j| self.players[j].pos.y).sum::<f32>();
            // auf die Seite mit weniger Gegnern, sonst zufällig
            self.gk_side = if opp_y.abs() > 15.0 { -opp_y.signum() } else if self.rng.chance(0.5) { 1.0 } else { -1.0 };
        }
        self.phase = Phase::SetPiece {
            kind,
            team,
            spot,
            t: 0.0,
            taker,
            ai_delay: delay,
        };
        if kind != SetPieceKind::KickOff {
            self.event(GameEvent::SetPiece {
                kind: kind.name(),
                team,
            });
        }
        self.execute_pending_subs(false);
        // Menschen übernehmen den Schützen
        if let Some(tk) = taker {
            for c in &mut self.controllers {
                if c.team == team {
                    c.active = Some(tk);
                }
            }
        }
    }

    fn choose_taker(&self, kind: SetPieceKind, team: u8, spot: Vec2) -> Option<usize> {
        let mates = self.on_pitch(team);
        if kind == SetPieceKind::GoalKick {
            return self.keeper(team).or_else(|| mates.first().cloned());
        }
        let field: Vec<usize> = mates
            .iter()
            .cloned()
            .filter(|&i| !self.players[i].is_gk)
            .collect();
        let score = |i: usize| -> f32 {
            let p = &self.players[i];
            let d = p.pos.distance(spot);
            match kind {
                SetPieceKind::Penalty => -(p.sk.shooting * 2.0 + p.sk.control),
                SetPieceKind::FreeKick if spot.distance(self.goal_pos(team)) < 30.0 => {
                    -(p.sk.curve * 2.0 + p.sk.shooting)
                }
                SetPieceKind::Corner => -(p.sk.curve + p.sk.passing) * 1.5 + d * 0.02,
                SetPieceKind::KickOff => {
                    let s = self.slot_of(i);
                    if s.role == Role::Fwd {
                        0.0
                    } else {
                        10.0 + d
                    }
                }
                _ => d,
            }
        };
        field
            .into_iter()
            .min_by(|&a, &b| score(a).partial_cmp(&score(b)).unwrap())
    }

    /// Positionen während einer Standardsituation
    pub fn setpiece_target(&self, i: usize) -> Vec2 {
        let Phase::SetPiece {
            kind,
            team,
            spot,
            taker,
            ..
        } = self.phase.clone()
        else {
            return self.players[i].pos;
        };
        let p = &self.players[i];
        let my = p.team;
        let dir = self.teams[my as usize].dir;
        let slot = self.slot_of(i);
        if Some(i) == taker {
            let back = match kind {
                SetPieceKind::ThrowIn => Vec2::new(0.0, spot.y.signum() * 0.4),
                SetPieceKind::Corner => Vec2::new(spot.x.signum() * 0.6, spot.y.signum() * 0.6),
                _ => {
                    let g = self.goal_pos(team);
                    -(g - spot).normalize_or_zero() * 0.6
                }
            };
            return spot + back;
        }
        let attacking = my == team;
        let goal_att = self.goal_pos(team);
        let def_team = 1 - team;
        match kind {
            SetPieceKind::KickOff => {
                let mut t = from_rel(0.04 + slot.u * 0.45, slot.v * 0.8, dir);
                if !attacking && t.length() < CIRCLE_R + 1.0 {
                    t = t.normalize_or(Vec2::new(-dir, 0.0)) * (CIRCLE_R + 1.0);
                }
                if t.x * dir > -0.5 {
                    t.x = -0.5 * dir;
                }
                t
            }
            SetPieceKind::Penalty => {
                if p.is_gk && !attacking {
                    return Vec2::new(goal_att.x, 0.0);
                }
                // alle außerhalb des Strafraums
                let gx = goal_att.x;
                let row = (self.on_pitch(my).iter().position(|&j| j == i).unwrap_or(0) as f32
                    - 5.0)
                    * 2.5;
                if p.is_gk {
                    return self.own_goal(my) + Vec2::new(dir * 3.0, 0.0);
                }
                Vec2::new(
                    gx - gx.signum() * (BOX_L + 2.0 + (i % 2) as f32 * 2.0),
                    row.clamp(-18.0, 18.0),
                )
            }
            SetPieceKind::Corner | SetPieceKind::FreeKick | SetPieceKind::IndirectFreeKick
                if spot.distance(goal_att) < 38.0 && kind != SetPieceKind::Corner
                    || kind == SetPieceKind::Corner =>
            {
                let gx = goal_att.x;
                let into = -gx.signum();
                // Strafraumbesetzung
                let box_spots = [
                    Vec2::new(gx + into * 5.0, -2.5),
                    Vec2::new(gx + into * 6.5, 2.5),
                    Vec2::new(gx + into * 11.0, 0.0),
                    Vec2::new(gx + into * 9.0, -5.5),
                    Vec2::new(gx + into * 8.0, 5.5),
                    Vec2::new(gx + into * 15.0, -8.0),
                    Vec2::new(gx + into * 17.0, 7.0),
                ];
                if p.is_gk {
                    return if attacking {
                        self.own_goal(my) + Vec2::new(dir * 12.0, 0.0)
                    } else {
                        Vec2::new(gx + into * 0.6, spot.y.signum() * 0.8)
                    };
                }
                if attacking {
                    // die besten Kopfballspieler in den Strafraum
                    let mut cands: Vec<usize> = self
                        .on_pitch(my)
                        .into_iter()
                        .filter(|&j| Some(j) != taker && !self.players[j].is_gk)
                        .collect();
                    cands.sort_by(|&a, &b| {
                        let ha = self.players[a].sk.heading + self.players[a].height;
                        let hb = self.players[b].sk.heading + self.players[b].height;
                        hb.partial_cmp(&ha).unwrap()
                    });
                    let n_in =
                        (self.teams[my as usize].tactics.corner_attackers as usize).clamp(2, 7);
                    if let Some(r) = cands.iter().position(|&j| j == i) {
                        if r < n_in {
                            return box_spots[r];
                        }
                        if r < n_in + 2 {
                            return Vec2::new(
                                gx + into * 24.0,
                                if r % 2 == 0 { -12.0 } else { 12.0 },
                            );
                        }
                    }
                    let t = slot_target(&slot, spot, dir, true, &self.teams[my as usize].tactics);
                    return Vec2::new(t.x, t.y);
                }
                // Verteidiger: Mauer bei direktem Freistoß, sonst Raumdeckung
                let dtac = self.teams[def_team as usize].tactics.clone();
                // bei Ecken bleiben die schnellsten Angreifer für den Konter vorne
                if kind == SetPieceKind::Corner && dtac.corner_forward > 0 {
                    let mut fwd: Vec<usize> = self
                        .on_pitch(def_team)
                        .into_iter()
                        .filter(|&j| self.slot_of(j).role.attacking())
                        .collect();
                    fwd.sort_by(|&a, &b| {
                        self.players[b]
                            .sk
                            .pace
                            .partial_cmp(&self.players[a].sk.pace)
                            .unwrap()
                    });
                    if let Some(k) = fwd
                        .iter()
                        .take(dtac.corner_forward.min(3) as usize)
                        .position(|&j| j == i)
                    {
                        return Vec2::new(gx + into * 56.0, if k % 2 == 0 { -8.0 } else { 8.0 });
                    }
                }
                let mut defs: Vec<usize> = self
                    .on_pitch(def_team)
                    .into_iter()
                    .filter(|&j| !self.players[j].is_gk)
                    .collect();
                defs.sort_by(|&a, &b| {
                    self.players[a]
                        .pos
                        .distance(spot)
                        .partial_cmp(&self.players[b].pos.distance(spot))
                        .unwrap()
                });
                let r = defs.iter().position(|&j| j == i).unwrap_or(0);
                if kind == SetPieceKind::FreeKick && spot.distance(goal_att) < 32.0 {
                    let auto = if spot.distance(goal_att) < 22.0 { 4 } else { 3 };
                    let n_wall = if dtac.wall_size > 0 {
                        (dtac.wall_size as usize).min(6)
                    } else {
                        auto
                    };
                    if r < n_wall {
                        let to_goal = (Vec2::new(gx, spot.y.signum() * -1.0 * 1.5) - spot)
                            .normalize_or_zero();
                        let perp = Vec2::new(-to_goal.y, to_goal.x);
                        return spot
                            + to_goal * CIRCLE_R
                            + perp * ((r as f32 - (n_wall - 1) as f32 * 0.5) * 0.65);
                    }
                }
                let ds = [
                    Vec2::new(gx + into * 3.0, -1.5),
                    Vec2::new(gx + into * 6.0, 3.0),
                    Vec2::new(gx + into * 7.0, -4.0),
                    Vec2::new(gx + into * 10.0, 0.5),
                    Vec2::new(gx + into * 9.0, 6.0),
                    Vec2::new(gx + into * 12.0, -7.0),
                    Vec2::new(gx + into * 14.0, 3.0),
                    Vec2::new(gx + into * 18.0, -2.0),
                    Vec2::new(gx + into * 22.0, 10.0),
                    Vec2::new(gx + into * 30.0, 0.0),
                ];
                let t = ds[r.min(ds.len() - 1)];
                // Abstand zum Ball einhalten
                if t.distance(spot) < CIRCLE_R {
                    spot + (t - spot).normalize_or(Vec2::new(into, 0.0)) * CIRCLE_R
                } else {
                    t
                }
            }
            _ => {
                let poss = attacking;
                let mut t = slot_target(&slot, spot, dir, poss, &self.teams[my as usize].tactics);
                let nt = match self.phase { Phase::SetPiece { t, .. } => t, _ => 0.0 };
                if kind == SetPieceKind::GoalKick && self.gk_side != 0.0 && !p.is_gk {
                    // ganze Mannschaft verschiebt zur angesagten Seite, Angreifer rücken auf
                    let side = self.gk_side;
                    if attacking {
                        let up = if slot.role.attacking() { 6.0 } else { 0.0 };
                        t = Vec2::new(t.x + dir * up, (t.y + side * 13.0).clamp(-HALF_W + 3.0, HALF_W - 3.0));
                    } else {
                        t.y = (t.y + side * 8.0).clamp(-HALF_W + 3.0, HALF_W - 3.0);
                    }
                }
                if attacking && kind != SetPieceKind::KickOff && !p.is_gk {
                    // gerufener Spieler läuft zum gewünschten Punkt
                    if let Some((ci, ct)) = self.sp_call {
                        if ci == i {
                            return ct;
                        }
                    }
                    // die drei nächsten Mitspieler bieten sich an: kommen entgegen, lösen sich, laufen wieder weg
                    let mut near: Vec<usize> = self
                        .on_pitch(my)
                        .into_iter()
                        .filter(|&j| Some(j) != taker && !self.players[j].is_gk)
                        .collect();
                    near.sort_by(|&a, &b| {
                        self.players[a].pos.distance(spot).partial_cmp(&self.players[b].pos.distance(spot)).unwrap()
                    });
                    let gk_long = kind == SetPieceKind::GoalKick && self.gk_side != 0.0;
                    if let Some(r) = near.iter().take(if gk_long { 1 } else { 3 }).position(|&j| j == i) {
                        let ph = nt * (0.7 + r as f32 * 0.17) + i as f32 * 1.7;
                        let to = (t - spot).normalize_or(Vec2::new(dir, 0.0));
                        let perp = Vec2::new(-to.y, to.x);
                        let want = match kind {
                            SetPieceKind::ThrowIn => 6.0 + r as f32 * 4.0,
                            SetPieceKind::GoalKick => 12.0 + r as f32 * 6.0,
                            _ => 9.0 + r as f32 * 5.0,
                        };
                        let dist = (want + ph.sin() * 3.0).max(4.0);
                        t = spot + to * dist + perp * (ph * 0.8).cos() * 2.5;
                    }
                }
                if !attacking && kind != SetPieceKind::KickOff && !p.is_gk && t.distance(spot) < 28.0 {
                    // Gegenspieler decken: zwischen Gegner und eigenes Tor
                    let og = self.own_goal(my);
                    let opp = self
                        .on_pitch(team)
                        .into_iter()
                        .filter(|&j| Some(j) != taker && !self.players[j].is_gk)
                        .min_by(|&a, &b| self.players[a].pos.distance(t).partial_cmp(&self.players[b].pos.distance(t)).unwrap());
                    if let Some(o) = opp {
                        let op = self.players[o].pos;
                        if op.distance(t) < 12.0 {
                            t = op + (og - op).normalize_or_zero() * 1.7;
                        }
                    }
                }
                if !attacking {
                    let min = if kind == SetPieceKind::ThrowIn {
                        2.0
                    } else {
                        CIRCLE_R
                    };
                    if t.distance(spot) < min {
                        t = spot + (t - spot).normalize_or(Vec2::new(-dir, 0.0)) * min;
                    }
                    if kind == SetPieceKind::GoalKick && self.in_box_of(team, t) {
                        t.x = self.own_goal(team).x + self.teams[team as usize].dir * (BOX_L + 1.0);
                    }
                }
                t.x = t.x.clamp(-HALF_L + 1.0, HALF_L - 1.0);
                t.y = t.y.clamp(-HALF_W + 1.0, HALF_W - 1.0);
                t
            }
        }
    }

    pub fn setpiece_step(&mut self, dt: f32, game_dt: f32) {
        if let Some(tr) = self.traube.as_mut() {
            tr.2 += dt;
        }
        let Phase::SetPiece {
            kind,
            team,
            spot,
            t,
            taker,
            ai_delay,
        } = self.phase.clone()
        else {
            return;
        };
        // GF: nach dem Pfiff laufen alle aus (ElizaController „stand still“), bei Gelb/Rot schauen sie
        // ab 1 s zum Schiedsrichter; erst danach wird der Standard vorbereitet
        if self.sp_stopping {
            self.sp_stop_t += dt;
            // GF: bei Gelb/Rot +10 s – hier bis die Karte gezeigt und weggesteckt ist
            let card = self.card_show.is_some();
            if self.sp_stop_t < 2.0 || (card && self.sp_stop_t < 12.0) {
                self.stoppage_step(dt, game_dt, card);
                return;
            }
            self.sp_stopping = false;
        }
        let nt = t + dt;
        self.phase = Phase::SetPiece {
            kind,
            team,
            spot,
            t: nt,
            taker,
            ai_delay,
        };
        self.ball.place(spot);
        self.ball.last_touch_team = 1 - team;
        // Einwurf: Ball in den Händen über dem Kopf
        if kind == SetPieceKind::ThrowIn && self.sp_aimed {
            if let Some(tk) = taker {
                let p = &self.players[tk];
                let back = p.pos - p.facing_dir() * 0.18;
                self.ball.pos = Vec3::new(back.x, back.y, p.height + 0.08);
            }
        }

        // Spieler laufen auf ihre Positionen (nach 4 s: hinstellen)
        let mut all_ready = true;
        let att_goal = self.goal_pos(team);
        for i in self.all_on_pitch() {
            if self.sub_waiting(i) {
                // Wechsel: erst wenn der andere draußen ist (Standard wartet so lange)
                self.players[i].want_vel = Vec2::ZERO;
                all_ready = false;
                continue;
            }
            if self.players[i].entering {
                all_ready = false;
            }
            let traube = if kind == SetPieceKind::KickOff { self.traube_target(i) } else { None };
            let target = traube.map(|t| t.0).unwrap_or_else(|| self.setpiece_target(i));
            let aimed = self.sp_aimed;
            let p = &mut self.players[i];
            let d = target.distance(p.pos);
            if Some(i) == taker {
                p.no_fidget = true;
            }
            if Some(i) == taker && aimed {
                // Schütze steht am Ball: die letzten Zentimeter seitlich hintrippeln, Blick bleibt
                p.look = Some(p.facing);
                p.want_vel = if d > 0.12 { (target - p.pos) / d * (d * 2.5).min(1.2) } else { Vec2::ZERO };
                continue;
            }
            if d > 0.3 {
                // zum Anstoß zurück: traben, nicht sprinten
                let vmax = match traube {
                    Some((_, v)) => v,
                    // der Schütze läuft zum Ball (zügig, ohne Sprint), auf den letzten Metern trabt er
                    None if Some(i) == taker && kind != SetPieceKind::KickOff => {
                        if d > 8.0 {
                            6.5
                        } else {
                            crate::gf::defines::DRIBBLE_VELOCITY + 0.1
                        }
                    }
                    // weit weg: GF-Lauftempo (5 m/s), sonst traben
                    None if kind == SetPieceKind::KickOff => {
                        if d > 12.0 {
                            crate::gf::defines::WALK_VELOCITY
                        } else {
                            4.2
                        }
                    }
                    // zum Standard trabt/läuft man, man sprintet nicht (sieht sonst aus wie weiterspielen)
                    None => {
                        // weit weg traben, sonst gehen (eigene Gehbewegung)
                        if d > 8.0 {
                            crate::gf::defines::DRIBBLE_VELOCITY + 0.1
                        } else {
                            1.5
                        }
                    }
                };
                // unter Dribbeltempo kennt GF nur Stehen: auf den letzten Metern mit Dribbelschritten
                // hin (GF-Abbremsbewegung), sonst bleibt man einen Meter vor dem Platz stehen
                let v = (d * 1.5).max(if d > 0.6 { crate::gf::defines::DRIBBLE_VELOCITY + 0.1 } else { 0.0 });
                p.want_vel = (target - p.pos).normalize() * v.min(vmax);
                p.sprint = d > 6.0 && kind != SetPieceKind::KickOff;
                if Some(i) == taker || d > 2.0 || traube.is_some() {
                    all_ready = false;
                }
            } else {
                p.want_vel = Vec2::ZERO;
            }
            if Some(i) == taker && !self.sp_aimed {
                // Schütze schaut ins Feld: auf den letzten Metern mit Drehschritten einschwenken
                let aim = match kind {
                    SetPieceKind::ThrowIn => Vec2::new(0.0, -spot.y.signum()),
                    _ => (att_goal - spot).normalize_or_zero(),
                };
                if d < 3.0 {
                    p.look = Some(angle_of(aim));
                }
                let off = wrap_angle(angle_of(aim) - p.facing).abs();
                // angekommen und (fast) ausgerichtet – danach dreht der Mensch selbst
                if d < 0.8 && (off < 0.3 || nt > 6.0) {
                    let a = if off < 0.3 { angle_of(aim) } else { p.facing };
                    if let Some(s) = self.body.aim.get_mut(i) {
                        *s = Some(a);
                    }
                    self.sp_aimed = true;
                }
            }
        }
        // Spielerbewegung ohne Ballkontakt
        for i in self.all_on_pitch() {
            let _ = self.players[i].update(&self.env, dt, game_dt, false, &mut self.rng);
        }
        // wer steht, schaut zum Ball bzw. Schützen
        for i in self.all_on_pitch() {
            if Some(i) == taker {
                continue;
            }
            let p = &mut self.players[i];
            if p.vel.length() < 1.2 {
                // zum Ball schauen: über die Laufbewegung (Drehschritte), nicht auf der Stelle drehen
                p.look = Some(angle_of(spot - p.pos));
            }
        }
        let _ = resolve_collisions(&mut self.players);
        // Torwart vor dem Elfmeter auf die Linie
        let Some(tk) = taker else {
            // niemand da (sollte nicht passieren): Neustart
            self.phase = Phase::Play;
            return;
        };
        // Schütze muss am Ball stehen (spätestens nach 5 s wird er hingestellt)
        let tk_target = self.setpiece_target(tk);
        let mut tk_d = self.players[tk].pos.distance(tk_target);
        // Schütze läuft zum Ball (Notlösung nur, falls er nach 12 s immer noch nicht da ist)
        if nt > if kind == SetPieceKind::KickOff { 25.0 } else { 12.0 } && tk_d > 0.8 {
            self.players[tk].pos = tk_target;
            self.players[tk].vel = Vec2::ZERO;
            tk_d = 0.0;
        }
        if tk_d < 0.8 && !self.sp_aimed && nt > 8.0 {
            let aim = match kind {
                SetPieceKind::ThrowIn => Vec2::new(0.0, -spot.y.signum()),
                _ => (att_goal - spot).normalize_or_zero(),
            };
            self.set_aim(tk, angle_of(aim));
            self.sp_aimed = true;
        }
        // laufender Wechsel: weiter erst, wenn der Neue auf dem Platz ist (höchstens 25 s)
        let subs_busy = self.players.iter().any(|p| p.leaving || p.entering) && nt < 25.0;
        // Anstoß erst, wenn alle in ihrer Hälfte stehen (höchstens 25 s)
        let ready = if kind == SetPieceKind::KickOff {
            // nach 12 s reicht „fast da“ (alle höchstens 8 m vom Platz, in der eigenen Hälfte)
            let nearly = nt > 12.0 && self.setpiece_unready().iter().all(|u| u.1 < 8.0 && u.2.x * self.own_goal(self.players[u.0].team).x.signum() > -0.5);
            (all_ready && nt > 1.0 || nearly || nt > 25.0) && tk_d < 0.8 && !subs_busy
        } else {
            ((all_ready && nt > 1.0) || nt > 3.0) && tk_d < 0.8 && !subs_busy
        };
        let callers: Vec<usize> = self.controllers.iter().enumerate().filter(|(_, c)| c.team == team && c.active == Some(tk)).map(|(i, _)| i).collect();
        for ci in callers {
            self.setpiece_call(ci, tk);
            // Trick-Taste beim eigenen Standard: Kamera-Ansicht wechseln
            if self.controllers[ci].pressed(crate::sim::control::B_SKILL) {
                self.sp_view_alt = !self.sp_view_alt;
            }
        }
        if !ready {
            // schon vor der Freigabe drehen/zielen dürfen
            if self.sp_aimed {
                for c in 0..self.controllers.len() {
                    let cc = &self.controllers[c];
                    if cc.team == team && cc.active == Some(tk) {
                        let pad = cc.pad.clone();
                        self.aim_turn(tk, &pad, SP_TURN, dt);
                        self.clamp_sp_facing(tk);
                    }
                }
            }
            for c in &mut self.controllers {
                c.consume_input();
            }
            return;
        }
        // alle Geräte des ausführenden Teams dürfen den Standard ausführen
        let humans: Vec<usize> = self
            .controllers
            .iter()
            .enumerate()
            .filter(|(_, c)| c.team == team && c.active == Some(tk))
            .map(|(i, _)| i)
            .collect();
        for (ci, c) in self.controllers.iter_mut().enumerate() {
            if !humans.contains(&ci) {
                c.consume_input();
            }
        }
        if !humans.is_empty() {
            // Mensch führt aus: Eingaben auswerten (Aufladen wie im Spiel)
            for &ci in &humans {
                if !matches!(self.phase, Phase::SetPiece { .. }) {
                    self.controllers[ci].consume_input();
                    continue;
                }
                self.setpiece_human(ci, tk, dt);
            }
            // nach 15 s automatisch
            if nt > 15.0 {
                self.setpiece_ai(kind, team, tk);
            }
        } else if nt > 1.0 + ai_delay {
            self.setpiece_ai(kind, team, tk);
        }
    }

    /// Spielerwechsel-Taste beim eigenen Standard = Mitspieler rufen: der nächste in Stick-Richtung kommt entgegen
    fn setpiece_call(&mut self, ci: usize, tk: usize) {
        if self.controllers[ci].pressed(crate::sim::control::B_SWITCH) {
            let c = &self.controllers[ci];
            let aim = if c.pad.aim.length() > 0.35 { c.pad.aim } else { c.pad.mv };
            let team = self.players[tk].team;
            let from = self.ball.xy();
            let dirn = if aim.length() > 0.3 { aim.normalize() } else { Vec2::new(self.teams[team as usize].dir, 0.0) };
            let best = self
                .on_pitch(team)
                .into_iter()
                .filter(|&j| j != tk && !self.players[j].is_gk)
                .map(|j| {
                    let v = self.players[j].pos - from;
                    let cos = v.normalize_or_zero().dot(dirn);
                    (j, v.length() * (1.6 - cos))
                })
                .min_by(|a, b| a.1.partial_cmp(&b.1).unwrap());
            if let Some((j, _)) = best {
                let v = self.players[j].pos - from;
                let target = from + v.normalize_or(dirn) * (v.length() * 0.45).clamp(4.0, 8.0);
                let target = Vec2::new(target.x.clamp(-HALF_L + 1.0, HALF_L - 1.0), target.y.clamp(-HALF_W + 1.0, HALF_W - 1.0));
                self.sp_call = Some((j, target));
                self.event(GameEvent::Message { text: format!("{} kommt!", self.players[j].name) });
            }
        }
    }

    fn setpiece_human(&mut self, ci: usize, tk: usize, dt: f32) {
        // Bewegung sperren, Zielen mit dem Stick
        self.players[tk].want_vel = Vec2::ZERO;
        // Nutzt die normale Lade-Logik: dafür muss der Schütze "den Ball haben"
        self.ball.owner = Some(tk);
        let phase_before = self.phase.clone();
        self.controllers_step_one(ci, dt);
        if let Some((req, _)) = self.players[tk].pending.take() {
            self.kick(tk, req);
        }
        if self.ball.owner.is_none() || self.ball.vel.length() > 0.1 {
            // ausgeführt
            if let Phase::SetPiece { kind, .. } = phase_before {
                self.after_setpiece_kick(kind);
            }
        } else {
            self.ball.owner = None;
        }
    }

    fn controllers_step_one(&mut self, ci: usize, dt: f32) {
        // Nur den einen Controller verarbeiten, dabei aktiven Spieler festhalten
        let keep = self.controllers[ci].active;
        let pad = self.controllers[ci].pad.clone();
        let mv = pad.mv;
        self.controller_tick(ci, dt);
        self.controllers[ci].active = keep;
        if let Some(tk) = keep {
            self.players[tk].want_vel = Vec2::ZERO;
            // Zielen beim Standard: Richtung dreht sich gleichmäßig zur Eingabe (auch mit WASD fein einstellbar)
            let _ = mv;
            self.aim_turn(tk, &pad, SP_TURN, dt);
            self.clamp_sp_facing(tk);
        }
    }

    /// Einwurf: nur ins Feld zielen (höchstens 80° neben der Senkrechten zur Linie)
    fn clamp_sp_facing(&mut self, tk: usize) {
        if let Phase::SetPiece { kind: SetPieceKind::ThrowIn, spot, .. } = self.phase {
            let inward = angle_of(Vec2::new(0.0, -spot.y.signum()));
            let f = self.aim_angle(tk);
            let d = crate::sim::util::wrap_angle(f - inward).clamp(-1.4, 1.4);
            self.set_aim(tk, crate::sim::util::wrap_angle(inward + d));
        }
    }

    fn after_setpiece_kick(&mut self, kind: SetPieceKind) {
        if matches!(
            kind,
            SetPieceKind::ThrowIn | SetPieceKind::GoalKick | SetPieceKind::Corner
        ) {
            self.offside_marks.clear();
            self.offside_team = None;
        }
        self.phase = Phase::Play;
        if kind == SetPieceKind::Penalty {
            self.penalty_keeper_guess();
        }
    }

    fn penalty_keeper_guess(&mut self) {
        let kicking_team = self.ball.last_touch_team;
        let Some(k) = self.keeper(1 - kicking_team) else {
            return;
        };
        // Ziel des Balles an der Linie
        let line = self
            .ball
            .predict(&self.env, 1.5, 0.05)
            .into_iter()
            .find(|b| b.x.abs() >= HALF_L - 0.2);
        let Some(l) = line else { return };
        let right_guess = self
            .rng
            .chance(0.3 + self.players[k].sk.gk_positioning * 0.25);
        let side = if right_guess {
            l.y.signum()
        } else {
            -l.y.signum()
        };
        let stay = l.y.abs() < 1.0 && self.rng.chance(0.25);
        if !stay {
            let dir = Vec2::new(0.0, side);
            self.players[k].vel = dir * (4.0 + self.players[k].sk.gk_diving * 3.0);
            self.players[k].state = PState::Dive {
                t: 0.9,
                dir,
                height: l.z,
            };
            self.players[k].z = l.z.min(1.6);
        }
    }

    /// CPU führt die Standardsituation aus.
    pub fn setpiece_ai(&mut self, kind: SetPieceKind, team: u8, tk: usize) {
        let p = self.players[tk].clone();
        let goal = self.goal_pos(team);
        let spot = self.ball.xy();
        let tac = self.teams[team as usize].tactics.clone();
        match kind {
            SetPieceKind::Penalty => {
                let side = if self.rng.chance(0.5) { 1.0 } else { -1.0 };
                let ty = side * self.rng.range(1.6, GOAL_HALF_W - 0.4);
                let mut req = KickReq::new(KickKind::Shot, Vec2::new(goal.x, ty));
                req.power = self.rng.range(0.55, 0.85);
                req.target_z = self.rng.range(0.3, 1.8);
                self.kick(tk, req);
            }
            SetPieceKind::FreeKick if spot.distance(goal) < 28.0 && (spot.y.abs() < 20.0) => {
                let side = if self.rng.chance(0.5) { 1.0 } else { -1.0 };
                let mut req = KickReq::new(
                    KickKind::Shot,
                    Vec2::new(goal.x, side * (GOAL_HALF_W - 0.7)),
                );
                req.power = 0.62;
                req.target_z = 1.9;
                req.finesse = true;
                self.kick(tk, req);
            }
            SetPieceKind::Corner | SetPieceKind::FreeKick
                if kind == SetPieceKind::Corner || spot.distance(goal) < 40.0 =>
            {
                // Flanke auf den besten Kopfballspieler im Strafraum
                let into = -goal.x.signum();
                let targets = [
                    Vec2::new(goal.x + into * 6.0, -2.0),
                    Vec2::new(goal.x + into * 11.0, 0.0),
                    Vec2::new(goal.x + into * 7.0, 3.0),
                ];
                let t = targets[(self.rng.f32() * 3.0) as usize % 3];
                let r = self
                    .on_pitch(team)
                    .into_iter()
                    .filter(|&j| j != tk)
                    .min_by(|&a, &b| {
                        self.players[a]
                            .pos
                            .distance(t)
                            .partial_cmp(&self.players[b].pos.distance(t))
                            .unwrap()
                    });
                let mut req = KickReq::new(KickKind::Lob, t);
                req.receiver = r;
                req.target_z = 1.8;
                req.finesse = true;
                self.kick(tk, req);
            }
            SetPieceKind::GoalKick => {
                let long = self.gk_side != 0.0 || tac.passing_length > 0.55 || self.rng.chance(0.35);
                if long {
                    let side = self.gk_side;
                    let fwd = self
                        .on_pitch(team)
                        .into_iter()
                        .filter(|&j| self.slot_of(j).role.attacking())
                        .min_by(|&a, &b| {
                            // auf der angesagten Seite, möglichst frei
                            let oa = self.openness(a) + self.players[a].pos.y * side * 0.08;
                            let ob = self.openness(b) + self.players[b].pos.y * side * 0.08;
                            ob.partial_cmp(&oa).unwrap()
                        });
                    let target = fwd
                        .map(|f| self.players[f].pos)
                        .unwrap_or(Vec2::new(0.0, 0.0));
                    let mut req = KickReq::new(KickKind::Lob, target);
                    req.receiver = fwd;
                    self.kick(tk, req);
                } else {
                    self.ai_best_pass(tk, true);
                }
            }
            SetPieceKind::ThrowIn => {
                let r = self
                    .on_pitch(team)
                    .into_iter()
                    .filter(|&j| j != tk && !self.players[j].is_gk)
                    .filter(|&j| self.players[j].pos.distance(spot) < 22.0)
                    .max_by(|&a, &b| {
                        let sa = self.openness(a) - self.players[a].pos.distance(spot) * 0.1;
                        let sb = self.openness(b) - self.players[b].pos.distance(spot) * 0.1;
                        sa.partial_cmp(&sb).unwrap()
                    });
                let target = r.map(|r| self.players[r].pos).unwrap_or(
                    spot + Vec2::new(self.teams[team as usize].dir * 8.0, -spot.y.signum() * 4.0),
                );
                let mut req = KickReq::new(KickKind::Throw, target);
                req.receiver = r;
                req.target_z = 0.6;
                self.kick(tk, req);
            }
            _ => {
                if !self.ai_best_pass(tk, true) {
                    let target = p.pos + Vec2::new(self.teams[team as usize].dir * 10.0, 0.0);
                    self.kick(tk, KickReq::new(KickKind::Pass, target));
                }
            }
        }
        self.after_setpiece_kick(kind);
    }
}

impl Match {
    /// Spieler, die beim Standard noch nicht auf ihrem Platz sind (Abstand), für Prüfungen
    pub fn setpiece_unready(&self) -> Vec<(usize, f32, Vec2, Vec2)> {
        self.all_on_pitch()
            .into_iter()
            .map(|i| (i, self.players[i].pos.distance(self.setpiece_target(i)), self.players[i].pos, self.players[i].want_vel))
            .filter(|x| x.1 > 2.0)
            .collect()
    }
}

impl Match {
    /// Zwischen Pfiff und Standard (GF: !IsInPlay): auslaufen, stehen bleiben, zum Ball bzw. bei
    /// einer Karte zum Schiedsrichter schauen. Gefoulte bleiben liegen (Zustand „gefallen“).
    fn stoppage_step(&mut self, dt: f32, game_dt: f32, card: bool) {
        let ball = self.ball.xy();
        let referee = self.officials.first().map(|r| r.pos);
        for i in self.all_on_pitch() {
            if self.players[i].leaving {
                continue;
            }
            // eigener Zufall (wie die Schiedsrichter), damit das Spiel selbst gleich bleibt
            let roll = self.officials_rng.range(0.0, 3.2);
            let p = &mut self.players[i];
            // Ausgang ist das bisherige Wunschtempo (fällt stetig), nicht das Tempo des Körpers
            let speed = p.want_vel.length().min(p.vel.length().max(0.5));
            let dir = if p.vel.length() > 0.3 { p.vel.normalize() } else { p.facing_dir() };
            // desiredDirection = Laufrichtung·0,6 + zur Mitte·0,4; Tempo = ClampVelocity(v·0,95 − rnd(0..3,2))
            let to_mid = (-p.pos).normalize_or(dir);
            let d = (dir * 0.6 + to_mid * 0.4).normalize_or(dir);
            // GF entscheidet das je Bewegung (~0,3 s); hier je Bild anteilig
            let k = dt / 0.3;
            let v = (speed * 0.95f32.powf(k) - roll * k).max(0.0);
            p.want_vel = d * v;
            p.sprint = false;
            let focus = match referee {
                Some(r) if card && self.sp_stop_t > 1.0 => r,
                _ => ball,
            };
            p.look = Some(angle_of(focus - p.pos));
        }
        for i in self.all_on_pitch() {
            let _ = self.players[i].update(&self.env, dt, game_dt, false, &mut self.rng);
        }
        let _ = super::player::resolve_collisions(&mut self.players);
    }
}
