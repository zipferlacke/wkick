//! `elizacontroller.cpp`, `playercontroller.cpp`, `strategies/offtheball/*` 1:1
use super::aif::*;
use super::*;

/// PlayerController::_CalculateSituation (+ _Preprocess)
#[derive(Clone, Copy, Debug, Default)]
pub struct Situation {
    pub has_possession: bool,
    pub has_unique: bool,
    pub team_has_possession: bool,
    pub team_has_unique: bool,
    pub opp_team_has_possession: bool,
    pub opp_team_has_unique: bool,
    pub has_best_chance: bool,
    pub team_has_best: bool,
    pub possession_amount: f32,
    pub team_possession_amount: f32,
    pub fading: f32,
    pub opp_ttb: i32,
    pub has_best: bool,
    pub opp_player: usize,
    pub time_needed: i32,
}

pub(crate) fn cmd(ft: FunctionType) -> PlayerCommand {
    PlayerCommand { desired_function_type: ft, ..Default::default() }
}

impl Match {
    pub fn situation(&self, i: usize) -> Situation {
        let team = self.players[i].team;
        let t = &self.gfm.tm[team as usize];
        let o = &self.gfm.tm[1 - team as usize];
        let st = &self.gfm.pl[i];
        let time_needed = st.ttb_ms;
        let mut s = Situation {
            has_possession: st.has_possession,
            has_unique: st.has_unique,
            team_has_possession: t.has_possession,
            team_has_unique: self.team_has_unique(team),
            opp_team_has_possession: o.has_possession,
            opp_team_has_unique: self.team_has_unique(1 - team),
            has_best_chance: t.designated == Some(i),
            team_has_best: self.gfm.best_team == Some(team),
            possession_amount: (o.ttb_ms + 200) as f32 / (time_needed + 200) as f32,
            team_possession_amount: t.possession_amount,
            fading: t.fading,
            opp_ttb: o.ttb_ms,
            has_best: false,
            opp_player: self.best_possession_player(1 - team).unwrap_or(i),
            time_needed,
        };
        if s.has_best_chance {
            let db = normalized_clamp((self.bp(300).get_2d() - self.gpos(i)).length(), 2.0, 14.0).powf(2.0);
            s.fading = s.fading * db + s.team_possession_amount * (1.0 - db);
        }
        s.has_best = s.has_possession && s.possession_amount >= 1.0;
        s
    }

    fn mimg(&self, i: usize) -> usize {
        self.image_index(self.gfm.pl[i].mental_time)
    }

    /// PlayerController::GetLastSwitchBias
    pub fn last_switch_bias(&self, i: usize) -> f32 {
        let st = &self.gfm.pl[i];
        let mut last = st.last_switch_ms;
        if !self.gfm.in_play || self.gfm.in_set_piece {
            last = -10000;
        }
        if st.last_switch_dur > 0 {
            return 1.0 - ((self.body.time_ms - last) as f32 / st.last_switch_dur as f32).clamp(0.0, 1.0);
        }
        0.0
    }

    /// PlayerController::OppBetweenBallAndMeDot
    fn opp_between_ball_and_me_dot(&self, i: usize) -> f32 {
        let team = self.players[i].team;
        let opp = self.designated_team(1 - team);
        let me_opp = (self.gpos(opp) + self.gmov(opp) * 0.1) - (self.gpos(i) + self.gmov(i) * 0.1);
        let opp_ball = self.mi_ball(self.mimg(i), 100).get_2d() - (self.gpos(opp) + self.gmov(opp) * 0.1);
        me_opp.normalized0().dot(&opp_ball.normalized0())
    }
    /// PlayerController::CouldWinABallDuelLikeliness
    fn could_win_duel(&self, i: usize) -> f32 {
        let dot = self.opp_between_ball_and_me_dot(i) * 0.5 + 0.5;
        1.0 - dot
    }

    /// PlayerController::AddDefensiveComponent
    pub fn add_defensive_component(&self, i: usize, desired: &mut Vector3, bias: f32, forced_opp: Option<usize>) {
        let team = self.players[i].team;
        let side = self.side(team);
        let opp = forced_opp.or(self.gfm.pl[i].man_marking);
        if !(self.gfm.in_play && !self.gfm.in_set_piece && self.gf_role(i) != GfRole::Gk) {
            return;
        }
        let Some(opp) = opp else { return };
        let mut defend = *desired;
        let im = self.mi_player(self.image_index(self.controller_reaction_time_ms(i)), opp);
        let opp_pos = im.position + im.movement * 0.5;
        let shoot_t = if opp == self.designated() { 24.0 } else { 8.0 };
        let min_d = 0.4;
        let buffer = 4.0;
        let goal = v3(ph_w() * side, 0.0, 0.0);
        let otg = (goal - opp_pos).length();
        let mut ott = (otg - shoot_t).clamp(min_d, ph_w());
        let mut sp = opp_pos + (goal - opp_pos).normalized0() * ott;
        let trap = self.gfm.tm[team as usize].offside_trap_x;
        if sp.c[0] * side > trap * side {
            let l1 = Line(opp_pos, goal);
            let l2 = Line(v3(trap, -ph_h(), 0.0), v3(trap, ph_h(), 0.0));
            sp = l1.intersection(&l2).0;
            ott = (sp - opp_pos).length();
        }
        let me_t = sp - *desired;
        let me_td = me_t.length();
        let slack = me_td - (ott - buffer);
        if slack > 0.0 {
            defend = *desired + me_t.normalized0() * slack.clamp(0.0, me_td);
        }
        let actual = self.gpos(i) + self.gmov(i) * 0.14;
        let atd = (sp - actual).length();
        let aslack = atd - ott;
        if aslack > 0.0 {
            defend += (goal - defend).normalized0() * aslack * 0.7;
        }
        *desired = *desired * (1.0 - bias) + defend * bias;
    }

    /// PlayerController::GetDefendPosition
    fn defend_position(&self, i: usize, opp: usize, distance: f32) -> Vector3 {
        let team = self.players[i].team;
        let im = self.mi_player(self.mimg(i), opp);
        let goal = v3(ph_w() * self.side(team), 0.0, 0.0);
        let op = im.position;
        let otg = goal - op;
        let og = Line(op, goal);
        let mo = Line(self.gpos(i), op);
        let mid = mo.0 * 0.5 + mo.1 * 0.5;
        let perp = Line(mid, mid + (mo.0 - mid).rotated2d(0.5 * PI));
        let (_, u) = og.intersection(&perp);
        let u = u.clamp(0.0, 1.0);
        let mut target = og.0 + (og.1 - og.0) * u;
        target += otg.normalized0() * SPRINT_VELOCITY * 0.1 + im.movement * 0.14 + otg.normalized0() * distance;
        target
    }

    // ------------------------------------------------------------ Befehle

    /// _KeeperDeflectCommand
    pub(crate) fn keeper_deflect_command(&self, i: usize, q: &mut PlayerCommandQueue, only_pickup: bool) {
        let team = self.players[i].team;
        if self.gf_role(i) != GfRole::Gk {
            return;
        }
        if self.bp(400).distance(&self.gpos(i)) > BALL_DISTANCE_OPTIMIZE_THRESHOLD + 10.0 {
            return;
        }
        if self.gfm.last_touch_team == Some(team) && self.last_touch_player_g() != Some(i) && self.gfm.last_touch_team_types[0] == Some(team) {
            return;
        }
        if self.gfm.retainer.is_some() {
            return;
        }
        if self.bp(160).c[1].abs() > BOX_HALF_W - 0.1 {
            return;
        }
        if self.bp(160).c[0] * -self.side(team) > -ph_w() + BOX_L - 0.1 {
            return;
        }
        let mut c = cmd(FunctionType::Deflect);
        c.use_desired_movement = false;
        c.use_desired_look_at = false;
        c.only_deflect_anims_that_pickup_ball = only_pickup;
        q.push(c);
    }

