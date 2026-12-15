//! `teamAIcontroller.cpp` 1:1 (Formation, Abseitsfalle, Deckung, Laufwege, Standardaufstellung)
use super::aif::*;
use super::*;

/// baseTeamTactics + Nutzerregler (liveTeamTactics)
#[derive(Clone, Copy, Debug)]
pub struct LiveTactics {
    pub offense_depth: f32,
    pub defense_depth: f32,
    pub offense_width: f32,
    pub defense_width: f32,
    pub offense_ownhalf: f32,
    pub defense_ownhalf: f32,
    pub offense_midfieldfocus: f32,
    pub defense_midfieldfocus: f32,
    pub offense_midfieldfocus_strength: f32,
    pub defense_midfieldfocus_strength: f32,
    pub offense_sidefocus_strength: f32,
    pub defense_sidefocus_strength: f32,
    pub offense_microfocus_strength: f32,
    pub defense_microfocus_strength: f32,
    pub dribble_offensiveness: f32,
    pub dribble_centermagnet: f32,
}

impl Default for LiveTactics {
    fn default() -> Self {
        LiveTactics {
            offense_depth: 0.9,
            defense_depth: 0.75,
            offense_width: 0.9,
            defense_width: 0.8,
            offense_ownhalf: 0.52,
            defense_ownhalf: 0.54,
            offense_midfieldfocus: 0.6,
            defense_midfieldfocus: 0.5,
            offense_midfieldfocus_strength: 0.35,
            defense_midfieldfocus_strength: 0.35,
            offense_sidefocus_strength: 0.1,
            defense_sidefocus_strength: 0.4,
            offense_microfocus_strength: 0.7,
            defense_microfocus_strength: 0.8,
            dribble_offensiveness: 0.5,
            dribble_centermagnet: 0.5,
        }
    }
}

/// TeamAIController::Reset
pub fn reset(t: &mut GfTm) {
    t.taker = None;
    t.set_piece = GameMode::Normal;
    t.offside_trap_x = 0.0;
    t.end_run_ms = 0;
    t.run_player = None;
    t.end_pressure_ms = 0;
    t.pressure_player = None;
    t.end_keeper_rush_ms = 0;
}

/// mixup
fn mixup(base: f32, var: &str, role: GfRole) -> f32 {
    let v = match (role, var) {
        (GfRole::Cb, "offense_width") => Some(0.2),
        (GfRole::Lb | GfRole::Rb, "defense_ownhalf") => Some(-0.075),
        (GfRole::Lb | GfRole::Rb, "offense_width") => Some(0.2),
        (GfRole::Lb | GfRole::Rb, "offense_ownhalf") => Some(-0.1),
        (GfRole::Lm | GfRole::Rm, "defense_ownhalf") => Some(-0.05),
        (GfRole::Lm | GfRole::Rm, "offense_ownhalf") => Some(-0.1),
        (GfRole::Am | GfRole::Cf, "defense_depth") => Some(0.125),
        _ => None,
    };
    match v {
        Some(v) => (base + v).clamp(0.0, 1.0),
        None => base,
    }
}

