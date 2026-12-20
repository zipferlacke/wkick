//! `AIfunctions.cpp` 1:1
use super::*;

#[derive(Clone, Copy, Debug, Default)]
pub struct TimeNeeded {
    pub usual_ms: i32,
    pub optimistic_ms: i32,
}

/// ForceSpot
#[derive(Clone, Copy, Debug)]
pub struct ForceSpot {
    pub origin: Vector3,
    pub repel: bool,
    pub constant: bool,
    pub power: f32,
    pub scale: f32,
    pub exp: f32,
}

impl ForceSpot {
    pub fn attract_const(origin: Vector3, power: f32) -> Self {
        ForceSpot { origin, repel: false, constant: true, power, scale: 1.0, exp: 1.0 }
    }
    pub fn var(origin: Vector3, repel: bool, power: f32, scale: f32, exp: f32) -> Self {
        ForceSpot { origin, repel, constant: false, power, scale, exp }
    }
}

/// AI_GetForceFieldMovement
pub fn force_field_movement(field: &[ForceSpot], cur: &Vector3, damping: f32) -> Vector3 {
    let mut cum = Vector3::ZERO;
    let mut cum_f = 0.0;
    for s in field {
        let dist = (s.origin - *cur).length();
        let intensity = if s.constant {
            1.0
        } else {
            let mut i = (1.0 - dist / s.scale).clamp(0.0, 1.0);
            if s.exp != 1.0 {
                i = i.powf(s.exp);
            }
            i
        };
        if intensity > 0.0 {
            let mut rel = (s.origin - *cur).normalized0();
            if s.repel {
                rel = -rel;
            } else if dist < damping {
                rel = rel * (dist / damping);
            }
            let f = s.power * intensity;
            cum += rel * f;
            cum_f += f;
        }
    }
    if cum_f == 0.0 {
        Vector3::ZERO
    } else {
        (cum / cum_f) * SPRINT_VELOCITY
    }
}

/// AI_GetAdaptedFormationPosition
#[allow(clippy::too_many_arguments)]
pub fn adapted_formation_position(
    m: &Match,
    i: usize,
    back_x: f32,
    front_x: f32,
    low_y: f32,
    high_y: f32,
    x_focus: f32,
    x_focus_strength: f32,
    y_focus: f32,
    y_focus_strength: f32,
    micro_focus: Vector3,
    micro_focus_strength: f32,
    midfield_focus: f32,
    midfield_focus_strength: f32,
    dynamic: bool,
) -> Vector3 {
    let team = m.players[i].team;
    let side = m.side(team);
    let mut position = if dynamic { m.gf_dyn_entry(i).0 } else { m.entry_of(i).0 };
    if midfield_focus_strength > 0.0 {
        let mpf = midfield_focus * 2.0 - 1.0;
        let mut stretch = (1.0 - (position.c[0] * 1.2).abs()).clamp(0.0, 1.0);
        stretch = curve(stretch, 1.0);
        stretch *= midfield_focus_strength;
        position.c[0] = position.c[0] * (1.0 - stretch) + mpf * stretch;
    }
    let x_len = front_x - back_x;
    position.c[0] = back_x + (position.c[0] * 0.5 + 0.5) * x_len;
    let y_len = high_y - low_y;
    position.c[1] = low_y + (position.c[1] * -side * 0.5 + 0.5) * y_len;
    let pure = position;
    if x_focus_strength > 0.0 {
        let mut bias = 1.0 - ((x_focus - position.c[0]).abs() / (back_x - front_x).abs()).clamp(0.0, 1.0);
        bias = -(bias * PI).cos() * 0.5 + 0.5;
        bias = bias.powf(0.8);
        bias *= x_focus_strength;
        position.c[0] = position.c[0] * (1.0 - bias) + x_focus * bias;
    }
    if y_focus_strength > 0.0 {
        let distance = ((y_focus - position.c[1]).abs() / (high_y - low_y).abs()).clamp(0.0, 1.0);
        let mut bias = 1.0 - distance;
        bias *= 0.2 + 0.8 * y_focus.abs() / ph_h();
        bias *= y_focus_strength;
        position.c[1] = position.c[1] * (1.0 - bias) + y_focus * bias;
    }
    if micro_focus_strength > 0.0 {
        let hy_infl = 0.2;
        let hy_pos = 0.4;
        let dist = ((micro_focus - pure) * v3(1.0, 1.0 - hy_infl, 0.0)).length() / 50.0;
        if dist < 1.0 {
            let mut b = 1.0 * (1.0 - dist);
            b = curve(b, 0.3);
            let (peak_loc, peak_w, peak_h) = (0.15, 0.25, 0.1);
            b += (1.0 - normalized_clamp((dist - peak_loc).abs(), 0.0, peak_w)) * peak_h;
            b = b.clamp(0.0, 1.0);
            b *= micro_focus_strength;
            let mfp = micro_focus * v3(1.0, 1.0 - hy_pos, 1.0) + position * v3(0.0, hy_pos, 0.0);
            position = position * (1.0 - b) + mfp * b;
        }
    }
    position
}

