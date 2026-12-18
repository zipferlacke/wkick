//! 1:1-Übersetzung von GF `onthepitch/player/humanoid/animcollection.{hpp,cpp}`:
//! alle Bewegungen laden (Vorlagen → automatisch erzeugte Übergänge, jede Datei auch gespiegelt),
//! Schwierigkeit, Ballkontakt-Körperteil, Quadranten, grobe Vorauswahl (CrudeSelection).

use super::animation::*;
use super::defines::*;
use super::math::*;

#[derive(Clone, Copy, Debug)]
pub struct Quadrant {
    pub id: i32,
    pub position: Vector3,
    pub velocity: Velocity,
    pub angle: f32,
}

#[derive(Clone, Debug, Default)]
pub struct CrudeSelectionQuery {
    pub by_function_type: bool,
    pub function_type: FunctionType,
    pub by_foot: bool,
    pub foot: Option<Foot>,
    pub heed_forced_foot: bool,
    pub strong_foot: Option<Foot>,
    pub by_side: bool,
    pub look_at_vec_rel: Vector3,
    pub allow_last_ditch_anims: bool,
    pub by_incoming_velocity: bool,
    pub incoming_velocity_strict: bool,
    pub incoming_velocity_no_dribble_to_idle: bool,
    pub incoming_velocity_no_dribble_to_sprint: bool,
    pub incoming_velocity_force_linearity: bool,
    pub incoming_velocity: Velocity,
    pub by_outgoing_velocity: bool,
    pub outgoing_velocity: Velocity,
    pub by_pickup_ball: bool,
    pub pickup_ball: bool,
    pub by_incoming_body_direction: bool,
    pub incoming_body_direction: Vector3,
    pub incoming_body_direction_strict: bool,
    pub incoming_body_direction_force_linearity: bool,
    pub by_incoming_ball_direction: bool,
    pub incoming_ball_direction: Vector3,
    pub by_outgoing_ball_direction: bool,
    pub outgoing_ball_direction: Vector3,
    pub by_trip_type: bool,
    pub trip_type: i32,
    pub properties: VariableCache,
}

pub type DataSet = Vec<usize>;

pub struct AnimCollection {
    pub animations: Vec<Animation>,
    /// Match::animPositionCache: Position des Wurzelknotens je Bild (z = 0)
    pub position_cache: Vec<Vec<Vector3>>,
    pub quadrants: Vec<Quadrant>,
    max_incoming_ball_direction_deviation: f32,
    max_outgoing_ball_direction_deviation: f32,
}

/// Geometrie-Name je Knoten (player.object) – für „touch_bodypart“
fn geometry_name(p: BodyPart) -> &'static str {
    use BodyPart::*;
    match p {
        Body => "pelvis",
        Middle => "trunk",
        Neck => "head",
        LeftShoulder => "left_upperarm",
        LeftElbow => "left_lowerarm",
        RightShoulder => "right_upperarm",
        RightElbow => "right_lowerarm",
        LeftThigh => "left_upperleg",
        LeftKnee => "left_lowerleg",
        LeftAnkle => "left_foot",
        RightThigh => "right_upperleg",
        RightKnee => "right_lowerleg",
        RightAnkle => "right_foot",
        Player => "",
    }
}

fn get_angle(direction_id: u32) -> f32 {
    match direction_id {
        0 => 0.0,
        1 => 0.25 * PI,
        2 => -0.25 * PI,
        3 => 0.50 * PI,
        4 => -0.50 * PI,
        5 => 0.75 * PI,
        6 => -0.75 * PI,
        7 => 0.99 * PI,
        8 => -0.99 * PI,
        _ => 0.0,
    }
}

/// C++ int_to_str(float): Abschneiden Richtung 0
fn i2s(v: f32) -> String {
    format!("{}", v as i32)
}