impl Match {
    /// TeamAIController::UpdateTactics (WKick-Regler 0..1 → GF-Nutzerwerte, Modifikator wie im Original)
    pub(crate) fn update_tactics(&mut self, team: u8) {
        let t = &self.teams[team as usize];
        let tac = t.tactics.clone();
        let goals = t.score as f32;
        let opp_goals = self.teams[1 - team as usize].score as f32;
        let goal_factor = (0.5 + (opp_goals - goals) * 0.25).clamp(0.0, 1.0);
        let total_ms = (self.rules.half_minutes.max(0.5) * 2.0 * 60_000.0) as f32;
        let elapsed = (if self.half == 2 { total_ms * 0.5 } else { 0.0 }) + self.clock / self.time_scale() * 1000.0;
        let time_factor = 0.5 + 0.5 * (elapsed / total_ms).clamp(0.0, 1.0);
        let offense_bias = (0.5 + (goal_factor - 0.5) * time_factor).clamp(0.0, 1.0);
        // GetPossessionFactor_60seconds: Ballbesitz der letzten Minute (-1 Heim … 1 Gast)
        let pf = self.possession_factor_60s();
        let recent = if team == 0 { 0.5 - pf * 0.5 } else { 0.5 + pf * 0.5 };
        let mut lt = LiveTactics::default();
        // userProperties: Mentalität → Tiefe/eigene Hälfte, Abwehrlinie, Breite (Multiplikatoren wie GF)
        let user = |base: f32, val: f32, mult: f32| (base + (val - 0.5) * 2.0 * mult).clamp(0.0, 1.0);
        let ment = tac.mentality;
        let line = tac.line_height;
        let width = tac.width;
        lt.offense_depth = user(lt.offense_depth, 0.5 + (ment - 0.5) * 0.5, 0.1);
        lt.defense_depth = user(lt.defense_depth, 1.0 - line, 0.1);
        lt.offense_width = user(lt.offense_width, width, 0.1);
        lt.defense_width = user(lt.defense_width, width, 0.1);
        lt.offense_ownhalf = (lt.offense_ownhalf - (ment - 0.5) * 0.2).clamp(0.3, 0.7);
        lt.defense_ownhalf = (lt.defense_ownhalf - (line - 0.5) * 0.24 - (ment - 0.5) * 0.08).clamp(0.3, 0.75);
        lt.offense_midfieldfocus = user(lt.offense_midfieldfocus, ment, 0.3);
        lt.defense_midfieldfocus = user(lt.defense_midfieldfocus, line, 0.3);
        lt.dribble_offensiveness = ment;
        let tm = &mut self.gfm.tm[team as usize];
        tm.offensiveness = offense_bias * 0.5 + recent * 0.5;
        tm.tactics = lt;
    }

    /// Ballbesitz der letzten 60 s: -1 = Heim … 1 = Gast
    fn possession_factor_60s(&self) -> f32 {
        let s = self.average_possession_side(60_000);
        // side_hist misst, auf welcher Spielfeldseite der Ballbesitz liegt; GF zählt Zeit pro Team
        let home = self.gfm.tm[0].fading;
        let away = self.gfm.tm[1].fading;
        let _ = s;
        ((away - home) / 1.0).clamp(-1.0, 1.0)
    }

    /// SelectAttackingRunPlayer
    fn select_attacking_run_player(&self, team: u8) -> Option<usize> {
        let pp = self.designated_team(team);
        let focus = self.gpos(pp) + v3(-self.side(team) * 26.0, 0.0, 0.0);
        closest_player(self, team, &focus, true, Some(pp), false)
    }

    /// TeamAIController::Process
    pub(crate) fn team_ai_process(&mut self, team: u8) {
        if self.body.time_ms % 1000 == 0 {
            self.update_tactics(team);
        }
        let side = self.side(team);
        let t = team as usize;
        let off = self.gfm.tm[t].offensiveness;
        let start_d = 30.0 + 20.0 * off;
        let force_d = 6.0;
        let mut deepest = (ph_w() - start_d) * side;
        let mut abx = self.bp(0).c[0] * side;
        let off_x = 20.0 + 10.0 * (1.0 - off);
        let stf = normalized_clamp(abx, ph_w() - start_d - off_x, ph_w() - force_d);
        abx += off_x * (1.0 - stf);
        abx *= side;
        if abx * side > deepest * side {
            deepest = abx;
        }
        let b700 = self.bp(700).c[0];
        if b700 * side > deepest * side {
            deepest = b700;
        }
        let opp = self.designated_team(1 - team);
        let caution = 4.0 * side;
        let opx = self.gpos(opp).c[0] + self.gmov(opp).c[0] * 0.15 + caution;
        if opx * side > deepest * side {
            deepest = self.gpos(opp).c[0] + self.gmov(opp).c[0] * 0.1 + caution;
        }
        let line_x = offside_line(self, 0, team, 0);
        let slack = 4.0;
        if line_x * side - slack > deepest * side {
            deepest = line_x - slack * side;
        }
        self.gfm.tm[t].offside_trap_x = deepest;
        // Gegner nach Gefahr
        let mut most = v3((ph_w() - 2.0) * side, 0.0, 0.0);
        most = most * 0.8 + self.bp(100).get_2d() * 0.2;
        let opp_des = self.designated_team(1 - team);
        let mut info: Vec<(usize, f32)> = self
            .active(1 - team)
            .into_iter()
            .map(|p| {
                let mut d = 1.0 - normalized_clamp((self.gpos(p) - most).length(), 0.0, ph_w() * 2.0);
                d *= 0.95;
                if p == opp_des {
                    d += 0.05;
                }
                (p, d)
            })
            .collect();
        info.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
        self.gfm.tm[t].opp_info = info;
        // Laufweg in die Tiefe
        if self.body.time_ms % 500 == 0 && self.gfm.tm[t].end_run_ms <= self.body.time_ms && self.human_count(team) < 2 && self.gfm.best_team == Some(team) {
            if let Some(runner) = self.select_attacking_run_player(team) {
                let des = self.designated_team(team);
                let dist = (self.gpos(runner) - self.gpos(des)).length();
                let dr = (1.0 - normalized_clamp(dist, 0.0, 40.0)).powf(0.5);
                let spot = self.gpos(runner) * v3(1.0, 0.8, 0.0) + v3(side * 10.0, 0.0, 0.0);
                let opps = closest_players(self, 1 - team, &spot, false, 4, false);
                let mut dens = 1.0;
                for o in opps {
                    let od = (self.gpos(o) - spot).length();
                    let inv = curve(1.0 - normalized_clamp(od, 0.0, 15.0), 1.0).powf(0.5);
                    dens -= inv * 0.3;
                }
                if dr * dens >= 0.5 {
                    self.apply_attacking_run(team, None);
                }
            }
        }
        if self.body.time_ms % 1500 == 0 {
            let des = self.designated_team(team);
            let p = self.gpos(des) * v3(1.0, 1.0, 0.0) + v3(-side * 1.5, 0.0, 0.0);
            self.gfm.tm[t].forward_support = closest_player(self, team, &p, false, Some(des), false);
        }
    }