/// AI_CalculateFreeSpace
pub fn calculate_free_space(m: &Match, img: usize, team: u8, focus: &Vector3, safe: f32, future_sec: f32) -> f32 {
    let mut cur = 0.0;
    for (mut pos, mov, role) in m.mi_team(img, 1 - team) {
        if role != GfRole::Gk {
            pos = pos + mov * 0.2;
            let mut to = (*focus - pos).normalized0() * SPRINT_VELOCITY * (future_sec - 0.2).clamp(0.0, 1000.0);
            if to.length() > (*focus - pos).length() {
                to = *focus - pos;
            }
            pos += to;
            cur += 1.0 - (pos - *focus).length().clamp(0.0, safe) / safe;
        }
    }
    1.0 - normalized_clamp(cur, 0.0, 2.5)
}

/// AI_GetOffsideLine (Linie der Mannschaft `team`)
pub fn offside_line(m: &Match, img: usize, team: u8, future_ms: i32) -> f32 {
    let side = m.side(team);
    let mut imgs = m.mi_team(img, team);
    if imgs.is_empty() {
        return 0.0;
    }
    let mut dud = 0;
    for k in 0..imgs.len() {
        imgs[k].0.c[0] += imgs[k].1.c[0] * future_ms as f32 * 0.001;
        if imgs[k].0.c[0] * side > imgs[dud].0.c[0] * side {
            dud = k;
        }
    }
    let mut deepest = Vector3::ZERO;
    for (k, p) in imgs.iter().enumerate() {
        if p.0.c[0] * side > deepest.c[0] * side && k != dud {
            deepest = p.0;
        }
    }
    let mut line = deepest.c[0];
    let b = m.mi_ball(img, 0);
    if b.c[0] * side > line * side {
        line = b.c[0];
    }
    if line * side < 0.0 {
        line = 0.0;
    }
    line.clamp(-ph_w(), ph_w())
}

/// AI_GetBestDribbleMovement
pub fn best_dribble_movement(m: &Match, i: usize, img: usize) -> (Vector3, f32) {
    let team = m.players[i].team;
    let my_pos = m.gpos(i);
    let my_mov = m.gmov(i);
    let tac = &m.gfm.tm[team as usize].tactics;
    let offense = 0.7 + tac.dribble_offensiveness * 0.05 + mind_set(m.gf_dyn_role(i)) * 0.05;
    let power_mult = 1.0;
    let future = 0.25;
    let side = m.side(team);
    let opps = closest_players(m, 1 - team, &my_pos, false, 5, false);
    let near_backline = normalized_clamp(my_pos.c[0].abs() / ph_w(), 0.0, 1.0);
    let mut center_inv = 1.0 - near_backline.powf(2.0);
    center_inv *= 0.5;
    let opp_goal = v3(-side * ph_w(), my_pos.c[1] * (1.0 - tac.dribble_centermagnet) * center_inv, 0.0);
    let mut field = vec![];
    for o in opps {
        let im = m.mi_player(img, o);
        field.push(ForceSpot::var(im.position + im.movement * future, true, 2.0 * power_mult, 10.0, 1.0));
    }
    field.push(ForceSpot::var(v3(my_pos.c[0], (ph_h() + 5.0) * sign_side(my_pos.c[1]) as f32, 0.0), true, 4.0 * power_mult, 20.0, 0.7));
    field.push(ForceSpot::var(v3((ph_w() + 5.0) * sign_side(my_pos.c[0]) as f32, my_pos.c[1], 0.0), true, 4.0 * power_mult, 20.0, 0.7));
    field.push(ForceSpot::attract_const(opp_goal, offense * power_mult));
    let ffm = force_field_movement(&field, &(my_pos + my_mov * future), 1.0);
    let dir = ffm.normalized_or(m.gdir(i));
    let vel = range_velocity((ffm.length() * DISTANCE_TO_VELOCITY_MULTIPLIER).clamp(IDLE_VELOCITY, SPRINT_VELOCITY));
    (dir, vel)
}

