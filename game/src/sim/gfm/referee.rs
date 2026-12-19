//! `referee.cpp` + `refereecontroller.cpp` 1:1, mit WKick-Ereignissen (Pfiff, Foul, Karte, Abseits,
//! Standard), Regel-Schaltern und eigener Torjubel-Dauer.
use super::aif::*;
use super::*;
use crate::sim::events::GameEvent;
use crate::sim::SetPieceKind;

/// RefereeBuffer
#[derive(Clone, Debug, Default)]
pub struct Buffer {
    pub active: bool,
    pub desired: GameMode,
    pub team: u8,
    /// setpiece_team (beim Anstoß: wer anstößt)
    pub setpiece_team: u8,
    pub stop_ms: i64,
    pub prepare_ms: i64,
    pub start_ms: i64,
    pub restart_pos: Vector3,
    pub taker: Option<usize>,
    pub end_phase: bool,
}

/// Foul
#[derive(Clone, Debug, Default)]
pub struct Foul {
    pub foul_player: Option<usize>,
    pub foul_victim: Option<usize>,
    /// 0 nichts, 1 Foul, 2 Gelb, 3 Rot
    pub foul_type: i32,
    pub advantage: bool,
    pub foul_time: i64,
    pub foul_position: Vector3,
    pub processed: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Referee {
    pub buffer: Buffer,
    pub after_relax_ms: i32,
    pub offside_players: Vec<usize>,
    pub foul: Foul,
    /// WKick: Vorbereitung erst nach Ende der Unterbrechung (Flitzer, Pyro)
    pub held: bool,
}

/// Dauer des Torjubels bis zum Schnitt zum Anstoß (GF: 500 ms mit Wiederholung dazwischen)
pub const GOAL_PREPARE_MS: i64 = 6500;

pub fn kind_of(g: GameMode) -> SetPieceKind {
    match g {
        GameMode::KickOff | GameMode::Normal => SetPieceKind::KickOff,
        GameMode::GoalKick => SetPieceKind::GoalKick,
        GameMode::FreeKick => SetPieceKind::FreeKick,
        GameMode::Corner => SetPieceKind::Corner,
        GameMode::ThrowIn => SetPieceKind::ThrowIn,
        GameMode::Penalty => SetPieceKind::Penalty,
    }
}

impl Match {
    fn ref_stop(&mut self, desired: GameMode, team: u8, restart: Vector3, prepare_after_ms: i64) {
        self.gfm.in_play = false;
        let now = self.body.time_ms;
        let b = &mut self.gfm.referee.buffer;
        b.desired = desired;
        b.stop_ms = now;
        b.prepare_ms = now + prepare_after_ms;
        b.start_ms = b.prepare_ms + 2000;
        b.restart_pos = restart;
        b.team = team;
        b.active = true;
        if desired != GameMode::KickOff {
            self.stoppage_counter += 0.15;
        }
        let kind = if desired == GameMode::KickOff { "short" } else { "short" };
        self.event(GameEvent::Whistle { kind });
    }