    /// TeamAIController::GetAdaptedFormationPosition
    pub fn adapted_formation_pos(&self, i: usize, dynamic: bool) -> Vector3 {
        let team = self.players[i].team;
        let t = &self.gfm.tm[team as usize];
        let lt = t.tactics;
        let side = self.side(team);
        let role = if dynamic { self.gf_dyn_role(i) } else { self.gf_role(i) };
        let mut focal = self.gpos(self.designated());
        let urgency = 1.0 - normalized_clamp((focal - self.gpos(i)).length(), 2.0, 30.0);
        let ball_x = self.ball_avg((3500.0 * (1.0 - urgency * 0.7)) as u32).c[0];
        let ball_y = self.ball_avg((4000.0 * (1.0 - urgency * 0.5)) as u32).c[1];
        let o_depth = mixup(lt.offense_depth, "offense_depth", role);
        let d_depth = mixup(lt.defense_depth, "defense_depth", role);
        let o_width = mixup(lt.offense_width, "offense_width", role);
        let d_width = mixup(lt.defense_width, "defense_width", role);
        let o_own = mixup(lt.offense_ownhalf, "offense_ownhalf", role);
        let d_own = mixup(lt.defense_ownhalf, "defense_ownhalf", role);
        let o_mid = lt.offense_midfieldfocus;
        let d_mid = lt.defense_midfieldfocus;
        let o_mid_s = lt.offense_midfieldfocus_strength;
        let d_mid_s = lt.defense_midfieldfocus_strength;
        let mut o_side_s = lt.offense_sidefocus_strength;
        let mut d_side_s = lt.defense_sidefocus_strength;
        let o_micro = lt.offense_microfocus_strength;
        let d_micro = lt.defense_microfocus_strength;
        o_side_s += (-0.5 + mind_set(role)) * 0.2;
        d_side_s += (0.5 - mind_set(role)) * 0.2;
        o_side_s = (o_side_s - 0.3 + t.offensiveness * 0.3).clamp(0.0, 1.0);
        d_side_s = (d_side_s - 0.3 + (1.0 - t.offensiveness) * 0.3).clamp(0.0, 1.0);
        let pab = normalized_clamp(t.fading - 0.5, 0.3, 0.7);
        let ball_bias = normalized_clamp((ball_x / ph_w()) * -side, -0.7, 0.7);
        let mut bbb = 1.0 - (pab * 2.0 - 1.0).abs();
        bbb *= 0.6;
        let mut pb = pab * (1.0 - bbb) + ball_bias * bbb;
        pb = (pb + (t.offensiveness - 0.5) * 0.3).clamp(0.0, 1.0);
        focal = (self.ball_avg(3000).get_2d()) * pb + (self.ball_avg(2000).get_2d() * 0.5 + focal * 0.5) * (1.0 - pb);
        let depth = t.depth * (o_depth * pb + d_depth * (1.0 - pb));
        let width = t.width * (o_width * pb + d_width * (1.0 - pb));
        let offset_x = ph_w() * side * ((o_own * 2.0 - 1.0) * pb + (d_own * 2.0 - 1.0) * (1.0 - pb));
        let side_s = o_side_s * pb + d_side_s * (1.0 - pb);
        let side_focus = pb * 2.0 - 1.0;
        let side_x = 0.2 * side_focus * -side * ph_w() + 0.8 * -self.average_possession_side(6000) * ph_w();
        let mut cx = ((ball_x * (1.0 - side_s) + side_x * side_s) + offset_x).clamp(-ph_w(), ph_w());
        let mut cy = ball_y.clamp(-ph_h(), ph_h());
        cx *= (1.0 - depth) * 0.95 + 0.05;
        cy *= (1.0 - width) * 0.9 + 0.1;
        let mut back_x = cx - depth * ph_w() * -side;
        let front_x = cx + depth * ph_w() * -side;
        let low_y = cy - width * ph_h();
        let high_y = cy + width * ph_h();
        if back_x * side > t.offside_trap_x * side {
            back_x = t.offside_trap_x.clamp(-ph_w(), ph_w());
        }
        let y_focus = ball_y;
        let y_focus_s = 0.5 * pb + 0.2 * (1.0 - pb);
        let mut micro = focal;
        let def_focus = v3((micro.c[0] + side * 2.0).clamp(-ph_w(), back_x * side), micro.c[1] * 0.9, 0.0);
        micro = v3((micro.c[0] - side * 1.0).clamp(-ph_w(), ph_w()), micro.c[1] * 0.9, 0.0) * pb + def_focus * (1.0 - pb);
        let mut micro_s = o_micro * pb + d_micro * (1.0 - pb);
        let mut msb = normalized_clamp((ball_x / ph_w()) * -side, -0.7, 0.7);
        msb = msb * 0.7 + 0.3;
        let auto_micro = msb.powf(0.8) * pb + (1.0 - msb).powf(0.6) * (1.0 - pb);
        micro_s *= 0.2 + 0.8 * auto_micro;
        let manual_mid = o_mid * pb + d_mid * (1.0 - pb);
        let auto_mid = normalized_clamp((ball_x / ph_w()) * -side, -0.8, 0.8);
        let mid_focus = manual_mid * 0.7 + auto_mid * 0.3;
        let mid_s = o_mid_s * pb + d_mid_s * (1.0 - pb);
        let mut p = adapted_formation_position(self, i, back_x, front_x, low_y, high_y, 0.0, 0.0, y_focus, y_focus_s, micro, micro_s, mid_focus, mid_s, dynamic);
        p.c[0] = p.c[0].clamp(-ph_w(), ph_w());
        p.c[1] = p.c[1].clamp(-ph_h(), ph_h());
        p
    }

