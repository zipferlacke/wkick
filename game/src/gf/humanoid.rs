//! 1:1-Übersetzung von GF `humanoidbase.cpp`, `humanoid.cpp` und `humanoid_utils.cpp`:
//! Bewegungsauswahl (SelectAnim, Sortierungen, Quadranten), Körperphysik (CalculatePhysicsVector),
//! Lagezustand (SpatialState), Ballkontakte (Trap/Ballführung/Pass/Schuss/Abwehr/Grätsche),
//! Schmuggel-Versätze, Haltungs-Versätze (CalculateGeomOffsets) und das Anwenden der Pose.
//!
//! Alles, was GF aus `Match`/`Player`/`Team` liest oder dort tut, läuft über das Merkmal
//! [`World`]. Die Figur rechnet in GF-Koordinaten (x Länge, y Breite, z oben).

use super::animation::*;
use super::animcollection::*;
use super::defines::*;
use super::math::*;
use std::sync::Arc;

const BODY_ROTATION_SMOOTHING_FACTOR: f32 = 1.0;
const BODY_ROTATION_SMOOTHING_MAX_ANGLE: f32 = 0.25 * PI;
const ANIM_SMOOTHING: bool = true;
const CHEAT_FACTOR: f32 = 0.5;
const USE_CONTINUOUS_BALL_CHECK: bool = true;
const ENABLE_MOVEMENT_SMUGGLE: bool = true;
const CHEAT_DISCARD_DISTANCE: f32 = 0.02;
const CHEAT_DISTANCE_BONUS: f32 = 0.02;
const CHEAT_DISCARD_DISTANCE_MULTIPLIER: f32 = 0.4;
const MAX_SMUGGLE_DISCARD_DISTANCE: f32 = 0.2;
const ENABLE_ACTION_SMUGGLE_DISCARD: bool = true;
const DISCARD_FORWARD_SMUGGLE: bool = true;
const INITIAL_REQUEUE_DELAY_FRAMES: i32 = 22;
const MIN_REMAINING_MOVEMENT_REQUEUE_FRAMES: i32 = 6;
const MIN_REMAINING_TRAP_REQUEUE_FRAMES: i32 = 6;
const MAX_BALL_CONTROL_REQUEUE_FRAME: i32 = 8;
const ALLOW_REQUEUE: bool = true;
const ALLOW_MOVEMENT_REQUEUE: bool = true;
const ALLOW_BALL_CONTROL_REQUEUE: bool = true;
const ALLOW_TRAP_REQUEUE: bool = true;
const BALL_DISTANCE_OPTIMIZE_THRESHOLD: f32 = 10.0;
/// WKick: ab diesem Wunschtempo wird gegangen statt gestanden (eigene Gehbewegungen)
pub const WKICK_WALK_MIN: f32 = 0.6;
pub const LINE_HALF_W: f32 = 0.06;
pub const MODIFIER_KNOCK_ON: i32 = 1;
/// WKick: Finte – Pass-/Schussbewegung wird kurz vor dem Ballkontakt abgebrochen
pub const MODIFIER_FEINT: i32 = 2;

fn vfwd() -> Vector3 {
    v3(0.0, -1.0, 0.0)
}

fn allowed_body_dir_vecs() -> [Vector3; 5] {
    [vfwd(), vfwd().rotated2d(-0.25 * PI), vfwd().rotated2d(0.25 * PI), vfwd().rotated2d(-0.75 * PI), vfwd().rotated2d(0.75 * PI)]
}
const ALLOWED_BODY_DIR_ANGLES: [f32; 5] = [0.0 * PI, 0.25 * PI, -0.25 * PI, 0.75 * PI, -0.75 * PI];
fn preferred_direction_vecs() -> [Vector3; 11] {
    [
        vfwd(),
        vfwd().rotated2d(0.111 * PI),
        vfwd().rotated2d(-0.111 * PI),
        vfwd().rotated2d(0.25 * PI),
        vfwd().rotated2d(-0.25 * PI),
        vfwd().rotated2d(0.5 * PI),
        vfwd().rotated2d(-0.5 * PI),
        vfwd().rotated2d(0.75 * PI),
        vfwd().rotated2d(-0.75 * PI),
        vfwd().rotated2d(0.999 * PI),
        vfwd().rotated2d(-0.999 * PI),
    ]
}
const PREFERRED_DIRECTION_ANGLES: [f32; 11] =
    [0.0 * PI, 0.111 * PI, -0.111 * PI, 0.25 * PI, -0.25 * PI, 0.5 * PI, -0.5 * PI, 0.75 * PI, -0.75 * PI, 0.999 * PI, -0.999 * PI];

fn fix_angle(a: f32) -> f32 {
    modulate_into_range(-PI, PI, a + 0.5 * PI)
}

/// std::stable_sort mit GF-Vergleich (bool less)
fn stable_sort<F: FnMut(usize, usize) -> bool>(ds: &mut DataSet, mut less: F) {
    ds.sort_by(|&a, &b| {
        if less(a, b) {
            std::cmp::Ordering::Less
        } else if less(b, a) {
            std::cmp::Ordering::Greater
        } else {
            std::cmp::Ordering::Equal
        }
    });
}