    /// Referee::Process
    pub(crate) fn referee_process(&mut self) {
        let now = self.body.time_ms;
        if self.gfm.in_play && !self.gfm.in_set_piece {
            let ball = self.bp(0);
            if ball.c[0].abs() > ph_w() + 0.06 + 0.11 || self.gfm.goal_scored {
                self.gfm.referee.foul.advantage = false;
                let is_foul = if !self.gfm.goal_scored { self.check_foul() } else {
                    self.gfm.referee.foul.foul_type = 0;
                    false
                };
                if !is_foul {
                    let ltt = self.last_touch_team();
                    let last_side = self.side(ltt);
                    if self.gfm.goal_scored {
                        let conceding = 1 - self.gfm.last_goal_team.unwrap_or(0);
                        self.ref_stop(GameMode::KickOff, conceding, Vector3::ZERO, GOAL_PREPARE_MS);
                        self.gfm.referee.buffer.setpiece_team = conceding;
                    } else if (ball.c[0] > 0.0 && last_side > 0.0) || (ball.c[0] < 0.0 && last_side < 0.0) {
                        let y = if ball.c[1] > 0.0 { ph_h() } else { -ph_h() };
                        self.ref_stop(GameMode::Corner, 1 - ltt, v3(ph_w() * last_side, y, 0.0), 2000);
                        self.teams[1 - ltt as usize].stats.corners += 1;
                    } else {
                        // GF: 0,92 · Halbfeld – WKick: an der Fünfmeterraumlinie
                        self.ref_stop(GameMode::GoalKick, 1 - ltt, v3((ph_w() - SIX_L) * -last_side, 0.0, 0.0), 2000);
                    }
                }
            }
            if self.gfm.referee.after_relax_ms == 0 && ball.c[1].abs() > ph_h() + 0.06 + 0.11 && self.gfm.in_play {
                self.gfm.referee.foul.advantage = false;
                if !self.check_foul() {
                    let ltt = self.last_touch_team();
                    let x = ball.c[0].clamp(-ph_w() + 0.6, ph_w() - 0.6);
                    let y = if ball.c[1] > 0.0 { ph_h() } else { -ph_h() };
                    self.ref_stop(GameMode::ThrowIn, 1 - ltt, v3(x, y, 0.0), 2000);
                }
            }
            if self.gfm.in_play {
                self.check_foul();
            }
        } else if !self.gfm.in_play && !self.gfm.in_set_piece && self.gfm.referee.buffer.active {
            if self.gfm.referee.held {
                // Unterbrechung: Vorbereitung verschiebt sich
                let b = &mut self.gfm.referee.buffer;
                b.prepare_ms = now + 1000;
                b.start_ms = b.prepare_ms + 2000;
            }
            if self.gfm.referee.buffer.prepare_ms == now {
                self.gfm.referee.buffer.end_phase = false;
                let d = self.gfm.referee.buffer.desired;
                self.prepare_set_piece(d);
            }
            if self.gfm.referee.buffer.start_ms == now {
                self.gfm.in_play = true;
                self.gfm.in_set_piece = true;
                self.gfm.sp_kick_noted = false;
                let b = self.gfm.referee.buffer.clone();
                self.event(GameEvent::SetPiece { kind: kind_of(b.desired).name(), team: b.team });
                if b.desired == GameMode::KickOff {
                    self.event(GameEvent::Whistle { kind: "short" });
                }
            }
        }
        if self.gfm.in_set_piece {
            let b = self.gfm.referee.buffer.clone();
            // GF: Schütze hat seine Ballbewegung ausgeführt. WKick-Absicherung: ist der Ball schon
            // deutlich vom Punkt weg (Bewegung zu Ende, bevor der Schiedsrichter sie gesehen hat),
            // ist der Standard ebenfalls ausgeführt – sonst hinge das Spiel.
            let moved = { let bp = self.bp(0); let d = bp - b.restart_pos; (d.c[0] * d.c[0] + d.c[1] * d.c[1]).sqrt() > 1.0 };
            let done = b.desired == GameMode::KickOff || moved || b.taker.map(|t| self.touch_anim(t) && !self.touch_pending(t)).unwrap_or(true);
            if done {
                // Einwurf (Ball aus den Händen) meldet die Figur nicht als Schuss/Pass
                if let (Some(t), false) = (b.taker, self.gfm.sp_kick_noted) {
                    if b.desired != GameMode::KickOff {
                        let c = self.hum(t).map(|h| h.current_anim.originating_command).unwrap_or_default();
                        self.note_kick(t, FunctionType::ShortPass, &c);
                    }
                }
                self.gfm.sp_kick_noted = false;
                self.gfm.referee.buffer.active = false;
                self.gfm.in_set_piece = false;
                self.team_prepare_set_piece(0, GameMode::Normal, 0, -1);
                self.team_prepare_set_piece(1, GameMode::Normal, 0, -1);
                self.gfm.referee.after_relax_ms = 400;
                self.gfm.referee.foul.foul_player = None;
                self.gfm.referee.foul.foul_type = 0;
            }
        }
        if self.gfm.referee.after_relax_ms > 0 {
            self.gfm.referee.after_relax_ms -= 10;
        }
    }