    /// _SetPieceCommand
    pub(crate) fn set_piece_command(&self, i: usize, q: &mut PlayerCommandQueue) {
        let mut c = cmd(FunctionType::Movement);
        c.use_desired_movement = true;
        c.use_desired_look_at = true;
        c.desired_direction = self.gdir(i);
        c.desired_velocity_float = IDLE_VELOCITY;
        c.desired_look_at = if self.gfm.retainer == Some(i) || self.gfm.tm[self.players[i].team as usize].taker == Some(i) && self.is_human(i) {
            self.gpos(i) + self.gfm.pl[i].input_dir * 10.0
        } else {
            self.bp(0).get_2d()
        };
        q.push(c);
    }

    /// _BallControlCommand
    pub(crate) fn ball_control_command(&self, i: usize, s: &Situation, q: &mut PlayerCommandQueue, idle_turn: bool, knock_on: bool, sticky: bool, keep_body: bool) {
        let team = self.players[i].team;
        if self.bp(200).distance(&self.gpos(i)) > BALL_DISTANCE_OPTIMIZE_THRESHOLD {
            return;
        }
        if self.gfm.retainer.is_some() {
            return;
        }
        if !self.gfm.pl[i].has_possession && !self.allow_last_ditch(i, true) {
            let strict = 3.0;
            if self.ball.vel.z.abs() > 5.0 * strict {
                return;
            }
            if (self.ball_mov().get_2d() - self.gmov(i)).length() > 5.0 * strict {
                return;
            }
        }
        if self.designated() == i || (self.designated_team(team) == i && self.could_win_duel(i) >= 0.25) {
            let st = &self.gfm.pl[i];
            let mut c = cmd(FunctionType::BallControl);
            c.use_desired_movement = true;
            c.desired_direction = st.input_dir;
            c.desired_velocity_float = st.input_vel;
            if float_to_enum_velocity(c.desired_velocity_float) == Velocity::Idle && idle_turn {
                c.desired_direction = v3(-self.side(team), 0.0, 0.0);
            }
            if knock_on {
                c.modifier |= 1;
            }
            let dv = self.gdir(i);
            if s.has_possession && s.has_best && c.desired_velocity_float > WALK_SPRINT_SWITCH && self.gfvel(i) > DRIBBLE_WALK_SWITCH && sticky {
                let a = c.desired_direction.angle2d_to(&dv);
                if a.abs() > 0.125 * PI && a.abs() < 0.7 * PI {
                    c.desired_direction = dv.rotated2d(0.125 * PI * a.signum());
                }
            }
            c.use_desired_look_at = true;
            if keep_body && matches!(self.genum(i), Velocity::Walk | Velocity::Dribble) && float_to_enum_velocity(c.desired_velocity_float) == Velocity::Dribble {
                c.desired_velocity_float = WALK_VELOCITY;
                c.desired_look_at = self.gpos(i) + dv * 10.0;
            } else {
                c.desired_look_at = self.gpos(i) + self.gmov(i) * 0.2 + c.desired_direction * 10.0;
            }
            q.push(c);
        }
    }

    /// _TrapCommand
    pub(crate) fn trap_command(&self, i: usize, s: &Situation, q: &mut PlayerCommandQueue, idle_turn: bool, knock_on: bool) {
        let team = self.players[i].team;
        if self.ball_mov().get_2d().length() < 2.0 {
            return;
        }
        if self.bp(200).distance(&self.gpos(i)) > BALL_DISTANCE_OPTIMIZE_THRESHOLD {
            return;
        }
        if self.gfm.retainer.is_some() {
            return;
        }
        let st = &self.gfm.pl[i];
        if !s.has_possession && (self.designated() == i || (self.designated_team(team) == i && st.ttb_opt_ms < 1000 && s.opp_ttb > 400 && !s.opp_team_has_possession && self.could_win_duel(i) >= 0.5)) {
            let mut c = cmd(FunctionType::Trap);
            c.use_desired_movement = true;
            c.desired_direction = st.input_dir;
            c.desired_velocity_float = st.input_vel;
            if self.gf_role(i) == GfRole::Gk && !self.is_human(i) {
                c.desired_direction = v3(-self.side(team), 0.0, 0.0);
                c.desired_velocity_float = IDLE_VELOCITY;
            }
            if float_to_enum_velocity(c.desired_velocity_float) == Velocity::Idle && idle_turn {
                c.desired_direction = v3(-self.side(team), 0.0, 0.0);
            }
            if knock_on {
                c.modifier |= 1;
            }
            c.use_desired_look_at = true;
            c.desired_look_at = self.gpos(i) + self.gmov(i) * 0.3 + c.desired_direction * 10.0;
            q.push(c);
        }
    }

    /// _InterfereCommand
    pub(crate) fn interfere_command(&self, i: usize, s: &Situation, q: &mut PlayerCommandQueue, by_any_means: bool) {
        if self.bp(200).distance(&self.gpos(i)) > BALL_DISTANCE_OPTIMIZE_THRESHOLD {
            return;
        }
        if self.gfm.retainer.is_some() {
            return;
        }
        if !s.team_has_best {
            if !by_any_means && self.could_win_duel(i) < 0.2 {
                return;
            }
            let st = &self.gfm.pl[i];
            let mut c = cmd(FunctionType::Interfere);
            c.use_desired_movement = true;
            c.strict_movement = if by_any_means { StrictMovement::False } else { StrictMovement::True };
            c.desired_direction = st.input_dir;
            c.desired_velocity_float = st.input_vel;
            q.push(c);
        }
    }

    /// WKick: fällt der Verteidiger auf die Ausholbewegung herein? Zufall (je 0,5 s fest);
    /// gute Verteidiger und höhere Schwierigkeit seltener, gute Dribbler öfter
    pub(crate) fn feint_bites(&self, i: usize, opp: usize) -> bool {
        let team = self.players[i].team;
        let calm = self.gstat(i, |st| st.defensivepositioning).clamp(0.0, 1.0);
        let skill = self.gstat(opp, |st| st.dribble).clamp(0.0, 1.0);
        let p = (1.0 - 0.35 * calm - 0.25 * self.difficulty_for(team) + 0.3 * (skill - 0.5)).clamp(0.15, 0.9);
        // splitmix64 über (Verteidiger, Angreifer, 0,5-s-Fenster, Spiel-Seed)
        let mut z = (i as u64) << 40 ^ (opp as u64) << 20 ^ (self.body.time_ms as u64 / 500) ^ self.cfg.seed.wrapping_mul(0x9E37_79B9);
        z = z.wrapping_add(0x9E37_79B9_7F4A_7C15);
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^= z >> 31;
        ((z % 1000) as f32 / 1000.0) < p
    }

    /// _SlidingCommand
    pub(crate) fn sliding_command(&self, i: usize, s: &Situation, q: &mut PlayerCommandQueue) {
        let team = self.players[i].team;
        if self.human_count(team) != 0 {
            return;
        }
        if self.gfm.retainer.is_some() {
            return;
        }
        if !self.rules.fouls && false {
            return;
        }
        if self.could_win_duel(i) < 0.7 {
            return;
        }
        // WKick: Ballführender holt zum Pass/Schuss aus (oder täuscht es an) → auch der direkte
        // Gegenspieler kann sich in den Ball werfen (Block), sonst nur die GF-Regel unten
        {
            let opp = s.opp_player;
            let windup = matches!(self.gft(opp), FunctionType::Shot | FunctionType::ShortPass | FunctionType::HighPass | FunctionType::LongPass) && self.touch_pending(opp);
            let ball = self.bp(0);
            let pp = self.gpos(i) + self.gmov(i) * 0.2;
            let bd = (pp - ball).length();
            if windup && self.players[opp].team != team && bd > 0.6 && bd < 3.0 && self.feint_bites(i, opp) {
                let mut c = cmd(FunctionType::Sliding);
                c.use_desired_movement = true;
                c.desired_direction = ((ball.get_2d() + self.gmov(opp) * 0.2) - pp).normalized_or(v3(-self.side(team), 0.0, 0.0));
                c.desired_velocity_float = SPRINT_VELOCITY;
                c.use_desired_look_at = true;
                c.desired_look_at = self.gpos(i) + self.gmov(i) * 0.1 + c.desired_direction * 10.0;
                q.push(c);
                return;
            }
        }
        if !s.team_has_best && s.possession_amount < 0.6 && self.designated() != i && s.opp_team_has_possession {
            let opp = s.opp_player;
            let ball = self.mi_ball(self.image_index(20), 200);
            let pp = self.gpos(i) + self.gmov(i) * 0.2;
            let bd = (pp - ball).length();
            // WKick: auch gegen eine Pass-Ausholbewegung blocken
            let windup = matches!(self.gft(opp), FunctionType::Shot | FunctionType::ShortPass | FunctionType::HighPass | FunctionType::LongPass) && self.touch_pending(opp);
            if (bd > 0.7 && bd < 1.6 && s.opp_ttb > 260) || (bd > 0.6 && bd < 1.8 && windup) {
                let mut c = cmd(FunctionType::Sliding);
                c.use_desired_movement = true;
                c.desired_direction = ((ball.get_2d() + self.gmov(opp) * 0.2) - pp).normalized_or(v3(-self.side(team), 0.0, 0.0));
                c.desired_velocity_float = SPRINT_VELOCITY;
                c.use_desired_look_at = true;
                c.desired_look_at = self.gpos(i) + self.gmov(i) * 0.1 + c.desired_direction * 10.0;
                q.push(c);
            }
        }
    }