/// Line::GetClosestToPoint (2D)
fn line_closest(v0: Vector3, v1: Vector3, p: Vector3) -> f32 {
    if v0 == v1 {
        return 0.0;
    }
    let ld = (v1 - v0).length();
    if ld < 0.000001 {
        return 0.0;
    }
    ((p.c[0] - v0.c[0]) * (v1.c[0] - v0.c[0]) + (p.c[1] - v0.c[1]) * (v1.c[1] - v0.c[1])) / (ld * ld)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum InterruptAnim {
    #[default]
    None,
    Switch,
    Sliding,
    Bump,
    Trip,
    Cheat,
    Cancel,
    ReQueue,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct RotationSmuggle {
    pub begin: f32,
    pub end: f32,
}

#[derive(Clone, Debug, Default)]
pub struct Anim {
    pub id: usize,
    pub frame_num: i32,
    pub function_type: FunctionType,
    pub originating_interrupt: InterruptAnim,
    pub action_smuggle: Vector3,
    pub action_smuggle_offset: Vector3,
    pub action_smuggle_sustain: Vector3,
    pub action_smuggle_sustain_offset: Vector3,
    pub movement_smuggle: Vector3,
    pub movement_smuggle_offset: Vector3,
    pub rotation_smuggle: RotationSmuggle,
    pub rotation_smuggle_offset: f32,
    pub touch_frame: i32,
    pub touch_pos: Vector3,
    pub incoming_movement: Vector3,
    pub outgoing_movement: Vector3,
    pub position_offset: Vector3,
    pub originating_command: PlayerCommand,
    pub positions: Vec<Vector3>,
    /// WKick: Trick dieser Bewegung (0 = keiner) und Ball nach dem Kontakt (Welt, m/s)
    pub trick: u8,
    pub trick_ball: Vector3,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct AnimApplyBuffer {
    pub anim: usize,
    pub frame_num: i32,
    pub smooth: bool,
    pub smooth_factor: f32,
    pub no_pos: bool,
    pub position: Vector3,
    pub orientation: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct SpatialState {
    pub position: Vector3,
    pub angle: f32,
    pub direction_vec: Vector3,
    pub enum_velocity: Velocity,
    pub float_velocity: f32,
    pub actual_movement: Vector3,
    pub physics_movement: Vector3,
    pub anim_movement: Vector3,
    pub movement: Vector3,
    pub action_smuggle_movement: Vector3,
    pub movement_smuggle_movement: Vector3,
    pub position_offset_movement: Vector3,
    pub body_angle: f32,
    pub body_direction_vec: Vector3,
    pub rel_body_angle_nonquantized: f32,
    pub rel_body_angle: f32,
    pub rel_body_direction_vec: Vector3,
    pub rel_body_direction_vec_nonquantized: Vector3,
    pub foot: Foot,
}
impl Default for SpatialState {
    fn default() -> Self {
        SpatialState {
            position: Vector3::ZERO,
            angle: 0.0,
            direction_vec: vfwd(),
            enum_velocity: Velocity::Idle,
            float_velocity: 0.0,
            actual_movement: Vector3::ZERO,
            physics_movement: Vector3::ZERO,
            anim_movement: Vector3::ZERO,
            movement: Vector3::ZERO,
            action_smuggle_movement: Vector3::ZERO,
            movement_smuggle_movement: Vector3::ZERO,
            position_offset_movement: Vector3::ZERO,
            body_angle: 0.0,
            body_direction_vec: vfwd(),
            rel_body_angle_nonquantized: 0.0,
            rel_body_angle: 0.0,
            rel_body_direction_vec: vfwd(),
            rel_body_direction_vec_nonquantized: vfwd(),
            foot: Foot::Right,
        }
    }
}

/// Was die Figur aus dem Spiel liest und dort tut (GF: Match, Ball, Player, Team, MentalImage)
pub trait World {
    // --- Ball
    fn ball_predict(&self, ms: i32) -> Vector3;
    fn ball_movement(&self) -> Vector3;
    /// GetMentalImage(imageTime)->GetBallPrediction(ms)
    fn mental_ball_prediction(&self, image_time_ms: i32, ms: i32) -> Vector3;
    fn ball_touch(&mut self, touch_vec: Vector3);
    fn ball_set_rotation(&mut self, x: f32, y: f32, z: f32, bias: f32);
    fn ball_set_position(&mut self, pos: Vector3);
    fn ball_retainer(&self) -> Option<usize>;
    fn set_ball_retainer(&mut self, p: Option<usize>);
    /// WKick: Rückpass-Regel – Torwart darf den Ball nicht aufnehmen
    fn backpass_forbids(&self, _p: usize) -> bool {
        false
    }
    // --- Spiel
    fn actual_time_ms(&self) -> i64;
    fn is_in_play(&self) -> bool;
    fn is_in_set_piece(&self) -> bool;
    fn designated_possession_player(&self) -> Option<usize>;
    fn team_designated_possession_player(&self, team: u8) -> Option<usize>;
    fn last_touch_team(&self) -> Option<u8>;
    fn second_team(&self) -> u8 {
        1
    }
    fn team_last_touch_bias(&self, team: u8, decay_ms: i32) -> f32;
    fn team_last_touch_player(&self, team: u8) -> Option<usize>;
    fn team_best_possession_player(&self, team: u8) -> Option<usize>;
    fn team_dynamic_side(&self, team: u8) -> f32;
    fn set_last_touch_player(&mut self, p: usize, touch_type: TouchType);
    fn select_player(&mut self, team: u8, p: usize);
    fn pitch_half_w(&self) -> f32 {
        55.0
    }
    fn pitch_half_h(&self) -> f32 {
        36.0
    }
    // --- Spieler (Index)
    fn team_of(&self, p: usize) -> u8;
    fn player_position(&self, p: usize) -> Vector3;
    fn player_movement(&self, p: usize) -> Vector3;
    fn player_direction_vec(&self, p: usize) -> Vector3;
    fn player_body_direction_vec(&self, p: usize) -> Vector3;
    fn stats(&self, p: usize) -> PlayerStats;
    fn max_velocity(&self, p: usize) -> f32;
    fn height(&self, p: usize) -> f32;
    fn has_possession(&self, p: usize) -> bool;
    fn is_goalkeeper(&self, p: usize) -> bool;
    /// WKick: Finte ausgeführt (Bewegung vor dem Ballkontakt abgebrochen)
    fn on_feint(&mut self, _p: usize) {}
    /// WKick: Trick beginnt (fake = Richtung, in die angetäuscht wird, Welt; Null = keine Täuschung)
    fn on_trick_start(&mut self, _p: usize, _trick: u8, _fake: Vector3) {}
    /// WKick: Trick-Ballkontakt (through = Ball darf durch die Beine des Gegners)
    fn on_trick_touch(&mut self, _p: usize, _trick: u8, _through: bool) {}
    /// WKick: Timing beim Schuss aus der Luft (0 = perfekt, 1 = viel zu früh abgedrückt);
    /// anim_ms = Zeit vom Start der Schussbewegung bis zum Kontakt
    fn shot_timing_error(&self, _p: usize, _anim_ms: i64) -> f32 {
        0.0
    }
    /// WKick: Spieler nimmt am Spiel teil (nicht vom Platz gestellt, nicht beim Wechsel)
    fn takes_part(&self, _p: usize) -> bool {
        true
    }
    fn reaction_time_ms(&self, p: usize) -> i32;
    fn controller_float_velocity(&self, p: usize) -> f32;
    fn allow_last_ditch(&self, p: usize, include_pre_touch: bool) -> bool;
    /// GetLastTouchBias(decay_ms, time_ms) – time_ms None = jetzt
    fn last_touch_bias(&self, p: usize, decay_ms: i32, time_ms: Option<i64>) -> f32;
    fn last_touch_time_ms(&self, p: usize) -> i64;
    fn last_touch_type(&self, p: usize) -> TouchType;
    fn closest_opponent_distance(&self, p: usize) -> f32;
    fn time_needed_to_get_to_ball_ms(&self, p: usize) -> i32;
    fn desired_time_to_ball_ms(&self, p: usize) -> i32;
    fn external_controller_direction(&self, p: usize) -> Option<Vector3>;
    /// Player::RequestCommand – Befehle des Reglers (KI oder Mensch)
    fn request_command(&mut self, p: usize, queue: &mut PlayerCommandQueue);
    /// AI_GetPass: (Richtung, Kraft, Zielspieler)
    #[allow(clippy::too_many_arguments)]
    fn ai_get_pass(
        &mut self,
        p: usize,
        ft: FunctionType,
        input_direction: Vector3,
        input_power: f32,
        auto_direction_bias: f32,
        auto_power_bias: f32,
        forced_target: Option<usize>,
    ) -> (Vector3, f32, Option<usize>);
    fn ai_get_shot_direction(&mut self, p: usize, input_direction: Vector3, auto_direction_bias: f32) -> Vector3;
    /// GF-Zufall (boostrandom, deterministischer Strom)
    fn random(&mut self, min: f32, max: f32) -> f32;
    /// Player::TriggerControlledBallCollision usw.
    fn trigger_controlled_ball_collision(&mut self, p: usize);
    /// Ballkontakt im Trefferbild: true = vom Spiel ausgeführt (GF-Ballvektor entfällt)
    fn on_touch(&mut self, _p: usize, _ft: FunctionType, _cmd: &PlayerCommand) -> bool {
        false
    }
    fn take_controlled_ball_collision(&mut self, p: usize) -> bool;
}

/// Eine Figur (GF Humanoid). `player` ist der Spielerindex in der Welt.
#[derive(Clone)]
pub struct Humanoid {
    pub anims: Arc<AnimCollection>,
    pub player: usize,
    pub skel: Skeleton,
    pub offsets: BiasedOffsets,
    pub current_anim: Anim,
    pub previous_anim_frame_num: i32,
    pub previous_anim_function_type: FunctionType,
    pub start_pos: Vector3,
    pub start_angle: f32,
    pub next_start_pos: Vector3,
    pub next_start_angle: f32,
    pub spatial: SpatialState,
    pub previous_position_2d: Vector3,
    pub interrupt_anim: InterruptAnim,
    pub requeue_delay_frames: i32,
    pub trip_type: i32,
    pub trip_direction: Vector3,
    /// WKick: schweres Foul (Typ 3) – Sturz, der im Liegen endet, bevorzugen
    pub trip_hard: bool,
    pub decaying_position_offset: Vector3,
    pub decaying_difficulty_factor: f32,
    pub apply: AnimApplyBuffer,
    pub apply_offsets: BiasedOffsets,
    pub movement_history: MovementHistory,
    pub mental_image_time: i32,
    pub z_multiplier: f32,
    // Prädikate (GF: mutable)
    p_desired_foot: Foot,
    p_incoming_velocity: Velocity,
    p_rel_desired_direction: Vector3,
    p_cornering_bias: f32,
    p_desired_velocity: Velocity,
    p_rel_incoming_body_direction: Vector3,
    p_look_at: Vector3,
    p_rel_desired_trip_direction: Vector3,
    p_idle: f32,
}

impl Humanoid {
    pub fn new(anims: Arc<AnimCollection>, player: usize, height: f32, w: &mut dyn World, pos: Vector3, focus: Vector3) -> Humanoid {
        let mut h = Humanoid {
            anims,
            player,
            skel: Skeleton::player_object(),
            offsets: empty_offsets(),
            current_anim: Anim { touch_frame: -1, ..Default::default() },
            previous_anim_frame_num: 0,
            previous_anim_function_type: FunctionType::None,
            start_pos: Vector3::ZERO,
            start_angle: 0.0,
            next_start_pos: Vector3::ZERO,
            next_start_angle: 0.0,
            spatial: SpatialState::default(),
            previous_position_2d: Vector3::ZERO,
            interrupt_anim: InterruptAnim::None,
            requeue_delay_frames: 0,
            trip_type: 0,
            trip_direction: Vector3::ZERO,
            trip_hard: false,
            decaying_position_offset: Vector3::ZERO,
            decaying_difficulty_factor: 0.0,
            apply: AnimApplyBuffer::default(),
            apply_offsets: empty_offsets(),
            movement_history: vec![],
            mental_image_time: 0,
            z_multiplier: (1.0 / DEFAULT_PLAYER_HEIGHT) * height,
            p_desired_foot: Foot::Right,
            p_incoming_velocity: Velocity::Idle,
            p_rel_desired_direction: Vector3::ZERO,
            p_cornering_bias: 0.0,
            p_desired_velocity: Velocity::Idle,
            p_rel_incoming_body_direction: Vector3::ZERO,
            p_look_at: Vector3::ZERO,
            p_rel_desired_trip_direction: Vector3::ZERO,
            p_idle: 0.0,
        };
        h.skel.nodes[BodyPart::Player as usize].absolute = true;
        h.reset_position(pos, focus, w);
        h
    }

    fn anim(&self, i: usize) -> &Animation {
        self.anims.anim(i)
    }
    fn cur(&self) -> &Animation {
        self.anims.anim(self.current_anim.id)
    }
    fn pos_cache(&self, i: usize) -> &Vec<Vector3> {
        &self.anims.position_cache[i]
    }

    // ------------------------------------------------------------------ Zugriff

    pub fn position(&self) -> Vector3 {
        self.spatial.position
    }
    pub fn direction_vec(&self) -> Vector3 {
        self.spatial.direction_vec
    }
    pub fn body_direction_vec(&self) -> Vector3 {
        self.spatial.body_direction_vec
    }
    pub fn movement(&self) -> Vector3 {
        self.spatial.movement
    }
    pub fn enum_velocity(&self) -> Velocity {
        self.spatial.enum_velocity
    }
    pub fn current_function_type(&self) -> FunctionType {
        self.current_anim.function_type
    }
    pub fn previous_function_type(&self) -> FunctionType {
        self.previous_anim_function_type
    }
    pub fn current_anim_name(&self) -> &str {
        &self.cur().name
    }
    pub fn touch_pending(&self) -> bool {
        self.current_anim.frame_num < self.current_anim.touch_frame
    }
    pub fn touch_anim(&self) -> bool {
        self.current_anim.touch_frame != -1
    }
    pub fn frame_num(&self) -> i32 {
        self.current_anim.frame_num
    }
    pub fn frame_count(&self) -> i32 {
        self.cur().frame_count()
    }
    pub fn decaying_position_offset_length(&self) -> f32 {
        self.decaying_position_offset.length()
    }
    pub fn decaying_difficulty_factor(&self) -> f32 {
        self.decaying_difficulty_factor
    }
    /// abgeleitete Gelenklage (für Skinning/Render), Weltkoordinaten GF
    pub fn joint(&self, p: BodyPart) -> (Vector3, Quaternion) {
        (self.skel.derived_position(p), self.skel.derived_rotation(p))
    }

    // ------------------------------------------------------------------ Lage zurücksetzen

    fn get_idle_movement_anim_id(&mut self) -> usize {
        let q = CrudeSelectionQuery {
            by_function_type: true,
            function_type: FunctionType::Movement,
            by_incoming_velocity: true,
            incoming_velocity: Velocity::Idle,
            by_outgoing_velocity: true,
            outgoing_velocity: Velocity::Idle,
            ..Default::default()
        };
        let mut ds = DataSet::new();
        self.anims.crude_selection(&mut ds, &q);
        // WKick: eigene Gehbewegungen sind keine Ruhebewegung
        let anims = self.anims.clone();
        if ds.iter().any(|&i| !anims.anim(i).is_wkick_walk()) {
            ds.retain(|&i| !anims.anim(i).is_wkick_walk());
        }
        self.p_idle = 1.0;
        let anims = self.anims.clone();
        let pi = self.p_idle;
        stable_sort(&mut ds, |a, b| (anims.anim(a).vars.idlelevel() - pi).abs() < (anims.anim(b).vars.idlelevel() - pi).abs());
        self.p_rel_incoming_body_direction = vfwd();
        stable_sort(&mut ds, |a, b| self.compare_incoming_body_direction_similarity(a, b));
        self.p_incoming_velocity = Velocity::Idle;
        stable_sort(&mut ds, |a, b| self.compare_incoming_velocity_similarity(a, b));
        self.set_movement_similarity_predicate(vfwd(), Velocity::Idle);
        self.p_look_at = self.spatial.position + v3(0.0, -10.0, 0.0).rotated2d(self.spatial.angle);
        stable_sort(&mut ds, |a, b| self.direction_similarity_rating(a) < self.direction_similarity_rating(b));
        stable_sort(&mut ds, |a, b| self.compare_movement_similarity(a, b));
        ds[0]
    }

    pub fn reset_position(&mut self, new_pos: Vector3, focus_pos: Vector3, w: &mut dyn World) {
        self.start_pos = new_pos;
        self.start_angle = fix_angle((focus_pos - new_pos).normalized_or(vfwd()).angle2d());
        self.next_start_pos = self.start_pos;
        self.next_start_angle = self.start_angle;
        self.previous_position_2d = self.start_pos;
        self.spatial = SpatialState {
            position: self.start_pos,
            angle: self.start_angle,
            direction_vec: vfwd().rotated2d(self.start_angle),
            ..SpatialState::default()
        };
        let idle = self.get_idle_movement_anim_id();
        self.current_anim.id = idle;
        self.current_anim.positions = self.pos_cache(idle).clone();
        let efc = self.anim(idle).effective_frame_count();
        self.current_anim.frame_num = w.random(0.0, (efc - 1) as f32) as i32;
        self.current_anim.touch_frame = -1;
        self.current_anim.originating_interrupt = InterruptAnim::None;
        self.current_anim.action_smuggle = Vector3::ZERO;
        self.current_anim.action_smuggle_offset = Vector3::ZERO;
        self.current_anim.action_smuggle_sustain = Vector3::ZERO;
        self.current_anim.action_smuggle_sustain_offset = Vector3::ZERO;
        self.current_anim.movement_smuggle = Vector3::ZERO;
        self.current_anim.movement_smuggle_offset = Vector3::ZERO;
        self.current_anim.rotation_smuggle = RotationSmuggle::default();
        self.current_anim.rotation_smuggle_offset = 0.0;
        self.current_anim.function_type = FunctionType::Movement;
        self.current_anim.incoming_movement = Vector3::ZERO;
        self.current_anim.outgoing_movement = Vector3::ZERO;
        self.current_anim.position_offset = Vector3::ZERO;
        self.previous_anim_frame_num = 0;
        self.previous_anim_function_type = FunctionType::Movement;
        self.skel.set_position(BodyPart::Player, self.start_pos);
        self.apply = AnimApplyBuffer {
            anim: idle,
            frame_num: self.current_anim.frame_num,
            smooth: false,
            smooth_factor: 0.0,
            no_pos: false,
            position: self.start_pos,
            orientation: self.start_angle,
        };
        self.apply_offsets = empty_offsets();
        self.interrupt_anim = InterruptAnim::None;
        self.trip_type = 0;
        self.decaying_position_offset = Vector3::ZERO;
        self.decaying_difficulty_factor = 0.0;
        self.movement_history.clear();
        self.requeue_delay_frames = 0;
        self.trip_direction = Vector3::ZERO;
        for p in ALL_PARTS.iter().take(BODY_PART_MAX - 1) {
            self.skel.set_rotation(*p, QUATERNION_IDENTITY);
        }
    }

    pub fn reset_situation(&mut self, focus_pos: Vector3, w: &mut dyn World) {
        self.mental_image_time = 0;
        let p = self.spatial.position;
        self.reset_position(p, focus_pos, w);
    }

    pub fn offset_position(&mut self, offset: Vector3) {
        self.next_start_pos += offset;
        self.start_pos += offset;
        self.spatial.position += offset;
        self.spatial.position_offset_movement += offset * 100.0;
        self.decaying_position_offset += offset;
        if self.decaying_position_offset.length() > 0.1 {
            self.decaying_position_offset = self.decaying_position_offset.normalized() * 0.1;
        }
        self.current_anim.position_offset += offset;
    }

    pub fn trip_me(&mut self, trip_vector: Vector3, trip_type: i32, w: &dyn World) {
        if w.ball_retainer() == Some(self.player) {
            return;
        }
        let c = self.cur();
        if c.vars.incoming_special_state().is_empty()
            && c.vars.outgoing_special_state().is_empty()
            && self.interrupt_anim == InterruptAnim::None
            && (self.current_anim.function_type != FunctionType::Trip || (c.variable("triptype") == "1" && trip_type > 1))
            && self.current_anim.function_type != FunctionType::Sliding
        {
            self.interrupt_anim = InterruptAnim::Trip;
            self.trip_direction = trip_vector;
            self.trip_type = trip_type;
            self.trip_hard = trip_type >= 3;
        }
    }

    fn high_or_bouncy_ball(&self, w: &dyn World) -> bool {
        let h1 = w.ball_predict(10).c[2];
        let h2 = w.ball_predict(DEFAULT_TOUCH_OFFSET_MS as i32).c[2];
        let bounce = w.ball_movement().c[2].abs();
        h1 > 0.3 || h2 > 0.3 || bounce > 1.0
    }

    // ------------------------------------------------------------------ Lagezustand

    fn calculate_spatial_state(&mut self, w: &dyn World) {
        let ca = &self.current_anim;
        let position;
        if ca.positions.len() > ca.frame_num as usize {
            position = self.start_pos + ca.positions[ca.frame_num as usize] + ca.action_smuggle_offset + ca.action_smuggle_sustain_offset + ca.movement_smuggle_offset;
        } else {
            let (_, mut p, _) = self.cur().get_key_frame(BodyPart::Player, ca.frame_num).unwrap_or_default();
            p.c[2] = 0.0;
            position = self.start_pos + p.rotated2d(self.start_angle) + ca.action_smuggle_offset + ca.action_smuggle_sustain_offset + ca.movement_smuggle_offset;
        }
        if ca.frame_num > 12 {
            self.spatial.foot = self.cur().outgoing_foot();
        }
        let s = &mut self.spatial;
        s.actual_movement = (position - self.previous_position_2d) * 100.0;
        let ign = 0.5f32;
        s.physics_movement = s.actual_movement - s.action_smuggle_movement - s.movement_smuggle_movement - s.position_offset_movement * ign;
        s.anim_movement = s.physics_movement;
        if !self.current_anim.positions.is_empty() {
            let pc = &self.anims.position_cache[self.current_anim.id];
            self.spatial.anim_movement = calculate_movement_at_frame(pc, self.current_anim.frame_num as usize, 1).rotated2d(self.start_angle);
        }
        let s = &mut self.spatial;
        s.movement = s.physics_movement;
        let (bo, _, _) = self.anims.anim(self.current_anim.id).get_key_frame(BodyPart::Body, self.current_anim.frame_num).unwrap_or_default();
        let (_, _, z) = bo.angles();
        let body_direction_vec = vfwd().rotated2d(z + self.start_angle + self.current_anim.rotation_smuggle_offset);
        s.float_velocity = s.movement.length();
        s.enum_velocity = float_to_enum_velocity(s.float_velocity);
        if s.enum_velocity != Velocity::Idle {
            s.direction_vec = s.movement.normalized();
        } else {
            s.direction_vec = body_direction_vec;
        }
        s.position = position;
        s.angle = modulate_into_range(-PI, PI, fix_angle(s.direction_vec.angle2d()));
        if s.enum_velocity != Velocity::Idle {
            let mut adapted = body_direction_vec.rotated2d(-s.angle);
            let rel = adapted.angle2d_to(&vfwd());
            if s.enum_velocity == Velocity::Sprint && rel.abs() >= 0.125 * PI {
                adapted = vfwd().rotated2d(0.12 * PI * sign_side(rel) as f32);
            } else if s.enum_velocity == Velocity::Walk && rel.abs() >= 0.5 * PI {
                adapted = vfwd().rotated2d(0.495 * PI * sign_side(rel) as f32);
            }
            s.rel_body_direction_vec_nonquantized = adapted;
            s.rel_body_direction_vec = force_into_allowed_body_direction_vec(&adapted);
        } else {
            s.rel_body_direction_vec_nonquantized = vfwd();
            s.rel_body_direction_vec = vfwd();
        }
        s.rel_body_angle = s.rel_body_direction_vec.angle2d_to(&vfwd());
        s.rel_body_angle_nonquantized = s.rel_body_direction_vec_nonquantized.angle2d_to(&vfwd());
        s.body_direction_vec = s.rel_body_direction_vec.rotated2d(s.angle);
        s.body_angle = s.body_direction_vec.angle2d_to(&vfwd());
        self.previous_position_2d = position;
        let _ = w;
    }

    fn calculate_factual_spatial_state(&mut self) {
        self.spatial.foot = self.cur().outgoing_foot();
        if !self.cur().vars.outgoing_special_state().is_empty() {
            self.spatial.float_velocity = 0.0;
            self.spatial.enum_velocity = Velocity::Idle;
            self.spatial.movement = Vector3::ZERO;
        }
    }

    fn calculate_predicted_situation(&self) -> (Vector3, f32) {
        let ca = &self.current_anim;
        let c = self.cur();
        let pp = if ca.positions.len() > ca.frame_num as usize {
            self.spatial.position + ca.positions[c.effective_frame_count() as usize] + ca.action_smuggle + ca.action_smuggle_sustain + ca.movement_smuggle
        } else {
            self.spatial.position + c.translation().get_2d().rotated2d(self.spatial.angle) + ca.action_smuggle + ca.action_smuggle_sustain + ca.movement_smuggle
        };
        let pa = modulate_into_range(-PI, PI, self.spatial.angle + c.outgoing_angle() + ca.rotation_smuggle.end);
        (pp, pa)
    }

    fn calculate_outgoing_movement(positions: &[Vector3]) -> Vector3 {
        if positions.len() < 2 {
            return Vector3::ZERO;
        }
        (positions[positions.len() - 1] - positions[positions.len() - 2]) * 100.0
    }

    // ------------------------------------------------------------------ Befehle

    fn get_trip_command(&self, trip_vector: Vector3, trip_type: i32) -> PlayerCommand {
        PlayerCommand {
            desired_function_type: FunctionType::Trip,
            use_desired_movement: false,
            use_desired_trip_direction: true,
            desired_trip_direction: trip_vector,
            desired_velocity_float: self.spatial.float_velocity,
            use_trip_type: true,
            trip_type,
            ..Default::default()
        }
    }
    fn add_trip_command_to_queue(&self, q: &mut PlayerCommandQueue, trip_type: i32) {
        let td = self.trip_direction;
        if trip_type == 1 {
            q.push(self.get_trip_command(td, trip_type));
        } else {
            let other = if trip_type == 3 { 2 } else { 3 };
            q.push(self.get_trip_command(td, trip_type));
            q.push(self.get_trip_command(td, other));
            q.push(self.get_trip_command(td, 1));
        }
    }
    pub fn get_basic_movement_command(&self, _desired_direction: Vector3, velocity_float: f32) -> PlayerCommand {
        let d = self.spatial.direction_vec;
        PlayerCommand {
            desired_function_type: FunctionType::Movement,
            use_desired_movement: true,
            use_desired_look_at: true,
            desired_direction: d,
            desired_velocity_float: velocity_float,
            desired_look_at: self.spatial.position + d * 10.0,
            ..Default::default()
        }
    }

    // ------------------------------------------------------------------ Vergleiche

    fn compare_foot_similarity(&self, a: usize, b: usize) -> bool {
        let mut one = 1;
        let mut two = 1;
        if self.anim(a).current_foot == self.p_desired_foot {
            one = 0;
        }
        if self.anim(b).current_foot == self.p_desired_foot {
            two = 0;
        }
        if float_to_enum_velocity(self.anim(a).incoming_velocity()) == Velocity::Idle {
            one = 0;
        }
        if float_to_enum_velocity(self.anim(b).incoming_velocity()) == Velocity::Idle {
            two = 0;
        }
        one < two
    }
    fn compare_incoming_velocity_similarity(&self, a: usize, b: usize) -> bool {
        let cur = velocity_id(self.p_incoming_velocity, false);
        let a_in = velocity_id(float_to_enum_velocity(self.anim(a).incoming_velocity()), false);
        let b_in = velocity_id(float_to_enum_velocity(self.anim(b).incoming_velocity()), false);
        let mut r1 = ((a_in - cur).clamp(-3, 3) as f32).abs();
        let mut r2 = ((b_in - cur).clamp(-3, 3) as f32).abs();
        let a_out = velocity_id(float_to_enum_velocity(self.anim(a).outgoing_velocity()), false);
        let b_out = velocity_id(float_to_enum_velocity(self.anim(b).outgoing_velocity()), false);
        if a_in > cur.max(a_out) {
            r1 += 0.5;
        }
        if a_in < cur.min(a_out) {
            r1 += 0.5;
        }
        if b_in > cur.max(b_out) {
            r2 += 0.5;
        }
        if b_in < cur.min(b_out) {
            r2 += 0.5;
        }
        r1 < r2
    }
    fn set_movement_similarity_predicate(&mut self, rel_desired_direction: Vector3, desired_velocity: Velocity) {
        self.p_rel_desired_direction = rel_desired_direction;
        self.p_desired_velocity = desired_velocity;
        self.p_cornering_bias = calculate_bias_for_fast_cornering(
            v3(0.0, -1.0 * self.spatial.float_velocity, 0.0),
            rel_desired_direction * enum_to_float_velocity(desired_velocity),
            1.0,
            0.9,
        );
    }
    fn get_movement_similarity(&self, i: usize, rel_desired_direction: Vector3, desired_velocity: Velocity, cornering_bias: f32) -> f32 {
        let mut desired_movement = rel_desired_direction * enum_to_float_velocity(desired_velocity);
        let od = force_into_preferred_direction_vec(&self.anim(i).outgoing_direction());
        let ov = range_velocity(self.anim(i).outgoing_velocity());
        let om = od * ov;
        desired_movement = desired_movement * (1.0 - cornering_bias);
        let mut value = (desired_movement - om).length();
        value -= rel_desired_direction.dot(&od).abs() * 4.0;
        value
    }
    fn compare_movement_similarity(&self, a: usize, b: usize) -> bool {
        let r1 = self.get_movement_similarity(a, self.p_rel_desired_direction, self.p_desired_velocity, self.p_cornering_bias);
        let r2 = self.get_movement_similarity(b, self.p_rel_desired_direction, self.p_desired_velocity, self.p_cornering_bias);
        r1 < r2
    }
    fn compare_incoming_body_direction_similarity(&self, a: usize, b: usize) -> bool {
        let pr = force_into_allowed_body_direction_vec(&self.p_rel_incoming_body_direction);
        let mut r1 = force_into_allowed_body_direction_vec(&self.anim(a).incoming_body_direction()).angle2d_to(&pr).abs() / PI;
        let mut r2 = force_into_allowed_body_direction_vec(&self.anim(b).incoming_body_direction()).angle2d_to(&pr).abs() / PI;
        if float_to_enum_velocity(self.anim(a).incoming_velocity()) == Velocity::Idle {
            r1 = 0.0;
        }
        if float_to_enum_velocity(self.anim(b).incoming_velocity()) == Velocity::Idle {
            r2 = 0.0;
        }
        r1 < r2
    }
    fn direction_similarity_rating(&self, i: usize) -> f32 {
        let a1 = self.anim(i);
        let rel = ((self.p_look_at - self.spatial.position).rotated2d(-self.spatial.angle) - a1.translation()).normalized_or(vfwd());
        let max_smuggle = 0.1 * PI;
        let oa1 = a1
            .outgoing_direction()
            .rotated2d(clamp(self.p_rel_desired_direction.angle2d_to(&a1.outgoing_direction()), -max_smuggle, max_smuggle))
            .angle2d_to(&vfwd());
        let pobd = a1.outgoing_body_direction().rotated2d(oa1);
        let mut r = pobd.angle2d_to(&rel).abs();
        r += a1.outgoing_body_angle().abs() * 0.05;
        r
    }
    fn compare_trip_direction_similarity(&self, a: usize, b: usize) -> bool {
        let r1 = -vector_from_string(self.anim(a).variable("bumpdirection")).dot(&self.p_rel_desired_trip_direction);
        let r2 = -vector_from_string(self.anim(b).variable("bumpdirection")).dot(&self.p_rel_desired_trip_direction);
        r1 < r2
    }
    fn compare_baseanim_similarity(&self, a: usize, b: usize) -> bool {
        self.anim(a).vars.baseanim() && !self.anim(b).vars.baseanim()
    }
    fn compare_catch_or_deflect(&self, a: usize, b: usize) -> bool {
        !self.anim(a).variable("outgoing_retain_state").is_empty() && self.anim(b).variable("outgoing_retain_state").is_empty()
    }
    fn compare_idle_variable(&self, a: usize, b: usize) -> bool {
        (self.anim(a).vars.idlelevel() - self.p_idle).abs() < (self.anim(b).vars.idlelevel() - self.p_idle).abs()
    }
    fn compare_priority_variable(&self, a: usize, b: usize) -> bool {
        atof(self.anim(a).variable("priority")).abs() < atof(self.anim(b).variable("priority")).abs()
    }

    // ------------------------------------------------------------------ Auswahl-Filter

    fn keep_best_direction_anims(&self, ds: &mut DataSet, command: &PlayerCommand, strict: bool, allowed_angle: f32, allowed_velocity_steps: i32, forced_quadrant_id: i32) {
        let mut best_q = forced_quadrant_id;
        if best_q == -1 {
            let order: Vec<(usize, f32)> = ds
                .iter()
                .map(|&a| (a, self.get_movement_similarity(a, self.p_rel_desired_direction, self.p_desired_velocity, self.p_cornering_bias)))
                .collect();
            let of = |i: usize| order.iter().find(|(a, _)| *a == i).map(|x| x.1).unwrap_or(0.0);
            stable_sort(ds, |a, b| of(a) < of(b));
            if strict && command.desired_function_type != FunctionType::Movement {
                stable_sort(ds, |a, b| self.compare_baseanim_similarity(a, b));
            }
            best_q = self.anim(ds[0]).vars.quadrant_id();
        }
        let bq = *self.anims.quadrant(best_q);
        let first = ds[0];
        let mut out = vec![first];
        for &i in ds.iter().skip(1) {
            let a = self.anim(i);
            let keep = if strict {
                a.vars.quadrant_id() == best_q
            } else {
                let q = self.anims.quadrant(a.vars.quadrant_id());
                let mut pred = true;
                if !a.vars.lastditch() && (velocity_id(q.velocity, true) - velocity_id(bq.velocity, true)).abs() > allowed_velocity_steps {
                    pred = false;
                }
                if (q.angle - bq.angle).abs() > allowed_angle {
                    pred = false;
                }
                pred
            };
            if keep {
                out.push(i);
            }
        }
        *ds = out;
    }

    fn keep_best_body_direction_anims(&self, ds: &mut DataSet, command: &PlayerCommand, strict: bool, allowed_angle: f32) {
        let order: Vec<(usize, f32)> = ds.iter().map(|&a| (a, self.direction_similarity_rating(a))).collect();
        let of = |i: usize| order.iter().find(|(a, _)| *a == i).map(|x| x.1).unwrap_or(0.0);
        stable_sort(ds, |a, b| of(a) < of(b));
        if strict && command.desired_function_type != FunctionType::Movement {
            stable_sort(ds, |a, b| self.compare_baseanim_similarity(a, b));
        }
        let best = self.anim(ds[0]);
        let best_look = force_into_allowed_body_direction_angle(best.outgoing_body_angle()) + force_into_preferred_direction_angle(best.outgoing_angle());
        let first = ds[0];
        let mut out = vec![first];
        for &i in ds.iter().skip(1) {
            let a = self.anim(i);
            let look = force_into_allowed_body_direction_angle(a.outgoing_body_angle()) + force_into_preferred_direction_angle(a.outgoing_angle());
            let aa = if strict { 0.06 * PI } else { allowed_angle };
            if (look - best_look).abs() <= aa {
                out.push(i);
            }
        }
        *ds = out;
    }

    // ------------------------------------------------------------------ Körperphysik

    #[allow(clippy::too_many_arguments)]
    fn calculate_physics_vector(
        &self,
        w: &dyn World,
        anim_id: usize,
        use_desired_movement: bool,
        desired_movement: Vector3,
        _use_desired_body_direction: bool,
        desired_body_direction_rel: Vector3,
        positions_ret: &mut Vec<Vector3>,
    ) -> (Vector3, f32) {
        positions_ret.clear();
        let anim = self.anim(anim_id);
        let p = self.player;
        let st = w.stats(p);
        let anim_touch_frame = atoi(anim.variable("touchframe"));
        let touch = anim_touch_frame > 0;
        let (stat_agility, stat_acceleration, stat_dribble) = (st.agility, st.acceleration, st.dribble);
        let incoming_switch_bias = 0.0f32;
        let mut outgoing_switch_bias = 0.0f32;
        let at = anim.anim_type;
        match at {
            DefString::BallControl | DefString::Trap | DefString::Interfere | DefString::Sliding => outgoing_switch_bias = 0.0,
            DefString::Deflect | DefString::Special => outgoing_switch_bias = 1.0,
            DefString::Trip => outgoing_switch_bias = 0.5,
            _ => {
                if touch {
                    outgoing_switch_bias = 1.0;
                }
            }
        }
        if !anim.vars.incoming_special_state().is_empty() || !anim.vars.outgoing_special_state().is_empty() {
            outgoing_switch_bias = 1.0;
        }
        let s = &self.spatial;
        let anim_incoming = vfwd().rotated2d(s.angle) * range_velocity(anim.incoming_velocity());
        let adapted_current = anim_incoming * incoming_switch_bias + s.movement * (1.0 - incoming_switch_bias);
        let predicted_outgoing = anim.outgoing_movement().rotated2d(s.angle);
        let velocified_desired = if use_desired_movement { desired_movement } else { predicted_outgoing };
        let adapted_desired = predicted_outgoing * outgoing_switch_bias + velocified_desired * (1.0 - outgoing_switch_bias);
        let mut max_velocity = w.max_velocity(p);
        if touch {
            max_velocity *= 0.92;
        }
        let time_step_ms = 10i32;
        let difficulty_factor = atof(anim.variable("animdifficultyfactor"));
        let difficulty_penalty_factor = clamp(difficulty_factor * (1.0 - (stat_agility * 0.2 + stat_acceleration * 0.2)) * 2.0, 0.0, 1.0).powf(0.7);
        let mut power_factor = 1.0 - clamp(w.last_touch_bias(p, 1000, None).powf(0.8) * (0.8 - stat_dribble * 0.3), 0.0, 0.4);
        power_factor *= 1.0 - clamp(self.decaying_position_offset.length() * (10.0 - st.balance * 5.0) - 0.1, 0.0, 0.3);
        let mut temporal = adapted_current;
        let orig_pc = self.pos_cache(anim_id);
        let mut current_position = Vector3::ZERO;
        let mut physics_bias = 1.0f32;
        let mut max_under = 0.125 * PI;
        let mut max_over = 0.125 * PI;
        let mut max_straight = 0.125 * PI;
        if touch {
            let mut bonus = 1.0 - normalized_clamp((adapted_current + predicted_outgoing).length() * 0.5, 0.0, SPRINT_VELOCITY).powf(0.8) * 0.8;
            bonus *= 0.6 + 0.4 * st.ballcontrol;
            max_under = 0.2 * PI * bonus;
            max_over = 0.0;
            max_straight = 0.1 * PI * bonus;
        }
        if at == DefString::Sliding {
            max_under = 0.5 * PI;
            max_over = 0.5 * PI;
            max_straight = 0.5 * PI;
        }
        match at {
            DefString::ShortPass | DefString::HighPass | DefString::Shot | DefString::Deflect | DefString::Special => physics_bias *= 0.0,
            DefString::Interfere => physics_bias *= 0.5,
            DefString::Trip => {
                if anim.variable("triptype") == "1" {
                    physics_bias *= 0.5
                } else {
                    physics_bias *= 0.0
                }
            }
            _ => {}
        }
        if !anim.vars.incoming_special_state().is_empty() {
            physics_bias *= 0.0;
        }
        let acceleration_multiplier = 0.5 + DEFAULT_ACCELERATION_FACTOR;
        let mut to_desired_angle_capped = 0.0f32;
        if physics_bias > 0.0 {
            let mut anim_out_vec = predicted_outgoing.normalized0();
            if float_to_enum_velocity(predicted_outgoing.length()) == Velocity::Idle {
                anim_out_vec = anim.outgoing_direction().rotated2d(s.angle);
            }
            let mut desired_vec = adapted_desired.normalized0();
            if float_to_enum_velocity(adapted_desired.length()) == Velocity::Idle {
                desired_vec = desired_body_direction_rel.rotated2d(s.angle);
            }
            let to_desired_angle = desired_vec.angle2d_to(&anim_out_vec);
            if to_desired_angle.abs() <= 0.5 * PI || at == DefString::Sliding {
                let anim_change = anim_out_vec.angle2d_to(&s.direction_vec);
                if anim_change.abs() > 0.06 * PI {
                    let sign = sign_side(anim_change);
                    if sign_side(to_desired_angle) == sign {
                        to_desired_angle_capped = clamp(to_desired_angle, -max_over, max_over);
                    } else {
                        to_desired_angle_capped = clamp(to_desired_angle, -max_under, max_under);
                    }
                } else {
                    to_desired_angle_capped = clamp(to_desired_angle, -max_straight, max_straight);
                }
            }
        }
        let efc = anim.effective_frame_count();
        let fc = anim.frame_count();
        let mut time_ms = 0;
        while time_ms < fc * 10 {
            let frame_bias = (time_ms + 10) as f32 / ((efc + 1) * 10) as f32;
            let mut lag_exp = 1.0f32;
            if physics_bias > 0.0 && (at == DefString::BallControl || at == DefString::Movement) {
                lag_exp = 1.4 - DEFAULT_AGILITY_FACTOR * 0.8;
                lag_exp *= 1.2 - stat_agility * 0.4;
                if touch {
                    lag_exp += -0.1 + clamp(difficulty_factor * 0.4, 0.0, 0.5);
                } else {
                    lag_exp += -0.2 + clamp(difficulty_factor * 0.2, 0.0, 0.2);
                }
                lag_exp = clamp(lag_exp, 0.25, 4.0);
                if touch && time_ms < anim_touch_frame * 10 {
                    lag_exp = lag_exp.max(0.7);
                }
                lag_exp = lag_exp * physics_bias + 1.0 * (1.0 - physics_bias);
            }
            let adapted_frame_bias = frame_bias.powf(lag_exp);
            let anim_movement = calculate_movement_at_frame(orig_pc, (efc as f32 * adapted_frame_bias) as usize, 1).rotated2d(s.angle);
            let anim_velo = anim_movement.length();
            let mut adapted_anim_movement = anim_movement;
            let mut adapted_anim_velo = anim_velo;
            if anim_velo > WALK_SPRINT_SWITCH
                && (at == DefString::Movement || at == DefString::BallControl || at == DefString::Trap)
                && max_velocity > anim_velo
            {
                adapted_anim_velo = stretch_sprint_to(anim_velo, ANIM_SPRINT_VELOCITY, max_velocity);
                adapted_anim_movement = adapted_anim_movement.normalized0() * adapted_anim_velo;
            }
            let mut max_slower = 1.6f32;
            if touch {
                max_slower = 1.2;
            }
            let mut max_faster = 0.0f32;
            if temporal.length() > adapted_anim_velo {
                max_faster = (0.0 + 1.0 * (1.0 - frame_bias)).min(max_faster.max(temporal.length() - adapted_anim_velo));
            }
            if max_faster > 0.0 {
                max_faster *= 0.0f32.max(adapted_anim_movement.normalized_max(1.0).dot(&adapted_desired.normalized0()));
            }
            if at == DefString::Sliding {
                max_faster = 100.0;
            }
            let desired_velocity = adapted_desired.length();
            adapted_anim_velo = clamp(desired_velocity, adapted_anim_velo - max_slower, adapted_anim_velo + max_faster);
            adapted_anim_movement = adapted_anim_movement.normalized0() * adapted_anim_velo;
            let mut rpm = adapted_anim_movement;
            rpm = rpm.rotated2d(to_desired_angle_capped * frame_bias);
            rpm = rpm * physics_bias + anim_movement * (1.0 - physics_bias);
            let mut to_desired = rpm - temporal;
            let penalty_break_factor = 0.0f32;
            // mod_MaxCornering
            {
                let predicted = temporal + to_desired;
                let start_velo = IDLE_DRIBBLE_SWITCH;
                if temporal.length() > start_velo && predicted.length() > start_velo {
                    let angle = predicted.normalized().angle2d_to(&temporal.normalized());
                    let mut maf = 1.0 * (time_step_ms as f32 / 1000.0);
                    maf *= 0.7 + 0.3 * stat_agility;
                    if !touch {
                        maf *= 1.5;
                    }
                    let mut max_angle = maf * PI;
                    let velo_factor = normalized_clamp(temporal.length(), 0.0, SPRINT_VELOCITY).powf(1.0);
                    max_angle /= velo_factor + 0.01;
                    if angle.abs() > max_angle {
                        let over = angle.abs() - max_angle;
                        to_desired += -temporal * clamp(over / PI * 3.0, 0.0, 1.0);
                    }
                }
            }
            // mod_MaxChange
            {
                let mut max_change = 0.03f32;
                if at == DefString::Trip {
                    max_change *= 0.7;
                }
                if at == DefString::Sliding {
                    max_change = 0.1;
                }
                let velo_factor = normalized_clamp(temporal.length(), 0.0, SPRINT_VELOCITY).powf(1.5);
                let mut first_step = velo_factor;
                if at == DefString::Movement {
                    first_step *= 0.4;
                }
                max_change *= (1.0 - first_step) + first_step * curve(normalized_clamp(time_ms as f32, 0.0, 160.0), 1.0);
                max_change *= 1.2 - velo_factor * 0.4;
                max_change *= 0.75 + DEFAULT_AGILITY_FACTOR * 0.5;
                max_change *= power_factor;
                let dl = to_desired.length();
                let max_add = max_change * time_step_ms as f32;
                to_desired.normalize_max(dl.min(max_add));
            }
            // mod_AirResistance
            if at != DefString::Sliding && at != DefString::Deflect {
                let velo_exp = 1.8f32;
                let mut accel_power = 11.0 * acceleration_multiplier;
                let falloff = IDLE_DRIBBLE_SWITCH;
                if (temporal + to_desired).length() > falloff {
                    accel_power *= 1.0 - difficulty_penalty_factor * 0.4;
                    let var = clamp(clamp((temporal.length() - falloff) / (w.max_velocity(p) - falloff), 0.0, 1.0).powf(velo_exp), 0.0, 1.0);
                    let mut forward = Vector3::ZERO;
                    if (temporal + to_desired).length() > temporal.length() {
                        let dest = temporal + to_desired;
                        let velo = temporal.length();
                        let accel = dest.length() - velo;
                        forward = dest.normalized0() * accel;
                    }
                    let add = forward.length();
                    let max_mps = accel_power * (1.0 - var) * (stat_acceleration * 0.3 + 0.7);
                    let max_add = max_mps * (time_step_ms as f32 / 1000.0);
                    if add > max_add {
                        let rem = max_add / add;
                        to_desired = to_desired - forward * (1.0 - rem);
                    }
                }
            }
            let mut tmp = temporal + to_desired;
            if time_ms >= (fc - 2) * 10 {
                // hardQuantize
                if float_to_enum_velocity(anim.outgoing_velocity()) == Velocity::Idle && float_to_enum_velocity(tmp.length()) != Velocity::Idle {
                    tmp = Vector3::ZERO;
                } else if float_to_enum_velocity(anim.outgoing_velocity()) != Velocity::Idle && float_to_enum_velocity(tmp.length()) == Velocity::Idle {
                    tmp = anim.outgoing_movement().rotated2d(s.angle).normalized_to(DRIBBLE_VELOCITY);
                }
            }
            temporal = tmp;
            current_position += temporal * (1.0 - penalty_break_factor) * (time_step_ms as f32 / 1000.0);
            positions_ret.push(current_position);
            time_ms += time_step_ms;
        }
        let resulting = temporal;
        let rotation_offset = if float_to_enum_velocity(anim.outgoing_velocity()) != Velocity::Idle && float_to_enum_velocity(resulting.length()) != Velocity::Idle {
            resulting.rotated2d(-s.angle).angle2d_to(&anim.outgoing_movement())
        } else {
            to_desired_angle_capped * physics_bias
        };
        (resulting, rotation_offset)
    }

    // ------------------------------------------------------------------ Ablauf je Bild (10 ms)

    /// Humanoid::Process
    pub fn process(&mut self, w: &mut dyn World) {
        let p = self.player;
        let team = w.team_of(p);
        self.decaying_position_offset *= 0.95;
        if self.decaying_position_offset.length() < 0.005 {
            self.decaying_position_offset = Vector3::ZERO;
        }
        self.decaying_difficulty_factor = clamp(self.decaying_difficulty_factor - 0.002, 0.0, 1.0);
        let insta = w.last_touch_team() == Some(team);
        self.mental_image_time = if insta { 0 } else { w.reaction_time_ms(p) };
        self.calculate_spatial_state(w);
        self.spatial.position_offset_movement = Vector3::ZERO;
        self.current_anim.frame_num += 1;
        self.previous_anim_frame_num += 1;
        if self.current_anim.frame_num == self.cur().frame_count() - 1 && self.interrupt_anim == InterruptAnim::None {
            self.interrupt_anim = InterruptAnim::Switch;
        }
        // WKick-Finte: zwei Bilder vor dem Ballkontakt abbrechen – kein Kontakt, nächste Bewegung
        // wird gewählt (mit der normalen GF-Überblendung)
        {
            let ca = &mut self.current_anim;
            if ca.originating_command.modifier & MODIFIER_FEINT != 0
                && matches!(ca.function_type, FunctionType::ShortPass | FunctionType::LongPass | FunctionType::HighPass | FunctionType::Shot)
                && ca.touch_frame > 0
                && ca.frame_num >= ca.touch_frame - 2
                && self.interrupt_anim == InterruptAnim::None
            {
                ca.touch_frame = -1;
                self.interrupt_anim = InterruptAnim::Switch;
                w.on_feint(p);
            }
        }
        let mut may_requeue = ALLOW_REQUEUE;
        if may_requeue && self.interrupt_anim != InterruptAnim::None {
            may_requeue = false;
        }
        if may_requeue {
            let action_distance = ((self.spatial.position + self.spatial.movement * 0.1) - w.ball_predict(100).get_2d()).length();
            let team_id: i64 = if team == w.second_team() { 1 } else { 0 };
            let t = w.actual_time_ms();
            let pred = if w.designated_possession_player() == Some(p) && action_distance < 3.0 {
                (t + team_id * 10) % 20 == 0
            } else if w.designated_possession_player() == Some(p) {
                (t + team_id * 10) % 30 == 0
            } else if w.team_designated_possession_player(team) == Some(p) {
                (t + team_id * 20) % 40 == 0
            } else if action_distance < 5.0 {
                (t + team_id * 20) % 50 == 0
            } else if action_distance < 10.0 {
                (t + team_id * 40) % 80 == 0
            } else {
                false
            };
            if !pred {
                may_requeue = false;
            }
        }
        if may_requeue {
            let ball_distance = (w.mental_ball_prediction(self.mental_image_time, 500).get_2d() - self.spatial.position).length();
            let ft = self.current_anim.function_type;
            let hp = w.has_possession(p);
            let c = self.cur();
            may_requeue = ((ft == FunctionType::Movement && !hp && ball_distance < 16.0)
                || (ft == FunctionType::Movement && hp)
                || (ft == FunctionType::Trap && self.touch_pending())
                || (ft == FunctionType::BallControl && self.touch_pending()))
                && c.vars.incoming_special_state().is_empty()
                && c.vars.outgoing_special_state().is_empty()
                // WKick: ein Trick läuft durch (nicht durch eine neue Ballführung ersetzen)
                && self.current_anim.trick == 0;
        }
        if may_requeue {
            self.interrupt_anim = InterruptAnim::ReQueue;
        }
        if self.interrupt_anim != InterruptAnim::None {
            let mut queue = PlayerCommandQueue::new();
            if self.interrupt_anim == InterruptAnim::Trip && self.trip_type != 0 {
                let tt = self.trip_type;
                self.add_trip_command_to_queue(&mut queue, tt);
                self.trip_type = 0;
                let fv = self.spatial.float_velocity;
                let td = self.trip_direction;
                queue.push(self.get_basic_movement_command(td, fv));
            } else {
                w.request_command(p, &mut queue);
            }
            let mut found = false;
            let mut prefer_pass_and_shot = false;
            let ia = self.interrupt_anim;
            for command in queue.iter() {
                if matches!(command.desired_function_type, FunctionType::ShortPass | FunctionType::LongPass | FunctionType::HighPass | FunctionType::Shot) {
                    prefer_pass_and_shot = true;
                }
                found = self.select_anim(w, command, ia, prefer_pass_and_shot);
                if found {
                    break;
                }
            }
            if ia == InterruptAnim::Switch && !found {
                // GF bricht hier ab; wir nehmen die Ruhebewegung (sollte nie passieren)
                let fv = self.spatial.float_velocity;
                let d = self.spatial.direction_vec;
                let cmd = self.get_basic_movement_command(d, fv);
                found = self.select_anim(w, &cmd, ia, false);
            }
            if found {
                self.start_pos = self.spatial.position;
                self.start_angle = self.spatial.angle;
                let (np, na) = self.calculate_predicted_situation();
                self.next_start_pos = np;
                self.next_start_angle = na;
                self.apply.anim = self.current_anim.id;
                self.apply.smooth = ANIM_SMOOTHING;
                let ft = self.current_anim.function_type;
                self.apply.smooth_factor = if ia == InterruptAnim::Switch && self.previous_anim_function_type == FunctionType::Movement && ft == FunctionType::Movement { 0.0 } else { 1.0 };
                if ft == FunctionType::Shot {
                    self.apply.smooth_factor = 0.8;
                }
                if matches!(ft, FunctionType::ShortPass | FunctionType::HighPass | FunctionType::Deflect | FunctionType::Sliding | FunctionType::BallControl | FunctionType::Trap) {
                    self.apply.smooth_factor = 0.8;
                }
                let diff = atof(self.cur().variable("animdifficultyfactor"));
                if diff > self.decaying_difficulty_factor {
                    self.decaying_difficulty_factor = diff;
                }
                if ia == InterruptAnim::ReQueue && self.previous_anim_function_type == ft {
                    self.requeue_delay_frames = INITIAL_REQUEUE_DELAY_FRAMES;
                }
            }
        }
        self.requeue_delay_frames = (self.requeue_delay_frames - 1).max(0);
        self.interrupt_anim = InterruptAnim::None;

        // --- kontrollierter Ballkontakt (Ball läuft weg) und Ballkontakt im Berührungsbild
        let ball_distance_now = (w.ball_predict(0).get_2d() - self.spatial.position).length();
        let ball_distance_future = (w.ball_predict(200).get_2d() - (self.spatial.position + self.spatial.movement * 0.2)).length();
        let last_touch_bias = w.last_touch_bias(p, 1500, None);
        let opp_last_touch_bias = w.team_last_touch_bias(opp(team), 240);
        if w.designated_possession_player() == Some(p)
            && ((last_touch_bias <= 0.01
                && opp_last_touch_bias <= 0.01
                && self.current_anim.function_type == FunctionType::Movement
                && ball_distance_now < 0.6
                && ball_distance_future > 0.65
                && ball_distance_future > ball_distance_now)
                || (last_touch_bias <= 0.7 && w.has_possession(p) && self.current_anim.function_type == FunctionType::Trip && ball_distance_now < 0.4))
            && w.ball_predict(0).c[2] < 1.6
        {
            w.trigger_controlled_ball_collision(p);
        }
        let controlled = w.take_controlled_ball_collision(p);
        if controlled && self.current_anim.touch_frame == -1 {
            let current_ball_vec = w.ball_movement();
            let c = self.cur();
            let next_body_angle = self.start_angle + c.outgoing_angle() + c.outgoing_body_angle() + self.current_anim.rotation_smuggle.end;
            let om = Self::calculate_outgoing_movement(&self.current_anim.positions);
            let (mut touch_vec, xr, yr) = self.get_trap_vector(w, next_body_angle, om);
            if self.current_anim.originating_command.modifier & MODIFIER_KNOCK_ON != 0 {
                touch_vec *= 1.35;
            }
            let bumpy = 0.0f32;
            touch_vec = touch_vec * (1.0 - bumpy) + current_ball_vec * bumpy;
            w.ball_touch(touch_vec);
            w.ball_set_rotation(xr, yr, 0.0, 0.2 * (1.0 - bumpy));
            let tt = get_touch_type_for_body_part(self.cur().variable("touch_bodypart"));
            w.set_last_touch_player(p, tt);
        }
        if self.current_anim.touch_frame == self.current_anim.frame_num {
            self.execute_touch(w);
        }
        // --- Ball festhalten (Torwart)
        if w.ball_retainer() == Some(p) {
            let c = self.cur();
            let ca = &self.current_anim;
            let ok = (ca.touch_frame <= ca.frame_num && !c.variable("outgoing_retain_state").is_empty())
                || (ca.touch_frame > ca.frame_num && !c.vars.incoming_retain_state().is_empty())
                || (!c.variable("incoming_retain_state").is_empty() && !c.variable("outgoing_retain_state").is_empty());
            if ok {
                let out = c.variable("outgoing_retain_state").to_string();
                let inc = c.variable("incoming_retain_state").to_string();
                let bp = BodyPart::from_name(&out).or_else(|| BodyPart::from_name(&inc));
                if let Some(bp) = bp {
                    let pos = self.skel.derived_position(bp) + self.skel.derived_rotation(bp) * v3(0.0, 0.0, -0.36);
                    w.ball_touch(Vector3::ZERO);
                    w.ball_set_rotation(0.0, 0.0, 0.0, 1.0);
                    w.ball_set_position(pos);
                    w.set_last_touch_player(p, TouchType::IntentionalNonkicked);
                }
            } else {
                w.set_ball_retainer(None);
            }
        }
        // --- Schmuggel-Versätze
        let ca = &mut self.current_anim;
        let efc = self.anims.anim(ca.id).effective_frame_count();
        if ca.touch_frame != -1 && ca.frame_num <= ca.touch_frame {
            let mut value = ((ca.frame_num as f32 / (ca.touch_frame + 1) as f32 - 0.5) * PI * 2.0).cos() + 1.0;
            value = value * 0.1 + 0.9;
            self.spatial.action_smuggle_movement = (ca.action_smuggle / (ca.touch_frame + 1) as f32) * value * 100.0;
            ca.action_smuggle_offset += self.spatial.action_smuggle_movement / 100.0;
        } else {
            self.spatial.action_smuggle_movement = Vector3::ZERO;
        }
        if ca.touch_frame == -1 && ca.frame_num <= efc {
            let mut value = ((ca.frame_num as f32 / (efc + 1) as f32 - 0.5) * PI * 2.0).cos() + 1.0;
            value = value * 0.1 + 0.9;
            self.spatial.movement_smuggle_movement = (ca.movement_smuggle / (efc + 1) as f32) * value * 100.0;
            ca.movement_smuggle_offset += self.spatial.movement_smuggle_movement / 100.0;
        } else {
            self.spatial.movement_smuggle_movement = Vector3::ZERO;
        }
        let begin_rotation_frame_count = 16;
        let capped = 1.0f32.min((ca.frame_num + 1) as f32 / begin_rotation_frame_count.min(efc + 1) as f32);
        let mut begin_fb = capped;
        let mut end_fb = capped;
        if ca.touch_frame != -1 {
            begin_fb = 1.0f32.min((ca.frame_num + 1) as f32 / begin_rotation_frame_count.min(ca.touch_frame + 1) as f32);
            if ca.frame_num > ca.touch_frame {
                end_fb = (ca.frame_num - ca.touch_frame) as f32 / (efc - ca.touch_frame) as f32;
            } else {
                end_fb = 0.0;
            }
        }
        ca.rotation_smuggle_offset = ca.rotation_smuggle.begin * (1.0 - begin_fb) + ca.rotation_smuggle.end * end_fb;
        // --- Torwart mit Ball im Strafraum halten
        if w.ball_retainer() == Some(p) && w.is_goalkeeper(p) && !w.is_in_set_piece() && w.is_in_play() {
            let b = w.ball_predict(0);
            let side = w.team_dynamic_side(team);
            let phw = w.pitch_half_w();
            if b.c[1] > 20.05 {
                self.offset_position(v3(0.0, clamp(20.05 - b.c[1], -0.5, 0.5), 0.0) * 0.3);
            }
            if b.c[1] < -20.05 {
                self.offset_position(v3(0.0, clamp(-20.05 - b.c[1], -0.5, 0.5), 0.0) * 0.3);
            }
            if b.c[0] * -side > -phw + 16.4 {
                self.offset_position(v3(clamp((-phw + 16.4) - b.c[0] * -side, -0.5, 0.5), 0.0, 0.0) * -side * 0.3);
            }
            if b.c[0] * -side < -phw + 0.1 {
                self.offset_position(v3(clamp((-phw + 0.1) - b.c[0] * -side, -0.5, 0.5), 0.0, 0.0) * -side * 0.4);
            }
        }
        let ca = &self.current_anim;
        self.apply.frame_num = ca.frame_num;
        if ca.positions.len() > ca.frame_num as usize {
            self.apply.position = self.start_pos + ca.positions[ca.frame_num as usize] + ca.action_smuggle_offset + ca.action_smuggle_sustain_offset + ca.movement_smuggle_offset;
            self.apply.orientation = self.start_angle + ca.rotation_smuggle_offset;
            self.apply.no_pos = true;
        } else {
            self.apply.position = self.start_pos + ca.action_smuggle_offset + ca.action_smuggle_sustain_offset + ca.movement_smuggle_offset;
            self.apply.orientation = self.start_angle;
            self.apply.no_pos = false;
        }
        self.apply_offsets = self.offsets;
    }

    /// Ballkontakt im Berührungsbild der Bewegung (Teil von Humanoid::Process)
    fn execute_touch(&mut self, w: &mut dyn World) {
        let p = self.player;
        let team = w.team_of(p);
        let c = self.cur().clone();
        let ca = self.current_anim.clone();
        let desired_ball_position = c.football.as_ref().and_then(|f| f.touch_pos(ca.touch_frame)).unwrap_or_default();
        let desired_ball_height = desired_ball_position.c[2];
        let mut touchable = 0.4f32;
        let mut full_ball_distance = (w.ball_predict(0) - (ca.touch_pos + ca.position_offset)).length();
        if !c.vars.incoming_retain_state().is_empty() {
            full_ball_distance = 0.0;
            touchable = 1.0;
        }
        let mut bumpy = full_ball_distance / touchable;
        bumpy = clamp(bumpy - 0.001, 0.0, 1.0);
        bumpy = curve(bumpy, 1.0);
        bumpy = curve(bumpy, 0.5);
        let current_ball_vec = w.ball_movement();
        if !(full_ball_distance < touchable && (desired_ball_height - w.ball_predict(0).c[2]).abs() < 1.0) {
            return;
        }
        // Spiel übernimmt den Ballkontakt im Trefferbild (eigene Ballregeln, bis ball.cpp portiert ist)
        if w.on_touch(p, ca.function_type, &ca.originating_command) {
            return;
        }
        let next_body_angle = self.start_angle + c.outgoing_angle() + c.outgoing_body_angle() + ca.rotation_smuggle.end;
        let om = Self::calculate_outgoing_movement(&ca.positions);
        let tt = get_touch_type_for_body_part(c.variable("touch_bodypart"));
        let ft = ca.function_type;
        let knock = ca.originating_command.modifier & MODIFIER_KNOCK_ON != 0;
        if ca.trick != 0 {
            // WKick-Trick: Ball wie gebaut (trick_ball), je nach Dribbel-/Ballkontrollwert ungenauer
            let st = w.stats(p);
            let skill = st.dribble * 0.6 + st.ballcontrol * 0.4;
            let sloppy = clamp((0.95 - skill) / 0.45, 0.0, 1.0);
            let mut tv = ca.trick_ball;
            if ca.trick == TRICK_HEEL {
                // Hackenpass: Ziel wie beim Pass (GF-Passhilfe), nach hinten, etwas schwächer
                let back = -vfwd().rotated2d(self.spatial.angle);
                let input = ca.originating_command.touch_info.input_direction;
                let input = if input.length() > 0.1 && input.normalized0().dot(&back) > 0.2 { input } else { back };
                let (dir, power, target) = w.ai_get_pass(p, FunctionType::ShortPass, input, 0.4, 0.8, 0.8, None);
                let dir = if dir.get_2d().normalized0().dot(&back) > 0.0 { dir } else { back };
                tv = dir.get_2d().normalized0() * (36.0 * (power + 0.3) * 0.65).min(16.0);
                if let Some(t) = target {
                    w.select_player(team, t);
                }
            }
            let err_angle = w.random(-1.0, 1.0) * sloppy * 0.45;
            let err_power = 1.0 + w.random(-1.0, 1.0) * sloppy * 0.35;
            let mut flat = tv.get_2d().rotated2d(err_angle) * err_power;
            if matches!(ca.trick, TRICK_JUGGLE | TRICK_JUGGLEWALK | TRICK_FLICKUP) {
                // Hochhalten: der Ball soll vor dem anderen Fuß wieder runterkommen (Flugzeit aus der
                // Steiggeschwindigkeit, Spieler läuft mit om weiter) – schlechte Techniker treffen ihn schief
                let ball = w.ball_predict(0);
                let h = (ball.c[2] - 0.3).max(0.0);
                let vz = tv.c[2];
                let t = ((vz + (vz * vz + 2.0 * 9.81 * h).sqrt()) / 9.81).max(0.2);
                let fw = vfwd().rotated2d(self.spatial.angle);
                let left = v3(-fw.c[1], fw.c[0], 0.0);
                let side = if (ball - self.spatial.position).dot(&left) > 0.0 { -1.0 } else { 1.0 };
                let target = self.spatial.position + om * t + fw * 0.34 + left * (0.2 * side);
                flat = (target - ball).get_2d() * (1.0 / t);
                flat = flat.rotated2d(err_angle * 0.3) * err_power.sqrt();
                flat += v3(w.random(-1.0, 1.0), w.random(-1.0, 1.0), 0.0) * sloppy * 0.7;
            }
            tv = flat + v3(0.0, 0.0, tv.c[2] * (1.0 + w.random(-1.0, 1.0) * sloppy * 0.2));
            tv = tv * (1.0 - bumpy) + current_ball_vec * bumpy;
            w.ball_touch(tv);
            let spin = tv.get_2d().normalized0() * clamp(tv.length(), 0.0, 8.0) * 2.0;
            w.ball_set_rotation(spin.c[1], spin.c[0], 0.0, 0.6 * (1.0 - bumpy));
            w.set_last_touch_player(p, tt);
            w.on_trick_touch(p, ca.trick, c.variable("trick_through") == "true");
            return;
        }
        if ft == FunctionType::Trap || (ft == FunctionType::BallControl && !w.has_possession(p)) {
            let (mut tv, xr, yr) = self.get_trap_vector(w, next_body_angle, om);
            if knock {
                tv *= 1.35;
            }
            tv = tv * (1.0 - bumpy) + current_ball_vec * bumpy;
            w.ball_touch(tv);
            w.ball_set_rotation(xr, yr, 0.0, 0.5 * (1.0 - bumpy));
            w.set_last_touch_player(p, tt);
        } else if ft == FunctionType::BallControl {
            let (mut tv, xr, yr) = self.get_ball_control_vector(w, next_body_angle, om, 0.0);
            if knock {
                tv *= 1.35;
            }
            tv = tv * (1.0 - bumpy) + current_ball_vec * bumpy;
            w.ball_touch(tv);
            w.ball_set_rotation(xr, yr, 0.0, 0.6 * (1.0 - bumpy));
            w.set_last_touch_player(p, tt);
        } else if matches!(ft, FunctionType::ShortPass | FunctionType::LongPass | FunctionType::HighPass) {
            let ti = ca.originating_command.touch_info;
            let mut ball_direction = ti.desired_direction;
            let mut ball_power = ti.desired_power;
            let mut target = ti.target_player;
            let mut input_direction = ti.input_direction;
            if let Some(d) = w.external_controller_direction(p) {
                input_direction = d;
            }
            let (tmp_dir, tmp_power, tmp_target) = w.ai_get_pass(
                p,
                ca.originating_command.desired_function_type,
                input_direction,
                ti.input_power,
                ti.auto_direction_bias,
                ti.auto_power_bias,
                ti.forced_target_player,
            );
            let max_dev = 0.15 * PI;
            let angle_diff = tmp_dir.get_2d().angle2d_to(&ball_direction.get_2d());
            if angle_diff.abs() <= max_dev {
                ball_direction = tmp_dir;
                ball_power = tmp_power;
                target = tmp_target;
            } else if angle_diff.abs() < 2.0 * max_dev {
                let clamped = clamp(angle_diff, -max_dev, max_dev);
                ball_direction = ball_direction.rotated2d(clamped);
                if tmp_target != target {
                    let refined = normalized_clamp(clamped.abs(), 0.0, angle_diff.abs());
                    ball_power = ball_power * (1.0 - refined) + tmp_power * refined;
                    target = tmp_target;
                } else {
                    ball_power = tmp_power;
                }
            }
            if let Some(t) = target {
                w.select_player(team, t);
            }
            let mut touch_vec = ball_direction * 36.0 * (ball_power + 0.3);
            touch_vec = self.get_best_possible_touch(w, touch_vec, ft);
            let mut body_touch_angle = self.spatial.body_direction_vec.angle2d_to(&touch_vec) / PI;
            if body_touch_angle.abs() > 0.5 {
                body_touch_angle = (1.0 - body_touch_angle.abs()) * sign_side(body_touch_angle) as f32;
            }
            body_touch_angle *= 2.0;
            let mut amount = body_touch_angle * 0.25;
            if ft == FunctionType::HighPass {
                amount *= 0.2;
            }
            touch_vec.rotate2d(amount * (0.4 + 0.6 * normalized_clamp(touch_vec.length(), 0.0, 70.0)));
            let zcurve = amount * -340.0;
            touch_vec = touch_vec * (1.0 - bumpy) + current_ball_vec * bumpy;
            w.ball_touch(touch_vec);
            let forwardness = if ft == FunctionType::HighPass { -1.3 } else { 3.5 };
            let xr = touch_vec.normalized0().c[1] * (clamp(touch_vec.length(), 0.0, 15.0) * forwardness);
            let yr = touch_vec.normalized0().c[0] * (clamp(touch_vec.length(), 0.0, 15.0) * forwardness);
            w.ball_set_rotation(xr, yr, zcurve, 0.9 * (1.0 - bumpy));
            w.set_last_touch_player(p, tt);
        } else if ft == FunctionType::Shot {
            let ti = ca.originating_command.touch_info;
            let mut ball_direction = ti.desired_direction;
            let mut input_direction = ti.input_direction;
            if let Some(d) = w.external_controller_direction(p) {
                input_direction = d;
            }
            let altered = w.ai_get_shot_direction(p, input_direction, ti.auto_direction_bias);
            let max_dev = 0.1 * PI;
            let angle_diff = altered.get_2d().angle2d_to(&ball_direction.get_2d());
            if angle_diff.abs() > max_dev {
                ball_direction = ball_direction.rotated2d(clamp(angle_diff, -max_dev, max_dev));
            } else {
                ball_direction = altered;
            }
            let _ = ball_direction;
            let (mut tv, xr, yr, zr) = self.get_shot_vector(w, next_body_angle, ti.auto_direction_bias);
            tv = tv * (1.0 - bumpy) + current_ball_vec * bumpy;
            w.ball_touch(tv);
            w.ball_set_rotation(xr, yr, zr, 0.7 * (1.0 - bumpy));
            w.set_last_touch_player(p, tt);
        } else if ft == FunctionType::Interfere {
            let (mut tv, xr, yr) = self.get_trap_vector(w, next_body_angle, om);
            let r = w.random(0.5, 1.5);
            tv = tv * 0.5 + (w.ball_predict(0).get_2d() - self.spatial.position).normalized() * 4.0 + v3(0.0, 0.0, r);
            tv = tv * (1.0 - bumpy) + current_ball_vec * bumpy;
            w.ball_touch(tv);
            // GF ruft SetRotation(x, y, 0.3·…) mit drei Werten: z = 0,3·(1−bumpy), Gewicht Standard
            w.ball_set_rotation(xr, yr, 0.3 * (1.0 - bumpy), 1.0);
            w.set_last_touch_player(p, TouchType::Accidental);
        } else if ft == FunctionType::Deflect {
            let mut can_retain = !c.variable("outgoing_retain_state").is_empty();
            if w.ball_retainer().is_some() || w.backpass_forbids(p) {
                can_retain = false;
            }
            let velo_diff = normalized_clamp((w.ball_movement() - w.player_movement(p)).length(), 0.0, 40.0);
            let mut reaction_diff = 0.0f32;
            if let Some(ltp) = w.team_last_touch_player(opp(team)) {
                reaction_diff = w.last_touch_bias(ltp, (1200.0 - w.stats(p).reaction * 400.0) as i32, None).powf(0.6);
            }
            if (1.0 - velo_diff) * (1.0 - reaction_diff) < 0.3 {
                can_retain = false;
            }
            if can_retain {
                w.set_ball_retainer(Some(p));
            } else {
                let cbm = w.ball_movement().get_2d();
                let pm = self.spatial.movement;
                let side = w.team_dynamic_side(team);
                let r = w.random(-1.0, 1.0);
                let mut tv = (-cbm * 0.1 + pm * 2.0 + v3(-side, 0.0, 0.0) * 4.0 + v3(0.0, r, 0.0)).normalized0() * (cbm.length() * 0.3 + pm.length() * 2.5);
                tv.c[2] += 1.2;
                tv = tv * (1.0 - bumpy) + current_ball_vec * bumpy;
                w.ball_touch(tv);
                w.ball_set_rotation(0.0, 0.0, 0.0, 0.2 * (1.0 - bumpy));
            }
            w.set_last_touch_player(p, TouchType::Accidental);
        } else if ft == FunctionType::Sliding {
            let mut tv = vector_from_string(c.variable("balldirection")).rotated2d(self.spatial.angle);
            tv = tv * 6.0 + w.ball_movement() * -0.28;
            tv += v3(0.0, 0.0, 6.0);
            tv = tv * (1.0 - bumpy) + current_ball_vec * bumpy;
            w.ball_touch(tv);
            w.set_last_touch_player(p, TouchType::Accidental);
        }
    }

    /// FetchPutBuffers: Pose für dieses Bild anwenden (mit Glättung)
    pub fn fetch_put_buffers(&mut self) {
        let anims = self.anims.clone();
        let a = anims.anim(self.apply.anim);
        let mut offs = self.apply_offsets;
        a.apply(
            &mut self.skel,
            self.apply.frame_num,
            -1,
            self.apply.smooth,
            self.apply.smooth_factor,
            self.apply.position,
            self.apply.orientation,
            &mut offs,
            Some(&mut self.movement_history),
            10,
            self.apply.no_pos,
        );
    }

    // ------------------------------------------------------------------ Haltungs-Versätze

    fn set_offset(&mut self, bp: BodyPart, bias: f32, orientation: Quaternion) {
        self.offsets[bp as usize] = BiasedOffset { bias, orientation };
    }

    /// Humanoid::CalculateGeomOffsets (PreparePutBuffers)
    pub fn calculate_geom_offsets(&mut self, w: &dyn World) {
        use BodyPart::*;
        for bp in [Middle, Neck, LeftThigh, RightThigh, LeftKnee, RightKnee, LeftAnkle, RightAnkle, LeftShoulder, RightShoulder, LeftElbow, RightElbow, Body] {
            self.set_offset(bp, 0.0, QUATERNION_IDENTITY);
        }
        let p = self.player;
        let team = w.team_of(p);
        if !(w.is_in_play() && w.ball_retainer() != Some(p)) {
            return;
        }
        // WKick: wer vom Platz geht (Rot, Wechsel), dreht den Oberkörper nicht mehr zum Ball –
        // sonst ruckt er beim Wiederanpfiff mitten im Schritt herum (GF nimmt ihn sofort heraus)
        if !w.takes_part(p) {
            return;
        }
        if self.current_anim.function_type != FunctionType::Movement {
            return;
        }
        // Beine ans echte Tempo anpassen
        {
            let infl = 0.7f32;
            let actual = self.spatial.actual_movement.length();
            let animv = self.spatial.anim_movement.length();
            let mut vf = (actual + 0.2) / (animv + 0.2);
            let mut allow_faster = 0.0f32;
            if self.spatial.actual_movement.length() > 7.0 {
                allow_faster += 0.1;
            }
            vf = clamp(vf, 0.1, 1.0 + allow_faster);
            let bend = 0.8f32;
            let lh = Quaternion::from_angle_axis(-0.15 * PI * bend, &v3(1.0, 0.06, -0.12).normalized());
            let rh = Quaternion::from_angle_axis(-0.15 * PI * bend, &v3(1.0, -0.06, 0.12).normalized());
            let kn = Quaternion::from_angle_axis(0.3 * PI * bend, &v3(1.0, 0.0, 0.0));
            let an = Quaternion::from_angle_axis(-0.1 * PI * bend, &v3(1.0, 0.0, 0.0));
            let b = (1.0 - vf) * infl;
            self.set_offset(LeftThigh, b, lh);
            self.set_offset(RightThigh, b, rh);
            self.set_offset(LeftKnee, b, kn);
            self.set_offset(RightKnee, b, kn);
            self.set_offset(LeftAnkle, b, an);
            self.set_offset(RightAnkle, b, an);
        }
        // Oberkörper/Kopf zum Ball drehen
        if !w.has_possession(p) {
            let infl = 0.5f32;
            let to_ball = (w.mental_ball_prediction(self.mental_image_time, 10).get_2d() - self.spatial.position).normalized_or(self.spatial.direction_vec);
            let mut angle = to_ball.angle2d_to(&self.spatial.rel_body_direction_vec_nonquantized.rotated2d(self.spatial.angle));
            angle = clamp(angle.abs() - 0.05 * PI, 0.0, PI) * sign_side(angle) as f32;
            let mut bias = (1.0 - (angle / PI).abs()).powf(0.3);
            bias = clamp(bias * infl, 0.0, 1.0);
            let bd = w.ball_predict(100).get_2d().distance(&self.spatial.position);
            let falloff = 1.6f32;
            if bd < falloff {
                bias *= normalized_clamp(bd, falloff * 0.4, falloff);
            }
            bias *= 1.0 - normalized_clamp(self.spatial.float_velocity, IDLE_VELOCITY, SPRINT_VELOCITY - 0.5).powf(2.0) * 0.3;
            let q = Quaternion::from_angle_axis(angle, &v3(0.0, 0.0, 1.0)).normalized();
            self.set_offset(Middle, bias * 0.3, q);
            self.set_offset(Neck, bias * 0.7, q);
        }
        // Arme gegen den Gegenspieler
        if let Some(opp) = w.team_best_possession_player(opp(team)) {
            let infl = 0.9f32;
            let op = w.player_position(opp);
            if (op - self.spatial.position).length() < 1.4 && w.player_direction_vec(opp).dot(&self.spatial.direction_vec) > 0.0 {
                let base = vfwd().rotated2d(self.spatial.angle).rotated2d(self.spatial.rel_body_angle);
                let ov = op - self.spatial.position;
                let angle = base.angle2d_to(&ov.normalized_or(base));
                let aa = angle.abs() as f64;
                if aa > 0.6 * std::f64::consts::PI && aa < 0.85 * std::f64::consts::PI {
                    if angle > 0.0 {
                        self.set_offset(RightShoulder, 0.8 * infl, Quaternion::from_angle_axis(0.4 * PI, &v3(0.0, 1.0, 0.0)).normalized());
                        self.set_offset(RightElbow, 0.7 * infl, Quaternion::from_angle_axis(0.0, &v3(0.0, 1.0, 0.0)).normalized());
                    } else {
                        self.set_offset(LeftShoulder, 0.8 * infl, Quaternion::from_angle_axis(-0.4 * PI, &v3(0.0, 1.0, 0.0)).normalized());
                        self.set_offset(LeftElbow, 0.7 * infl, Quaternion::from_angle_axis(0.0, &v3(0.0, 1.0, 0.0)).normalized());
                    }
                    self.set_offset(Middle, 0.3 * infl, Quaternion::from_angle_axis(0.2 * PI, &v3(1.0, 0.0, 0.0)).normalized());
                }
                if aa > 0.2 * std::f64::consts::PI && aa <= 0.6 * std::f64::consts::PI {
                    if angle > 0.0 {
                        self.set_offset(RightShoulder, 0.7 * infl, Quaternion::from_angle_axis(0.4 * PI, &v3(0.0, 1.0, 0.0)).normalized());
                        self.set_offset(RightElbow, 0.8 * infl, Quaternion::from_angle_axis(-0.5 * PI, &v3(1.0, 0.0, 0.0)).normalized());
                    } else {
                        self.set_offset(LeftShoulder, 0.7 * infl, Quaternion::from_angle_axis(-0.4 * PI, &v3(0.0, 1.0, 0.0)).normalized());
                        self.set_offset(LeftElbow, 0.8 * infl, Quaternion::from_angle_axis(-0.5 * PI, &v3(1.0, 0.0, 0.0)).normalized());
                    }
                }
                if aa < 0.2 {
                    let sh = Quaternion::from_angle_axis(-0.4 * PI, &v3(1.0, 0.0, 0.0)).normalized();
                    let el = Quaternion::from_angle_axis(-0.2 * PI, &v3(1.0, 0.0, 0.0)).normalized();
                    if angle > 0.0 {
                        self.set_offset(RightShoulder, 0.6 * infl, sh);
                        self.set_offset(RightElbow, 0.8 * infl, el);
                    } else {
                        self.set_offset(LeftShoulder, 0.6 * infl, sh);
                        self.set_offset(LeftElbow, 0.8 * infl, el);
                    }
                }
            }
        }
    }

    // ------------------------------------------------------------------ Halten (Torwart)

    pub fn select_retain_anim(&mut self, w: &mut dyn World) {
        let mut q = CrudeSelectionQuery {
            by_function_type: true,
            function_type: FunctionType::Movement,
            by_incoming_velocity: true,
            incoming_velocity: Velocity::Idle,
            by_outgoing_velocity: true,
            outgoing_velocity: Velocity::Idle,
            ..Default::default()
        };
        q.properties.set("incoming_retain_state", "right_elbow");
        q.properties.set("outgoing_retain_state", "right_elbow");
        let mut ds = DataSet::new();
        self.anims.crude_selection(&mut ds, &q);
        if ds.is_empty() {
            return;
        }
        stable_sort(&mut ds, |a, b| self.compare_movement_similarity(a, b));
        self.start_angle = fix_angle((Vector3::ZERO - self.start_pos).angle2d());
        self.current_anim.positions.clear();
        self.current_anim.id = ds[0];
        self.current_anim.frame_num = 0;
        self.current_anim.touch_frame = -1;
        self.current_anim.action_smuggle = Vector3::ZERO;
        self.current_anim.action_smuggle_offset = Vector3::ZERO;
        self.current_anim.action_smuggle_sustain = Vector3::ZERO;
        self.current_anim.action_smuggle_sustain_offset = Vector3::ZERO;
        self.current_anim.movement_smuggle = Vector3::ZERO;
        self.current_anim.movement_smuggle_offset = Vector3::ZERO;
        self.current_anim.rotation_smuggle = RotationSmuggle::default();
        self.current_anim.rotation_smuggle_offset = 0.0;
        self.current_anim.function_type = FunctionType::Movement;
        self.apply.anim = ds[0];
        self.apply.smooth = false;
        self.apply.position = self.start_pos;
        self.apply.orientation = self.start_angle;
        w.set_ball_retainer(Some(self.player));
    }

    // ------------------------------------------------------------------ SelectAnim

    /// WKick: Trick-Bewegung wählen. GF hat keine Tricks; die Bewegung wird wie eine Ballführung
    /// behandelt (gleiche Ausrichtung am Ball über den Aktions-Versatz wie GetBestCheatableAnimID),
    /// aber gezielt nach Namen und Seite gewählt und so abgespielt, wie sie gebaut ist.
    fn select_trick(&mut self, w: &mut dyn World, command: &PlayerCommand, local_interrupt: InterruptAnim) -> bool {
        let p = self.player;
        if w.ball_retainer().is_some() {
            return false;
        }
        let name = TRICK_NAMES[command.trick as usize];
        let Some(id) = (0..self.anims.animations.len()).find(|&i| {
            let a = self.anim(i);
            a.trick() == name && a.is_mirrored() == command.trick_mirror
        }) else {
            if std::env::var("WKICK_TRICK_DEBUG").is_ok() {
                eprintln!("trick {name} m{} nicht gefunden", command.trick_mirror);
            }
            return false;
        };
        self.calculate_factual_spatial_state();
        let mut positions = vec![];
        // aus dem Dribbling heraus: Schwung mitnehmen (sonst liegt der Ball zu weit vorn)
        let mv = self.spatial.movement.get_2d();
        let run = mv.length() > 2.0;
        let (_, rs) = self.calculate_physics_vector(w, id, run, mv * 0.8, false, vfwd(), &mut positions);
        let anim = self.anim(id).clone();
        let Some((abp_raw, tf)) = anim.football.as_ref().and_then(|f| f.first_touch()) else { return false };
        if positions.is_empty() {
            return false;
        }
        let atf = (tf.max(0) as usize).min(positions.len() - 1);
        let (_, abp, _) = anim.get_key_frame(BodyPart::Player, tf).unwrap_or_default();
        let mut anim_ball = (abp_raw - abp).rotated2d(self.spatial.angle) + positions[atf];
        anim_ball.c[2] = abp_raw.c[2] * (w.height(p) / DEFAULT_PLAYER_HEIGHT);
        let ball = w.mental_ball_prediction(self.mental_image_time, tf * 10) - self.spatial.position;
        let smuggle = (ball - anim_ball).get_2d();
        let dz = (ball.c[2] + self.spatial.position.c[2] - anim_ball.c[2]).abs();
        let reach = if matches!(command.trick, TRICK_JUGGLE | TRICK_JUGGLEWALK) { 0.85 } else { 0.6 };
        // aus dem Lauf: was der Schwung bis zum Kontakt trägt, zählt nicht als Versatz
        let md = mv.normalized0();
        let along = smuggle.dot(&md);
        let carry = (mv.length() * tf as f32 * 0.01 * 0.8).max(0.0);
        let along_left = if along > 0.0 { (along - carry).max(0.0) } else { along };
        let eff = (smuggle - md * along + md * along_left).length();
        if eff > reach || dz > 0.35 {
            if std::env::var("WKICK_TRICK_DEBUG").is_ok() {
                eprintln!("trick {name} m{} abgelehnt: smuggle {:.2} dz {:.2} ball {:?} anim {:?}", command.trick_mirror, smuggle.length(), dz, ball.c, anim_ball.c);
            }
            return false;
        }
        let tb = vector_from_string(anim.variable("trick_ball")).rotated2d(self.spatial.angle);
        let fake = vector_from_string(anim.variable("trick_fake")).rotated2d(self.spatial.angle);
        self.previous_anim_frame_num = self.current_anim.frame_num;
        self.previous_anim_function_type = self.current_anim.function_type;
        let ca = &mut self.current_anim;
        ca.id = id;
        ca.function_type = FunctionType::BallControl;
        ca.frame_num = 0;
        ca.touch_frame = tf;
        ca.originating_interrupt = local_interrupt;
        ca.touch_pos = w.mental_ball_prediction(self.mental_image_time, tf * 10);
        ca.rotation_smuggle.begin = 0.0;
        ca.rotation_smuggle.end = rs;
        ca.rotation_smuggle_offset = 0.0;
        ca.action_smuggle = smuggle;
        ca.action_smuggle_offset = Vector3::ZERO;
        ca.action_smuggle_sustain = Vector3::ZERO;
        ca.action_smuggle_sustain_offset = Vector3::ZERO;
        ca.movement_smuggle = Vector3::ZERO;
        ca.movement_smuggle_offset = Vector3::ZERO;
        ca.incoming_movement = self.spatial.movement;
        ca.outgoing_movement = Self::calculate_outgoing_movement(&positions);
        ca.positions = positions;
        ca.position_offset = Vector3::ZERO;
        ca.originating_command = *command;
        ca.trick = command.trick;
        ca.trick_ball = tb;
        w.on_trick_start(p, command.trick, fake);
        true
    }

    fn select_anim(&mut self, w: &mut dyn World, command: &PlayerCommand, local_interrupt: InterruptAnim, prefer_pass_and_shot: bool) -> bool {
        let p = self.player;
        let mit = self.mental_image_time;
        let ft = command.desired_function_type;
        if ft == FunctionType::BallControl && command.trick != 0 {
            return self.select_trick(w, command, local_interrupt);
        }
        let ball_fn = !matches!(ft, FunctionType::Movement | FunctionType::Trip | FunctionType::Special | FunctionType::Sliding);
        if ball_fn {
            if (w.mental_ball_prediction(mit, 200).get_2d() - self.spatial.position).length() > BALL_DISTANCE_OPTIMIZE_THRESHOLD {
                return false;
            }
            let bp80 = w.mental_ball_prediction(mit, DEFAULT_TOUCH_OFFSET_MS as i32).get_2d();
            if (bp80 - self.spatial.position).length() > 2.0
                && (bp80 - (w.player_position(p) + w.player_movement(p) * (DEFAULT_TOUCH_OFFSET_MS as f32 * 0.001))).length()
                    > (w.mental_ball_prediction(mit, 0).get_2d() - w.player_position(p)).length()
            {
                return false;
            }
        }
        if ball_fn && ft != FunctionType::Deflect && w.ball_retainer() != Some(p) && (w.mental_ball_prediction(mit, 1000) - w.ball_predict(1000)).length() > 2.0 {
            return false;
        }
        if local_interrupt == InterruptAnim::ReQueue {
            let cft = self.current_anim.function_type;
            let focus_distance = w
                .designated_possession_player()
                .map(|d| (w.player_position(d) - self.spatial.position).length())
                .unwrap_or(0.0);
            let efc = self.cur().effective_frame_count();
            let fnum = self.current_anim.frame_num;
            use FunctionType as F;
            if cft != F::Movement && ft == F::Movement {
                return false;
            }
            if cft == F::Movement && ft == F::Movement && (w.has_possession(p) || focus_distance > 12.0) {
                return false;
            }
            if cft == F::Movement && ft == F::Movement && fnum + MIN_REMAINING_MOVEMENT_REQUEUE_FRAMES > efc {
                return false;
            }
            if cft == F::Movement && ft == F::Movement && (!ALLOW_MOVEMENT_REQUEUE || self.requeue_delay_frames > 0) {
                return false;
            }
            if cft == F::BallControl && ft == F::BallControl && (!ALLOW_BALL_CONTROL_REQUEUE || fnum > MAX_BALL_CONTROL_REQUEUE_FRAME || self.requeue_delay_frames > 0) {
                return false;
            }
            if cft == F::BallControl && ft == F::Trap {
                return false;
            }
            let tf = self.current_anim.touch_frame;
            if cft == F::Trap && (ft == F::Trap || ft == F::BallControl) && (!ALLOW_TRAP_REQUEUE || fnum + MIN_REMAINING_TRAP_REQUEUE_FRAMES > tf || self.requeue_delay_frames > 0) {
                return false;
            }
            let oc = &self.current_anim.originating_command;
            if oc.desired_function_type == ft
                && ((oc.desired_direction * oc.desired_velocity_float) - (command.desired_direction * command.desired_velocity_float)).length() < 1.5
            {
                return false;
            }
            if (cft == F::Movement && ft == F::Movement) || (cft == F::BallControl && ft == F::BallControl) || (cft == F::Trap && ft == F::BallControl) || (cft == F::Trap && ft == F::Trap) {
                let planned = self.current_anim.outgoing_movement - self.current_anim.incoming_movement;
                let desired = (command.desired_direction * command.desired_velocity_float) - self.spatial.movement;
                if (desired.dot(&planned) > 0.0 && desired.distance(&planned) < 4.0) || desired.dot(&planned) > 0.8 || desired.distance(&planned) < 2.0 {
                    return false;
                }
            }
            if cft == F::Movement
                && ft == F::BallControl
                && (w.actual_time_ms() - w.last_touch_time_ms(p) < 600 && w.last_touch_type(p) == TouchType::IntentionalKicked)
                && w.has_possession(p)
            {
                let change = (self.spatial.movement - (command.desired_direction * command.desired_velocity_float)).length();
                if change < 1.0 {
                    return false;
                }
            }
        }
        if local_interrupt != InterruptAnim::ReQueue || self.current_anim.frame_num > 12 {
            self.calculate_factual_spatial_state();
        }
        let mut q = CrudeSelectionQuery {
            by_function_type: true,
            function_type: ft,
            ..Default::default()
        };
        if q.function_type == FunctionType::LongPass {
            q.function_type = FunctionType::ShortPass;
        }
        if command.touch_info.desired_power != 0.0 {
            q.by_outgoing_ball_direction = true;
            q.outgoing_ball_direction = command.touch_info.desired_direction.rotated2d(-self.spatial.angle);
        }
        q.by_incoming_velocity = true;
        q.incoming_velocity = self.spatial.enum_velocity;
        if q.function_type != FunctionType::Movement && q.incoming_velocity == Velocity::Dribble {
            q.incoming_velocity = Velocity::Walk;
        }
        q.incoming_velocity_strict = false;
        if q.function_type != FunctionType::Movement && q.function_type != FunctionType::BallControl {
            q.incoming_velocity_force_linearity = false;
            if q.function_type != FunctionType::Deflect {
                q.incoming_velocity_no_dribble_to_sprint = true;
                if !matches!(q.function_type, FunctionType::ShortPass | FunctionType::LongPass | FunctionType::HighPass | FunctionType::Shot) {
                    q.incoming_velocity_force_linearity = true;
                    q.incoming_velocity_no_dribble_to_idle = true;
                }
            }
        } else {
            q.incoming_velocity_strict = true;
        }
        q.by_incoming_body_direction = true;
        q.incoming_body_direction = self.spatial.rel_body_direction_vec;
        if q.function_type != FunctionType::Movement {
            q.incoming_body_direction_strict = false;
            q.incoming_body_direction_force_linearity = q.function_type != FunctionType::Deflect && q.function_type != FunctionType::BallControl;
        } else {
            q.incoming_body_direction_strict = true;
        }
        let cur_out_special = self.cur().vars.outgoing_special_state().to_string();
        if command.use_desired_look_at && cur_out_special.is_empty() && w.ball_retainer() != Some(p) {
            let look = (command.desired_look_at - self.spatial.position).normalized_or(self.spatial.direction_vec);
            q.look_at_vec_rel = look.rotated2d(-self.spatial.angle);
            q.by_side = true;
        }
        if command.only_deflect_anims_that_pickup_ball {
            q.by_pickup_ball = true;
            q.pickup_ball = true;
        }
        if matches!(ft, FunctionType::Trap | FunctionType::Interfere | FunctionType::Deflect) {
            q.by_incoming_ball_direction = true;
            q.incoming_ball_direction = (w.mental_ball_prediction(mit, 180) - w.mental_ball_prediction(mit, 120)).rotated2d(-self.spatial.angle).normalized0();
        }
        q.allow_last_ditch_anims = w.allow_last_ditch(p, true);
        if ft == FunctionType::Trip {
            q.by_trip_type = true;
            q.trip_type = command.trip_type;
        }
        q.properties.set("incoming_special_state", &cur_out_special);
        if w.ball_retainer() == Some(p) {
            let ors = self.cur().variable("outgoing_retain_state").to_string();
            q.properties.set("incoming_retain_state", &ors);
        }
        if command.use_special_var1 {
            q.properties.set_specialvar1(command.special_var1 as f32);
        }
        if command.use_special_var2 {
            q.properties.set_specialvar2(command.special_var2 as f32);
        }
        if !cur_out_special.is_empty() {
            q.incoming_velocity = Velocity::Idle;
        }
        let mut ds = DataSet::new();
        self.anims.crude_selection(&mut ds, &q);
        if ds.is_empty() {
            if ft == FunctionType::Movement {
                let id = self.get_idle_movement_anim_id();
                ds.push(id);
            } else {
                return false;
            }
        }
        if command.use_desired_movement {
            let rel = command.desired_direction.rotated2d(-self.spatial.angle);
            self.set_movement_similarity_predicate(rel, float_to_enum_velocity(command.desired_velocity_float));
            self.p_look_at = command.desired_look_at;
            match ft {
                FunctionType::Movement => {
                    self.keep_best_direction_anims(&mut ds, command, true, 0.0, 0, -1);
                    if command.use_desired_look_at {
                        self.keep_best_body_direction_anims(&mut ds, command, true, 0.0);
                    }
                }
                FunctionType::BallControl => {
                    let strict = !w.allow_last_ditch(p, true);
                    if command.use_desired_look_at {
                        self.keep_best_body_direction_anims(&mut ds, command, strict, 0.0);
                    }
                    self.keep_best_direction_anims(&mut ds, command, strict, 0.0, 0, -1);
                }
                FunctionType::Trap => {
                    let mut strict = true;
                    if w.allow_last_ditch(p, false) || self.high_or_bouncy_ball(w) {
                        strict = false;
                    }
                    let aba = 0.3 * PI;
                    self.keep_best_direction_anims(&mut ds, command, strict, aba, 2, -1);
                    if command.use_desired_look_at {
                        self.keep_best_body_direction_anims(&mut ds, command, strict, aba);
                    }
                    if !self.high_or_bouncy_ball(w) && !q.allow_last_ditch_anims {
                        let desired_movement = command.desired_direction * command.desired_velocity_float;
                        let best = self.anim(ds[0]);
                        let best_mov = best.outgoing_movement().rotated2d(self.spatial.angle);
                        let cdd = command.desired_direction.dot(&self.spatial.direction_vec);
                        let mut allow = true;
                        let ad = best.outgoing_direction().rotated2d(self.spatial.angle).angle2d_to(&command.desired_direction).abs();
                        if ad > 0.375 * PI {
                            allow = false;
                        }
                        let dbd = best_mov - desired_movement;
                        if (dbd.length() > WALK_VELOCITY + 0.5 && cdd > 0.0) || (dbd.length() > SPRINT_VELOCITY + 0.5 && cdd <= 0.0) {
                            allow = false;
                        }
                        if !allow {
                            return false;
                        }
                    }
                }
                FunctionType::Interfere => {
                    let strict = command.strict_movement == StrictMovement::True;
                    self.keep_best_direction_anims(&mut ds, command, strict, 0.3 * PI, 1, -1);
                    if command.use_desired_look_at {
                        self.keep_best_body_direction_anims(&mut ds, command, strict, 0.3 * PI);
                    }
                }
                _ => {}
            }
        }
        stable_sort(&mut ds, |a, b| self.compare_priority_variable(a, b));
        let mut idle_level = 0.0;
        if !w.is_in_play() {
            idle_level = 2.0;
        }
        if w.is_in_set_piece() || (w.ball_predict(200) - self.spatial.position).length() > 16.0 {
            idle_level = 1.0;
        }
        self.p_idle = idle_level;
        stable_sort(&mut ds, |a, b| self.compare_idle_variable(a, b));
        self.p_desired_foot = self.spatial.foot;
        stable_sort(&mut ds, |a, b| self.compare_foot_similarity(a, b));
        if ft != FunctionType::BallControl {
            self.p_rel_incoming_body_direction = self.spatial.rel_body_direction_vec;
            stable_sort(&mut ds, |a, b| self.compare_incoming_body_direction_similarity(a, b));
        }
        self.p_incoming_velocity = self.spatial.enum_velocity;
        stable_sort(&mut ds, |a, b| self.compare_incoming_velocity_similarity(a, b));
        if command.use_desired_trip_direction {
            self.p_rel_desired_trip_direction = command.desired_trip_direction.rotated2d(-self.spatial.angle);
            stable_sort(&mut ds, |a, b| self.compare_trip_direction_similarity(a, b));
            // WKick: nach einer Grätsche liegt man (GF hat für langsames Tempo nur Typ-2-Stürze)
            if self.trip_hard {
                let lies = |i: usize| !self.anim(i).vars.outgoing_special_state().is_empty();
                stable_sort(&mut ds, |a, b| lies(a) && !lies(b));
            }
        }
        if ft != FunctionType::Movement {
            stable_sort(&mut ds, |a, b| self.compare_baseanim_similarity(a, b));
        }
        if ft == FunctionType::Deflect {
            stable_sort(&mut ds, |a, b| self.compare_catch_or_deflect(a, b));
        }
        // WKick-Ergänzung: Gehen unter Dribbeltempo. GF kennt unter 1,8 m/s nur Stehen; die eigenen
        // Gehbewegungen (Kennzeichen wkick_walk, Geschwindigkeitsklasse „idle“) stehen in derselben
        // Sammlung und kommen nur für Gehtempo bzw. zum Anhalten aus dem Gehen dran.
        if ft == FunctionType::Movement && !ds.is_empty() {
            let want_v = if command.use_desired_movement { command.desired_velocity_float } else { 0.0 };
            let cur_v = self.spatial.float_velocity;
            let slow = want_v >= WKICK_WALK_MIN && float_to_enum_velocity(want_v) == Velocity::Idle;
            let stopping = !slow && cur_v > 0.8 && self.spatial.enum_velocity == Velocity::Idle;
            let anims = self.anims.clone();
            if slow || stopping {
                let rel = command.desired_direction.rotated2d(-self.spatial.angle);
                let score = |i: usize| {
                    let a = anims.anim(i);
                    // echtes Tempo aus dem Laufweg (GF rundet auf seine vier Tempoklassen)
                    let pc = &anims.position_cache[i];
                    let vin = calculate_movement_at_frame(pc, 1, 1).length();
                    let mout = calculate_movement_at_frame(pc, pc.len().saturating_sub(1), 1);
                    let vout = mout.length();
                    let mut s = (vout - want_v).abs() + (vin - cur_v).abs() * 0.5;
                    if slow && vout > 0.3 {
                        s += mout.normalized_or(vfwd()).angle2d_to(&rel).abs() / PI * 3.0;
                    }
                    if !a.is_wkick_walk() {
                        s += 1.0;
                    }
                    s
                };
                // im Gehen streng abwechselnd links/rechts (GF ignoriert den Fuß in der Stehklasse;
                // ein zweimal gleicher Schritt lässt das Bein springen)
                let walking = anims.anim(self.current_anim.id).is_wkick_walk() && cur_v > 0.3;
                if walking {
                    let foot = self.spatial.foot;
                    let ok = |i: usize| {
                        let a = anims.anim(i);
                        !a.is_wkick_walk() || a.current_foot == foot
                    };
                    if ds.iter().any(|&i| anims.anim(i).is_wkick_walk() && ok(i)) {
                        ds.retain(|&i| ok(i));
                    }
                }
                let sc: Vec<(usize, f32)> = ds.iter().map(|&i| (i, score(i))).collect();
                let of = |i: usize| sc.iter().find(|x| x.0 == i).map(|x| x.1).unwrap_or(0.0);
                stable_sort(&mut ds, |a, b| of(a) < of(b));
            } else if ds.iter().any(|&i| !anims.anim(i).is_wkick_walk()) {
                ds.retain(|&i| !anims.anim(i).is_wkick_walk());
            }
        }
        let mut selected: Option<usize> = None;
        let mut positions_tmp: Vec<Vector3> = vec![];
        let mut touch_frame_tmp = -1;
        let mut touch_pos_tmp = Vector3::ZERO;
        let mut action_smuggle_tmp = Vector3::ZERO;
        let mut rotation_smuggle_tmp = 0.0f32;
        if ds.is_empty() && ft == FunctionType::Movement {
            let id = self.get_idle_movement_anim_id();
            ds.push(id);
        }
        let mut desired_body_direction_rel = vfwd();
        if command.use_desired_look_at {
            desired_body_direction_rel = (command.desired_look_at - (self.spatial.position + self.spatial.movement * 0.1)).normalized_or(vfwd()).rotated2d(-self.spatial.angle);
        }
        let desired_movement = command.desired_direction * command.desired_velocity_float;
        match ft {
            FunctionType::Movement | FunctionType::Trip | FunctionType::Special => {
                let id = ds[0];
                let (_, rs) = self.calculate_physics_vector(w, id, command.use_desired_movement, desired_movement, command.use_desired_look_at, desired_body_direction_rel, &mut positions_tmp);
                rotation_smuggle_tmp = rs;
                selected = Some(id);
            }
            FunctionType::BallControl => {
                if self.need_touch(w, ds[0], command) {
                    selected = self.get_best_cheatable_anim_id(
                        w,
                        &ds,
                        command,
                        desired_body_direction_rel,
                        &mut positions_tmp,
                        &mut touch_frame_tmp,
                        &mut touch_pos_tmp,
                        &mut action_smuggle_tmp,
                        &mut rotation_smuggle_tmp,
                        prefer_pass_and_shot,
                    );
                }
            }
            FunctionType::Trap | FunctionType::Interfere | FunctionType::Deflect => {
                selected = self.get_best_cheatable_anim_id(
                    w,
                    &ds,
                    command,
                    desired_body_direction_rel,
                    &mut positions_tmp,
                    &mut touch_frame_tmp,
                    &mut touch_pos_tmp,
                    &mut action_smuggle_tmp,
                    &mut rotation_smuggle_tmp,
                    prefer_pass_and_shot,
                );
            }
            FunctionType::ShortPass | FunctionType::LongPass | FunctionType::HighPass | FunctionType::Shot => {
                selected = self.get_best_cheatable_anim_id(
                    w,
                    &ds,
                    command,
                    desired_body_direction_rel,
                    &mut positions_tmp,
                    &mut touch_frame_tmp,
                    &mut touch_pos_tmp,
                    &mut action_smuggle_tmp,
                    &mut rotation_smuggle_tmp,
                    false,
                );
            }
            FunctionType::Sliding => {
                selected = self.get_best_cheatable_anim_id(
                    w,
                    &ds,
                    command,
                    desired_body_direction_rel,
                    &mut positions_tmp,
                    &mut touch_frame_tmp,
                    &mut touch_pos_tmp,
                    &mut action_smuggle_tmp,
                    &mut rotation_smuggle_tmp,
                    false,
                );
                if selected.is_none() && !ds.is_empty() {
                    let id = ds[0];
                    let (_, rs) = self.calculate_physics_vector(w, id, command.use_desired_movement, desired_movement, command.use_desired_look_at, desired_body_direction_rel, &mut positions_tmp);
                    rotation_smuggle_tmp = rs;
                    selected = Some(id);
                }
            }
            _ => {}
        }
        if local_interrupt == InterruptAnim::ReQueue && selected.is_some() && self.current_anim.positions.len() > 1 && positions_tmp.len() > 1 {
            let sel = self.anim(selected.unwrap());
            let c = self.cur();
            if self.current_anim.function_type == ft
                && ((float_to_enum_velocity(c.outgoing_velocity()) != Velocity::Idle && c.vars.quadrant_id() == sel.vars.quadrant_id())
                    || ((float_to_enum_velocity(c.outgoing_velocity()) == Velocity::Idle && float_to_enum_velocity(sel.outgoing_velocity()) == Velocity::Idle)
                        && (force_into_preferred_direction_angle(c.outgoing_angle()) - force_into_preferred_direction_angle(sel.outgoing_angle())).abs() < 0.06 * PI))
            {
                selected = None;
            }
        }
        if let Some(id) = selected {
            self.previous_anim_frame_num = self.current_anim.frame_num;
            self.previous_anim_function_type = self.current_anim.function_type;
            self.current_anim.id = id;
            self.current_anim.function_type = ft;
            self.current_anim.frame_num = 0;
            self.current_anim.touch_frame = touch_frame_tmp;
            self.current_anim.originating_interrupt = local_interrupt;
            self.current_anim.touch_pos = touch_pos_tmp;
            let mult = if ft == FunctionType::Movement { 1.0 } else { 0.5 };
            self.current_anim.rotation_smuggle.begin = clamp(
                modulate_into_range(-PI, PI, self.spatial.rel_body_angle_nonquantized - self.anim(id).incoming_body_angle()) * BODY_ROTATION_SMOOTHING_FACTOR,
                -BODY_ROTATION_SMOOTHING_MAX_ANGLE * mult,
                BODY_ROTATION_SMOOTHING_MAX_ANGLE * mult,
            );
            self.current_anim.rotation_smuggle.end = rotation_smuggle_tmp;
            self.current_anim.rotation_smuggle_offset = 0.0;
            self.current_anim.action_smuggle = action_smuggle_tmp;
            self.current_anim.action_smuggle_offset = Vector3::ZERO;
            self.current_anim.action_smuggle_sustain = Vector3::ZERO;
            self.current_anim.action_smuggle_sustain_offset = Vector3::ZERO;
            self.current_anim.movement_smuggle = Vector3::ZERO;
            self.current_anim.movement_smuggle_offset = Vector3::ZERO;
            self.current_anim.incoming_movement = self.spatial.movement;
            self.current_anim.outgoing_movement = Self::calculate_outgoing_movement(&positions_tmp);
            self.current_anim.positions = positions_tmp;
            self.current_anim.position_offset = Vector3::ZERO;
            self.current_anim.originating_command = *command;
            self.current_anim.trick = 0;
            self.current_anim.movement_smuggle = self.calculate_movement_smuggle(w);
            self.current_anim.movement_smuggle_offset = Vector3::ZERO;
            return true;
        }
        false
    }

    fn need_touch(&self, w: &dyn World, anim_id: usize, command: &PlayerCommand) -> bool {
        let anim = self.anim(anim_id);
        // GF: FloatToEnumVelocity(anim->GetOutgoingVelocity() != e_Velocity_Idle) – Vergleich im Argument
        let flag = if anim.outgoing_velocity() != 0.0 { 1.0 } else { 0.0 };
        if float_to_enum_velocity(flag) != Velocity::Idle {
            return true;
        }
        if command.desired_velocity_float > IDLE_DRIBBLE_SWITCH {
            return true;
        }
        if w.ball_movement().length().abs() > 2.0 {
            return true;
        }
        let mut am = anim.outgoing_movement().rotated2d(self.spatial.angle) * 0.3 + self.spatial.movement * 0.7;
        let av = am.length();
        am.normalize_or(self.spatial.direction_vec);
        am *= self.spatial.movement.length() * 0.8 + av * 0.2;
        let mit = self.mental_image_time;
        let bm = (w.mental_ball_prediction(mit, 250).get_2d() - w.mental_ball_prediction(mit, 240).get_2d()) * 100.0;
        if anim.outgoing_angle().abs() > 0.125 * PI {
            return true;
        }
        if (am - bm).length() >= 2.0 {
            return true;
        }
        let vd = am.length() - bm.length();
        if !(-1.4..0.7).contains(&vd) {
            return true;
        }
        if float_to_enum_velocity(anim.outgoing_velocity()) != Velocity::Idle {
            let ad = am.normalized_or(self.spatial.direction_vec).dot(&bm.normalized_or(self.spatial.direction_vec));
            if ad < 0.975 {
                return true;
            }
        }
        false
    }

    #[allow(clippy::too_many_arguments)]
    fn body_ball_distance_advantage(
        &self,
        anim: &Animation,
        anim_touch_movement: Vector3,
        touch_movement: Vector3,
        incoming_movement: Vector3,
        outgoing_movement: Vector3,
        outgoing_angle: f32,
        body_pos: Vector3,
        ffo: Vector3,
        anim_ball_pos_2d: Vector3,
        actual_ball_pos_2d: Vector3,
        radius_factor: f32,
        radius_cheat_distance: f32,
    ) -> f32 {
        let touch_velocity = touch_movement.length();
        let anim_touch_velocity = anim_touch_movement.length();
        let _highest_touch = anim_touch_velocity.max(touch_velocity);
        let incoming_velocity = incoming_movement.length();
        let outgoing_velocity = outgoing_movement.length();
        let avg_in_out = (incoming_movement + outgoing_movement).length() * 0.5;
        let velocity_change = outgoing_velocity - incoming_velocity;
        let velocity_change_mps = velocity_change / (anim.frame_count() as f32 * 0.01);
        let body_anim_ball_bonus = 1.0 - curve(normalized_clamp(((body_pos + ffo.normalized0() * 0.1) - anim_ball_pos_2d).length(), 0.0, 0.7), 0.7);
        let body_actual_ball_bonus = 1.0 - curve(normalized_clamp(((body_pos + ffo.normalized0() * 0.1) - actual_ball_pos_2d).length(), 0.0, 0.7), 0.4);
        let velocity_bonus = 1.0 - normalized_clamp(avg_in_out, IDLE_VELOCITY, SPRINT_VELOCITY);
        let velocity_change_bonus = 1.0 - normalized_clamp(velocity_change_mps / 20.0, -1.0, 1.0);
        let mut radius = radius_factor;
        radius *= 1.0 + 1.0 * body_anim_ball_bonus + 0.6 * body_actual_ball_bonus + 0.8 * body_anim_ball_bonus * body_actual_ball_bonus + 0.0 * velocity_change_bonus + 1.0 * velocity_bonus;
        let eff = radius_cheat_distance;
        let outgoing_direction = if float_to_enum_velocity(outgoing_movement.length()) == Velocity::Idle { vfwd().rotated2d(outgoing_angle) } else { outgoing_movement.normalized() };
        let behind_unscaled = -(incoming_movement * 0.1 + touch_movement * 0.2 + outgoing_movement * 0.7);
        let mut behind = behind_unscaled.normalized0() * normalized_clamp(behind_unscaled.length(), 0.0, SPRINT_VELOCITY).powf(0.5);
        let mut dot = vfwd().dot(&outgoing_direction);
        dot = 0.5 + clamp(dot * 0.5 + 0.5, 0.0, 1.0) * 0.5;
        behind *= dot;
        let mut anim_to_actual = actual_ball_pos_2d - anim_ball_pos_2d;
        {
            let sav_unscaled = incoming_movement;
            let sav = sav_unscaled.normalized_or(outgoing_direction);
            let to_straight = vfwd().angle2d_to(&sav);
            anim_to_actual.rotate2d(to_straight);
            let lrf = 0.6 - 0.3 * normalized_clamp(sav_unscaled.length(), IDLE_VELOCITY, SPRINT_VELOCITY).powf(0.7);
            anim_to_actual.c[0] /= lrf;
            radius *= (1.0 / lrf).powf(0.5);
            anim_to_actual.rotate2d(-to_straight);
        }
        let adapted = anim_ball_pos_2d + anim_to_actual;
        let rcbb = 0.6f32;
        let behind_center = anim_ball_pos_2d + behind * (radius + eff * rcbb) * CHEAT_FACTOR;
        let allowed = (radius + eff) * CHEAT_FACTOR + CHEAT_DISTANCE_BONUS;
        if adapted.distance(&behind_center) > allowed {
            0.0
        } else {
            1.0
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn get_best_cheatable_anim_id(
        &self,
        w: &dyn World,
        sorted: &DataSet,
        command: &PlayerCommand,
        desired_body_direction_rel: Vector3,
        positions_ret: &mut Vec<Vector3>,
        anim_touch_frame_ret: &mut i32,
        touch_pos_ret: &mut Vector3,
        action_smuggle_ret: &mut Vector3,
        rotation_smuggle_ret: &mut f32,
        prefer_pass_and_shot: bool,
    ) -> Option<usize> {
        let p = self.player;
        if w.ball_retainer().is_some() && w.ball_retainer() != Some(p) {
            return None;
        }
        if sorted.is_empty() {
            return None;
        }
        let incoming_movement = self.spatial.movement.rotated2d(-self.spatial.angle);
        let mut best: Option<usize> = None;
        let mut best_action_smuggle_2d = Vector3::ZERO;
        let desired_movement = command.desired_direction * command.desired_velocity_float;
        let player_height = w.height(p);
        let function_type = string_to_function_type(self.anim(sorted[0]).anim_type);
        let mut rot_tmp = 0.0f32;
        let mut predicted_angle = 0.0f32;
        let mut found = false;
        let mit = self.mental_image_time;
        let phw = w.pitch_half_w();
        let phh = w.pitch_half_h();
        for &ai in sorted.iter() {
            if found {
                break;
            }
            let anim = self.anim(ai);
            let is_base = anim.vars.baseanim();
            let orig_pc = self.pos_cache(ai);
            let (_, rs) = self.calculate_physics_vector(w, ai, command.use_desired_movement, desired_movement, command.use_desired_look_at, desired_body_direction_rel, positions_ret);
            rot_tmp = rs;
            predicted_angle = modulate_into_range(-PI, PI, anim.outgoing_angle() + rot_tmp);
            let outgoing_movement = Self::calculate_outgoing_movement(positions_ret).rotated2d(-self.spatial.angle);
            let adapted_outgoing_movement = outgoing_movement;
            let fe = match &anim.football {
                Some(f) => f,
                None => continue,
            };
            let total = fe.touch_count() as i32;
            let mut ids: Vec<i32> = vec![];
            let mut i = total / 2;
            while i > -1 {
                ids.push(i);
                i -= 1;
            }
            for i in (total / 2 + 1)..total {
                ids.push(i);
            }
            let default_touch_frame = atoi(anim.variable("touchframe"));
            let mut touch_num = 0;
            while touch_num < total && !found {
                let Some((mut anim_ball_pos, anim_touch_frame)) = fe.touch(ids[touch_num as usize] as usize) else {
                    touch_num += 1;
                    continue;
                };
                if w.ball_retainer() != Some(p) {
                    let abs_ball = w.ball_predict(anim_touch_frame * 10);
                    if abs_ball.c[0].abs() > phw + LINE_HALF_W + 0.11 || abs_ball.c[1].abs() > phh + LINE_HALF_W + 0.11 {
                        touch_num += 1;
                        continue;
                    }
                }
                let atf = anim_touch_frame.clamp(0, positions_ret.len() as i32 - 1) as usize;
                let touch_movement = calculate_movement_at_frame(positions_ret, atf, 1).rotated2d(-self.spatial.angle);
                let anim_touch_movement = calculate_movement_at_frame(orig_pc, (anim_touch_frame as usize).min(orig_pc.len() - 1), 1);
                let mut ball_pos = w.mental_ball_prediction(mit, anim_touch_frame * 10);
                let mut ball_movement = (w.mental_ball_prediction(mit, anim_touch_frame * 10 + 10) - w.mental_ball_prediction(mit, anim_touch_frame * 10)) * 100.0;
                ball_pos = (ball_pos - self.spatial.position).rotated2d(-self.spatial.angle);
                ball_movement = ball_movement.rotated2d(-self.spatial.angle);
                let mut body_pos = positions_ret[atf].rotated2d(-self.spatial.angle);
                body_pos.c[2] = 0.0;
                let (abr, abp, _) = anim.get_key_frame(BodyPart::Player, anim_touch_frame).unwrap_or_default();
                let (_, _, z) = abr.angles();
                let anim_ball_height = anim_ball_pos.c[2];
                anim_ball_pos = (anim_ball_pos - abp) + positions_ret[atf].rotated2d(-self.spatial.angle);
                anim_ball_pos.c[2] = anim_ball_height * (player_height / DEFAULT_PLAYER_HEIGHT);
                if USE_CONTINUOUS_BALL_CHECK {
                    let l0 = ball_pos - ball_movement * 0.006;
                    let l1 = ball_pos + ball_movement * 0.003;
                    let u = clamp(line_closest(l0, l1, anim_ball_pos), 0.0, 1.0);
                    ball_pos = l0 + (l1 - l0) * u;
                }
                let asv3 = ball_pos - anim_ball_pos;
                let asv2 = asv3.get_2d();
                let mut bdz = asv3.c[2].abs();
                bdz *= 1.0 - clamp(((anim_ball_pos.c[2] as f64 - 0.11) * 0.3) as f32, 0.0, 0.2);
                bdz *= 1.0 - clamp(((ball_pos.c[2] as f64 - 0.11) * 0.4) as f32, 0.0, 0.3);
                if ball_pos.c[2] > 1.8 && ball_pos.c[2] > anim_ball_pos.c[2] + 0.12 {
                    bdz *= 2.0;
                }
                if ball_pos.c[2] > 2.6 && ball_pos.c[2] > anim_ball_pos.c[2] + 0.08 {
                    bdz *= 20.0;
                }
                if function_type == FunctionType::Deflect {
                    bdz *= 0.8;
                }
                if w.ball_retainer() == Some(p) {
                    bdz = 0.0;
                }
                if ball_pos.c[2] < 0.5 && is_base {
                    bdz = (bdz - 0.15).max(0.0);
                }
                if bdz < 0.22 {
                    let mut awk = normalized_clamp((default_touch_frame - anim_touch_frame).abs() as f32, 0.0, 4.0);
                    awk = awk.powf(2.0) * 0.5;
                    let mut tff = anim_touch_frame as f32 / 24.0;
                    tff = tff.powf(0.7);
                    if tff > 1.0 {
                        tff = 1.0 + (tff - 1.0) * 0.5;
                    }
                    let mut rco = 0.0f32;
                    let mut rf = 0.3 * (1.0 - awk);
                    match function_type {
                        FunctionType::Deflect => {
                            rf *= 1.8;
                            rco += 0.4;
                        }
                        FunctionType::Sliding => {
                            rf *= 0.2;
                            rco = 0.0;
                        }
                        FunctionType::Interfere => {
                            rf *= 1.4;
                            rco += 0.2;
                        }
                        FunctionType::ShortPass | FunctionType::LongPass | FunctionType::HighPass | FunctionType::Shot => {
                            rf *= 1.3;
                            rco += 0.15;
                        }
                        _ => {}
                    }
                    if matches!(function_type, FunctionType::Trap | FunctionType::BallControl) && prefer_pass_and_shot {
                        rf *= 0.3;
                    }
                    rco *= 1.0 - awk;
                    let touch_velo = touch_movement.length();
                    let mut ffo = get_front_of_foot_offset_rel(touch_velo, z, ball_pos.c[2]);
                    if float_to_enum_velocity(touch_velo) != Velocity::Idle {
                        ffo.rotate2d(fix_angle(touch_movement.normalized_or(vfwd()).angle2d()));
                    }
                    let ltb = curve(w.last_touch_bias(p, 600, Some(w.actual_time_ms() + anim_touch_frame as i64 * 10)), 1.0);
                    if ltb > 0.0 {
                        let f = 1.0 - ltb * 0.97 * (1.0 - w.stats(p).ballcontrol * 0.1);
                        rf *= f;
                        rco *= f;
                    }
                    let tfr = rf * tff;
                    let adv = self.body_ball_distance_advantage(
                        anim,
                        anim_touch_movement,
                        touch_movement,
                        incoming_movement,
                        adapted_outgoing_movement,
                        predicted_angle,
                        body_pos,
                        ffo,
                        anim_ball_pos.get_2d(),
                        ball_pos.get_2d(),
                        tfr,
                        rco,
                    );
                    if adv >= 1.0 || w.ball_retainer() == Some(p) {
                        found = true;
                        best = Some(ai);
                        best_action_smuggle_2d = asv2;
                        *anim_touch_frame_ret = anim_touch_frame;
                    }
                }
                touch_num += 1;
            }
            if found {
                // positions_ret gehört zur gefundenen Bewegung
                break;
            }
        }
        if found {
            *touch_pos_ret = w.mental_ball_prediction(mit, *anim_touch_frame_ret * 10);
            let full = best_action_smuggle_2d.rotated2d(self.spatial.angle);
            let mut asr = full;
            if ENABLE_ACTION_SMUGGLE_DISCARD {
                let mut sd = asr.length();
                let mut acddm = CHEAT_DISCARD_DISTANCE_MULTIPLIER;
                if function_type != FunctionType::BallControl {
                    acddm *= 0.8;
                }
                if touch_pos_ret.c[2] > 0.5 {
                    acddm *= 0.7;
                }
                if touch_pos_ret.c[2] > 1.0 {
                    acddm *= 0.7;
                }
                let mut bonus = 0.0f32;
                if function_type == FunctionType::Interfere {
                    bonus += 0.1;
                }
                sd = clamp(sd - (CHEAT_DISCARD_DISTANCE + bonus), 0.0, 100.0);
                sd *= 1.0 - acddm;
                sd = sd.min(asr.length() - MAX_SMUGGLE_DISCARD_DISTANCE);
                if w.ball_retainer() == Some(p) {
                    sd = 0.0;
                }
                asr = asr.normalized0() * sd;
                if DISCARD_FORWARD_SMUGGLE {
                    let to_straight = self.spatial.angle + predicted_angle;
                    asr.rotate2d(-to_straight);
                    let shorten = 0.02f32;
                    let aom = Self::calculate_outgoing_movement(positions_ret).rotated2d(-self.spatial.angle);
                    let mut allow = 0.25 * (1.0 - normalized_clamp(aom.length(), IDLE_VELOCITY, SPRINT_VELOCITY - 2.0).powf(0.6)) * (*anim_touch_frame_ret as f32 * 0.1);
                    if function_type != FunctionType::BallControl && function_type != FunctionType::Trap {
                        allow += 0.1;
                    }
                    if asr.c[1] < 0.0 {
                        asr.c[1] = clamp(asr.c[1] + shorten, -allow, 0.0);
                    }
                    asr.rotate2d(to_straight);
                }
                asr *= 0.7 + 0.3 * normalized_clamp(w.closest_opponent_distance(p), 0.6, 1.2);
            }
            *action_smuggle_ret = asr;
        }
        *rotation_smuggle_ret = rot_tmp;
        best
    }

    fn calculate_movement_smuggle(&self, w: &dyn World) -> Vector3 {
        if !ENABLE_MOVEMENT_SMUGGLE {
            return Vector3::ZERO;
        }
        let p = self.player;
        let team = w.team_of(p);
        let c = self.cur();
        let ca = &self.current_anim;
        if w.team_designated_possession_player(team) != Some(p)
            || w.designated_possession_player() != Some(p)
            || ca.touch_frame != -1
            || (ca.function_type == FunctionType::Trip && c.variable("triptype") != "1")
            || !c.vars.incoming_special_state().is_empty()
            || !c.vars.outgoing_special_state().is_empty()
            || !w.is_in_play()
            || w.is_in_set_piece()
            || w.ball_retainer().is_some()
        {
            return Vector3::ZERO;
        }
        let mut ttb = w.time_needed_to_get_to_ball_ms(p);
        if w.desired_time_to_ball_ms(p) > ttb {
            ttb = w.desired_time_to_ball_ms(p);
        }
        let anim_time_ms = c.frame_count() * 10;
        let future_ms = (anim_time_ms + DEFAULT_TOUCH_OFFSET_MS as i32).max(ttb);
        let pom = Self::calculate_outgoing_movement(&ca.positions);
        let (pp, pa) = self.calculate_predicted_situation();
        let mit = self.mental_image_time;
        let ball_pos = w.mental_ball_prediction(mit, future_ms);
        let ffo = get_front_of_foot_offset_rel(pom.length(), c.outgoing_body_angle(), ball_pos.c[2]).rotated2d(pa);
        let desired_ball_pos = pp + ffo;
        let mut to_desired;
        if !w.has_possession(p) {
            let l0 = w.mental_ball_prediction(mit, 0).get_2d();
            let l1 = w.mental_ball_prediction(mit, future_ms).get_2d();
            if (l1 - l0).length() < 0.5 {
                return Vector3::ZERO;
            }
            let u = line_closest(l0, l1, desired_ball_pos);
            let closest = l0 + (l1 - l0) * u;
            to_desired = closest - desired_ball_pos;
        } else {
            to_desired = ball_pos.get_2d() - desired_ball_pos;
        }
        let mut max_thresh = 250 + DEFAULT_TOUCH_OFFSET_MS as i32;
        if float_to_enum_velocity(c.outgoing_velocity()) == Velocity::Idle {
            max_thresh = 2000;
        }
        let max_effect_velocity = DRIBBLE_WALK_SWITCH;
        let max_smuggle_mps = 1.6f32;
        // GF rechnet hier unsigned: negative Differenz → sehr groß
        let diff = future_ms - (anim_time_ms + DEFAULT_TOUCH_OFFSET_MS as i32);
        if diff < 0 || diff > max_thresh {
            return Vector3::ZERO;
        }
        let tdm = to_desired / (anim_time_ms as f32 * 0.001);
        let rm = pom + tdm;
        if rm.length() > pom.length() && rm.length() > max_effect_velocity {
            return Vector3::ZERO;
        }
        to_desired.normalize_max(max_smuggle_mps * (c.effective_frame_count() as f32 * 0.01));
        let remove = 0.06f32;
        to_desired = to_desired.normalized0() * (to_desired.length() - remove).max(0.0);
        to_desired
    }

    fn get_best_possible_touch(&self, w: &mut dyn World, desired_touch: Vector3, ft: FunctionType) -> Vector3 {
        let p = self.player;
        let base = if ft == FunctionType::HighPass { 42.0 } else { 30.0 };
        let mut rt = desired_touch;
        let c = self.cur();
        let mut mpf = atof(c.variable("touch_maxpowerfactor"));
        if mpf == 0.0 {
            mpf = 1.0;
        }
        mpf = mpf * 0.7 + 0.3;
        let mut max_power = base * mpf * (1.0 - clamp(self.decaying_position_offset.length() * 2.5, 0.0, 0.25));
        max_power += w.ball_movement().length() * 0.5;
        if rt.length() > max_power {
            let missing = rt.length() - max_power;
            rt = rt.normalized0() * max_power;
            rt.c[2] += clamp(missing, 0.0, 10.0) * 0.25;
        }
        let st = w.stats(p);
        let mut df = atof(c.variable("touch_difficultyfactor"));
        if ft == FunctionType::ShortPass || ft == FunctionType::LongPass {
            df *= 1.0 - st.shortpass * 0.5;
        }
        if ft == FunctionType::HighPass {
            df *= 1.0 - st.highpass * 0.5;
        }
        let (dist_f, height_f, bm_f) = get_difficulty_factors(w, p, self.decaying_position_offset);
        let random_rotation = dist_f * 0.15 + height_f * 0.15 + bm_f * 0.3 + df * 0.5;
        let abd = vector_from_string(c.variable("balldirection")).rotated2d(self.start_angle + self.current_anim.rotation_smuggle_offset);
        if abd.length() > 0.01 {
            let bias = clamp(random_rotation * 1.5, 0.0, 1.0);
            let native = abd.normalized_or(rt).get_2d() * rt.length() + rt * v3(0.0, 0.0, 1.0);
            rt = rt * (1.0 - bias) + native * bias;
        } else {
            let r = w.random(-0.5 * PI, 0.5 * PI) * random_rotation.min(0.5);
            rt.rotate2d(r);
        }
        rt *= 1.0 - dist_f * 0.3;
        rt.c[2] += dist_f * 1.5;
        rt.c[2] += w.ball_movement().c[2] * height_f * 0.5 + height_f * 1.0;
        rt = rt * (1.0 - bm_f) + w.ball_movement() * bm_f;
        let r = w.random(0.2, 1.0);
        rt.c[2] += df * 5.0 * r;
        rt
    }

    // ------------------------------------------------------------------ Ballvektoren (humanoid_utils)

    fn get_ball_control_vector(&self, w: &mut dyn World, next_body_angle: f32, outgoing_movement: Vector3, ffo_offset: f32) -> (Vector3, f32, f32) {
        let p = self.player;
        let ca = &self.current_anim;
        let c = self.cur();
        let oc = &ca.originating_command;
        let mut physics_bias = 0.7f32;
        if !w.has_possession(p) {
            physics_bias = 0.9;
        }
        if float_to_enum_velocity(c.outgoing_velocity()) == Velocity::Idle {
            physics_bias = 1.0;
        }
        let explosiveness = 0.6f32;
        let mut max_overdrive = 1.0 * explosiveness;
        if oc.desired_velocity_float < DRIBBLE_WALK_SWITCH {
            max_overdrive = 0.0;
        }
        if oc.desired_velocity_float > WALK_SPRINT_SWITCH {
            max_overdrive = 2.0 * explosiveness;
        }
        let d1 = self.spatial.direction_vec.dot(&oc.desired_direction) * 0.5 + 0.5;
        let d2 = vfwd().rotated2d(self.next_start_angle).dot(&oc.desired_direction) * 0.5 + 0.5;
        let dotf = clamp(d1.min(d2), 0.0, 1.0);
        max_overdrive *= dotf;
        if float_to_enum_velocity(c.outgoing_velocity()) == Velocity::Idle {
            max_overdrive = 0.0;
        }
        let ob = 0.7f32;
        let mut desired_movement = oc.desired_direction * (oc.desired_velocity_float * ob + w.controller_float_velocity(p) * (1.0 - ob));
        if desired_movement.length() > WALK_SPRINT_SWITCH {
            desired_movement = desired_movement.normalized0() * stretch_sprint_to(desired_movement.length(), SPRINT_VELOCITY, w.max_velocity(p));
        }
        let velocity = clamp(desired_movement.length(), outgoing_movement.length(), outgoing_movement.length() + max_overdrive);
        desired_movement = desired_movement.normalized_or(vfwd().rotated2d(self.next_start_angle)) * velocity;
        let physics_movement = vfwd().rotated2d(self.next_start_angle) * velocity;
        let desired_velocity = desired_movement.length();
        let physics_velocity = physics_movement.length();
        let ball0 = w.ball_predict(0);
        let ffo_src = get_front_of_foot_offset_rel(physics_velocity, next_body_angle - self.spatial.angle, ball0.c[2]);
        let annoy_velo = curve(normalized_clamp(c.outgoing_velocity(), IDLE_VELOCITY, SPRINT_VELOCITY), 0.7);
        let st = w.stats(p);
        let opp_annoy = (1.0 - normalized_clamp(w.closest_opponent_distance(p), 0.5, 1.5)) * (1.0 - (st.calmness * 0.5 + st.balance * 0.3)) * annoy_velo;
        let mut ffo = vfwd().rotated2d(next_body_angle) * (ffo_src.length() + ffo_offset + opp_annoy * 3.0);
        let hfo = normalized_clamp(ball0.c[2], 0.5, 1.0) * 0.5;
        ffo += ffo_src * hfo * 0.5 + w.player_body_direction_vec(p) * hfo * 0.5;
        let ddt = normalized_clamp(desired_velocity, 0.0, SPRINT_VELOCITY).powf(2.0) * 0.60 + 0.25;
        let pdt = normalized_clamp(physics_velocity, 0.0, SPRINT_VELOCITY).powf(2.0) * 0.60 + 0.25;
        let dpb = self.next_start_pos + desired_movement * ddt + ffo;
        let ppb = self.next_start_pos + physics_movement * pdt + ffo;
        let planned = ppb * physics_bias + dpb * (1.0 - physics_bias);
        let to_planned = planned - ball0.get_2d();
        let mut ttg = ((c.effective_frame_count() - ca.frame_num) * 10) as f32 * 0.001;
        ttg += pdt * physics_bias + ddt * (1.0 - physics_bias);
        ttg += DEFAULT_TOUCH_OFFSET_MS as f32 * 0.001;
        let mut divisor = ttg * (0.38 + 0.02 * st.dribble);
        divisor *= 1.1;
        let power = (to_planned.length() / divisor).powf(0.7);
        let direction = to_planned.normalized_or(vfwd().rotated2d(next_body_angle));
        let height = clamp(0.1 + 1.5 * (power / 10.0).powf(1.6), 0.0, 1.5);
        let mut pm = 1.2 - st.ballcontrol * 0.03;
        let vb = normalized_clamp(velocity, WALK_VELOCITY, SPRINT_VELOCITY - 0.8);
        pm = 1.0 * (1.0 - vb) + pm * vb;
        let touch_vec = direction * power * pm + v3(0.0, 0.0, height);
        let backspin = 30.0f32;
        let velo = touch_vec.length();
        let vf = normalized_clamp(touch_vec.length(), 0.0, 10.0).powf(0.7);
        let dirv = (ffo.normalized0() * 0.6 + touch_vec.normalized0() * 0.4).normalized0();
        let xr = dirv.c[1] * ((2.0 * PI * velo) - (backspin * vf));
        let yr = dirv.c[0] * ((2.0 * PI * velo) - (backspin * vf));
        (touch_vec, xr, yr)
    }

    fn get_trap_vector(&self, w: &mut dyn World, next_body_angle: f32, outgoing_movement: Vector3) -> (Vector3, f32, f32) {
        let p = self.player;
        let (dist_f, height_f, bm_f) = get_difficulty_factors(w, p, self.decaying_position_offset);
        let (mut bc, xr, yr) = self.get_ball_control_vector(w, next_body_angle, outgoing_movement, dist_f);
        bc.c[2] += w.ball_movement().c[2] * height_f * 1.0 + height_f * 4.0;
        (bc * (1.0 - bm_f) + w.ball_movement() * bm_f, xr, yr)
    }

    fn get_shot_vector(&self, w: &mut dyn World, _next_body_angle: f32, _auto_direction_bias: f32) -> (Vector3, f32, f32, f32) {
        let p = self.player;
        let ca = &self.current_anim;
        let c = self.cur();
        let oc = &ca.originating_command;
        let pc = self.pos_cache(ca.id);
        let touch_movement = calculate_movement_at_frame(pc, (ca.frame_num as usize).min(pc.len() - 1), 1).rotated2d(self.spatial.angle);
        let mut touch_direction = touch_movement.normalized_or(self.spatial.direction_vec);
        let touch_velocity = touch_movement.length();
        if float_to_enum_velocity(touch_velocity) == Velocity::Idle {
            touch_direction = self.spatial.direction_vec;
        }
        let ideal = 0.2 * PI;
        let a1 = touch_direction.angle2d_to(&oc.touch_info.desired_direction.rotated2d(-ideal)).abs();
        let a2 = touch_direction.angle2d_to(&oc.touch_info.desired_direction.rotated2d(ideal)).abs();
        let angle = a1.min(a2);
        let mut dir_f = clamp(angle / PI, 0.0, 1.0);
        dir_f = curve(1.0 - dir_f, 0.8);
        let pddpf = dir_f.powf(0.8);
        let pvpf = normalized_clamp(touch_velocity, 0.0, SPRINT_VELOCITY).powf(0.3);
        let popf = 1.0 - normalized_clamp(self.decaying_position_offset.length(), 0.0, 0.1);
        let mut power_factor = 1.0 * (0.7 + pddpf * 0.3) * (0.7 + pvpf * 0.3) * (0.4 + popf * 0.6);
        power_factor = clamp(power_factor, 0.0, 1.0);
        let adp = 45.0 * (0.7 + oc.touch_info.desired_power.powf(0.5) * 0.3);
        let mut amp = atof(c.variable("touch_maxpowerfactor"));
        if amp == 0.0 {
            amp = 1.0;
        }
        let st = w.stats(p);
        let mut power = clamp(power_factor * adp, 0.0, (32.0 + st.shotpower * 13.0) * (0.2 + amp * 0.8));
        let mut pmbm = (touch_movement - w.ball_movement()).length();
        pmbm = normalized_clamp(pmbm, 0.0, 10.0);
        power *= 1.0 + pmbm * 0.2;
        let pdde = dir_f.powf(0.8);
        let pve = 1.0 - normalized_clamp((touch_velocity - DRIBBLE_VELOCITY).abs(), 0.0, 4.0);
        let poe = 1.0 - normalized_clamp(self.decaying_position_offset.length(), 0.0, 0.1);
        let pmbme = 1.0 - pmbm * (0.5 - st.volley * 0.3);
        let mut pe = 1.0 - normalized_clamp(power, 30.0, 100.0);
        pe = curve(pe, 1.0);
        let mut ease = 1.0 * (0.4 + pdde * 0.6) * (0.7 + pve * 0.3) * (0.3 + poe * 0.7) * (0.6 + pmbme * 0.4) * (0.6 + pe * 0.4);
        // WKick: Volley – Ball in der Luft ist schwerer, und es zählt, wann abgedrückt wurde
        // (zu früh = der Spieler wartet mit dem Schuss und trifft ihn schlechter); Volley-Wert hilft
        let bz = w.ball_predict(0).c[2];
        if bz > 0.3 {
            let tim = w.shot_timing_error(p, ca.touch_frame.max(0) as i64 * 10);
            let hgt = normalized_clamp(bz, 0.3, 1.3);
            let v = (tim * 0.85 + hgt * 0.25) * (1.25 - st.volley * 0.65);
            ease *= 1.0 - clamp(v, 0.0, 0.85);
            if std::env::var("WKICK_VOLLEY_DEBUG").is_ok() {
                eprintln!("volley p{p}: Höhe {bz:.2} Timing {tim:.2} Volley-Wert {:.2} → Erschwernis {v:.2}, ease {ease:.2}", st.volley);
            }
        }
        let diff = clamp(1.0 - ease, 0.0, 1.0);
        let desired_height = 0.05f32;
        let desired_shot = (oc.touch_info.desired_direction.get_2d() + v3(0.0, 0.0, desired_height)).normalized() * power;
        let mut worst_dir = oc.touch_info.desired_direction.get_2d();
        let ldb = diff * 0.8;
        worst_dir = (touch_direction * ldb + worst_dir * (1.0 - ldb)).normalized0();
        let r1 = w.random(-1.0, 1.0);
        let r2 = w.random(-1.0, 1.0);
        let r3 = w.random(-1.0, 1.0);
        worst_dir = worst_dir + v3(r1, r2, r3) * 0.5 * diff;
        worst_dir.normalize();
        let worst_height = curve(diff.powf(0.7), 0.7) * 0.7;
        let worst_power = power * (1.0 - diff.powf(0.7) * 0.5);
        let worst_shot = (worst_dir + v3(0.0, 0.0, worst_height)).normalized() * worst_power;
        let mut wcf = w.random(0.0, 1.0);
        wcf = wcf.powf(st.shot * 0.7);
        let mut shot = desired_shot * (1.0 - wcf) + worst_shot * wcf;
        let rcf = 0.3 + wcf * 0.7;
        let pcf = 0.7f32;
        let rx = w.random(-20.0, 20.0);
        let xr = -oc.touch_info.desired_direction.c[1] * 20.0 + rx * rcf;
        let ry = w.random(-20.0, 20.0);
        let yr = -oc.touch_info.desired_direction.c[0] * 20.0 + ry * rcf;
        let mut bta = self.spatial.body_direction_vec.angle2d_to(&shot) / PI;
        if bta.abs() > 0.5 {
            bta = (1.0 - bta.abs()) * sign_side(bta) as f32;
        }
        bta *= 2.0;
        let amount = bta * 0.25;
        shot.rotate2d(amount * (0.4 + 0.6 * normalized_clamp(shot.length(), 0.0, 70.0)));
        let rz = w.random(-20.0, 20.0);
        let zr = amount * -420.0 + rz * pcf;
        (shot, xr, yr, zr)
    }
}

// ------------------------------------------------------------------ freie Hilfsfunktionen

pub fn string_to_function_type(t: DefString) -> FunctionType {
    use DefString as D;
    use FunctionType as F;
    match t {
        D::Movement => F::Movement,
        D::BallControl => F::BallControl,
        D::Trap => F::Trap,
        D::ShortPass => F::ShortPass,
        D::LongPass => F::LongPass,
        D::HighPass => F::HighPass,
        D::Shot => F::Shot,
        D::Deflect => F::Deflect,
        D::Catch => F::Catch,
        D::Interfere => F::Interfere,
        D::Trip => F::Trip,
        D::Sliding => F::Sliding,
        D::Special => F::Special,
        _ => F::None,
    }
}

pub fn get_touch_type_for_body_part(name: &str) -> TouchType {
    if name.contains("foot") || name.contains("lowerleg") {
        TouchType::IntentionalKicked
    } else {
        TouchType::IntentionalNonkicked
    }
}

pub fn calculate_bias_for_fast_cornering(current_movement: Vector3, desired_movement: Vector3, velo_pow: f32, bias: f32) -> f32 {
    let angle = desired_movement.normalized_or(current_movement).angle2d_to(&current_movement);
    let cmb = (angle.abs() - 0.5 * PI).sin() * 0.5 + 0.5;
    let vb = clamp(current_movement.length() / (SPRINT_VELOCITY - 0.5), 0.0, 1.0).powf(velo_pow);
    vb * cmb * bias
}

pub fn calculate_movement_at_frame(positions: &[Vector3], frame_num: usize, smooth_frames: usize) -> Vector3 {
    let n = positions.len();
    if n < 2 {
        return Vector3::ZERO;
    }
    let frame_num = frame_num.min(n - 1);
    if frame_num == n - 1 {
        return (positions[n - 1] - positions[n - 2]).get_2d() * 100.0;
    }
    if frame_num == 0 {
        return (positions[1] - positions[0]).get_2d() * 100.0;
    }
    let mut total = Vector3::ZERO;
    let mut count = 0u32;
    let lo = frame_num as i64 - smooth_frames as i64;
    let hi = frame_num as i64 + smooth_frames as i64;
    for f in lo..=hi {
        if f > 0 && (f as usize) < n {
            total += (positions[f as usize] - positions[f as usize - 1]).get_2d() * 100.0;
            count += 1;
        }
    }
    if count > 0 {
        total = total / count as f32;
    }
    total
}

pub fn get_front_of_foot_offset_rel(velocity: f32, body_angle_rel: f32, height: f32) -> Vector3 {
    let full = 1.0f32;
    let distance = 0.34 + velocity * DEFAULT_TOUCH_OFFSET_MS as f32 * 0.001 * full;
    let ffo = v3(0.0, -distance * 0.8, 0.0);
    let mut ba = body_angle_rel;
    if velocity < IDLE_DRIBBLE_SWITCH {
        ba = 0.0;
    }
    let angled = v3(0.0, -distance * 0.2, 0.0).rotated2d(ba);
    (ffo + angled) * (1.0 - clamp((height - 0.11) / 4.0, 0.0, 0.5))
}

pub fn stretch_sprint_to(input_velocity: f32, input_space_max: f32, target_max: f32) -> f32 {
    if input_velocity < WALK_SPRINT_SWITCH {
        return input_velocity;
    }
    let how = input_velocity - WALK_SPRINT_SWITCH;
    let old = input_space_max - WALK_SPRINT_SWITCH;
    let new = target_max - WALK_SPRINT_SWITCH;
    WALK_SPRINT_SWITCH + how * (new / old)
}

pub fn get_difficulty_factors(w: &mut dyn World, p: usize, position_offset: Vector3) -> (f32, f32, f32) {
    let mut df = 0.0f32;
    let mut hf = 0.0f32;
    let mut bmf = 0.0f32;
    let pop = normalized_clamp(position_offset.length(), 0.0, 0.1) * 2.0;
    let bbv = normalized_clamp((w.player_movement(p) - w.ball_movement()).length(), 10.0, 50.0).powf(1.5) * 5.0;
    let fap = normalized_clamp(((w.player_position(p) + w.player_direction_vec(p) * 0.2) - w.ball_predict(0).get_2d()).length(), 0.7, 1.3).powf(2.0) * 2.0;
    df += pop * 2.0;
    df += bbv;
    df += fap * 4.0;
    hf += pop * 0.5;
    hf += bbv * 2.0;
    hf += fap;
    let team = w.team_of(p);
    if w.last_touch_team() != Some(team) {
        if let Some(ltp) = w.team_last_touch_player(opp(team)) {
            let pen = w.last_touch_bias(ltp, (1000.0 - w.stats(p).reaction * 500.0) as i32, None).powf(0.6) * 5.0;
            df += pen;
            hf += pen;
            bmf += pen * 0.1;
        }
    }
    bmf = clamp(bmf, 0.0, 0.9);
    let r = w.random(0.5, 1.0);
    let spm = (1.0 - w.stats(p).ballcontrol * 0.5) * r;
    df *= spm;
    hf *= spm;
    bmf *= spm;
    (clamp(df, 0.0, 1.0), clamp(hf, 0.0, 1.0), clamp(bmf, 0.0, 1.0))
}

pub fn force_into_allowed_body_direction_vec(src: &Vector3) -> Vector3 {
    let mut best_dot = -1.0f32;
    let mut best = Vector3::ZERO;
    for v in allowed_body_dir_vecs().iter() {
        let d = v.dot(src);
        if d > best_dot {
            best_dot = d;
            best = *v;
        }
    }
    best
}
pub fn force_into_allowed_body_direction_angle(angle: f32) -> f32 {
    let mut bd = 10000.0f32;
    let mut bv = 0.0f32;
    for v in ALLOWED_BODY_DIR_ANGLES {
        let d = (v - angle).abs();
        if d < bd {
            bd = d;
            bv = v;
        }
    }
    bv
}
pub fn force_into_preferred_direction_vec(src: &Vector3) -> Vector3 {
    let mut best_dot = -1.0f32;
    let mut best = Vector3::ZERO;
    for v in preferred_direction_vecs().iter() {
        let d = v.dot(src);
        if d > best_dot {
            best_dot = d;
            best = *v;
        }
    }
    best
}
pub fn force_into_preferred_direction_angle(angle: f32) -> f32 {
    let mut bd = 10000.0f32;
    let mut bv = 0.0f32;
    for v in PREFERRED_DIRECTION_ANGLES {
        let d = (v - angle).abs();
        if d < bd {
            bd = d;
            bv = v;
        }
    }
    bv
}

/// Gegnermannschaft (Schiedsrichter/Figuren außerhalb der Teams: keine)
fn opp(team: u8) -> u8 {
    if team < 2 {
        1 - team
    } else {
        team
    }
}