    /// Referee::PrepareSetPiece – Teleport (verdeckt durch Kameraschnitt)
    pub(crate) fn prepare_set_piece(&mut self, sp: GameMode) {
        let mut rp = self.gfm.referee.buffer.restart_pos;
        if sp == GameMode::FreeKick {
            rp.c[0] = rp.c[0].clamp(-0.95 * ph_w(), 0.95 * ph_w());
            rp.c[1] = rp.c[1].clamp(-0.95 * ph_h(), 0.95 * ph_h());
            self.gfm.referee.buffer.restart_pos = rp;
        }
        // Wechsel nur in Unterbrechungen
        self.execute_pending_subs(false);
        self.finish_walk_offs();
        self.reset_situation(rp);
        let b = self.gfm.referee.buffer.clone();
        let kick_team = if sp == GameMode::KickOff { b.setpiece_team } else { b.team };
        if sp == GameMode::KickOff {
            self.gfm.referee.buffer.team = kick_team;
        }
        self.team_prepare_set_piece(0, sp, kick_team, kick_team as i32);
        self.team_prepare_set_piece(1, sp, kick_team, kick_team as i32);
        self.gfm.referee.buffer.taker = self.gfm.tm[kick_team as usize].taker;
        self.gfm.referee.offside_players.clear();
        // Menschen: Schütze bzw. nächster Spieler
        self.human_select_for_set_piece(kick_team);
        self.sp_view_alt = false;
        self.event(GameEvent::CameraCut);
    }

    /// Referee::AlterSetPiecePrepareTime
    pub(crate) fn alter_set_piece_prepare_time(&mut self, t: i64) {
        let b = &mut self.gfm.referee.buffer;
        if b.active {
            b.prepare_ms = t;
            b.start_ms = b.prepare_ms + 2000;
        }
    }

    pub(crate) fn referee_reset_situation(&mut self) {}

    /// Referee::BallTouched (Abseits)
    pub(crate) fn referee_ball_touched(&mut self) {
        let Some(ltt) = self.gfm.last_touch_team else { return };
        if !self.rules.offside {
            self.gfm.referee.offside_players.clear();
            return;
        }
        if self.gfm.in_play && !self.gfm.in_set_piece && !self.gfm.referee.buffer.active && self.active(1 - ltt).len() > 1 {
            let owner = self.last_touch_player_g();
            if let Some(o) = owner {
                if self.gfm.referee.offside_players.contains(&o) {
                    self.gfm.referee.foul.advantage = false;
                    if !self.check_foul() {
                        let pos = self.gpos(o);
                        self.ref_stop(GameMode::FreeKick, 1 - ltt, pos, 2000);
                        self.teams[ltt as usize].stats.offsides += 1;
                        let name = self.players[o].name.clone();
                        self.event(GameEvent::Offside { team: ltt, player: name });
                        self.offside_marks = vec![o];
                        self.offside_team = Some(ltt);
                    }
                }
            }
        }
        self.gfm.referee.offside_players.clear();
        let b = &self.gfm.referee.buffer;
        if self.gfm.in_play && (!b.active || (b.desired != GameMode::ThrowIn && b.desired != GameMode::Corner)) {
            // MentalImage(match): Lage jetzt
            let im = self.make_image();
            self.gfm.images.insert(0, im);
            let line = offside_line(self, 0, 1 - ltt, 0);
            self.gfm.images.remove(0);
            let side = self.side(ltt);
            let lp = self.gfm.tm[ltt as usize].last_touch_player;
            let mut v = vec![];
            for p in self.active(ltt) {
                if Some(p) != lp && self.gpos(p).c[0] * side < line * side {
                    v.push(p);
                }
            }
            self.gfm.referee.offside_players = v;
        }
    }