    /// TeamAIController::CalculateDynamicRoles (Ungarische Methode)
    pub(crate) fn calculate_dynamic_roles(&mut self, team: u8) {
        let players: Vec<usize> = self.active(team).into_iter().filter(|&p| self.gf_role(p) != GfRole::Gk).collect();
        let n = players.len();
        if n == 0 {
            return;
        }
        let forms: Vec<Vector3> = players.iter().map(|&p| self.adapted_formation_pos(p, false)).collect();
        let cost: Vec<Vec<i64>> = players
            .iter()
            .map(|&x| {
                let pp = self.gpos(x) + self.gmov(x) * 0.5;
                forms.iter().map(|f| ((pp - *f).length() * 10.0).round() as i64).collect()
            })
            .collect();
        // GF begrenzt Kosten schrittweise, um lange Wege zu vermeiden; das Optimum ist dasselbe
        let assign = super::super::gf::hungarian(&cost);
        for (x, &y) in assign.iter().enumerate() {
            self.gfm.pl[players[x]].dyn_entry = players[y];
        }
    }

    /// TeamAIController::CalculateMarkingQuality
    fn marking_quality(&self, team: u8, p: usize, opp: usize) -> f32 {
        let side = self.side(team);
        let op = self.gpos(opp) + self.gmov(opp) * 0.1;
        let pp = self.gpos(p) + self.gmov(p) * 0.1;
        let goal = v3(ph_w() * side, 0.0, 0.0);
        let to_goal = goal - pp;
        let ll = to_goal.length().clamp(4.0, 14.0);
        let tgn = to_goal.normalized_or(v3(side, 0.0, 0.0));
        let safety = -tgn * 0.5;
        let line = Line(pp + safety + tgn.rotated2d(-0.5 * PI) * ll, pp + safety + tgn.rotated2d(0.5 * PI) * ll);
        let right = line.what_side(&op);
        let (d, u) = line.distance_to_point(&op);
        let mut ad = d;
        if right {
            ad = (d - 2.0).abs();
        }
        let dfac = normalized_clamp(ad, 0.0, 60.0).powf(0.5);
        let ofac = (u * 2.0 - 1.0).abs().clamp(0.0, 1.0).powf(0.5);
        let mut r = 1.0 - dfac * 0.5 - ofac * 0.5;
        r = r.clamp(0.0, 1.0);
        if !right {
            r *= 0.6;
        }
        let od = 1.0 - normalized_clamp((pp - op).length(), 0.0, ph_w() * 2.0);
        r * 0.8 + od * 0.2
    }

