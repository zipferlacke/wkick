//! Spielablauf von WKick auf den GF-Strukturen: Uhr, Halbzeiten, Tore, Platzverweis zu Fuß,
//! Wechsel in Unterbrechungen, Spielunterbrechungen (Flitzer/Pyro), Statistik und Ereignisse.
//! Pfiffe, Fouls, Standards und Anstöße entscheidet der GF-Schiedsrichter (sim/gfm/referee.rs).
use super::events::GameEvent;
use super::gfm::*;
use super::tactics::Role;
use super::*;
use crate::gf::defines::*;
use crate::gf::math::*;

impl Match {
    /// Platzverweis: geht sichtbar vom Platz (Weg in subs_walk_step), Torwart wird ersetzt
    pub(crate) fn sent_off(&mut self, i: usize) {
        let t = self.players[i].team as usize;
        self.players[i].red = true;
        self.players[i].on_pitch = false;
        self.players[i].leaving = true;
        self.teams[t].stats.red += 1;
        if let Some(s) = self.teams[t].lineup.iter().position(|&g| g == Some(i)) {
            self.teams[t].lineup[s] = None;
        }
        if self.ball.owner == Some(i) {
            self.ball.owner = None;
        }
        if self.gfm.retainer == Some(i) {
            self.gfm.retainer = None;
        }
        self.pending_subs.retain(|s| s.off != i);
        if self.players[i].is_gk {
            let gk_slot = self.teams[t].slots.iter().position(|s| s.role == Role::Gk).unwrap_or(0);
            if let Some(s) = (1..11).rev().find(|&s| self.teams[t].lineup[s].is_some()) {
                let g = self.teams[t].lineup[s].unwrap();
                self.teams[t].lineup[s] = None;
                self.teams[t].lineup[gk_slot] = Some(g);
                self.players[g].slot = gk_slot;
                self.players[g].is_gk = true;
                self.gfm.pl[g].dyn_entry = g;
            }
        }
    }

    /// Bei der Standard-Vorbereitung (Teleport hinter dem Kameraschnitt): wer Rot gesehen hat und
    /// vom Platz geht, ist weg; Eingewechselte stehen schon auf dem Platz
    pub(crate) fn finish_walk_offs(&mut self) {
        self.red_walk_ms = None;
        for i in 0..self.players.len() {
            // Rot: ist schon ein Stück gegangen – nach dem Schnitt weg (Ausgewechselte gehen danach
            // weiter vom Platz, der Wechsel passiert ja erst in diesem Schnitt)
            if self.players[i].leaving && self.players[i].red {
                self.players[i].leaving = false;
                self.players[i].want_vel = Vec2::ZERO;
            }
            if self.players[i].entering {
                self.players[i].entering = false;
                self.gfm.pl[i] = GfPl { dyn_entry: i, ..Default::default() };
            }
        }
    }

    /// Tor (Match::Process) – Spielstand, Ereignis, Taktik
    pub(crate) fn on_goal(&mut self, scored: u8, own_goal: bool) {
        self.teams[scored as usize].score += 1;
        let scorer = self.gfm.last_goal_scorer;
        if let (Some(s), false) = (scorer, own_goal) {
            self.players[s].goals += 1;
        }
        let name = scorer.map(|s| self.players[s].name.clone()).unwrap_or_default();
        let minute = self.minute();
        self.event(GameEvent::Goal { team: scored, scorer: name, minute, own_goal });
        self.event(GameEvent::Whistle { kind: "goal" });
        self.update_tactics(scored);
        self.update_tactics(1 - scored);
        self.stoppage_counter += 0.5;
    }