    /// Referee::TripNotice (1 kleines Stolpern, 2 Sturz nach Tackling, 3 Grätsche)
    pub(crate) fn trip_notice(&mut self, tripee: usize, tripper: usize, tackle_type: i32) {
        if self.gfm.referee.buffer.active || !self.rules.fouls {
            return;
        }
        let now = self.body.time_ms;
        let tt = self.players[tripee].team;
        let rt = self.players[tripper].team;
        if tackle_type == 2 {
            let ft = self.gft(tripper);
            if self.gfm.tm[tt as usize].fading > 1.1 && matches!(ft, FunctionType::Interfere | FunctionType::Sliding) && (self.gpos(tripee) - self.bp(0).get_2d()).length() < 2.0 && rt != tt {
                let fpos = self.gpos(tripee);
                let f = &mut self.gfm.referee.foul;
                f.foul_type = 1;
                f.advantage = true;
                f.foul_player = Some(tripper);
                f.foul_victim = Some(tripee);
                f.foul_time = now;
                f.foul_position = fpos;
                f.processed = false;
                self.foul_reason = "Rempler";
                self.advantage = Some((tt, 3.0));
            }
        } else if tackle_type == 3 && (Some(tripper) != self.gfm.referee.foul.foul_player || self.gfm.referee.foul.foul_type == 0) {
            let lt = self.body.last_touch_ms.get(tripper).copied().unwrap_or(0);
            if now - lt > 600 && self.gft(tripper) == FunctionType::Sliding && rt != tt && (self.bp(0) - self.gpos(tripee)).length() < 8.0 {
                let mut severity = 1.0;
                if self.touch_anim(tripper) {
                    let tf = self.touch_frame(tripper).max(1) as f32;
                    severity = (((tf - self.frame_num(tripper) as f32).abs() / tf).clamp(0.0, 1.0)).powf(0.7) * 0.5;
                    severity += normalized_clamp((self.bp(0) - self.touch_pos(tripper)).length(), 0.0, 2.0) * 0.5;
                }
                let behind = (self.gpos(tripee) - self.gpos(tripper)).normalized0().dot(&self.gdir(tripee)) * 0.5 + 0.5;
                severity += behind;
                // Wucht: ein schwerer Grätscher gegen einen leichten Spieler trifft härter (eher Karte)
                severity += (self.players[tripper].bulk - self.players[tripee].bulk) * 0.25;
                if severity > 1.0 {
                    let fpos = self.gpos(tripee);
                    let f = &mut self.gfm.referee.foul;
                    f.foul_type = 1;
                    f.advantage = false;
                    f.foul_player = Some(tripper);
                    f.foul_victim = Some(tripee);
                    f.foul_time = now;
                    f.foul_position = fpos;
                    f.processed = false;
                    if severity > 1.4 {
                        f.foul_type = 2;
                    }
                    if severity > 2.0 {
                        f.foul_type = 3;
                    }
                    self.foul_reason = if behind > 0.75 { "von hinten in die Beine" } else { "Grätsche – Ball verfehlt" };
                    // WKick-Erweiterung (echte Regel, fehlt in GF): Notbremse – der Gefoulte lief allein
                    // aufs Tor zu (nur noch der Torwart vor ihm, Ball nah) → Rot
                    if self.denies_goal_chance(tripee, tripper) {
                        self.gfm.referee.foul.foul_type = 3;
                        self.foul_reason = "Notbremse";
                    }
                    if !self.rules.cards {
                        self.gfm.referee.foul.foul_type = 1;
                    }
                }
            }
        }
    }