/// AI_GetTimeNeededForDistance_ms
pub fn time_needed_for_distance_ms(player_pos: &Vector3, player_mov: &Vector3, target: &Vector3, max_vel: f32, precise: bool, max_time_ms: i32) -> TimeNeeded {
    let mut r = TimeNeeded::default();
    let optimize = if precise { 48.0 } else { 16.0 };
    let initial = (*player_pos - *target).length();
    let default_ms = ((*target - (*player_pos + *player_mov * 0.2)).length() / (max_vel * 0.75) * 1000.0).round() as i32;
    if initial > optimize {
        r.usual_ms = default_ms;
        r.optimistic_ms = r.usual_ms - 200;
        return r;
    }
    let mut cur = *player_pos;
    let mut cur_mov;
    let ffo = 0.1;
    if player_mov.length() > IDLE_DRIBBLE_SWITCH {
        cur += player_mov.normalized() * ffo;
        cur += *player_mov * 0.01;
    } else {
        cur += (*target - *player_pos).normalized0() * ffo;
    }
    let mut t = 0i32;
    let step = 10i32;
    let change = 700i32;
    let mut r_usual = 0.28f32;
    let mut r_opt = 0.9f32;
    let res_r_usual;
    let mut found_opt = false;
    let amv = max_vel * 0.94;
    loop {
        let bias = (t as f32 / change as f32).clamp(0.0, 1.0);
        if bias >= 1.0 {
            let rem = ((*target - cur).length() - r_usual).clamp(0.0, 100000.0);
            r.usual_ms = t + ((rem / amv) * 1000.0) as i32;
            res_r_usual = r_usual + rem;
            if !found_opt {
                let rem_o = ((*target - cur).length() - r_opt).clamp(0.0, 100000.0);
                r.optimistic_ms = t + ((rem_o / amv) * 1000.0) as i32;
            }
            break;
        } else {
            cur_mov = v3(player_mov.c[0] * (1.0 - bias), player_mov.c[1] * (1.0 - bias), 0.0);
            cur.c[0] += cur_mov.c[0] * step as f32 * 0.001;
            cur.c[1] += cur_mov.c[1] * step as f32 * 0.001;
            r_usual += amv * bias * step as f32 * 0.001;
            r_opt += amv * bias * step as f32 * 0.001;
            let td = (*target - cur).squared_length();
            if (td < r_opt * r_opt || (max_time_ms != -1 && t > max_time_ms)) && !found_opt {
                r.optimistic_ms = t;
                found_opt = true;
            }
            if td < r_usual * r_usual || (max_time_ms != -1 && t > max_time_ms) {
                res_r_usual = r_usual;
                r.usual_ms = t;
                break;
            }
        }
        t += step;
    }
    if max_time_ms != -1 && t > max_time_ms {
        r.usual_ms = default_ms.max((t + 100) * 2);
        if !found_opt {
            r.optimistic_ms = r.usual_ms;
        }
        return r;
    }
    if r.usual_ms == 0 {
        r.usual_ms = (((*target - *player_pos).length() / res_r_usual).clamp(0.0, 1.0) * 10.0).round() as i32;
        r.optimistic_ms = r.usual_ms;
    }
    r
}

/// GetFrontOfFootOffsetRel (Länge)
fn ffo_length(vel: f32) -> f32 {
    crate::gf::humanoid::get_front_of_foot_offset_rel(vel, 0.0, 0.0).length()
}