fn generate_auto_anims(templates: &[Animation]) -> Vec<Animation> {
    let lean_amount = 0.001f32;
    let frame_count = 25i32;
    let margin = 0.01f32;
    let mut out = vec![];
    for anim1 in templates {
        for anim2 in templates {
            for direction in 0..9 {
                let angle = get_angle(direction);
                let in_v1 = anim1.incoming_velocity();
                let out_v2 = anim2.outgoing_velocity();
                let in_ba1 = anim1.incoming_body_angle();
                let out_ba2 = anim2.outgoing_body_angle();
                let mut legal = true;
                let in_id = velocity_id(float_to_enum_velocity(in_v1), false);
                let out_id = velocity_id(float_to_enum_velocity(out_v2), false);
                let avg_velo_factor = normalized_clamp((in_id + out_id) as f32, 0.0, 6.0);
                if out_id - in_id > 1 {
                    legal = false;
                }
                let dot = v3(0.0, -1.0, 0.0).dot(&v3(0.0, -1.0, 0.0).rotated2d(angle));
                let dd = (out_id as f32 * dot - in_id as f32).round() as i32;
                if dd < -3 {
                    legal = false;
                }
                if in_id == 3 && out_id == 1 && (out_ba2.abs() > 0.25 * PI + margin || angle.abs() > 0.25 * PI + margin) {
                    legal = false;
                }
                if in_id > 0 && out_id > 0 && angle.abs() > 0.50 * PI + margin {
                    legal = false;
                }
                if in_id + out_id > 5 && angle.abs() > 0.25 * PI + margin {
                    legal = false;
                }
                if in_id + out_id > 4 && angle.abs() > 0.25 * PI + margin {
                    legal = false;
                }
                let body_delta = modulate_into_range(-PI, PI, out_ba2 - in_ba1);
                if (angle + body_delta).abs() > 1.0 * PI + margin {
                    legal = false;
                }
                let anim_speed_factor = 1.0f32;
                if !legal {
                    continue;
                }
                let mut gen = anim1.clone();
                gen.name = format!(
                    "autogen [v{} b{}] => [v{} b{} a{}]",
                    in_id,
                    i2s(in_ba1 / PI * 180.0),
                    out_id,
                    i2s(out_ba2 / PI * 180.0),
                    i2s(angle / PI * 180.0)
                );
                gen.set_variable("priority", "1");
                for n in 0..anim1.node_anims.len() {
                    gen.node_anims[n].anim.d.clear();
                    let a_t1 = &anim1.node_anims[n].anim;
                    let a_t2 = &anim2.node_anims[n].anim;
                    let mut cumulative = Vector3::ZERO;
                    let mut prev_frame = 0;
                    let outgoing_movement = anim2.outgoing_movement().rotated2d(angle);
                    let mut movement_change_mps = (outgoing_movement - anim1.incoming_movement()) * (100.0 / frame_count as f32);
                    let mut key_frames: Vec<i32> = vec![];
                    key_frames.extend(a_t1.d.iter().map(|(f, _)| *f));
                    key_frames.extend(a_t2.d.iter().map(|(f, _)| *f));
                    if n == 0 {
                        key_frames.push(1);
                        key_frames.push(23);
                        let mut i = 2;
                        while i < frame_count - 2 {
                            key_frames.push(i);
                            i += 4;
                        }
                    }
                    key_frames.sort();
                    key_frames.dedup();
                    let node_name = anim1.node_anims[n].node;
                    for frame in key_frames {
                        let target_frame = frame as f32 * (1.0 / anim_speed_factor);
                        let (o1, p1) = anim1.interpolated(a_t1, frame);
                        let (o2, p2) = anim2.interpolated(a_t2, frame);
                        let orig_bias = clamp(frame as f32 - 1.0, 0.0, frame_count as f32 - 3.0) / (frame_count as f32 - 3.0);
                        let mut bias = orig_bias;
                        bias = bias.powf(1.0 * (0.3 + 0.4 * avg_velo_factor + 0.3 * normalized_clamp(movement_change_mps.length(), 0.0, 20.0)));
                        bias = curve(bias, 0.7);
                        let mut orientation = o1.slerped(bias, &o2);
                        if n == 1 {
                            let aq = Quaternion::from_angle_axis(angle * (bias * 0.7 + orig_bias * 0.3).powf(1.0), &v3(0.0, 0.0, 1.0));
                            orientation = aq * orientation;
                            movement_change_mps *= 0.5 + 0.5 * ((anim1.incoming_movement() * (1.0 - bias) + outgoing_movement * bias).length() / SPRINT_VELOCITY);
                            let lq = Quaternion::from_angle_axis(
                                movement_change_mps.length() * lean_amount * (0.5 + 0.5 * (orig_bias * PI).sin()),
                                &v3(0.0, 1.0, 0.0).rotated2d(movement_change_mps.normalized0().angle2d()),
                            );
                            orientation = lq * orientation;
                        }
                        let mut height = 0.0f32;
                        if n == 0 {
                            cumulative += anim1.incoming_movement() * ((frame - prev_frame) as f32 * 0.01) * (1.0 - bias)
                                + outgoing_movement * ((frame - prev_frame) as f32 * 0.01) * bias;
                            height = p1.c[2] * (1.0 - bias) + p2.c[2] * bias;
                        }
                        gen.set_key_frame(node_name, target_frame.floor() as i32, orientation, cumulative * (1.0 / anim_speed_factor) + v3(0.0, 0.0, height));
                        prev_frame = frame;
                    }
                }
                gen.update_cache();
                out.push(gen);
            }
        }
    }
    out
}