    /// Notbremse: Gefoulter vor dem gegnerischen Tor (≤ 35 m), kein Feldspieler der Abwehr näher am
    /// Tor, Ball in seiner Reichweite
    pub(crate) fn denies_goal_chance(&self, victim: usize, tripper: usize) -> bool {
        let vt = self.players[victim].team;
        let goal = v3(-self.side(vt) * ph_w(), 0.0, 0.0);
        let vp = self.gpos(victim);
        let dg = (goal - vp).length();
        if dg > 35.0 || (self.bp(0) - vp).get_2d().length() > 4.0 {
            return false;
        }
        !self.active(1 - vt).into_iter().any(|d| d != tripper && self.gf_role(d) != GfRole::Gk && (goal - self.gpos(d)).length() < dg)
    }

    /// Referee::CheckFoul
    pub(crate) fn check_foul(&mut self) -> bool {
        let now = self.body.time_ms;
        let f = self.gfm.referee.foul.clone();
        let mut penalty = false;
        if f.foul_type != 0 {
            if let Some(v) = f.foul_victim {
                let vside = self.side(self.players[v].team);
                // im Strafraum des Foulenden: |y| < 20,15 und x jenseits der 16,5-m-Linie
                let opp_side = -vside;
                if f.foul_position.c[1].abs() < BOX_HALF_W - 0.06 && f.foul_position.c[0] * opp_side > ph_w() - BOX_L + 0.06 {
                    penalty = true;
                }
            }
        }
        if f.advantage {
            if penalty {
                self.gfm.referee.foul.advantage = false;
            } else if now - 600 > f.foul_time {
                if now - 3000 > f.foul_time {
                    self.gfm.referee.foul.foul_player = None;
                    self.gfm.referee.foul.foul_type = 0;
                    self.advantage = None;
                } else if let Some(v) = f.foul_victim {
                    if self.gfm.tm[self.players[v].team as usize].fading < 1.0 {
                        self.gfm.referee.foul.advantage = false;
                    }
                }
            }
        }
        let f = self.gfm.referee.foul.clone();
        if f.foul_type != 0 && !f.advantage && !f.processed {
            let (Some(fp), Some(fv)) = (f.foul_player, f.foul_victim) else {
                self.gfm.referee.foul.processed = true;
                return false;
            };
            let vteam = self.players[fv].team;
            let extra = if f.foul_type >= 2 { 10_000 } else { 0 };
            if !penalty {
                self.ref_stop(GameMode::FreeKick, vteam, f.foul_position, 2000 + extra);
            } else {
                let fs = self.side(self.players[fp].team);
                self.ref_stop(GameMode::Penalty, vteam, v3((ph_w() - PEN_SPOT) * fs, 0.0, 0.0), 2000 + extra);
            }
            self.advantage = None;
            let fteam = self.players[fp].team;
            self.teams[fteam as usize].stats.fouls += 1;
            let (pn, vn) = (self.players[fp].name.clone(), self.players[fv].name.clone());
            self.event(GameEvent::Foul { team: fteam, player: pn.clone(), victim: vn, penalty, advantage: false });
            if f.foul_type == 2 {
                self.gfm.pl[fp].cards += 1;
                self.gfm.pl[fp].card_effective_ms = now + 6000;
                self.give_card(fp, false);
            }
            if f.foul_type == 3 {
                self.gfm.pl[fp].cards += 3;
                self.gfm.pl[fp].card_effective_ms = now + 6000;
                self.give_card(fp, true);
            }
            self.gfm.referee.foul.processed = true;
            return true;
        }
        false
    }