    /// TeamAIController::CalculateManMarking
    pub(crate) fn calculate_man_marking(&mut self, team: u8) {
        let info = self.gfm.tm[team as usize].opp_info.clone();
        let mut players = self.active(team);
        for &p in &players {
            self.gfm.pl[p].man_marking = None;
        }
        for &(opp, _) in info.iter().take(3) {
            let mut best: Option<(usize, f32)> = None;
            for (k, &p) in players.iter().enumerate() {
                if self.gf_role(p) != GfRole::Gk {
                    let q = self.marking_quality(team, p, opp);
                    if best.map(|b| q > b.1).unwrap_or(true) {
                        best = Some((k, q));
                    }
                }
            }
            if let Some((k, _)) = best {
                let p = players.remove(k);
                self.gfm.pl[p].man_marking = Some(opp);
            }
            if players.is_empty() {
                break;
            }
        }
    }

    /// TeamAIController::ApplyOffsideTrap
    pub fn apply_offside_trap(&self, team: u8, pos: &mut Vector3) {
        let side = self.side(team);
        let half = 2.0;
        let abs_x = pos.c[0] * side;
        let trap = self.gfm.tm[team as usize].offside_trap_x * side;
        if abs_x > trap - half {
            let front = trap - half;
            let f = ((abs_x - front) / (half * 2.0)).clamp(0.0, 1.0);
            pos.c[0] = (front + half * f) * side;
        }
    }

    /// TeamAIController::ApplyAttackingRun
    pub fn apply_attacking_run(&mut self, team: u8, manual: Option<usize>) {
        let p = manual.or_else(|| self.select_attacking_run_player(team));
        let t = &mut self.gfm.tm[team as usize];
        t.end_run_ms = self.body.time_ms + 4000;
        t.run_player = p;
    }

    /// TeamAIController::ApplyTeamPressure
    pub fn apply_team_pressure(&mut self, team: u8) {
        self.gfm.tm[team as usize].end_pressure_ms = self.body.time_ms + 500;
        let Some(opp) = self.best_possession_player(1 - team) else { return };
        let op = self.gpos(opp) + self.gmov(opp) * 0.24;
        let gk = self.active(team).into_iter().find(|&p| self.gf_role(p) == GfRole::Gk);
        let pp = closest_player(self, team, &(op + v3(self.side(team), 0.0, 0.0)), true, gk, false);
        self.gfm.tm[team as usize].pressure_player = pp;
        if let Some(p) = pp {
            self.gfm.pl[p].man_marking = Some(opp);
        }
    }

    /// TeamAIController::ApplyKeeperRush
    pub fn apply_keeper_rush(&mut self, team: u8) {
        self.gfm.tm[team as usize].end_keeper_rush_ms = self.body.time_ms + 300;
    }