/// AI_GetToBallMovement → (Zeit, Richtung, Tempo, Blickpunkt)
pub fn to_ball_movement(m: &Match, img: usize, i: usize, desired_dir: &Vector3, desired_vel: f32, haste: f32) -> (i32, Vector3, f32, Vector3) {
    let pos = m.gpos(i);
    let mut movement_w = 1.0;
    let mut time_w = 0.0;
    let mut perp_w = 0.1;
    let prev_target_w = 0.0;
    let ball_line = Line(m.mi_ball(img, 0).get_2d(), m.mi_ball(img, 1000).get_2d());
    let (_, u) = ball_line.distance_to_point(&pos);
    let shortest = ball_line.0 + (ball_line.1 - ball_line.0) * u;
    let bsd = (m.mi_ball(img, 0).get_2d() - m.mi_ball(img, 1000).get_2d()).normalized_or(*desired_dir);
    let to_ball_space = bsd.angle2d();
    let mut adbs = desired_dir.rotated2d(-to_ball_space);
    let mut a = adbs.angle2d();
    a /= PI * 2.0;
    a = (a * 16.0).round();
    a /= 16.0;
    a *= PI * 2.0;
    adbs = (adbs * 0.0 + v3(1.0, 0.0, 0.0).rotated2d(a)).normalized_or(adbs);
    let add = adbs.rotated2d(to_ball_space);
    let desired_mov = add * desired_vel;
    if haste > 0.0 {
        movement_w = 0.0;
        time_w = 1.0;
        perp_w = 0.0;
    }
    #[derive(Clone, Copy)]
    struct Choice {
        rating: f32,
        time_needed: i32,
        time: i32,
    }
    let mut best = Choice { rating: -10000.0, time: -10, time_needed: -10 };
    let st = &m.gfm.pl[i];
    let mut start = st.ttb_ms.clamp(40, BALL_PREDICTION_SIZE_MS - 10);
    let bpr = m.mi_ball(img, start);
    if bpr.c[0].abs() > ph_w() - 0.2 || bpr.c[1].abs() > ph_h() - 0.2 {
        start = 80;
    }
    let prev_desired = st.desired_ttb_ms;
    let ttb = st.ttb_ms;
    let _ffo = ffo_length(desired_vel * 0.2 + m.gfvel(i) * 0.8);
    let bmr = (m.mi_ball(img, ttb + 10) - m.mi_ball(img, ttb)).get_2d() * 100.0;
    let bdr = bmr.normalized_or(add);
    let mut tstep = 1;
    let maxv = m.gmax_vel(i);
    let mut t = start;
    while t < BALL_PREDICTION_SIZE_MS {
        let mut forced = false;
        let mut target = m.mi_ball(img, t);
        if target.c[0].abs() > ph_w() - 0.2 || target.c[1].abs() > ph_h() - 0.2 {
            forced = true;
        }
        if !forced && target.c[2] >= 1.0 {
            t += 10 * tstep;
            continue;
        }
        target = target.get_2d();
        let tn = time_needed_for_distance_ms(&pos, &m.gmov(i), &target, maxv, true, t);
        let tn_ms = tn.usual_ms;
        tstep = ((((tn_ms - t) as f32 * 0.05).round() as i32) - 5).max(1).min(10);
        if tn_ms <= t {
            let dot = (target - pos).normalized0().dot(&bdr);
            let jit = (ttb as f32 / t as f32).clamp(0.0, 1.0);
            if jit < 0.35 {
                forced = true;
            }
            if dot > 0.0 {
                forced = true;
            }
            let td = (target - pos).length();
            let tv = (td * DISTANCE_TO_VELOCITY_MULTIPLIER).clamp(IDLE_VELOCITY, SPRINT_VELOCITY);
            let tm = (target - pos).normalized0() * tv;
            let mut mr = 1.0 - normalized_clamp((desired_mov - tm).length(), 0.0, SPRINT_VELOCITY);
            let dr = 1.0 - normalized_clamp(add.angle2d_to(&tm.normalized_or(add)).abs(), 0.0, 0.5 * PI);
            mr = mr * 0.4 + dr * 0.6;
            let tr = 1.0 - normalized_clamp(t as f32, 0.0, 5000.0);
            let pr = 1.0 - normalized_clamp((shortest - target).length(), 0.0, 2.0 * SPRINT_VELOCITY);
            let mut ptr = 0.0;
            if prev_desired >= ttb {
                ptr = 1.0 - (prev_desired - ttb).abs() as f32 / 500.0;
            }
            let rating = mr * movement_w + tr * time_w + pr * perp_w + ptr * prev_target_w;
            if rating > best.rating || (forced && best.time == -10) {
                best = Choice { rating, time: t, time_needed: tn_ms };
            }
        }
        if forced {
            if best.time == -10 {
                best.time = t;
                best.time_needed = t;
            }
            break;
        }
        t += 10 * tstep;
    }
    if best.time == -10 {
        best.time = BALL_PREDICTION_SIZE_MS - 10;
        best.time_needed = BALL_PREDICTION_SIZE_MS - 10;
    }
    let target = m.mi_ball(img, best.time).get_2d();
    let best_dir = (target - pos).normalized_or(m.gdir(i));
    let mut best_vel = ((best.time_needed as f32 / best.time as f32) * maxv).clamp(IDLE_VELOCITY, SPRINT_VELOCITY);
    if best.time > 250 {
        best_vel = best_vel * 0.97 + m.gfvel(i) * 0.03;
    }
    let look_ball = (m.mi_ball(img, 20).get_2d() - pos).normalized_or(add);
    let look_dir = best_dir;
    let look_desired = if best.time < 100 {
        add
    } else if float_to_enum_velocity(best_vel) != Velocity::Idle {
        add.clamped2d(&look_ball, &look_dir)
    } else {
        add
    };
    let look_at = pos + look_ball.rotated2d(look_desired.angle2d_to(&look_ball).clamp(-0.25 * PI, 0.25 * PI)) * 10.0;
    (best.time, best_dir, best_vel, look_at)
}