    /// _MovementCommand
    pub(crate) fn movement_command_gf(&mut self, i: usize, s: &Situation, q: &mut PlayerCommandQueue, force_magnet: bool, extra_haste: bool) {
        let team = self.players[i].team;
        let side = self.side(team);
        let img = self.mimg(i);
        let st = self.gfm.pl[i].clone();
        let mut qin = st.input_dir;
        quantize_direction(&mut qin, 0.0);
        let mut c = cmd(FunctionType::Movement);
        c.use_desired_movement = true;
        c.use_desired_look_at = true;
        let manual_dir = qin;
        let manual_vel = st.input_vel;
        let dvf = 1.0 - normalized_clamp(st.input_vel.min(self.gfvel(i)), IDLE_DRIBBLE_SWITCH, SPRINT_VELOCITY).powf(0.5) * 0.3;
        let mut focus = self.mi_ball(img, 40).get_2d();
        focus += self.gdir(i) * 0.5;
        let to_focus = (focus - self.gpos(i)).normalized_or(manual_dir).angle2d_to(&manual_dir);
        let default_look = manual_dir.rotated2d(to_focus * dvf.powf(0.7));
        let mut auto_dir = manual_dir;
        let mut auto_vel = manual_vel;
        let mut auto_look = default_look;
        self.gfm.pl[i].desired_ttb_ms = 0;
        let mut auto_bias = 0.0;
        let own_half = normalized_clamp(st.input_dir.dot(&v3(side, 0.0, 0.0)), -1.0, 1.0);
        let des = self.designated();
        let des_team = self.designated_team(team);
        let ltb = self.player_last_touch_bias(i, 2000, None);
        let pa = s.possession_amount;
        if self.gfm.retainer == Some(i) {
            auto_bias = 0.0;
        } else if force_magnet || des == i || (ltb > 0.01 && pa > 0.5 && des_team == i) || (!s.opp_team_has_possession && pa > 0.5 && des_team == i) || (pa > 0.99 && des_team == i) || (s.has_best && des_team == i) {
            if s.has_best {
                let (t, d, v, la) = ball_control_movement(self, img, i, &qin, st.input_vel);
                self.gfm.pl[i].desired_ttb_ms = t;
                auto_dir = d;
                auto_vel = v;
                auto_look = (la - self.gpos(i)).normalized0();
                auto_bias = 1.0;
            } else {
                let haste = if extra_haste || force_magnet || pa < 1.1 { 1.0 } else { 0.0 };
                let (t, d, v, la) = to_ball_movement(self, img, i, &qin, st.input_vel, haste);
                self.gfm.pl[i].desired_ttb_ms = t;
                auto_dir = d;
                auto_vel = v;
                auto_look = (la - self.gpos(i)).normalized0();
                auto_bias = 1.0;
                if des != i {
                    let mut same = 1.0 - (auto_dir.angle2d_to(&manual_dir).abs() / PI).clamp(0.0, 1.0);
                    same = same * 0.5 + 0.5;
                    auto_bias = 0.0;
                    if ltb > 0.01 && self.gfm.pl[i].ttb_ms < 1700 {
                        auto_bias = ltb.powf(0.4) * same.powf(0.5);
                    }
                    if !s.opp_team_has_possession && self.is_human(i) {
                        let mut magnet = curve(same, 0.8).max(self.last_switch_bias(i).powf(0.5));
                        magnet *= 1.0 - own_half;
                        auto_bias = (((pa.max(0.5) - 0.5) * 2.0).powf(0.5) * magnet).clamp(auto_bias, 1.0);
                    }
                    if force_magnet {
                        auto_bias = 1.0;
                    }
                }
            }
        } else if self.players[des].team != team && des_team == i {
            let opp_im = self.mi_player(img, s.opp_player);
            let opp_pos = opp_im.position + opp_im.movement * 0.14 + opp_im.direction_vec * 0.6;
            let otg = (v3(ph_w() * side, 0.0, 0.0) - opp_pos).normalized0();
            if self.is_human(i) {
                auto_bias = self.last_switch_bias(i) * 0.3;
            }
            auto_bias *= 1.0 - own_half;
            if auto_bias > 0.0 {
                let pod = (opp_pos - self.gpos(i)).length();
                let mm = (1.0 - curve(normalized_clamp(pod, 0.0, 7.0), 0.7)).powf(1.2);
                let d_mm = opp_im.movement.normalized_or(st.input_dir);
                let v_mm = enum_to_float_velocity(opp_im.velocity);
                let l_mm = (self.mi_ball(img, 40).get_2d() - self.gpos(i)).normalized0();
                let hunt = opp_pos + otg * pod * 0.3;
                let hm = hunt - self.gpos(i);
                let d_h = hm.normalized_or(st.input_dir);
                let v_h = (hm.length() * DISTANCE_TO_VELOCITY_MULTIPLIER).clamp(IDLE_VELOCITY, SPRINT_VELOCITY);
                auto_dir = (d_mm * mm + d_h * (1.0 - mm)).normalized_or(st.input_dir);
                auto_vel = (v_mm * mm + v_h * (1.0 - mm)).clamp(IDLE_VELOCITY, SPRINT_VELOCITY);
                auto_look = (l_mm * mm + l_mm * (1.0 - mm)).normalized0();
            }
        }
        let am = auto_dir * auto_vel;
        let mm = manual_dir * manual_vel;
        let rm = mm * (1.0 - auto_bias) + am * auto_bias;
        c.desired_direction = rm.normalized_or(qin);
        c.desired_velocity_float = rm.length().clamp(IDLE_VELOCITY, SPRINT_VELOCITY);
        if c.desired_velocity_float < IDLE_DRIBBLE_SWITCH {
            c.desired_direction = auto_look;
        }
        c.desired_look_at = self.gpos(i) + auto_look * 10.0;
        q.push(c);
    }

    // ------------------------------------------------------------ Eliza

    /// ElizaController::GetLazyVelocity
    fn lazy_velocity(&self, i: usize, s: &Situation, desired: f32) -> f32 {
        let team = self.players[i].team;
        let mut adv = desired;
        if adv > SPRINT_VELOCITY {
            adv = SPRINT_VELOCITY + (adv - SPRINT_VELOCITY) * 0.1;
        }
        let fat = self.gfm.pl[i].fatigue_inv;
        let start = 20.0 * (fat * 0.8 + 0.2);
        let end = 65.0 * (fat * 0.5 + 0.5);
        let opp = self.gpos(self.designated_team(1 - team));
        let ad = (self.gpos(i) - opp).length();
        let tp = (s.fading - 0.5).clamp(0.0, 1.0);
        let ms = mind_set(self.gf_dyn_role(i));
        let by_role = ms + tp * (1.0 - ms * 2.0);
        let by_pos = normalized_clamp(ad, start, end);
        let lazy = by_pos * (0.5 + by_role * 0.5);
        let mut r = adv * (1.0 - lazy);
        if desired >= DRIBBLE_VELOCITY && r < DRIBBLE_VELOCITY {
            r = DRIBBLE_VELOCITY;
        }
        let mut breath = 1.0 - normalized_clamp(self.avg_velocity(i, 10.0), IDLE_VELOCITY, SPRINT_VELOCITY);
        let wr = self.gstat(i, |s| s.workrate);
        breath = breath.powf(0.8 - wr * 0.2);
        breath = (breath * 1.2).clamp(0.0, 1.0);
        breath = breath * lazy + (1.0 - lazy);
        r.min(SPRINT_VELOCITY * breath)
    }