/// Bewegungsdateien: (Pfad wie in GF, z. B. „media/animations/movement/idle/000_accel.anim“, Inhalt)
pub struct AnimSource {
    pub path: String,
    pub text: String,
}

impl AnimCollection {
    pub fn new() -> Self {
        let mut quadrants = vec![Quadrant { id: 0, velocity: Velocity::Idle, angle: 0.0, position: Vector3::ZERO }];
        let mut id = 1;
        for velocity_id in 1..4 {
            let velocity = match velocity_id {
                1 => Velocity::Dribble,
                2 => Velocity::Walk,
                _ => Velocity::Sprint,
            };
            for angle_id in 0..11 {
                let angle = match angle_id {
                    0 => PI / 180.0 * 0.0,
                    1 => PI / 180.0 * 20.0,
                    2 => PI / 180.0 * 45.0,
                    3 => PI / 180.0 * 90.0,
                    4 => PI / 180.0 * 135.0,
                    5 => PI / 180.0 * 179.0,
                    6 => PI / 180.0 * -20.0,
                    7 => PI / 180.0 * -45.0,
                    8 => PI / 180.0 * -90.0,
                    9 => PI / 180.0 * -135.0,
                    // angleID 10: radian bleibt unbelegt → 0
                    _ => 0.0,
                };
                quadrants.push(Quadrant {
                    id,
                    velocity,
                    angle,
                    position: v3(0.0, -1.0, 0.0).rotated2d(angle) * enum_to_float_velocity(velocity),
                });
                id += 1;
            }
        }
        AnimCollection {
            animations: vec![],
            position_cache: vec![],
            quadrants,
            max_incoming_ball_direction_deviation: 0.25 * PI,
            max_outgoing_ball_direction_deviation: 0.25 * PI,
        }
    }

    /// AnimCollection::Load + Positions-Cache aus Match::Match
    pub fn load(sources: &[AnimSource]) -> Self {
        let mut c = AnimCollection::new();
        let mut skel = Skeleton::player_object();
        let mut sorted: Vec<&AnimSource> = sources.iter().collect();
        sorted.sort_by(|a, b| a.path.as_bytes().cmp(b.path.as_bytes()));
        // Vorlagen
        let templates: Vec<Animation> = sorted
            .iter()
            .filter(|s| s.path.starts_with("media/animations/templates/"))
            .map(|s| Animation::load(&s.path, &s.text, false))
            .collect();
        let auto = generate_auto_anims(&templates);
        for a in auto {
            let mut m = a.clone();
            m.football = Some(FootballExtension::default());
            m.mirror();
            c.prepare_anim(m, &mut skel);
            let mut o = a;
            o.football = Some(FootballExtension::default());
            c.prepare_anim(o, &mut skel);
        }
        let omit_luxury = true;
        for s in &sorted {
            if (omit_luxury && s.path.contains("luxury")) || s.path.contains("templates") {
                continue;
            }
            for mirror in 0..2 {
                let mut a = Animation::load(&s.path, &s.text, true);
                if mirror == 1 {
                    a.mirror();
                }
                c.prepare_anim(a, &mut skel);
            }
        }
        // Positions-Cache
        for a in &c.animations {
            let mut ps = Vec::with_capacity(a.frame_count() as usize);
            for f in 0..a.frame_count() {
                let (_, mut p, _) = a.get_key_frame(BodyPart::Player, f).unwrap_or((QUATERNION_IDENTITY, Vector3::ZERO, false));
                p.c[2] = 0.0;
                ps.push(p);
            }
            c.position_cache.push(ps);
        }
        c
    }