/// AI_GetBallControlMovement → (Zeit, Richtung, Tempo, Blickpunkt)
pub fn ball_control_movement(m: &Match, img: usize, i: usize, _desired_dir: &Vector3, desired_vel: f32) -> (i32, Vector3, f32, Vector3) {
    let pos = m.gpos(i);
    let desired_t = 250 + DEFAULT_TOUCH_OFFSET_MS;
    let to_ball = m.mi_ball(img, desired_t).get_2d() - pos;
    let dist = to_ball.length();
    let mut auto_bias = 1.0;
    if dist < 0.4 {
        auto_bias = normalized_clamp(dist, 0.2, 0.4).powf(0.5);
    }
    let dv = m.gdir(i);
    let auto_dir = to_ball.normalized_or(dv);
    let manual = dv;
    let mut best_dir = auto_dir * auto_bias + manual * (1.0 - auto_bias);
    best_dir.normalize_or(dv);
    let look = best_dir;
    let mut v = dist * DISTANCE_TO_VELOCITY_MULTIPLIER;
    if v >= DRIBBLE_VELOCITY {
        v = desired_vel.clamp(v, v + 8.0);
        if range_velocity(v) < v {
            v = v * 0.9 + range_velocity(v) * 0.1;
        }
        if range_velocity(v) > v {
            v = v * 0.1 + range_velocity(v) * 0.9;
        }
    }
    (m.gfm.pl[i].ttb_ms, best_dir, v, pos + look * 10.0)
}

/// AI_HasPossession
pub fn has_possession(m: &Match, i: usize) -> bool {
    let pos = m.gpos(i);
    let mov = m.gmov(i);
    let b0 = m.bp(0);
    if (pos - b0).length() > 5.0 {
        return false;
    }
    if b0.c[2].abs() > 0.5 {
        return false;
    }
    let center = pos + mov * 0.05 + m.gdir(i) * 0.1;
    let dist_ok = (b0.get_2d() - center).length() <= 1.0;
    let bm = (m.bp(10) - b0) * 100.0;
    let mov_ok = (bm - mov).length() <= 6.0;
    dist_ok && mov_ok
}

/// AI_GetClosestPlayer
pub fn closest_player(m: &Match, team: u8, pos: &Vector3, only_ai: bool, except: Option<usize>, only_selectable: bool) -> Option<usize> {
    let mut best = None;
    let mut bd = 10000.0;
    for p in m.active(team) {
        if Some(p) == except {
            continue;
        }
        let d = (m.gpos(p) - *pos).length();
        if d < bd && (!only_ai || !m.is_human(p)) && (!only_selectable || m.selectable(p)) {
            bd = d;
            best = Some(p);
        }
    }
    best
}

/// AI_GetClosestPlayers
pub fn closest_players(m: &Match, team: u8, pos: &Vector3, only_ai: bool, n: usize, only_selectable: bool) -> Vec<usize> {
    let mut v: Vec<(f32, usize)> = m
        .active(team)
        .into_iter()
        .filter(|&p| (!only_ai || !m.is_human(p)) && (!only_selectable || m.selectable(p)))
        .map(|p| ((m.gpos(p) - *pos).length(), p))
        .collect();
    v.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
    v.into_iter().take(n).map(|x| x.1).collect()
}