    /// ElizaController::GetSupportPosition_ForceField
    fn support_position(&self, i: usize, img: usize, base: &Vector3, make_run: bool) -> Vector3 {
        let team = self.players[i].team;
        let side = self.side(team);
        let des = self.designated_team(team);
        let cur = self.gpos(i) + self.gmov(i) * 0.1;
        let main = self.gpos(des) + self.gmov(des) * 0.1;
        let mut field = vec![];
        let dms = mind_set(self.gf_dyn_role(i));
        let base_w = 0.7;
        let mut opp_w = 0.3;
        let mate_w = 0.4;
        let ball_w = 1.0;
        let run_w = 1.0;
        let flock_w = 0.45;
        let web = 0.75;
        match self.gf_dyn_role(i) {
            GfRole::Cb | GfRole::Lb | GfRole::Rb => opp_w *= 2.2,
            GfRole::Dm => opp_w *= 2.0,
            GfRole::Cm | GfRole::Lm | GfRole::Rm => opp_w *= 1.6,
            GfRole::Am => opp_w *= 1.2,
            _ => {}
        }
        let offside_x = offside_line(self, img, 1 - team, 240);
        {
            let mut o = *base;
            if self.gfm.tm[team as usize].forward_support == Some(i) {
                o.c[0] += -side * (0.3 + 0.7 * dms) * 12.0;
            } else {
                let mut amount = 22.0;
                let lane_y = -(sign_side(main.c[1]) as f32) * 8.0;
                amount *= curve(1.0 - normalized_clamp((lane_y - cur.c[1]).abs(), 0.0, 30.0), 1.0);
                o.c[0] += -side * dms.powf(1.5) * amount;
            }
            let mut s = ForceSpot::attract_const(o, base_w);
            s.power *= 0.3 + 0.7 * normalized_clamp((o - cur).length(), 0.0, 20.0);
            field.push(s);
        }
        if make_run {
            field.push(ForceSpot::attract_const(v3(-side * ph_w(), cur.c[1] * 0.5, 0.0), 2.0 * run_w));
        }
        // GF: mainManPos * 0.3 + currentPos + 0.7 (sic)
        let opps = closest_players(self, 1 - team, &(main * 0.3 + cur + v3(0.7, 0.7, 0.7)), false, 3, false);
        for o in opps {
            let im = self.mi_player(img, o);
            let op = im.position + im.movement * 0.1;
            let mut s = ForceSpot::var(op + (op - main).normalized0() * 2.0, true, opp_w, 5.0, 0.7);
            if make_run {
                s.scale = 2.0;
                s.power *= 0.5;
            }
            field.push(s);
        }
        if self.gfm.tm[team as usize].fading >= 1.02 {
            for p in closest_players(self, team, &cur, false, 6, false) {
                if p != i {
                    let im = self.mi_player(img, p);
                    field.push(ForceSpot::var(im.position + im.movement * 0.1, true, mate_w, 14.0 * web, 1.0));
                }
            }
        }
        if i != des && self.gfm.tm[team as usize].fading >= 1.06 {
            for t in [200, 350, 500, 650] {
                field.push(ForceSpot::var(self.mi_ball(img, t).get_2d(), true, ball_w, 2.0, 0.5));
            }
        }
        if i != des {
            field.push(ForceSpot::var(main, false, flock_w, 28.0 * web, 1.0));
            field.push(ForceSpot::var(main, true, flock_w, 16.0 * web, 1.0));
        }
        let mut p = cur + force_field_movement(&field, &cur, 7.0);
        let margin = 0.08;
        if p.c[0] * -side > (offside_x * -side) - margin {
            p.c[0] = offside_x - (margin * -side);
        }
        p.c[0] = p.c[0].clamp(-ph_w(), ph_w());
        p.c[1] = p.c[1].clamp(-ph_h(), ph_h());
        p
    }

    /// Default{Defense,Midfield,Offense}Strategy::RequestInput
    fn strategy_input(&self, i: usize, s: &Situation, img: usize, kind: u8) -> (Vector3, f32) {
        let team = self.players[i].team;
        let st_pos = self.adapted_formation_pos(i, false);
        let dyn_pos = self.adapted_formation_pos(i, true);
        let ad = normalized_clamp(self.gpos(i).distance(&self.gpos(self.designated())), 15.0, 20.0);
        let (spb_f, ab_lo, ab_hi, run_th, def_c) = match kind {
            0 => (1.0, 0.2, 0.9, 2.0, 1.9),
            1 => (0.9, 0.1, 0.7, 0.9, 1.5),
            _ => (0.8, 0.1, 0.6, 0.7, 1.3),
        };
        let spb = curve(spb_f * ad, 1.0);
        let mut desired = st_pos * spb + dyn_pos * (1.0 - spb);
        let attack = normalized_clamp(s.fading - 0.5, ab_lo, ab_hi);
        let mut make_run = false;
        if kind > 0 && attack > run_th {
            let t = &self.gfm.tm[team as usize];
            if t.end_run_ms > self.body.time_ms && t.run_player == Some(i) {
                make_run = true;
            }
        }
        let sup = self.support_position(i, img, &desired, make_run);
        desired = desired * (1.0 - attack) + sup * attack;
        let ms = mind_set(self.gf_dyn_role(i));
        self.add_defensive_component(i, &mut desired, (def_c - ms - s.fading).clamp(0.0, 1.0).powf(0.7), None);
        if kind < 2 {
            self.apply_offside_trap(team, &mut desired);
        }
        let dir = (desired - self.gpos(i)).normalized_or(self.gdir(i));
        let mut v = (desired - self.gpos(i)).length() * DISTANCE_TO_VELOCITY_MULTIPLIER;
        v = self.lazy_velocity(i, s, v);
        (dir, v.clamp(0.0, SPRINT_VELOCITY))
    }

    /// GoalieDefaultStrategy::CalculateIfBallIsBoundForGoal
    fn goalie_bound_for_goal(&mut self, i: usize, img: usize) {
        let team = self.players[i].team;
        let side = self.side(team);
        let st = &mut self.gfm.pl[i];
        st.goalie_bound = false;
        st.goalie_bound_y = 0.0;
        let panic = 1.02 + (1.0 - (self.gstat(i, |s| s.defensivepositioning) * 0.6 + self.gstat(i, |s| s.vision) * 0.4)) * 0.5;
        if self.mi_ball(img, 4000).c[0] * side > ph_w() && (self.gpos(i) - self.mi_ball(img, 250)).length() < 32.0 {
            let btg = Line(self.mi_ball(img, 0).get_2d(), self.mi_ball(img, 800).get_2d());
            let gl = Line(v3(ph_w() * side, -ph_h(), 0.0), v3(ph_w() * side, ph_h(), 0.0));
            let ip = btg.intersection(&gl).0.get_2d();
            if ip.c[1].abs() <= GOAL_HALF_W * panic {
                let st = &mut self.gfm.pl[i];
                st.goalie_bound_y = ip.c[1];
                st.goalie_bound = true;
            }
        }
    }