    /// TeamAIController::PrepareSetPiece – Spieler per Teleport aufstellen, Schützen bestimmen
    pub(crate) fn team_prepare_set_piece(&mut self, team: u8, sp: GameMode, kickoff_team: u8, taker_team: i32) {
        self.gfm.tm[team as usize].set_piece = sp;
        if sp == GameMode::Normal {
            return;
        }
        let side = self.side(team);
        let ball = self.bp(0).get_2d();
        let mut players = self.active(team);
        if let Some(k) = players.iter().position(|&p| self.gf_role(p) == GfRole::Gk || self.gfm.pl[p].dyn_entry != p && self.gf_dyn_role(p) == GfRole::Gk && self.active(team).iter().all(|&q| self.gf_role(q) != GfRole::Gk)) {
            let gk = players.remove(k);
            let mut focus = ball;
            if sp == GameMode::KickOff {
                focus = Vector3::ZERO;
            }
            self.reset_position(gk, v3(ph_w() * side * 0.98, 0.0, 0.0), focus);
        }
        let is_taker = taker_team == team as i32;
        self.gfm.tm[team as usize].fading = if is_taker { 1.5 } else { 0.5 };
        let (hw, hh) = (ph_w(), ph_h());
        for &p in &players {
            let base = match sp {
                GameMode::KickOff => {
                    let e = self.entry_of(p).0;
                    let mut b = e * v3(-side * hw * 0.6, -side * hh * 0.6, 0.0);
                    b.c[1] += self.grand(-2.0, 2.0);
                    b.c[0] *= 0.5;
                    b.c[0] += (hw * 0.2) * side;
                    if b.c[0] * side < 0.5 {
                        b.c[0] = 0.5 * side;
                    }
                    if b.length() < 9.4 {
                        b = b.normalized_or(v3(side, 0.0, 0.0)) * 9.4;
                    }
                    b
                }
                GameMode::GoalKick => {
                    let (bx, fx) = if is_taker { (side * hw * 0.5, -side * hw * 0.2) } else { (side * hw * 0.4, -side * hw * 0.1) };
                    adapted_formation_position(self, p, bx, fx, -hh * 0.7, hh * 0.7, 0.0, 0.0, 0.0, 0.0, Vector3::ZERO, 0.0, 0.0, 0.0, false)
                }
                GameMode::Corner => {
                    let (bx, fx, xf, xfs, yf, yfs, mf, mfs) = if is_taker {
                        let fx = -side * hw * 0.96;
                        (-side * hw * 0.2, fx, fx * 0.85, 0.7, ball.c[1] * 0.1, 0.7, 0.9, 0.5)
                    } else {
                        let bx = side * hw * 0.98;
                        (bx, side * hw * 0.5, bx * 0.94, 0.8, ball.c[1] * 0.1, 0.9, 0.1, 0.7)
                    };
                    adapted_formation_position(self, p, bx, fx, -hh * 0.6, hh * 0.6, xf, xfs, yf, yfs, v3(ball.c[0] * 0.95, ball.c[1] * 0.1, 0.0), 0.9, mf, mfs, false)
                }
                GameMode::ThrowIn => {
                    let (bx, fx, xf, xfs, yf, yfs) = if is_taker {
                        ((ball.c[0] + 30.0 * side).clamp(-hw, hw), (ball.c[0] + 20.0 * -side).clamp(-hw, hw), (ball.c[0] + 4.0 * -side).clamp(-hw, hw), 0.4, ball.c[1] * 0.996, 0.6)
                    } else {
                        ((ball.c[0] + 30.0 * side).clamp(-hw, hw), (ball.c[0] + 15.0 * -side).clamp(-hw, hw), (ball.c[0] + 16.0 * side).clamp(-hw, hw), 0.2, ball.c[1] * 0.95, 0.5)
                    };
                    adapted_formation_position(self, p, bx, fx, -hh * 0.75 + ball.c[1] * 0.25, hh * 0.75 + ball.c[1] * 0.25, xf, xfs, yf, yfs, ball, 0.7, 0.0, 0.0, false)
                }
                GameMode::FreeKick => {
                    let xo = ((ball.c[0] * -side) / hw).clamp(-1.0, 1.0) * 0.5 + 0.5;
                    let (bx, fx, xf, xfs, yf, yfs) = if is_taker {
                        ((side * hw * (0.7 - xo * 0.7)).clamp(-hw, hw), (side * hw * (-0.3 - xo * 0.7)).clamp(-hw, hw), (ball.c[0] + 10.0 * -side).clamp(-hw, hw), 0.5 + xo * 0.2, ball.c[1] * 0.4, 0.6 + xo * 0.2)
                    } else {
                        ((side * hw * (1.0 - xo * 0.6)).clamp(-hw, hw), (side * hw * (0.5 - xo * 0.8)).clamp(-hw, hw), (ball.c[0] + 20.0 * side).clamp(-hw, hw), 0.6 - xo * 0.4, ball.c[1] * 0.2, 0.8 - xo * 0.4)
                    };
                    let mut b = adapted_formation_position(self, p, bx, fx, -hh * 0.7, hh * 0.7, xf, xfs, yf, yfs, ball, 0.4, 0.0, 0.0, false);
                    if !is_taker && (b - ball).length() < 9.15 {
                        b = ball + (b - ball).normalized_or(v3(side, 0.0, 0.0)) * 9.15;
                    }
                    b
                }
                GameMode::Penalty => {
                    let (bx, fx, xf, xfs, yf, yfs) = if is_taker {
                        ((ball.c[0] + 50.0 * side).clamp(-hw, hw), (ball.c[0] + 10.0 * -side).clamp(-hw, hw), ball.c[0], 0.6, 0.0, 0.8)
                    } else {
                        ((ball.c[0] + 11.0 * side).clamp(-hw, hw), (ball.c[0] + 20.0 * -side).clamp(-hw, hw), ball.c[0], 1.0, 0.0, 1.0)
                    };
                    let mut b = adapted_formation_position(self, p, bx, fx, -hh * 0.8, hh * 0.8, xf, xfs, yf, yfs, Vector3::ZERO, 0.0, 0.0, 0.0, false);
                    let ps = if ball.c[0] < 0.0 { -1.0 } else { 1.0 };
                    if b.c[0] * ps > hw - BOX_L - 0.5 {
                        b.c[0] = (hw - BOX_L - 0.5) * ps;
                    }
                    if (b - ball).length() < 9.15 + 0.5 {
                        b = ball + (b - ball).normalized_or(v3(-ps, 0.0, 0.0)) * (9.15 + 0.5);
                    }
                    b
                }
                GameMode::Normal => continue,
            };
            let base = v3(base.c[0].clamp(-hw, hw), base.c[1].clamp(-hh, hh), 0.0);
            self.reset_position(p, base, ball);
        }
        if sp == GameMode::KickOff {
            // Anstoß: Mittelstürmer und ein Mitspieler am Kreis, Gegner außerhalb
            if is_taker {
                let r = closest_players(self, team, &Vector3::ZERO, false, 2, false);
                for (k, &p) in r.iter().enumerate() {
                    self.reset_position(p, v3(0.0, k as f32 * 1.4 * side, 0.0), ball);
                }
            }
            let _ = kickoff_team;
        }
        if sp == GameMode::FreeKick && !is_taker && (ball - v3(side * hw, 0.0, 0.0)).length() < 40.0 {
            // Mauer
            let r = closest_players(self, team, &ball, false, 3, false);
            for (k, &p) in r.iter().enumerate() {
                let mut tg = (v3(side * hw, 0.0, 0.0) - ball).normalized0();
                tg += v3(0.0, 1.0 - k as f32, 0.0) * 0.07;
                tg.normalize();
                self.reset_position(p, ball + tg * 9.15, ball);
            }
        }
        if is_taker {
            let r = closest_players(self, team, &ball, false, 2, false);
            let taker = r.first().copied();
            self.gfm.tm[team as usize].taker = taker;
            if let Some(tk) = taker {
                match sp {
                    GameMode::KickOff => {}
                    GameMode::ThrowIn => {
                        let off = ball.normalized_or(v3(0.0, -side, 0.0)) * 0.3;
                        let off = v3(0.0, off.c[1].signum().max(-1.0) * 0.3, 0.0);
                        self.reset_position(tk, ball + off, ball);
                    }
                    GameMode::FreeKick => {
                        self.reset_position(tk, ball + v3(side, 0.0, 0.0) * 2.3, ball);
                    }
                    GameMode::Penalty => {
                        self.reset_position(tk, ball + v3(side, 0.0, 0.0) * 3.0, ball);
                    }
                    _ => {
                        let off = ball.normalized_or(v3(0.0, -side, 0.0)) * 2.3;
                        self.reset_position(tk, ball + off, ball);
                    }
                }
                if sp == GameMode::ThrowIn {
                    if let Some(mut h) = self.body.players[tk].take() {
                        let mut w = super::super::body::world(self);
                        h.select_retain_anim(&mut w);
                        self.body.players[tk] = Some(h);
                    }
                }
            }
        } else {
            self.gfm.tm[team as usize].taker = None;
        }
    }
}