/// AI_GetBestSwitchTargetPlayer
pub fn best_switch_target(m: &Match, team: u8) -> Option<usize> {
    let des = m.designated();
    let action = m.gpos(des) * 0.5 + m.bp(100).get_2d() * 0.5;
    let side = m.side(team);
    let mut defense = (action * v3(1.0, 0.8, 0.0)) + v3(side * 4.0, 0.0, 0.0);
    let offense = (action * v3(1.0, 0.8, 0.0)) + v3(-side * 8.0, 0.0, 0.0);
    defense = defense * 0.8 + m.gpos(m.designated_team(team)) * 0.2;
    let t = &m.gfm.tm[team as usize];
    let mut ob = t.fading - 0.5;
    ob = ob * 0.2 + (t.possession_amount - 0.5).clamp(0.0, 1.0) * 0.8;
    ob = ((ob - 0.5) * 2.0 + 0.5).clamp(0.0, 1.0);
    ob = ob.powf(1.5).clamp(0.0, 1.0);
    let res = defense * (1.0 - ob) + offense * ob;
    let mut tp = closest_players(m, team, &res, true, 8, false);
    tp.retain(|&p| m.gf_role(p) != GfRole::Gk);
    if tp.is_empty() {
        return None;
    }
    let mut best = 0;
    if m.players[des].team != team {
        let goal = v3(side * ph_w(), 0.0, 0.0);
        let og = (goal - (m.gpos(des) + m.gmov(des) * 0.5)).length();
        for (k, &p) in tp.iter().enumerate() {
            let mg = (goal - (m.gpos(p) + m.gmov(p) * 0.5)).length();
            if mg < og + 1.0 + (og * 0.1).clamp(0.0, 3.0) {
                best = k;
                break;
            }
        }
    }
    Some(tp[best])
}

/// AI_GetAutoPass
pub fn auto_pass(pass_type: FunctionType, v: &Vector3) -> (Vector3, f32) {
    let mut height = 0.11;
    let mut power_factor = 1.8;
    let mut dist_exp = 1.4;
    if pass_type == FunctionType::HighPass {
        height = 0.45 - normalized_clamp(v.length(), 0.0, 60.0) * 0.15;
        power_factor = 1.15;
        dist_exp = 1.4;
    }
    let dir = (v.normalized0() + v3(0.0, 0.0, height)).normalized0();
    let power = normalized_clamp(v.length(), 0.0, 60.0).powf(dist_exp) * power_factor;
    (dir, power)
}

