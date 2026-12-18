//! GF `gamedefines.hpp` (Tempi, Funktionsarten, Spielerbefehl) und die Tempo-Hilfen aus
//! `animcollection.hpp` / `utils.cpp`.

use super::math::*;

pub const IDLE_VELOCITY: f32 = 0.0;
pub const DRIBBLE_VELOCITY: f32 = 3.5;
pub const WALK_VELOCITY: f32 = 5.0;
pub const SPRINT_VELOCITY: f32 = 8.0;
pub const ANIM_SPRINT_VELOCITY: f32 = 7.0;
pub const IDLE_DRIBBLE_SWITCH: f32 = 1.8;
pub const DRIBBLE_WALK_SWITCH: f32 = 4.2;
pub const WALK_SPRINT_SWITCH: f32 = 6.0;
pub const DEFAULT_AGILITY_FACTOR: f32 = 0.5;
pub const DEFAULT_ACCELERATION_FACTOR: f32 = 0.5;
pub const DEFAULT_TOUCH_OFFSET_MS: u32 = 80;
pub const DEFAULT_PLAYER_HEIGHT: f32 = 1.92;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Velocity {
    #[default]
    Idle,
    Dribble,
    Walk,
    Sprint,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum FunctionType {
    None,
    #[default]
    Movement,
    BallControl,
    Trap,
    ShortPass,
    LongPass,
    HighPass,
    Header,
    Shot,
    Deflect,
    Catch,
    Interfere,
    Trip,
    Sliding,
    Special,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum TouchType {
    IntentionalKicked,
    IntentionalNonkicked,
    Accidental,
    #[default]
    None,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum StrictMovement {
    False,
    True,
    #[default]
    Dynamic,
}

/// TouchInfo – Zielspieler als Index (GF: Player*)
#[derive(Clone, Copy, Debug, Default)]
pub struct TouchInfo {
    pub input_direction: Vector3,
    pub input_power: f32,
    pub auto_direction_bias: f32,
    pub auto_power_bias: f32,
    pub desired_direction: Vector3,
    pub desired_power: f32,
    pub target_player: Option<usize>,
    pub forced_target_player: Option<usize>,
}

/// PlayerCommand. specialVar1: 1 Jubel, 2 enttäuscht, 3 Schiedsrichter zeigt Karte
#[derive(Clone, Copy, Debug)]
pub struct PlayerCommand {
    pub desired_function_type: FunctionType,
    pub use_desired_movement: bool,
    pub desired_direction: Vector3,
    pub strict_movement: StrictMovement,
    pub desired_velocity_float: f32,
    pub use_desired_look_at: bool,
    pub desired_look_at: Vector3,
    pub use_touch_info: bool,
    pub touch_info: TouchInfo,
    pub only_deflect_anims_that_pickup_ball: bool,
    pub use_trip_type: bool,
    pub trip_type: i32,
    pub use_desired_trip_direction: bool,
    pub desired_trip_direction: Vector3,
    pub use_special_var1: bool,
    pub special_var1: i32,
    pub use_special_var2: bool,
    pub special_var2: i32,
    pub modifier: i32,
    /// WKick: Trick (Index in TRICK_NAMES, 0 = keiner) und Seite (gespiegelte Bewegung)
    pub trick: u8,
    pub trick_mirror: bool,
}

/// WKick: Tricks (Bewegungen in data/wkick/animations/trick, Variable <trick>)
pub const TRICK_NAMES: [&str; 11] = ["", "stepover", "bodyfeint", "dragback", "heel", "roulette", "chip", "nutmeg", "flickup", "juggle", "jugglewalk"];
pub const TRICK_STEPOVER: u8 = 1;
pub const TRICK_BODYFEINT: u8 = 2;
pub const TRICK_DRAGBACK: u8 = 3;
pub const TRICK_HEEL: u8 = 4;
pub const TRICK_ROULETTE: u8 = 5;
pub const TRICK_CHIP: u8 = 6;
pub const TRICK_NUTMEG: u8 = 7;
pub const TRICK_FLICKUP: u8 = 8;
pub const TRICK_JUGGLE: u8 = 9;
pub const TRICK_JUGGLEWALK: u8 = 10;

impl Default for PlayerCommand {
    fn default() -> Self {
        PlayerCommand {
            desired_function_type: FunctionType::Movement,
            use_desired_movement: false,
            desired_direction: Vector3::ZERO,
            strict_movement: StrictMovement::Dynamic,
            desired_velocity_float: IDLE_VELOCITY,
            use_desired_look_at: false,
            desired_look_at: Vector3::ZERO,
            use_touch_info: false,
            touch_info: TouchInfo::default(),
            only_deflect_anims_that_pickup_ball: false,
            use_trip_type: false,
            trip_type: 1,
            use_desired_trip_direction: false,
            desired_trip_direction: Vector3::ZERO,
            use_special_var1: false,
            special_var1: 0,
            use_special_var2: false,
            special_var2: 0,
            modifier: 0,
            trick: 0,
            trick_mirror: false,
        }
    }
}
pub type PlayerCommandQueue = Vec<PlayerCommand>;

pub fn range_velocity(v: f32) -> f32 {
    let mut r = IDLE_VELOCITY;
    if (IDLE_DRIBBLE_SWITCH..DRIBBLE_WALK_SWITCH).contains(&v) {
        r = DRIBBLE_VELOCITY;
    } else if (DRIBBLE_WALK_SWITCH..WALK_SPRINT_SWITCH).contains(&v) {
        r = WALK_VELOCITY;
    } else if v >= WALK_SPRINT_SWITCH {
        r = SPRINT_VELOCITY;
    }
    r
}
pub fn clamp_velocity(v: f32) -> f32 {
    if v < 0.0 {
        0.0
    } else if v > SPRINT_VELOCITY {
        SPRINT_VELOCITY
    } else {
        v
    }
}
pub fn enum_to_float_velocity(v: Velocity) -> f32 {
    match v {
        Velocity::Idle => IDLE_VELOCITY,
        Velocity::Dribble => DRIBBLE_VELOCITY,
        Velocity::Walk => WALK_VELOCITY,
        Velocity::Sprint => SPRINT_VELOCITY,
    }
}
pub fn float_to_enum_velocity(v: f32) -> Velocity {
    let r = range_velocity(v);
    if r == IDLE_VELOCITY {
        Velocity::Idle
    } else if r == DRIBBLE_VELOCITY {
        Velocity::Dribble
    } else if r == WALK_VELOCITY {
        Velocity::Walk
    } else if r == SPRINT_VELOCITY {
        Velocity::Sprint
    } else {
        Velocity::Idle
    }
}
pub fn velocity_id(v: Velocity, treat_dribble_as_walk: bool) -> i32 {
    let mut id = match v {
        Velocity::Idle => 0,
        Velocity::Dribble => 1,
        Velocity::Walk => 2,
        Velocity::Sprint => 3,
    };
    if treat_dribble_as_walk && id > 1 {
        id -= 1;
    }
    id
}

/// Spielerwerte (GF PlayerStat), 0..1
#[derive(Clone, Copy, Debug)]
pub struct PlayerStats {
    pub balance: f32,
    pub reaction: f32,
    pub acceleration: f32,
    pub velocity: f32,
    pub stamina: f32,
    pub agility: f32,
    pub shotpower: f32,
    pub standingtackle: f32,
    pub slidingtackle: f32,
    pub ballcontrol: f32,
    pub dribble: f32,
    pub shortpass: f32,
    pub highpass: f32,
    pub header: f32,
    pub shot: f32,
    pub volley: f32,
    pub calmness: f32,
    pub workrate: f32,
    pub resilience: f32,
    pub defensivepositioning: f32,
    pub offensivepositioning: f32,
    pub vision: f32,
}
impl PlayerStats {
    /// alle Werte mit einem Faktor (Player::GetStat: Schwierigkeit · Ermüdung)
    pub fn scale(&mut self, f: f32) {
        for v in [
            &mut self.balance, &mut self.reaction, &mut self.acceleration, &mut self.velocity, &mut self.stamina, &mut self.agility,
            &mut self.shotpower, &mut self.standingtackle, &mut self.slidingtackle, &mut self.ballcontrol, &mut self.dribble,
            &mut self.shortpass, &mut self.highpass, &mut self.header, &mut self.shot, &mut self.volley, &mut self.calmness,
            &mut self.workrate, &mut self.resilience, &mut self.defensivepositioning, &mut self.offensivepositioning, &mut self.vision,
        ] {
            *v *= f;
        }
    }
}
impl Default for PlayerStats {
    fn default() -> Self {
        let v = 0.7;
        PlayerStats {
            balance: v,
            reaction: v,
            acceleration: v,
            velocity: v,
            stamina: v,
            agility: v,
            shotpower: v,
            standingtackle: v,
            slidingtackle: v,
            ballcontrol: v,
            dribble: v,
            shortpass: v,
            highpass: v,
            header: v,
            shot: v,
            volley: v,
            calmness: v,
            workrate: v,
            resilience: v,
            defensivepositioning: v,
            offensivepositioning: v,
            vision: v,
        }
    }
}