    /// Pass/Schuss im Trefferbild: Statistik und Kommentar
    pub(crate) fn note_kick(&mut self, p: usize, ft: FunctionType, c: &PlayerCommand) {
        let kind = match ft {
            FunctionType::ShortPass => "pass",
            FunctionType::LongPass => "through",
            FunctionType::HighPass => "lob",
            // Schuss aus der Luft: Volley bzw. Kopfball
            FunctionType::Shot if self.ball.pos.z > 1.3 => "header_shot",
            FunctionType::Shot if self.ball.pos.z > 0.3 => "volley",
            FunctionType::Shot => "shot",
            FunctionType::Deflect => {
                if self.players[p].is_gk {
                    let (team, keeper) = (self.players[p].team, self.players[p].name.clone());
                    let shot = self.ball.vel.truncate().length() > 8.0 && self.ball.last_touch_team != team;
                    if shot {
                        self.event(GameEvent::Save { team, keeper, caught: false });
                    }
                }
                return;
            }
            _ => return,
        };
        let team = self.players[p].team;
        if self.gfm.in_set_piece && self.gfm.tm[team as usize].taker == Some(p) {
            self.gfm.sp_kick_noted = true;
        }
        let mut kind = kind;
        if self.gfm.retainer == Some(p) && self.players[p].is_gk {
            kind = "keeper";
        }
        if self.gfm.in_set_piece && self.gfm.tm[team as usize].taker == Some(p) && self.gfm.tm[team as usize].set_piece == GameMode::ThrowIn {
            kind = "throw";
        }
        let pos = self.players[p].pos;
        let goal_dist = (self.goal_pos(team) - pos).length();
        let rec = c.touch_info.target_player.or(c.touch_info.forced_target_player).filter(|&r| r != p && r < self.players.len());
        if ft == FunctionType::Shot {
            self.teams[team as usize].stats.shots += 1;
            let d = c.touch_info.desired_direction;
            let gx = self.goal_pos(team).x;
            if d.c[0].abs() > 1e-3 {
                let t = (gx - pos.x) / d.c[0];
                let y = pos.y + d.c[1] * t;
                if t > 0.0 && y.abs() < GOAL_HALF_W + 0.5 {
                    self.teams[team as usize].stats.on_target += 1;
                }
            }
        } else {
            self.teams[team as usize].stats.passes += 1;
            self.pass_from = Some(p);
            self.pass_target = rec;
        }
        let receiver = rec.map(|r| self.players[r].name.clone());
        let power = c.touch_info.desired_power.clamp(0.0, 1.0);
        self.last_kick_power = power;
        let name = self.players[p].name.clone();
        self.event(GameEvent::Kick { power, x: pos.x, y: pos.y, team, player: name, kind, receiver, goal_dist });
    }

    /// angekommener Pass (Statistik): erster Kontakt nach einem Pass durch einen Mitspieler
    pub(crate) fn note_receive(&mut self, p: usize) {
        if let Some(from) = self.pass_from {
            if from == p {
                return;
            }
            if self.players[from].team == self.players[p].team {
                let t = self.players[p].team as usize;
                self.teams[t].stats.passes_ok += 1;
            }
            self.pass_from = None;
            self.pass_target = None;
        }
    }

    /// ElizaController/HumanController::GetFloatVelocity
    pub(crate) fn controller_float_velocity(&self, p: usize) -> f32 {
        if self.is_human(p) {
            self.gfm.pl[p].input_vel
        } else {
            self.gfm.pl[p].last_desired_vel
        }
    }

    pub(crate) fn select_player_pub(&mut self, team: u8, p: usize) {
        if self.is_active(p) {
            self.gfm.tm[team as usize].designated = Some(p);
            if self.human_count(team) > 0 && self.selectable(p) && !self.is_human(p) && !self.lock_selection {
                // Team::SelectPlayer → Mensch übernimmt den Passempfänger
                let ci = (0..self.controllers.len()).find(|&c| self.controllers[c].team == team);
                if let Some(ci) = ci {
                    let old = self.controllers[ci].active;
                    if old != Some(p) {
                        self.controllers[ci].active = Some(p);
                        human::reset(&mut self.gfm.pl[p].hc);
                        self.gfm.pl[p].last_switch_ms = self.body.time_ms;
                        self.gfm.pl[p].last_switch_dur = 300;
                    }
                }
            }
        }
    }