/// AI_GetPass → (Richtung, Kraft, Zielspieler)
#[allow(clippy::too_many_arguments)]
pub fn get_pass(m: &Match, i: usize, pass_type: FunctionType, input_dir: &Vector3, input_power: f32, auto_dir_bias: f32, auto_power_bias: f32, forced: Option<usize>) -> (Vector3, f32, Option<usize>) {
    let mut full_auto_dir = false;
    let mut full_auto_pow = false;
    if m.is_human(i) {
        // GF: ExternalControllerActive → volle Automatik; WKick: Passhilfe des Geräts entscheidet
        let lvl = m.controllers.iter().find(|c| c.active == Some(i)).map(|c| c.assist).unwrap_or(1);
        full_auto_dir = lvl >= 2;
        full_auto_pow = lvl >= 2;
    }
    let mut adb = auto_dir_bias;
    let mut apb = auto_power_bias;
    let team = m.players[i].team;
    let mut ppos = m.gpos(i) + m.gmov(i).normalized0() * 0.2;
    if m.touch_anim(i) {
        ppos = m.touch_pos(i).get_2d();
    }
    let manual_target = ppos + *input_dir * (input_power * 60.0).clamp(1.0, 100.0);
    let mates = m.active(team);
    if mates.len() < 2 {
        let (d, p) = auto_pass(pass_type, &(m.gdir(i) * 10.0));
        return (d, p.max(0.3), Some(i));
    }
    let mut best_target = i;
    let mut auto_target;
    if let Some(f) = forced {
        best_target = f;
        let mut dur = 0.3 + (m.gpos(f) - ppos).length() * 0.05;
        dur = dur.clamp(0.0, 1.0).powf(0.7) * 0.7;
        auto_target = m.gpos(f) + m.gmov(f) * dur;
    } else {
        let mut best_r = 10000.0;
        auto_target = ppos;
        for &p in &mates {
            if p == i {
                continue;
            }
            let mut dur = 0.3 + (m.gpos(p) - ppos).length() * 0.05;
            dur = dur.clamp(0.0, 1.0).powf(0.7) * 0.7;
            let tp = m.gpos(p) + m.gmov(p) * dur;
            let dr = normalized_clamp((tp - manual_target).length(), 0.0, 70.0).powf(0.8) * 0.8;
            let ar = ((tp - ppos).normalized0().angle2d_to(input_dir) / PI).abs();
            if dr + ar < best_r {
                best_r = dr + ar;
                best_target = p;
                auto_target = tp;
            }
        }
    }
    let mut atr = auto_target - ppos;
    let mut mtr = manual_target - ppos;
    if forced.is_some() || (full_auto_dir && full_auto_pow) {
        adb = 1.0;
        apb = 1.0;
    } else {
        let df = 1.0 - ((atr - mtr).length() / 50.0).clamp(0.0, 1.0).powf(1.5);
        let prox = (1.0 - normalized_clamp((ppos - auto_target).length(), 0.0, 12.0)).powf(0.5);
        if full_auto_dir {
            adb = 1.0;
        } else {
            adb *= df;
            adb = adb.powf(1.0 - prox * 0.9);
        }
        if full_auto_pow {
            apb = 1.0;
        } else {
            apb *= df;
            apb = (apb * (1.0 + prox)).clamp(0.0, 1.0);
        }
    }
    if pass_type == FunctionType::LongPass {
        let td = atr.length() * adb + mtr.length() * (1.0 - adb);
        let off = v3(-m.side(team) * td * 0.2, 0.0, 0.0);
        atr += off;
        mtr += off;
    }
    let mut rel = (atr.normalized0() * adb + mtr.normalized0() * (1.0 - adb)).normalized_or(manual_target);
    rel = rel * (atr.length() * apb + mtr.length() * (1.0 - apb));
    let (d, p) = auto_pass(pass_type, &rel);
    (d, p, Some(best_target))
}

/// AI_GetShotDirection
pub fn shot_direction(m: &Match, i: usize, input_dir: &Vector3, auto_bias: f32) -> Vector3 {
    let team = m.players[i].team;
    let side = m.side(team);
    let mut goal = v3(side * -ph_w(), 0.0, 0.0);
    let from = m.gpos(i) + m.gmov(i) * 0.12;
    let to_goal = (goal - from).normalized0();
    let rel = to_goal.angle2d_to(input_dir);
    let mut sf = ((rel / PI) / 0.5).clamp(-1.0, 1.0);
    sf = sf.abs().powf(0.7) * sign_side(sf) as f32;
    goal.c[1] = sf * GOAL_HALF_W * 0.9 * side;
    let auto = (goal - from).normalized0();
    (*input_dir * (1.0 - auto_bias) + auto * auto_bias).normalized_or(*input_dir)
}

impl Match {
    /// FormationEntry.controllable (Torwart nur, wenn er den Ball hat).
    /// WKick: der Torwart ist auch wählbar, wenn es am eigenen Tor brennt (Wechsel-Taste).
    pub fn selectable(&self, p: usize) -> bool {
        let t = self.players[p].team;
        self.gf_role(p) != GfRole::Gk || self.gfm.retainer == Some(p) || self.keeper_danger(t) || (t < 2 && self.gfm.tm[t as usize].backpass)
    }

    /// WKick: Ball (jetzt oder in 0,5 s) im Umkreis von 30 m ums eigene Tor
    pub fn keeper_danger(&self, team: u8) -> bool {
        let goal = v3(self.side(team) * ph_w(), 0.0, 0.0);
        self.bp(0).get_2d().distance(&goal) < 30.0 || self.bp(500).get_2d().distance(&goal) < 30.0
    }

    /// Torwart der Mannschaft (aktiv auf dem Platz)
    pub fn keeper_of(&self, team: u8) -> Option<usize> {
        (0..self.players.len()).find(|&p| self.players[p].team == team && self.is_active(p) && self.gf_role(p) == GfRole::Gk)
    }
}