    /// GoalieDefaultStrategy::RequestInput
    fn goalie_input(&mut self, i: usize, s: &Situation, img: usize) -> (Vector3, f32) {
        let team = self.players[i].team;
        let side = self.side(team);
        let line_d = 10.0;
        let ball = self.mi_ball(img, (600.0 + self.gfm.pl[i].ttb_ms as f32 * 0.2) as i32).get_2d();
        let mut target = v3((ph_w() - line_d) * side, 0.0, 0.0);
        let goal = v3(ph_w() * side, 0.0, 0.0);
        let mut maxv = SPRINT_VELOCITY;
        let pos = self.gpos(i);
        if ball.c[0] * side > 0.0 {
            self.goalie_bound_for_goal(i, img);
            if !self.gfm.pl[i].goalie_bound {
                let p1 = v3(ph_w() * side, GOAL_HALF_W, 0.0) - ball;
                let p2 = v3(ph_w() * side, -GOAL_HALF_W, 0.0) - ball;
                let ang = p2.angle2d_to(&p1);
                let middle = p1.rotated2d(ang * 0.5).normalized_or(v3(side, 0.0, 0.0));
                let mut btg = Line(ball, ball + middle);
                let back = Line(v3((ph_w() - 0.7) * side, -ph_h(), 0.0), v3((ph_w() - 0.7) * side, ph_h(), 0.0));
                let mut inter = btg.intersection(&back).0.get_2d();
                inter.c[1] = inter.c[1].clamp(-GOAL_HALF_W, GOAL_HALF_W);
                btg.1 = inter;
                let mut away_off = 0.7;
                let mut away_bias = 0.3 * normalized_clamp(s.fading, 1.0, 1.5);
                if s.fading < 1.0 {
                    let opp = self.designated_team(1 - team);
                    let op = self.gpos(opp) + self.gmov(opp) * 0.32;
                    if !self.gfm.pl[opp].has_possession {
                        btg.0 = op * 0.6 + ball * 0.4;
                    } else {
                        btg.0 = op * 0.4 + ball * 0.6;
                    }
                    let shoot_t = 20.0;
                    let otg = (goal - op).length();
                    let ott = (otg - shoot_t * normalized_clamp(otg, 0.0, shoot_t * 2.0)).clamp(0.0, ph_w());
                    let sp = op + (goal - op).normalized0() * ott;
                    let mate = closest_player(self, team, &sp, false, Some(i), false);
                    let mut mtd = 99999.0;
                    if let Some(mt) = mate {
                        mtd = (sp - (self.gpos(mt) + self.gmov(mt) * 0.24)).length();
                    }
                    if mtd > ott + 1.0 {
                        away_bias = 1.0;
                        if let Some(h) = closest_player(self, 1 - team, &goal, false, Some(opp), false) {
                            let hp = self.gpos(h) + self.gmov(h) * 0.32;
                            let hst = 24.0;
                            let htg = (goal - hp).length();
                            let htt = (htg - hst * normalized_clamp(htg, 0.0, hst * 2.0)).clamp(0.0, ph_w());
                            let hsp = hp + (goal - hp).normalized0() * htt;
                            let mh = closest_player(self, team, &hsp, false, Some(i), false);
                            let mut mhd = 99999.0;
                            if let Some(mh) = mh {
                                mhd = (hsp - (self.gpos(mh) + self.gmov(mh) * 0.24)).length();
                            }
                            let mut sdd = 0.0;
                            if mhd > htt {
                                sdd = normalized_clamp(mhd - htt, 0.0, 2.0);
                            }
                            let mut ratio = 1.0 - normalized_clamp(htt / (ott + 0.0001), 1.0, 1.5);
                            ratio *= 0.7;
                            away_bias = (1.0 - sdd * ratio).clamp(0.0, 1.0);
                        }
                    }
                }
                if self.gfm.tm[team as usize].end_keeper_rush_ms > self.body.time_ms {
                    away_bias = 1.0;
                }
                let dist = (btg.length() - 0.5).max(0.0);
                away_off = (dist * away_bias).clamp(away_off, ph_w());
                target = btg.1 + (btg.0 - btg.1).normalized0() * away_off;
                let (dl, u) = btg.distance_to_point(&pos);
                if (target - goal).length() < (pos - goal).length() && dl < 1.0 && u > 0.0 {
                    maxv = WALK_VELOCITY;
                }
                target.c[0] = target.c[0].clamp(-ph_w() + 0.2, ph_w() - 0.2);
            } else {
                maxv = SPRINT_VELOCITY;
                let mut btg = Line(self.mi_ball(img, 10).get_2d(), Vector3::ZERO);
                let mut over = v3(ph_w() * side, self.gfm.pl[i].goalie_bound_y, 0.0);
                over += (btg.0 - over).normalized0() * 0.4;
                btg.1 = over;
                let (_, u) = btg.distance_to_point(&(pos + self.gmov(i) * 0.05));
                let (_, u1) = btg.distance_to_point(&self.mi_ball(img, 1010).get_2d());
                let mut run_to_goal = false;
                if u1 > 1e-4 {
                    let tt = u / u1;
                    let b = self.mi_ball(img, (10.0 + 1000.0 * tt) as i32);
                    if b.c[2] > 2.5 {
                        run_to_goal = true;
                    }
                }
                let u = u.clamp(0.0, 1.0);
                if run_to_goal {
                    target = over;
                } else {
                    target = btg.0 + (btg.1 - btg.0) * u;
                    target.c[2] = 0.0;
                    target.c[0] = target.c[0].clamp(-ph_w() + 0.2, ph_w() - 0.2);
                }
            }
        }
        let d = target - pos;
        let v = (d.length() * DISTANCE_TO_VELOCITY_MULTIPLIER).clamp(IDLE_VELOCITY, maxv);
        (d.normalized_or(self.gdir(i)), v)
    }

    /// ElizaController::_GetPassingOdds (Ziel)
    fn passing_odds_to(&self, i: usize, target: &Vector3, pt: FunctionType, opps: &[(Vector3, Vector3, GfRole)], bvm: f32) -> f32 {
        let scale = 1.0;
        let origin = self.gpos(i) + self.gmov(i) * 0.12;
        let line = Line(origin, *target);
        let mut danger = 0.0;
        for (p, m, _) in opps {
            let op = *p + *m * 0.2;
            let (od, u) = line.distance_to_point(&op);
            if (0.0..=1.2).contains(&u) && (pt != FunctionType::HighPass || u < 0.2 || u > 0.65) {
                let cu = u.clamp(0.0, 1.0);
                let inter = origin * (1.0 - cu) + *target * cu;
                let o_sec = (od + 1.0) / SPRINT_VELOCITY;
                let otb = inter - origin;
                let pen = if pt == FunctionType::HighPass && u > 0.5 { 2.5 } else { 0.0 };
                let mut b_sec = 0.7 + otb.length() * u * 0.03 + pen;
                b_sec *= 1.0 / bvm;
                danger += (b_sec - o_sec + scale * 0.5).clamp(0.0, scale);
            }
        }
        if pt == FunctionType::HighPass {
            danger += 0.4;
        }
        1.0 - normalized_clamp(danger, 0.0, scale)
    }
    /// ElizaController::_GetPassingOdds (Spieler)
    fn passing_odds(&self, i: usize, target: usize, pt: FunctionType, opps: &[(Vector3, Vector3, GfRole)]) -> f32 {
        let d0 = (self.gpos(target) - self.gpos(i)).length();
        if pt == FunctionType::HighPass && d0 < 10.0 {
            return 0.0;
        }
        let est = 0.7 + d0 * 0.03;
        let mut t = self.gpos(target) + self.gmov(target) * est.clamp(0.0, 0.5);
        if pt == FunctionType::LongPass {
            t += v3(-self.side(self.players[i].team) * d0 * 0.2, 0.0, 0.0);
        }
        self.passing_odds_to(i, &t, pt, opps, 1.0)
    }

    /// ElizaController::_AddPass
    fn add_pass(&self, i: usize, q: &mut PlayerCommandQueue, target: usize, pt: FunctionType) {
        let mut c = cmd(pt);
        c.use_desired_movement = false;
        c.use_desired_look_at = false;
        c.touch_info.forced_target_player = Some(target);
        c.touch_info.auto_direction_bias = 1.0;
        c.touch_info.auto_power_bias = 1.0;
        let (d, p, t) = get_pass(self, i, pt, &Vector3::ZERO, 0.0, 1.0, 1.0, Some(target));
        c.touch_info.desired_direction = d;
        c.touch_info.desired_power = p;
        c.touch_info.target_player = t;
        q.push(c);
    }