    /// Karte (WKick: Anzeige/Statistik/Ereignis; zweite Gelbe = Rot)
    fn give_card(&mut self, p: usize, red: bool) {
        let team = self.players[p].team;
        let second_yellow = !red && self.players[p].yellow >= 1;
        if red || second_yellow {
            self.players[p].yellow += if second_yellow { 1 } else { 0 };
            let name = self.players[p].name.clone();
            self.event(GameEvent::Card { team, player: name, color: if second_yellow { "yellow_red" } else { "red" } });
            if second_yellow {
                self.gfm.pl[p].cards = 2;
            }
            self.show_card(p, if second_yellow { "yellow_red" } else { "red" });
        } else {
            self.players[p].yellow += 1;
            self.teams[team as usize].stats.yellow += 1;
            let name = self.players[p].name.clone();
            self.event(GameEvent::Card { team, player: name, color: "yellow" });
            self.gfm.pl[p].cards = 1;
            self.show_card(p, "yellow");
        }
    }

    // ------------------------------------------------------------ WKick-Anbindung

    /// Halbzeit/Spielende: Schiedsrichter unterbricht, Anstoß bereitet der nächste Abschnitt vor
    pub(crate) fn referee_stop_for_phase(&mut self) {
        self.gfm.in_play = false;
        self.gfm.in_set_piece = false;
        let b = &mut self.gfm.referee.buffer;
        b.active = false;
        self.gfm.referee.foul = Foul { processed: true, ..Default::default() };
    }

    /// Anstoß (Spielbeginn, zweite Halbzeit, nach dem Tor) vorbereiten
    pub(crate) fn referee_kickoff(&mut self, team: u8, prepare_after_ms: i64) {
        self.gfm.in_play = false;
        self.gfm.in_set_piece = false;
        let now = self.body.time_ms;
        let b = &mut self.gfm.referee.buffer;
        b.desired = GameMode::KickOff;
        b.stop_ms = now;
        b.prepare_ms = now + prepare_after_ms.max(10) / 10 * 10;
        b.start_ms = b.prepare_ms + 2000;
        b.restart_pos = Vector3::ZERO;
        b.team = team;
        b.setpiece_team = team;
        b.active = true;
        b.end_phase = true;
        b.taker = None;
        self.gfm.referee.foul = Foul { processed: true, ..Default::default() };
        self.gfm.goal_scored = false;
    }

    /// Standard sofort (Szenen/Tests): Aufstellung ohne Pfiff-Wartezeit
    pub fn referee_set_piece_now(&mut self, sp: GameMode, team: u8, pos: Vector3) {
        self.gfm_ensure();
        self.gfm.in_play = false;
        self.gfm.in_set_piece = false;
        let now = self.body.time_ms;
        let b = &mut self.gfm.referee.buffer;
        b.desired = sp;
        b.stop_ms = now;
        b.prepare_ms = now;
        b.start_ms = now + 10;
        b.restart_pos = pos;
        b.team = team;
        b.setpiece_team = team;
        b.active = true;
        self.prepare_set_piece(sp);
        self.gfm.referee.buffer.start_ms = self.body.time_ms + 10;
    }

    /// Spielunterbrechung (Flitzer/Pyro): Spiel ruht, danach Schiedsrichterball als Freistoß
    pub(crate) fn referee_hold(&mut self, on: bool) {
        if on {
            if self.gfm.in_play && !self.gfm.referee.buffer.active {
                let team = self.gfm.best_team.unwrap_or_else(|| self.last_touch_team());
                let pos = self.bp(0).get_2d();
                self.ref_stop(GameMode::FreeKick, team, pos, 1000);
            }
            self.gfm.referee.held = true;
        } else {
            self.gfm.referee.held = false;
        }
    }