    pub fn anim(&self, i: usize) -> &Animation {
        &self.animations[i]
    }
    pub fn quadrant(&self, id: i32) -> &Quadrant {
        &self.quadrants[id as usize]
    }
    pub fn find(&self, name: &str) -> Option<usize> {
        self.animations.iter().position(|a| a.name == name)
    }

    fn check_function_type(t: DefString, q: FunctionType) -> bool {
        use DefString as D;
        use FunctionType as F;
        match q {
            F::Movement => t == D::Movement,
            F::BallControl => t == D::BallControl,
            F::Trap => t == D::Trap,
            F::ShortPass => t == D::ShortPass,
            F::LongPass => t == D::LongPass,
            F::HighPass => t == D::HighPass,
            F::Shot => t == D::Shot,
            F::Deflect => t == D::Deflect,
            F::Catch => t == D::Catch,
            F::Interfere => t == D::Interfere,
            F::Trip => t == D::Trip,
            F::Sliding => t == D::Sliding,
            F::Special => t == D::Special,
            _ => false,
        }
    }

    pub fn crude_selection(&self, data: &mut DataSet, q: &CrudeSelectionQuery) {
        let margin = 0.06 * PI;
        for (i, a) in self.animations.iter().enumerate() {
            // WKick: Tricks werden nur gezielt gewählt (Humanoid::select_trick)
            if !a.trick().is_empty() {
                continue;
            }
            let at = a.anim_type;
            if q.by_function_type && !Self::check_function_type(at, q.function_type) {
                continue;
            }
            if q.by_incoming_velocity {
                let aiv = float_to_enum_velocity(a.incoming_velocity());
                let qv = q.incoming_velocity;
                if !q.incoming_velocity_strict {
                    use Velocity::*;
                    if q.incoming_velocity_no_dribble_to_idle && aiv == Idle && qv == Dribble {
                        continue;
                    }
                    if (aiv == Idle && qv == Walk)
                        || (aiv == Idle && qv == Sprint)
                        || (aiv == Dribble && qv == Idle)
                        || (aiv == Walk && qv == Idle)
                        || (aiv == Sprint && qv == Idle)
                    {
                        continue;
                    }
                    if q.incoming_velocity_no_dribble_to_sprint && aiv == Sprint && qv == Dribble {
                        continue;
                    }
                    if q.incoming_velocity_force_linearity {
                        let mut ai = range_velocity(a.incoming_velocity());
                        let mut ao = range_velocity(a.outgoing_velocity());
                        let mut qf = enum_to_float_velocity(qv);
                        if float_to_enum_velocity(ai) == Dribble {
                            ai = WALK_VELOCITY;
                        }
                        if float_to_enum_velocity(ao) == Dribble {
                            ao = WALK_VELOCITY;
                        }
                        if float_to_enum_velocity(qf) == Dribble {
                            qf = WALK_VELOCITY;
                        }
                        if ai > qf.max(ao) || ai < qf.min(ao) {
                            continue;
                        }
                    }
                } else if aiv != qv {
                    continue;
                }
            }
            if q.by_outgoing_velocity && float_to_enum_velocity(a.outgoing_velocity()) != q.outgoing_velocity {
                continue;
            }
            if q.by_side {
                let aid = a.incoming_body_direction();
                let aod = a.outgoing_direction().rotated2d(a.outgoing_body_angle());
                let turn = aod.angle2d_to(&aid);
                let fenced = q.look_at_vec_rel.rotated2d(PI);
                if turn.abs() > 0.06 * PI {
                    let anim_side_left = turn > 0.0;
                    let a_in_fence = fenced.angle2d_to(&aid);
                    let q_in_fence = fenced.angle2d_to(&q.incoming_body_direction);
                    let fence_out = aod.angle2d_to(&fenced);
                    let a_in_fence_left = a_in_fence > 0.0;
                    let q_in_fence_left = q_in_fence > 0.0;
                    let fence_out_left = fence_out > 0.0;
                    if a_in_fence_left == anim_side_left && fence_out_left == anim_side_left && (a_in_fence + fence_out).abs() < PI {
                        continue;
                    }
                    // GF addiert hier versehentlich die Seiten-Aufzählung (0/1) statt des Winkels
                    let q_side_val = if q_in_fence_left { 0.0 } else { 1.0 };
                    if q_in_fence_left == anim_side_left && fence_out_left == anim_side_left && (q_side_val + fence_out).abs() < PI {
                        continue;
                    }
                }
            }
            if q.by_pickup_ball {
                let ret = a.variable("outgoing_retain_state");
                if (ret.is_empty() && q.pickup_ball) || (!ret.is_empty() && !q.pickup_ball) {
                    continue;
                }
            }
            if !q.allow_last_ditch_anims && a.vars.lastditch() {
                continue;
            }
            if q.by_incoming_body_direction && !(q.by_incoming_velocity && q.incoming_velocity == Velocity::Idle) {
                if float_to_enum_velocity(a.incoming_velocity()) != Velocity::Idle {
                    let ibd = a.incoming_body_direction();
                    if fix_angle_c(a.incoming_body_direction().angle2d()).abs() > fix_angle_c(q.incoming_body_direction.angle2d()).abs() + margin {
                        continue;
                    }
                    let obd = v3(0.0, -1.0, 0.0).rotated2d(a.outgoing_body_angle() + a.outgoing_angle());
                    if q.incoming_body_direction_strict {
                        if ibd.angle2d_to(&q.incoming_body_direction).abs() > margin {
                            continue;
                        }
                    } else if ibd.angle2d_to(&q.incoming_body_direction).abs() > 0.5 * PI + margin {
                        continue;
                    }
                    if q.incoming_body_direction_force_linearity {
                        let s1 = ibd.angle2d_to(&obd);
                        let s2 = ibd.angle2d_to(&q.incoming_body_direction);
                        if (s1 > margin && s2 > margin) || (s1 < -margin && s2 < -margin) {
                            continue;
                        }
                        if s1.abs() + s2.abs() > PI + margin {
                            continue;
                        }
                    }
                } else if q.incoming_body_direction_strict {
                    if v3(0.0, -1.0, 0.0).angle2d_to(&q.incoming_body_direction).abs() > margin {
                        continue;
                    }
                } else if v3(0.0, -1.0, 0.0).angle2d_to(&q.incoming_body_direction).abs() > 0.25 * PI + margin {
                    continue;
                }
            }
            if q.by_incoming_ball_direction {
                let mut abd = vector_from_string(a.variable("incomingballdirection"));
                if abd.length() != 0.0 && q.incoming_ball_direction.length() != 0.0 {
                    abd.c[2] *= 0.4;
                    abd.normalize();
                    let mut aibd = q.incoming_ball_direction;
                    aibd.c[2] *= 0.4;
                    aibd.normalize();
                    let ang = aibd.angle2d_to(&abd).abs();
                    let mut maxd = (atof(a.variable("incomingballdirection_maxdeviation")) * PI).abs();
                    if maxd == 0.0 {
                        maxd = self.max_incoming_ball_direction_deviation;
                        if at == DefString::Deflect {
                            maxd = 0.4 * PI;
                        }
                    }
                    if ang > maxd {
                        continue;
                    }
                }
            }
            if q.by_outgoing_ball_direction {
                let mut abd = vector_from_string(a.variable("balldirection"));
                abd.normalize_or(Vector3::ZERO);
                let ang = q.outgoing_ball_direction.get_2d().normalized_or(abd).angle2d_to(&abd).abs();
                let mut maxd = (atof(a.variable("outgoingballdirection_maxdeviation")) * PI).abs();
                if maxd == 0.0 {
                    maxd = self.max_outgoing_ball_direction_deviation;
                }
                if ang > maxd {
                    continue;
                }
            }
            if q.properties.incoming_special_state() != a.vars.incoming_special_state() {
                continue;
            }
            if (q.function_type == FunctionType::Deflect
                || (!q.properties.incoming_retain_state().is_empty()) != (!a.vars.incoming_retain_state().is_empty()))
                && q.properties.incoming_retain_state() != a.vars.incoming_retain_state()
            {
                continue;
            }
            if q.properties.specialvar1() != a.vars.specialvar1() {
                continue;
            }
            if q.properties.specialvar2() != a.vars.specialvar2() {
                continue;
            }
            if q.by_trip_type && (atof(a.variable("triptype")) as f64).round() as i32 != q.trip_type {
                continue;
            }
            if q.heed_forced_foot {
                let ff = a.variable("forcedfoot");
                let which = if ff == "strong" {
                    1
                } else if ff == "weak" {
                    2
                } else {
                    0
                };
                if which != 0 {
                    let tf = a.variable("touchfoot");
                    let mut af = if tf == "left" { Foot::Left } else { Foot::Right };
                    if a.current_foot == Foot::Left {
                        af = if af == Foot::Left { Foot::Right } else { Foot::Left };
                    }
                    let strong = q.strong_foot.unwrap_or(Foot::Right);
                    if which == 1 && strong != af {
                        continue;
                    }
                    if which == 2 && strong == af {
                        continue;
                    }
                }
            }
            data.push(i);
        }
    }