    /// ElizaController::_AddPanicPass
    fn add_panic_pass(&self, i: usize, q: &mut PlayerCommandQueue) {
        let team = self.players[i].team;
        let dv = self.gdir(i);
        let yside = sign_side(dv.c[1]) as f32;
        let mut away = ((dv * v3(0.8, 1.0, 0.0)).normalized0() + v3(-self.side(team) * 0.7, yside * 0.5, 0.0)).normalized0() + v3(0.0, 0.0, 0.3);
        away.normalize_or(dv);
        let mut c = cmd(FunctionType::HighPass);
        c.use_desired_movement = false;
        c.use_desired_look_at = false;
        c.touch_info.input_direction = away;
        c.touch_info.desired_direction = away;
        c.touch_info.input_power = 0.7;
        c.touch_info.desired_power = 0.7;
        q.push(c);
        c.desired_function_type = FunctionType::Shot;
        c.touch_info.input_power = 0.6;
        c.touch_info.desired_power = 0.6;
        q.push(c);
        c.desired_function_type = FunctionType::LongPass;
        c.touch_info.input_power = 0.8;
        c.touch_info.desired_power = 0.8;
        q.push(c);
    }

    /// ElizaController::GetOnTheBallCommands → Dribbelrichtung/-tempo
    fn on_the_ball_commands(&mut self, i: usize, s: &Situation, q: &mut PlayerCommandQueue) -> (Vector3, f32) {
        let team = self.players[i].team;
        let side = self.side(team);
        let img = self.mimg(i);
        let md = normalized_clamp((self.ball_mov() - self.gmov(i)).length(), 0.0, 10.0);
        let one_touch_hard = md - self.gstat(i, |s| s.shortpass) * md * 0.8;
        let opps = self.mi_team(img, 1 - team);
        let lpf = normalized_clamp(self.gfm.pl[i].possession_ms as f32, 0.0, 5000.0).powf(2.0);
        let ms = mind_set(self.gf_dyn_role(i));
        let (fsw, sw, fw) = (0.4, 0.3, 2.0 + ms * 6.0);
        let tw1 = fsw + sw + fw;
        let tit = 0.06 * (1.0 - ms);
        let tdw = 1.0 + ms.powf(2.0) * 10.0;
        let pw = 1.0;
        let pass_min = 0.2 * (1.0 - ms) - lpf * 0.1;
        let tw2 = tdw + pw;
        let pass_th = 0.1 - lpf * 0.05;
        let sit = self.gfm.pl[i].tactical;
        let tr = (sit.forward_space * fsw + sit.space * sw + sit.forward * fw) / tw1;
        let mut best_total = 0.0;
        let mut best: Option<(usize, f32, FunctionType)> = None;
        for m in self.active(team) {
            if m == i {
                continue;
            }
            let ms_ = self.gfm.pl[m].tactical;
            let mut mtr = (ms_.forward_space * fsw + ms_.space * sw + ms_.forward * fw) / tw1;
            if self.gf_role(m) == GfRole::Gk {
                mtr *= 0.7;
            }
            if mtr > tr + tit {
                let tdr = mtr - tr;
                let os = self.passing_odds(i, m, FunctionType::ShortPass, &opps);
                let ol = self.passing_odds(i, m, FunctionType::LongPass, &opps);
                let oh = self.passing_odds(i, m, FunctionType::HighPass, &opps);
                let (pr, pt) = if os >= ol && os >= oh {
                    (os, FunctionType::ShortPass)
                } else if ol >= oh {
                    (ol, FunctionType::LongPass)
                } else {
                    (oh, FunctionType::HighPass)
                };
                let total = (tdr * tdw + pr * pw - one_touch_hard) / tw2;
                if total > best_total && total > pass_th && pr > pass_min {
                    best_total = total;
                    best = Some((m, pr, pt));
                }
            }
        }
        if ms < 0.25 {
            let panic = 1.0 - ms * 2.0;
            let gc = 1.0 - normalized_clamp((self.gpos(i) - v3(ph_w() * side, 0.0, 0.0)).length(), 2.0, 16.0);
            if self.gf_dyn_role(i) != GfRole::Gk {
                if (best.is_none() || best.map(|b| b.1).unwrap_or(0.0) < panic * gc) && s.possession_amount < 0.9 + panic * gc * 0.8 {
                    self.add_panic_pass(i, q);
                }
            } else if s.possession_amount < 3.0 {
                self.add_panic_pass(i, q);
            }
        }
        if let Some((m, _, pt)) = best {
            self.add_pass(i, q, m, pt);
        }
        let goal_dist = normalized_clamp((v3(ph_w() * -side, 0.0, 0.0) - self.gpos(i)).length(), 0.0, 32.0);
        let mut ideal = 1.0 - normalized_clamp((v3((ph_w() - 7.0) * -side, 0.0, 0.0) - self.gpos(i)).length(), 0.0, 16.0);
        ideal = curve(ideal, 1.0);
        let (dribble_dir, dribble_vel) = best_dribble_movement(self, i, img);
        if ideal > 0.1 {
            let gx = (ph_w() + 1.0) * -side;
            let o1 = self.passing_odds_to(i, &v3(gx, -3.6, 0.0), FunctionType::Shot, &opps, 3.0);
            let o2 = self.passing_odds_to(i, &v3(gx, 0.0, 0.0), FunctionType::Shot, &opps, 3.0);
            let o3 = self.passing_odds_to(i, &v3(gx, 3.6, 0.0), FunctionType::Shot, &opps, 3.0);
            let mut odds = o2;
            let mut y = 0.0;
            if o1 > odds {
                odds = o1;
                y = -3.5;
            }
            if o3 > odds {
                odds = o3;
                y = 3.5;
            }
            odds = odds.powf(0.5);
            if odds + self.grand(0.0, 0.5) > 0.5 {
                let shot = self.gstat(i, |s| s.shot);
                let jitter = self.grand(-1.0 + shot, 1.0 - shot);
                let mut c = cmd(FunctionType::Shot);
                c.use_desired_movement = false;
                c.use_desired_look_at = false;
                c.desired_velocity_float = dribble_vel;
                let from = self.gpos(i) + self.gmov(i) * 0.2;
                let mut d = (v3(gx, y + jitter, 0.0) - from).normalized_or(v3(-side, 0.0, 0.0));
                d = (d * 0.7 + -self.gdir(i) * (self.gfvel(i) / SPRINT_VELOCITY) * 0.3).normalized();
                c.touch_info.desired_direction = d;
                c.touch_info.auto_direction_bias = 1.0;
                c.touch_info.desired_power = self.grand(0.7 * (0.6 + goal_dist * 0.4), 1.0 * (0.6 + goal_dist * 0.4));
                q.push(c);
            }
        }
        (dribble_dir, dribble_vel)
    }