    /// RefereeController::RequestCommand (Schiedsrichter k = 0, Linienrichter 1, 2)
    pub(crate) fn referee_commands(&self, k: usize, q: &mut PlayerCommandQueue) {
        let pos = self.official_pos(k);
        let dir = {
            let f = self.officials[k].facing;
            v3(f.cos(), f.sin(), 0.0)
        };
        let r = &self.gfm.referee;
        if k == 0 {
            let ft = r.foul.foul_type;
            if r.buffer.active && (ft == 2 || ft == 3) && r.buffer.prepare_ms > self.body.time_ms + 5000 && r.foul.foul_player.is_some() {
                let fp = self.gpos(r.foul.foul_player.unwrap());
                let desired = fp + (pos - fp).normalized0() * 2.0;
                if (pos - desired).length() > 2.0 {
                    q.push(PlayerCommand {
                        desired_function_type: FunctionType::Movement,
                        use_desired_movement: true,
                        use_desired_look_at: true,
                        desired_direction: (desired - pos).normalized_or(dir),
                        desired_velocity_float: range_velocity((desired - pos).length()),
                        desired_look_at: fp,
                        ..Default::default()
                    });
                } else {
                    q.push(PlayerCommand { desired_function_type: FunctionType::Special, use_special_var1: true, special_var1: 3, ..Default::default() });
                    q.push(PlayerCommand {
                        desired_function_type: FunctionType::Movement,
                        use_desired_movement: true,
                        use_desired_look_at: true,
                        desired_direction: (desired - pos).normalized_or(dir),
                        desired_velocity_float: IDLE_VELOCITY,
                        desired_look_at: fp,
                        ..Default::default()
                    });
                }
                return;
            }
            let mut field = vec![ForceSpot::attract_const(self.ball_avg(2000).get_2d() * 0.6, 0.5)];
            field.push(ForceSpot::var(self.bp(200).get_2d(), true, 0.5, 10.0, 1.0));
            for p in self.active_all() {
                field.push(ForceSpot::var(self.gpos(p) + self.gmov(p) * 0.4, true, 0.5, 10.0, 1.0));
            }
            let desired = pos + force_field_movement(&field, &pos, 1.0);
            let look = self.bp(60).get_2d();
            let mut v = ((desired - pos).length() * DISTANCE_TO_VELOCITY_MULTIPLIER * 0.5).clamp(IDLE_VELOCITY, SPRINT_VELOCITY);
            let mut d = (desired - pos).normalized_or(dir);
            // WKick: unter Dribbeltempo steht er (GF: Ruhe) und dreht sich zum Ball, statt bei jeder
            // kleinen Kraftfeld-Schwankung mit Gehschritten hin und her zu drehen
            if v < IDLE_DRIBBLE_SWITCH {
                v = IDLE_VELOCITY;
                d = (look - pos).normalized_or(dir);
            }
            q.push(PlayerCommand {
                desired_function_type: FunctionType::Movement,
                use_desired_movement: true,
                use_desired_look_at: true,
                desired_direction: d,
                desired_velocity_float: v,
                desired_look_at: look,
                ..Default::default()
            });
        } else {
            // Linienrichter: auf Höhe der Abseitslinie an der Seitenlinie (eigene Hälfte)
            // Linienrichter 1 an der Hälfte bei −x, 2 bei +x: Abwehrlinie der Mannschaft mit diesem Tor
            let left = pos.c[1] < 0.0;
            let half = if k == 1 { -1.0 } else { 1.0 };
            let team = if self.side(0) == half { 0 } else { 1 };
            let off = offside_line(self, 0, team, 0);
            let desired = v3(off, if left { -(ph_h() + 0.8) } else { ph_h() + 0.8 }, 0.0);
            let v = range_velocity((desired - pos).length() * DISTANCE_TO_VELOCITY_MULTIPLIER);
            let look = v3(desired.c[0], 0.0, 0.0);
            let d = if v < IDLE_DRIBBLE_SWITCH { (look - pos).normalized_or(dir) } else { (desired - pos).normalized_or(dir) };
            q.push(PlayerCommand {
                desired_function_type: FunctionType::Movement,
                use_desired_movement: true,
                use_desired_look_at: true,
                desired_direction: d,
                desired_velocity_float: v,
                desired_look_at: look,
                ..Default::default()
            });
        }
    }
}