    /// Phase für Darstellung/Netz aus dem GF-Zustand
    pub(crate) fn sync_phase(&mut self) {
        if matches!(self.phase, Phase::HalfTime { .. } | Phase::FullTime) {
            return;
        }
        let b = &self.gfm.referee.buffer;
        let now = self.body.time_ms;
        let kind = referee::kind_of(b.desired);
        let spot = glam::Vec2::new(b.restart_pos.c[0], b.restart_pos.c[1]);
        let since = (now - b.stop_ms) as f32 / 1000.0;
        self.phase = if self.gfm.in_play && !self.gfm.in_set_piece {
            Phase::Play
        } else if !self.gfm.in_play && self.gfm.goal_scored {
            Phase::Goal { team: self.gfm.last_goal_team.unwrap_or(0), t: since }
        } else {
            let taker = if b.prepare_ms <= now { b.taker } else { None };
            Phase::SetPiece { kind, team: b.team, spot, t: since, taker, ai_delay: 0.0 }
        };
        self.sp_stopping = !self.gfm.in_play && b.prepare_ms > now;
        self.sp_stop_t = since;
    }

    /// GF hat den Ball gerade nicht im Spiel (Pfiff bis Freigabe)
    pub fn gf_stopped(&self) -> bool {
        !self.gfm.in_play
    }

    /// Kameraschnitt-Zähler (Darstellung blendet bei Änderung kurz ab)
    pub fn cut_seq(&self) -> u32 {
        self.gfm.cut_seq
    }

    /// Anzeige: Ausdauer = GF-Ermüdung
    pub(crate) fn sync_fatigue(&mut self) {
        for i in 0..self.players.len().min(self.gfm.pl.len()) {
            let f = self.gfm.pl[i].fatigue_inv;
            self.players[i].stamina = f;
        }
    }

    /// Anstoß vorbereiten; `place`: sofort (Spielbeginn, zweite Halbzeit), sonst nach dem Jubel
    pub fn start_kickoff(&mut self, team: u8) {
        self.gfm_ensure();
        self.referee_kickoff(team, 10);
        // sofort aufstellen (Spielbeginn/zweite Halbzeit), Anpfiff 2 s später
        self.prepare_set_piece(GameMode::KickOff);
        let now = self.body.time_ms;
        let b = &mut self.gfm.referee.buffer;
        b.prepare_ms = now - 10;
        b.start_ms = now + 2000;
        self.ball.place(glam::Vec2::ZERO);
        self.ball.last_touch_team = team;
        self.offside_marks.clear();
        self.offside_team = None;
        self.pass_target = None;
        self.advantage = None;
        for t in 0..2u8 {
            self.update_tactics(t);
        }
    }

    /// Standard sofort aufstellen (Szenen/Tests)
    pub fn set_piece_direct(&mut self, kind: SetPieceKind, team: u8, spot: glam::Vec2) {
        let gm = match kind {
            SetPieceKind::KickOff => GameMode::KickOff,
            SetPieceKind::ThrowIn => GameMode::ThrowIn,
            SetPieceKind::GoalKick => GameMode::GoalKick,
            SetPieceKind::Corner => GameMode::Corner,
            SetPieceKind::FreeKick | SetPieceKind::IndirectFreeKick => GameMode::FreeKick,
            SetPieceKind::Penalty => GameMode::Penalty,
        };
        self.referee_set_piece_now(gm, team, v3(spot.x, spot.y, 0.0));
        // wie nach der GF-Vorbereitung: 2 s stehen, dann Freigabe
        self.gfm.referee.buffer.start_ms = self.body.time_ms + 2000;
        self.sync_phase();
    }

    /// Szenen/Tests: Spiel läuft ab sofort aus der aktuellen Aufstellung (kein Anstoß-Puffer)
    pub fn gf_play_now(&mut self) {
        self.gfm_ensure();
        self.gfm.in_play = true;
        self.gfm.in_set_piece = false;
        self.gfm.goal_scored = false;
        self.gfm.referee.buffer.active = false;
        self.gfm.referee.foul = referee::Foul { processed: true, ..Default::default() };
        self.gfm.images.clear();
        self.phase = Phase::Play;
        if self.ball.held {
            self.gfm.retainer = self.ball.last_touch;
        }
    }
}