    pub fn quadrant_id(&self, movement: &Vector3) -> i32 {
        let adapted = movement.normalized0() * range_velocity(movement.length());
        let mut qid = 0;
        let mut shortest = 100000.0f32;
        for q in &self.quadrants {
            let d = adapted.distance(&q.position);
            if d < shortest {
                shortest = d;
                qid = q.id;
            }
        }
        qid
    }

    fn add_extra_touches(anim: &mut Animation, skel: &mut Skeleton) -> i32 {
        let first = anim.football.as_ref().and_then(|f| f.first_touch());
        if let Some((ball_pos, touch_frame)) = first {
            let mut offs = empty_offsets();
            anim.apply(skel, touch_frame, 0, false, 1.0, Vector3::ZERO, 0.0, &mut offs, None, 10, false);
            // Körperteile in player.object-Reihenfolge (Tiefensuche)
            let mut closest = JOINT_ORDER[0];
            let mut cd = 100.0f32;
            for &p in JOINT_ORDER.iter() {
                let d = (ball_pos - skel.derived_position(p)).length();
                if d < cd {
                    cd = d;
                    closest = p;
                }
            }
            anim.set_variable("touch_bodypart", geometry_name(closest));
            return touch_frame;
        }
        -1
    }

    fn calculate_anim_difficulty(a: &Animation) -> (f32, f32) {
        let is_touch = a.football.as_ref().and_then(|f| f.first_touch()).is_some();
        let body_dir = clamp((a.incoming_body_direction().angle2d_to(&a.outgoing_body_direction()) / PI).abs(), 0.0, 1.0);
        let direction = clamp((v3(0.0, -1.0, 0.0).angle2d_to(&a.outgoing_direction()) / PI).abs(), 0.0, 1.0);
        let velo_change = clamp((a.incoming_velocity() - a.outgoing_velocity()).abs() / SPRINT_VELOCITY, 0.0, 1.0);
        let accel = clamp((a.outgoing_velocity() - a.incoming_velocity()) / SPRINT_VELOCITY, 0.0, 1.0);
        let velo = (velo_change as f64 * 0.5 + accel as f64 * 0.5) as f32;
        let avg = clamp(((a.incoming_velocity() + a.outgoing_velocity()) as f64 / (SPRINT_VELOCITY as f64 * 2.0)) as f32, 0.0, 1.0);
        let movement = clamp((a.incoming_movement() - a.outgoing_movement()).length() / SPRINT_VELOCITY, 0.0, 1.0) * avg.powf(2.0);
        let (wb, wd, wv, wm) = (0.5f32, 1.0f32, 1.0f32, 4.0f32);
        let mut result = body_dir * wb + direction * wd + velo * wv + movement * wm;
        result /= wb + wd + wv + wm;
        let mut expected = 20.0 + result * 80.0;
        let mut abs_diff = clamp(result, 0.0, 1.0);
        if is_touch {
            expected *= 1.1;
            expected += 4.0;
        }
        abs_diff *= 0.88;
        if is_touch {
            abs_diff += 0.12;
        }
        expected = clamp(expected * 1.0, 1.0, (a.effective_frame_count() + 16) as f32);
        (expected, abs_diff)
    }

    fn prepare_anim(&mut self, mut a: Animation, skel: &mut Skeleton) {
        let (_, abs_diff) = Self::calculate_anim_difficulty(&a);
        a.set_variable("animdifficultyfactor", &real_to_str(abs_diff));
        let tf = Self::add_extra_touches(&mut a, skel);
        a.set_variable("touchframe", &format!("{}", tf));
        let qid = self.quadrant_id(&a.outgoing_movement());
        a.set_variable("quadrant_id", &format!("{}", qid));
        self.animations.push(a);
    }
}

impl Default for AnimCollection {
    fn default() -> Self {
        Self::new()
    }
}

/// FixAngle aus animcollection.hpp
pub fn fix_angle_c(angle: f32) -> f32 {
    modulate_into_range(-PI, PI, angle + 0.5 * PI)
}