    /// ElizaController::_AddCelebration
    fn add_celebration(&self, i: usize, q: &mut PlayerCommandQueue) {
        let team = self.players[i].team;
        let pos = self.gpos(i);
        let x_side = if self.bp(0).c[0] > 0.0 { 1.0 } else { -1.0 };
        let mut y_side = self.side(team);
        let ltp = self.gfm.tm[team as usize].last_touch_player;
        if let Some(l) = ltp {
            y_side = if self.gpos(l).c[1] > 0.0 { 1.0 } else { -1.0 };
        }
        let mut cele = v3(ph_w() * x_side, ph_h() * y_side, 0.0);
        let mut dir = (cele - pos).normalized_or(self.gdir(i));
        let mut vel = clamp_velocity((cele - pos).length() / 4.0);
        let mut look = pos + self.gdir(i) * 1000.0;
        let cele_type;
        let mut made = 1;
        if self.gfm.last_goal_team != Some(team) {
            cele_type = 2;
            vel = IDLE_VELOCITY;
        } else {
            cele_type = 1;
            if ltp == Some(i) {
                made = 2;
                vel = SPRINT_VELOCITY;
            } else if let Some(l) = ltp {
                let lp = self.gpos(l);
                if (lp - pos).length() < 20.0 {
                    cele = lp;
                    dir = ((lp * 0.5 + cele * 0.5) - pos).normalized_or(dir);
                    vel = clamp_velocity((lp - pos).length() / 2.0);
                } else {
                    vel = IDLE_VELOCITY;
                }
                look = pos + self.gdir(l) * 100.0;
            }
        }
        let since = self.body.time_ms - self.gfm.referee.buffer.stop_ms;
        if since > 2000 && since < 4000 {
            let mut c = cmd(FunctionType::Special);
            c.use_special_var1 = true;
            c.special_var1 = cele_type;
            c.use_special_var2 = true;
            c.special_var2 = made;
            q.push(c);
        }
        // WKick: nicht durch Mitspieler hindurch zum Torschützen
        let mv = self.steer_around(&self.players[i], glam::Vec2::new(dir.c[0], dir.c[1]) * vel);
        let d2 = if mv.length() > 0.01 { v3(mv.x, mv.y, 0.0).normalized() } else { dir };
        let mut c = cmd(FunctionType::Movement);
        c.use_desired_movement = true;
        c.desired_direction = d2;
        c.desired_velocity_float = vel;
        c.use_desired_look_at = true;
        c.desired_look_at = look;
        q.push(c);
    }

    /// ElizaController::RequestCommand
    pub(crate) fn eliza_request_command(&mut self, i: usize, q: &mut PlayerCommandQueue) {
        let team = self.players[i].team;
        let side = self.side(team);
        let img = self.mimg(i);
        {
            let st = &mut self.gfm.pl[i];
            st.last_switch_dur = 0;
            st.last_switch_ms = 0;
            st.desired_ttb_ms = 0;
        }
        if self.gfm.passive == Some(team) && self.gf_role(i) != GfRole::Gk {
            let mut c = cmd(FunctionType::Movement);
            c.use_desired_movement = true;
            c.desired_direction = self.gdir(i);
            c.desired_velocity_float = IDLE_VELOCITY;
            c.use_desired_look_at = true;
            c.desired_look_at = self.bp(0).get_2d();
            q.push(c);
            return;
        }
        // WKick: auf einen Trick hereingefallen → kurz in die angetäuschte Richtung ausweichen
        if let Some((until, dir)) = self.gfm.pl[i].bait {
            if self.body.time_ms < until && self.gfm.in_play {
                let mut c = cmd(FunctionType::Movement);
                c.use_desired_movement = true;
                c.desired_direction = if dir.length() > 0.1 { dir } else { self.gdir(i) };
                c.desired_velocity_float = if dir.length() > 0.1 { WALK_VELOCITY } else { IDLE_VELOCITY };
                c.use_desired_look_at = true;
                c.desired_look_at = self.bp(0).get_2d();
                q.push(c);
                return;
            }
            self.gfm.pl[i].bait = None;
        }
        let s = self.situation(i);
        let role = self.gf_role(i);
        // Rückpass: Torwart spielt wie ein Feldspieler mit dem Fuß (nimmt den Ball nicht auf)
        let backpass = role == GfRole::Gk && self.backpass_forbids(i);
        let gk_feet = backpass && self.designated() == i;
        let mut raw_dir = self.gdir(i);
        let mut raw_vel = IDLE_VELOCITY;
        let mut manual_dir = self.gdir(i);
        let mut manual_vel = IDLE_VELOCITY;
        let mut manual_movement = false;
        let mut extra_haste = false;
        let r = &self.gfm.referee;
        let foul_t = r.foul.foul_type;
        if !self.gfm.in_play && self.gfm.goal_scored {
            self.add_celebration(i, q);
            return;
        } else if !self.gfm.in_play && r.buffer.active && (foul_t == 2 || foul_t == 3) && r.buffer.stop_ms < self.body.time_ms - 1000 && r.buffer.prepare_ms > self.body.time_ms {
            let mut c = cmd(FunctionType::Movement);
            c.use_desired_movement = true;
            c.use_desired_look_at = true;
            c.desired_direction = self.gdir(i);
            c.desired_velocity_float = IDLE_VELOCITY;
            c.desired_look_at = self.official_pos(0);
            q.push(c);
            return;
        } else if !self.gfm.in_play {
            let dv = self.gdir(i);
            let mut c = cmd(FunctionType::Movement);
            c.use_desired_movement = true;
            c.desired_direction = (dv * 0.6 + (Vector3::ZERO - self.gpos(i)).normalized_or(dv) * 0.4).normalized_or(dv);
            let rnd = self.grand(0.0, 3.2);
            c.desired_velocity_float = clamp_velocity(self.gfvel(i) * 0.95 - rnd);
            c.use_desired_look_at = true;
            c.desired_look_at = self.gpos(i) + (self.bp(0).get_2d() - self.gpos(i)).normalized_or(c.desired_direction) * 10.0;
            q.push(c);
            return;
        } else if (self.gfm.in_set_piece && self.gfm.tm[team as usize].taker == Some(i)) || self.gfm.retainer == Some(i) {
            let sp = self.gfm.tm[team as usize].set_piece;
            let mut ac = cmd(FunctionType::ShortPass);
            ac.use_desired_movement = false;
            ac.use_desired_look_at = false;
            if sp == GameMode::Penalty && self.gfm.in_set_piece {
                ac.desired_function_type = FunctionType::Shot;
                let y = self.grand(-5.0, 5.0);
                ac.touch_info.desired_direction = (v3(-side * ph_w(), y, 0.0) - self.gpos(i)).normalized_or(v3(-side, 0.0, 0.0));
                ac.touch_info.desired_power = self.grand(0.4, 1.0);
                q.push(ac);
            } else {
                ac.touch_info.input_direction = self.gdir(i);
                ac.touch_info.input_power = 0.5;
                ac.touch_info.auto_direction_bias = 1.0;
                ac.touch_info.auto_power_bias = 1.0;
                let mut target = Vector3::ZERO;
                let mut do_cmd = true;
                let humans = self.human_count(team);
                if !self.gfm.in_set_piece && self.gfm.retainer == Some(i) {
                    ac.desired_function_type = FunctionType::HighPass;
                    let y = self.grand(-ph_h(), ph_h());
                    // wie im Original: Ziel auf der eigenen Grundlinie → nächster (freier) Verteidiger
                    target = v3(ph_w() * side, y, 0.0);
                    if let Some(tp) = closest_player(self, team, &target, false, Some(i), false) {
                        if let Some(co) = closest_player(self, 1 - team, &self.gpos(tp), false, None, false) {
                            if ((self.gpos(co) + self.gmov(co) * 0.1) - self.gpos(tp)).length() > 10.0 || self.gfm.pl[i].possession_ms > 4000 {
                                ac.touch_info.forced_target_player = Some(tp);
                            } else {
                                do_cmd = false;
                            }
                        }
                    }
                } else {
                    match sp {
                        GameMode::GoalKick => {
                            if self.grand(0.0, 1.0) > 0.4 && humans == 0 {
                                ac.desired_function_type = FunctionType::HighPass;
                                let y = self.grand(-ph_h(), ph_h());
                                target = v3((ph_w() * -side) * 0.2, y, 0.0);
                            } else {
                                let y = self.grand(-ph_h(), ph_h());
                                target = v3(self.gpos(i).c[0] * 0.9, y, 0.0);
                            }
                        }
                        GameMode::KickOff => {
                            target = self.gpos(i) + self.gdir(i) * 1.0;
                        }
                        GameMode::FreeKick => {
                            if self.grand(0.0, 1.0) > 0.5 {
                                ac.desired_function_type = FunctionType::HighPass;
                                let y = self.grand(-10.0, 10.0);
                                target = v3(ph_w() * -side, y, 0.0);
                            } else {
                                let y = self.grand(-10.0, 10.0);
                                target = self.gpos(i) + v3(-side * 10.0, y, 0.0);
                            }
                        }
                        GameMode::Corner => {
                            if self.grand(0.0, 1.0) > 0.3 {
                                ac.desired_function_type = FunctionType::HighPass;
                                let f = self.grand(0.0, 0.12);
                                let y = self.grand(-10.0, 10.0);
                                target = v3((ph_w() * -side) * (0.99 - f), y, 0.0);
                            } else {
                                target = v3((ph_w() * -side) * 0.8, self.gpos(i).c[1] * 0.8, 0.0);
                            }
                        }
                        GameMode::ThrowIn => {
                            target = self.gpos(i);
                        }
                        _ => {}
                    }
                }
                if do_cmd {
                    if ac.touch_info.forced_target_player.is_none() {
                        ac.touch_info.forced_target_player = closest_player(self, team, &target, false, Some(i), false);
                    }
                    let (d, p, t) = get_pass(self, i, ac.desired_function_type, &ac.touch_info.input_direction, ac.touch_info.input_power, 1.0, 1.0, ac.touch_info.forced_target_player);
                    ac.touch_info.desired_direction = d;
                    ac.touch_info.desired_power = p;
                    ac.touch_info.target_player = t;
                    q.push(ac);
                }
            }
            if self.gfm.retainer != Some(i) {
                let (_, d, v, la) = ball_control_movement(self, img, i, &self.gdir(i), WALK_VELOCITY);
                let mut c = cmd(FunctionType::Movement);
                c.use_desired_movement = true;
                c.use_desired_look_at = true;
                c.desired_direction = d;
                c.desired_velocity_float = v;
                c.desired_look_at = la;
                q.push(c);
            } else {
                let mut c = cmd(FunctionType::Movement);
                c.use_desired_movement = true;
                let dd = ac.touch_info.desired_direction;
                c.desired_direction = if dd.length() > 0.0 { dd.get_2d().normalized_or(self.gdir(i)) } else { (Vector3::ZERO - self.gpos(i)).normalized_or(self.gdir(i)) };
                c.desired_velocity_float = IDLE_VELOCITY;
                c.use_desired_look_at = true;
                c.desired_look_at = self.gpos(i) + c.desired_direction * 10.0;
                q.push(c);
            }
            return;
        } else if self.gfm.in_play && !self.gfm.in_set_piece && self.gfm.retainer != Some(i) && self.designated() != i && role != GfRole::Gk {
            let kind = match role {
                GfRole::Lb | GfRole::Cb | GfRole::Rb => 0,
                GfRole::Cf => 2,
                _ => 1,
            };
            let (d, v) = self.strategy_input(i, &s, img, kind);
            raw_dir = d;
            raw_vel = v;
        } else if self.gfm.in_play && !self.gfm.in_set_piece && self.designated() == i && (self.human_count(team) == 0 || !self.is_human(i)) && (role != GfRole::Gk || gk_feet) {
            if self.gfm.pl[i].ttb_ms < 1000 {
                let (d, v) = self.on_the_ball_commands(i, &s, q);
                raw_dir = d;
                raw_vel = v;
            }
            extra_haste = false;
        } else if self.gfm.in_play && !self.gfm.in_set_piece && role == GfRole::Gk && !gk_feet {
            self.goalie_bound_for_goal(i, img);
            let bound = self.gfm.pl[i].goalie_bound;
            if bound || self.designated() != i {
                manual_movement = true;
            }
            let (d, v) = self.goalie_input(i, &s, img);
            manual_dir = d;
            manual_vel = v;
            if (!s.has_unique || s.possession_amount < 3.4) && !backpass {
                let only_pickup = !bound && s.possession_amount > 1.3;
                self.keeper_deflect_command(i, q, only_pickup);
            }
            if self.gfm.pl[i].ttb_ms < 1000 && self.designated() == i {
                let (d, v) = self.on_the_ball_commands(i, &s, q);
                raw_dir = d;
                raw_vel = v;
            }
        }
        let mut force_magnet = false;
        let t = &self.gfm.tm[team as usize];
        if self.gfm.in_play && !self.gfm.in_set_piece && (t.end_pressure_ms > self.body.time_ms && t.pressure_player == Some(i)) && !s.team_has_best && self.designated() != i && role != GfRole::Gk {
            force_magnet = true;
        }
        {
            let st = &mut self.gfm.pl[i];
            st.input_dir = raw_dir;
            st.input_vel = raw_vel;
            st.last_desired_dir = if raw_dir.length() != 0.0 { raw_dir } else { Vector3::ZERO };
            st.last_desired_vel = raw_vel;
        }
        if self.gfm.pl[i].last_desired_dir.length() == 0.0 {
            self.gfm.pl[i].last_desired_dir = self.gdir(i);
        }
        if self.gfm.in_play && !self.gfm.in_set_piece {
            self.ball_control_command(i, &s, q, false, false, false, false);
            self.trap_command(i, &s, q, false, false);
            self.interfere_command(i, &s, q, false);
            self.sliding_command(i, &s, q);
        }
        if !manual_movement && self.gfm.in_play && !self.gfm.in_set_piece {
            let opp = self.designated_team(1 - team);
            if self.designated() != i {
                let ms = mind_set(self.gf_dyn_role(i));
                let mut hunt = 10.0 + (1.0 - ms) * 10.0;
                hunt *= 0.5 * self.gfm.pl[i].fatigue_inv + 0.5 * (1.0 - normalized_clamp(self.avg_velocity(i, 10.0), IDLE_VELOCITY, SPRINT_VELOCITY));
                hunt *= 0.3 + self.difficulty_for(team) * 0.7;
                if force_magnet {
                    let mut d = v3(side * ph_w(), 0.0, 0.0) - self.gpos(i);
                    d.normalize_or(self.gdir(i));
                    self.gfm.pl[i].input_dir = d;
                    self.gfm.pl[i].input_vel = IDLE_VELOCITY;
                } else if !s.team_has_best && self.gfm.pl[i].man_marking.is_none() && ((self.gpos(opp) + self.gmov(opp) * 0.12) - (self.gpos(i) + self.gmov(i) * 0.04)).length() < hunt {
                    if self.designated_team(team) == i && s.possession_amount > 0.8 {
                        force_magnet = true;
                        extra_haste = true;
                    }
                    let close = closest_players(self, team, &(self.gpos(opp) + self.gmov(opp) * 0.1), false, 2, false);
                    if close.contains(&i) {
                        let dp = self.defend_position(i, opp, 0.0);
                        if need_defending_movement(side, &self.gpos(i), &dp) {
                            let st = &mut self.gfm.pl[i];
                            let pos = self.players[i].pos;
                            let gp = v3(pos.x, pos.y, 0.0);
                            let gp = self.body.players.get(i).and_then(|h| h.as_ref()).map(|h| h.position()).unwrap_or(gp);
                            st.input_dir = (dp - gp).normalized_or(st.input_dir);
                            st.input_vel = ((dp - gp).length() * DISTANCE_TO_VELOCITY_MULTIPLIER).clamp(0.0, SPRINT_VELOCITY);
                            force_magnet = true;
                        }
                    }
                }
            }
            let iv = self.gfm.pl[i].input_vel;
            self.gfm.pl[i].input_vel = range_velocity(iv);
            self.movement_command_gf(i, &s, q, force_magnet, extra_haste);
        } else {
            let mut c = cmd(FunctionType::Movement);
            c.use_desired_movement = true;
            c.desired_direction = manual_dir;
            c.desired_velocity_float = manual_vel;
            c.use_desired_look_at = true;
            c.desired_look_at = self.gpos(i) + (self.mi_ball(img, 40).get_2d() - self.gpos(i)).normalized0() * 10.0;
            q.push(c);
        }
    }

    pub(crate) fn official_pos(&self, k: usize) -> Vector3 {
        match self.body.officials.get(k).and_then(|h| h.as_ref()) {
            Some(h) => h.position(),
            None => self.officials.get(k).map(|o| v3(o.pos.x, o.pos.y, 0.0)).unwrap_or(Vector3::ZERO),
        }
    }
}
