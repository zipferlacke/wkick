//! Das Spiel aus Gameplay Football 1:1 (Bastiaan Konings Schuiling, gemeinfrei; weitergeführt von
//! Google Research Football, Apache-2.0): `match.cpp`, `team.cpp`, `player.cpp`, `referee.cpp`,
//! `teamAIcontroller.cpp`, `elizacontroller.cpp`, `playercontroller.cpp`, `humancontroller.cpp`,
//! `refereecontroller.cpp`, `strategies/*`, `AIfunctions.cpp`, `mentalimage.cpp`.
//!
//! Ein Schritt = 10 ms wie im Original (`Match::Process`). Die Figuren (`crate::gf::humanoid`)
//! und der Ball (`sim::ball`, = `ball.cpp`) laufen darin. WKick behält Menüs, Darstellung,
//! Wechsel, Flitzer, Wetter, Uhr/Halbzeiten, Ereignisse und Netzwerk und setzt diese auf die
//! GF-Strukturen.
//!
//! Koordinaten wie im Original: x längs (Tore bei ±HALF_L), y quer, z oben. `side` einer
//! Mannschaft = Seite ihres eigenen Tores (GF `GetDynamicSide`), also `-dir`.
pub mod aif;
pub mod collide;
pub mod eliza;
pub mod human;
pub mod referee;
pub mod team_ai;

use super::env::*;
use super::tactics::Role;
use super::Match;
use crate::gf::defines::*;
use crate::gf::humanoid::Humanoid;
use crate::gf::math::*;
use std::collections::VecDeque;

pub const DEFAULT_TOUCH_OFFSET_MS: i32 = 80;
pub const BALL_DISTANCE_OPTIMIZE_THRESHOLD: f32 = 10.0;
pub const DISTANCE_TO_VELOCITY_MULTIPLIER: f32 = 2.6;
pub const BALL_PREDICTION_SIZE_MS: i32 = 3000;
pub const MAX_DISTANCE_DEVIATION: f32 = 2.5;
pub const MAX_MOVEMENT_DEVIATION: f32 = WALK_VELOCITY;

pub fn ph_w() -> f32 {
    HALF_L
}
pub fn ph_h() -> f32 {
    HALF_W
}

/// GF e_PlayerRole
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum GfRole {
    Gk,
    #[default]
    Cb,
    Lb,
    Rb,
    Dm,
    Cm,
    Lm,
    Rm,
    Am,
    Cf,
}

/// AI_GetMindSet
pub fn mind_set(r: GfRole) -> f32 {
    match r {
        GfRole::Gk | GfRole::Cb => 0.0,
        GfRole::Lb | GfRole::Rb | GfRole::Dm => 0.25,
        GfRole::Lm | GfRole::Cm | GfRole::Rm => 0.5,
        GfRole::Am => 0.75,
        GfRole::Cf => 1.0,
    }
}

/// WKick-Formationsplatz → GF-Rolle
pub fn role_of_slot(role: Role, code: &str, v: f32) -> GfRole {
    match role {
        Role::Gk => GfRole::Gk,
        Role::Def => match code {
            "LV" => GfRole::Lb,
            "RV" => GfRole::Rb,
            _ => GfRole::Cb,
        },
        Role::Wb => {
            if v < 0.0 {
                GfRole::Lb
            } else {
                GfRole::Rb
            }
        }
        Role::Dm => GfRole::Dm,
        Role::Mid | Role::Wing => {
            if v < -0.55 {
                GfRole::Lm
            } else if v > 0.55 {
                GfRole::Rm
            } else {
                GfRole::Cm
            }
        }
        Role::Am => GfRole::Am,
        Role::Fwd => GfRole::Cf,
    }
}

/// e_GameMode
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum GameMode {
    #[default]
    Normal,
    KickOff,
    GoalKick,
    FreeKick,
    Corner,
    ThrowIn,
    Penalty,
}

/// GF Line (2D)
#[derive(Clone, Copy, Debug)]
pub struct Line(pub Vector3, pub Vector3);

impl Line {
    pub fn closest_u(&self, p: &Vector3) -> f32 {
        let (a, b) = (self.0, self.1);
        if a == b {
            return 0.0;
        }
        let ld = (b - a).length();
        if ld < 0.000001 {
            return 0.0;
        }
        ((p.c[0] - a.c[0]) * (b.c[0] - a.c[0]) + (p.c[1] - a.c[1]) * (b.c[1] - a.c[1])) / (ld * ld)
    }
    /// (Abstand, u)
    pub fn distance_to_point(&self, p: &Vector3) -> (f32, f32) {
        let u = self.closest_u(p);
        let (a, b) = (self.0, self.1);
        let i = v3(a.c[0] + u * (b.c[0] - a.c[0]), a.c[1] + u * (b.c[1] - a.c[1]), 0.0);
        ((i - *p).length(), u)
    }
    /// (Schnittpunkt, u)
    pub fn intersection(&self, l: &Line) -> (Vector3, f32) {
        let (v0, v1) = (self.0, self.1);
        let (l0, l1) = (l.0, l.1);
        let div = (l1.c[1] - l0.c[1]) * (v1.c[0] - v0.c[0]) - (l1.c[0] - l0.c[0]) * (v1.c[1] - v0.c[1]);
        if div == 0.0 {
            return (v0, 0.0);
        }
        let u = ((l1.c[0] - l0.c[0]) * (v0.c[1] - l0.c[1]) - (l1.c[1] - l0.c[1]) * (v0.c[0] - l0.c[0])) / div;
        (v0 + (v1 - v0) * u, u)
    }
    pub fn what_side(&self, p: &Vector3) -> bool {
        let (v0, v1) = (self.0, self.1);
        ((v1.c[0] - v0.c[0]) * (p.c[1] - v0.c[1]) - (v1.c[1] - v0.c[1]) * (p.c[0] - v0.c[0])) > 0.0
    }
    pub fn length(&self) -> f32 {
        (self.1 - self.0).length()
    }
}

/// PlayerImage
#[derive(Clone, Copy, Debug)]
pub struct PlayerImage {
    pub player: usize,
    pub position: Vector3,
    pub direction_vec: Vector3,
    pub velocity: Velocity,
    pub movement: Vector3,
    pub role: GfRole,
}

/// MentalImage: Lagebild alle 100 ms (Spieler + vorhergesagte Ballbahn)
#[derive(Clone, Debug, Default)]
pub struct MentalImage {
    pub time_ms: i64,
    pub players: Vec<PlayerImage>,
    pub ball: Vec<Vector3>,
}

/// TacticalPlayerSituation
#[derive(Clone, Copy, Debug, Default)]
pub struct Tactical {
    pub forward_space: f32,
    pub space: f32,
    pub forward: f32,
}

/// Zustand eines menschlichen Spielers (HumanController + HIDevice)
#[derive(Clone, Debug, Default)]
pub struct HumanState {
    pub action_mode: i32,
    pub action_button: usize,
    pub gauge_ms: i32,
    pub action_buffer_ms: i32,
    pub steady_direction: Vector3,
    pub previous_direction: Vector3,
    /// gehaltene Tasten (dieser und vorheriger Schritt)
    pub held: u16,
    pub prev_held: u16,
    pub presses: [u8; 16],
    pub dir: Vector3,
    /// WKick: laufende Aktion ist eine Finte (Trick-Taste + Pass/Schuss)
    pub feint: bool,
    /// WKick-Tricks: gewünschter Trick (TRICK_*), Seite, seit wann gewünscht
    pub trick_req: u8,
    pub trick_mirror: bool,
    pub trick_req_ms: i64,
    /// Stick-Ausschlag im letzten Schritt (Antippen erkennen), letzter Druck der Trick-Taste
    pub stick_prev: f32,
    /// Stick-Antippen: seit wann gedrückt (-1 = nicht), Richtung, Blickrichtung beim Antippen
    pub flick_ms: i64,
    /// Schuss losgelassen (für das Volley-Timing), -1 = nicht
    pub shot_release_ms: i64,
    pub flick_dir: Vector3,
    pub flick_fwd: Vector3,
    pub trick_tap_ms: i64,
    /// Übersteiger abwechselnd links/rechts
    pub trick_alt: bool,
    /// Hochhalten läuft (Trick-Taste zweimal gedrückt, gehalten), Zahl der Kontakte
    pub juggling: bool,
    pub juggle_n: u32,
}

/// Player + PlayerController/ElizaController-Zustand
#[derive(Clone, Debug)]
pub struct GfPl {
    pub has_possession: bool,
    pub has_best: bool,
    pub has_unique: bool,
    pub possession_ms: i32,
    pub ttb_ms: i32,
    pub ttb_opt_ms: i32,
    pub ttb_prev_ms: i32,
    pub desired_ttb_ms: i32,
    pub tactical: Tactical,
    pub man_marking: Option<usize>,
    /// Formationsplatz, den der Spieler gerade ausfüllt (Spielerindex des Platzinhabers)
    pub dyn_entry: usize,
    pub cards: i32,
    pub card_effective_ms: i64,
    pub fatigue_inv: f32,
    pub pos_hist: Vec<Vector3>,
    pub trigger_controlled: bool,
    // PlayerController
    pub mental_time: i32,
    pub input_dir: Vector3,
    pub input_vel: f32,
    pub last_desired_dir: Vector3,
    pub last_desired_vel: f32,
    pub last_switch_ms: i64,
    pub last_switch_dur: i32,
    pub goalie_bound: bool,
    pub goalie_bound_y: f32,
    pub hc: HumanState,
    /// WKick: auf einen Trick hereingefallen – bis (ms) in diese Richtung (Welt) ausweichen
    pub bait: Option<(i64, Vector3)>,
}

impl Default for GfPl {
    fn default() -> Self {
        GfPl {
            has_possession: false,
            has_best: false,
            has_unique: false,
            possession_ms: 0,
            ttb_ms: 1000,
            ttb_opt_ms: 1000,
            ttb_prev_ms: 1000,
            desired_ttb_ms: 0,
            tactical: Tactical::default(),
            man_marking: None,
            dyn_entry: usize::MAX,
            cards: 0,
            card_effective_ms: 0,
            fatigue_inv: 1.0,
            pos_hist: vec![],
            trigger_controlled: false,
            mental_time: 0,
            input_dir: v3(0.0, -1.0, 0.0),
            input_vel: 0.0,
            last_desired_dir: Vector3::ZERO,
            last_desired_vel: 0.0,
            last_switch_ms: -10000,
            last_switch_dur: 0,
            goalie_bound: false,
            goalie_bound_y: 0.0,
            hc: HumanState { steady_direction: v3(0.0, -1.0, 0.0), previous_direction: v3(0.0, -1.0, 0.0), trick_tap_ms: -10000, flick_ms: -1, shot_release_ms: -1, ..Default::default() },
            bait: None,
        }
    }
}

/// Team + TeamAIController
#[derive(Clone, Debug)]
pub struct GfTm {
    pub has_possession: bool,
    pub ttb_ms: i32,
    pub designated: Option<usize>,
    pub possession_amount: f32,
    pub fading: f32,
    pub last_touch_player: Option<usize>,
    pub offensiveness: f32,
    pub depth: f32,
    pub width: f32,
    pub offside_trap_x: f32,
    pub end_run_ms: i64,
    pub run_player: Option<usize>,
    pub end_pressure_ms: i64,
    pub pressure_player: Option<usize>,
    pub end_keeper_rush_ms: i64,
    pub forward_support: Option<usize>,
    pub taker: Option<usize>,
    pub set_piece: GameMode,
    /// Gegner nach Gefahr sortiert (Spieler, Gefahr)
    pub opp_info: Vec<(usize, f32)>,
    pub tactics: team_ai::LiveTactics,
    /// Menschen: zuletzt gewählter Spieler, Reihenfolge beim Wechseln (Index in controllers)
    pub main_selected: Option<usize>,
    pub switch_priority: VecDeque<usize>,
    /// Rückpass-Regel: ein Mitspieler hat den Ball absichtlich mit dem Fuß (oder per Einwurf) zum
    /// eigenen Torwart gespielt → der darf ihn nicht in die Hand nehmen, bis ein Gegner oder ein
    /// Mitspieler mit Kopf/Brust ihn berührt
    pub backpass: bool,
    /// WKick: so lange steht der Gegner schon mit dem Ball (ms) – dann wird angelaufen
    pub carrier_idle_ms: i64,
}

impl Default for GfTm {
    fn default() -> Self {
        GfTm {
            has_possession: false,
            ttb_ms: 100,
            designated: None,
            possession_amount: 1.0,
            fading: 1.0,
            last_touch_player: None,
            offensiveness: 0.5,
            depth: 0.45,
            width: 0.95,
            offside_trap_x: 0.0,
            end_run_ms: 0,
            run_player: None,
            end_pressure_ms: 0,
            pressure_player: None,
            end_keeper_rush_ms: 0,
            forward_support: None,
            taker: None,
            set_piece: GameMode::Normal,
            opp_info: vec![],
            tactics: team_ai::LiveTactics::default(),
            main_selected: None,
            switch_priority: VecDeque::new(),
            backpass: false,
            carrier_idle_ms: 0,
        }
    }
}

/// Match-Zustand des Originals
#[derive(Clone, Debug)]
pub struct Gfm {
    pub in_play: bool,
    pub in_set_piece: bool,
    pub pl: Vec<GfPl>,
    pub tm: [GfTm; 2],
    pub designated: Option<usize>,
    pub best_team: Option<u8>,
    pub retainer: Option<usize>,
    /// lastTouchTeamIDs je Berührungsart (TouchType als Index) und insgesamt
    pub last_touch_team_types: [Option<u8>; 4],
    pub last_touch_team: Option<u8>,
    pub goal_scored: bool,
    pub ball_in_goal: bool,
    pub last_goal_team: Option<u8>,
    pub last_goal_scorer: Option<usize>,
    pub last_body_ball_ms: i64,
    pub side_hist: VecDeque<f32>,
    pub images: Vec<MentalImage>,
    pub referee: referee::Referee,
    /// Ballposition zu Beginn des Schritts (für Tor durch die Torfläche)
    pub prev_ball: Vector3,
    /// Spielzeit (ms) seit Anpfiff, läuft nur im Spiel
    pub match_time_ms: i64,
    /// Zufall wie boostrandom
    pub rng: Rng,
    /// Kameraschnitt angefordert (Darstellung blendet kurz ab)
    pub cut_seq: u32,
    /// Schütze des laufenden Standards hat schon eine Kick-Meldung abgegeben
    pub sp_kick_noted: bool,
    /// WKick: Beinschuss – bis (ms) prallt der Ball nicht an Gegnern dieser Mannschaft ab
    pub nutmeg: Option<(i64, u8)>,
    /// Szenen/Training: diese Mannschaft steht nur und schaut zu (keine KI-Aktionen)
    pub passive: Option<u8>,
}

impl Default for Gfm {
    fn default() -> Self {
        Gfm {
            in_play: false,
            in_set_piece: false,
            pl: vec![],
            tm: [GfTm::default(), GfTm::default()],
            designated: None,
            best_team: None,
            retainer: None,
            last_touch_team_types: [None; 4],
            last_touch_team: None,
            goal_scored: false,
            ball_in_goal: false,
            last_goal_team: None,
            last_goal_scorer: None,
            last_body_ball_ms: 0,
            side_hist: VecDeque::new(),
            images: vec![],
            referee: referee::Referee::default(),
            prev_ball: Vector3::ZERO,
            match_time_ms: 0,
            rng: Rng::new(0x9f_2026),
            cut_seq: 0,
            sp_kick_noted: false,
            nutmeg: None,
            passive: None,
        }
    }
}

pub fn touch_index(t: TouchType) -> usize {
    match t {
        TouchType::IntentionalKicked => 0,
        TouchType::IntentionalNonkicked => 1,
        TouchType::Accidental => 2,
        TouchType::None => 3,
    }
}

/// QuantizeDirection (Standard-Bias 0 = unverändert)
pub fn quantize_direction(d: &mut Vector3, bias: f32) {
    if bias <= 0.0 {
        return;
    }
    let n = d.normalized0();
    let mut a = n.angle2d();
    a /= PI * 2.0;
    a = (a * 8.0).round();
    a /= 8.0;
    a *= PI * 2.0;
    *d = (n * (1.0 - bias) + v3(1.0, 0.0, 0.0).rotated2d(a) * bias).normalized_or(n) * d.length();
}

/// NeedDefendingMovement
pub fn need_defending_movement(my_side: f32, position: &Vector3, target: &Vector3) -> bool {
    let mut deep = ((target.c[0] - position.c[0]) * -my_side).max(0.0);
    let wide = (target.c[1] - position.c[1]).abs();
    deep -= 0.5;
    wide > deep * 0.8
}

impl Match {
    // ------------------------------------------------------------ Zugriffe

    pub(crate) fn hum(&self, i: usize) -> Option<&Humanoid> {
        self.body.players.get(i).and_then(|h| h.as_ref())
    }
    pub fn gpos(&self, i: usize) -> Vector3 {
        match self.hum(i) {
            Some(h) => h.position(),
            None => v3(self.players[i].pos.x, self.players[i].pos.y, 0.0),
        }
    }
    pub(crate) fn gmov(&self, i: usize) -> Vector3 {
        match self.hum(i) {
            Some(h) => h.movement(),
            None => v3(self.players[i].vel.x, self.players[i].vel.y, 0.0),
        }
    }
    pub(crate) fn gdir(&self, i: usize) -> Vector3 {
        match self.hum(i) {
            Some(h) => h.direction_vec(),
            None => {
                let f = self.players[i].facing;
                v3(f.cos(), f.sin(), 0.0)
            }
        }
    }
    pub(crate) fn gfvel(&self, i: usize) -> f32 {
        self.hum(i).map(|h| h.spatial.float_velocity).unwrap_or(0.0)
    }
    pub(crate) fn genum(&self, i: usize) -> Velocity {
        self.hum(i).map(|h| h.enum_velocity()).unwrap_or(Velocity::Idle)
    }
    pub fn gft(&self, i: usize) -> FunctionType {
        self.hum(i).map(|h| h.current_function_type()).unwrap_or(FunctionType::Movement)
    }
    pub fn touch_anim(&self, i: usize) -> bool {
        self.hum(i).map(|h| h.touch_anim()).unwrap_or(false)
    }
    pub fn touch_pending(&self, i: usize) -> bool {
        self.hum(i).map(|h| h.touch_pending()).unwrap_or(false)
    }
    pub(crate) fn frame_num(&self, i: usize) -> i32 {
        self.hum(i).map(|h| h.frame_num()).unwrap_or(0)
    }
    pub(crate) fn frame_count(&self, i: usize) -> i32 {
        self.hum(i).map(|h| h.frame_count()).unwrap_or(1)
    }
    pub(crate) fn touch_frame(&self, i: usize) -> i32 {
        self.hum(i).map(|h| h.current_anim.touch_frame).unwrap_or(-1)
    }
    pub(crate) fn touch_pos(&self, i: usize) -> Vector3 {
        self.hum(i).map(|h| h.current_anim.touch_pos).unwrap_or(Vector3::ZERO)
    }
    pub(crate) fn rel_body_angle(&self, i: usize) -> f32 {
        self.hum(i).map(|h| h.spatial.rel_body_angle).unwrap_or(0.0)
    }
    pub(crate) fn decaying_offset(&self, i: usize) -> f32 {
        self.hum(i).map(|h| h.decaying_position_offset_length()).unwrap_or(0.0)
    }

    /// Seite des eigenen Tores (GF GetDynamicSide)
    pub fn side(&self, team: u8) -> f32 {
        -self.teams[team as usize].dir
    }

    /// aktive Spieler (GF IsActive): auf dem Platz, nicht gerade beim Verlassen
    pub fn active(&self, team: u8) -> Vec<usize> {
        self.teams[team as usize]
            .lineup
            .iter()
            .flatten()
            .cloned()
            .filter(|&i| self.players[i].on_pitch && !self.players[i].leaving && !self.players[i].entering)
            .collect()
    }
    pub fn active_all(&self) -> Vec<usize> {
        let mut v = self.active(0);
        v.extend(self.active(1));
        v
    }
    pub fn is_active(&self, i: usize) -> bool {
        let p = &self.players[i];
        p.on_pitch && !p.leaving && !p.entering && self.teams[p.team as usize].lineup.contains(&Some(i))
    }

    /// Formationsplatz (GF FormationEntry.position: x -1 eigenes Tor … 1 vorne, y quer)
    pub fn entry_of(&self, owner: usize) -> (Vector3, GfRole) {
        let s = self.slot_of(owner);
        (v3(s.u * 2.0 - 1.0, -s.v, 0.0), role_of_slot(s.role, s.code, s.v))
    }
    pub fn gf_role(&self, i: usize) -> GfRole {
        self.entry_of(i).1
    }
    pub fn gf_dyn_entry(&self, i: usize) -> (Vector3, GfRole) {
        let o = self.gfm.pl.get(i).map(|p| p.dyn_entry).unwrap_or(usize::MAX);
        let o = if o == usize::MAX || o >= self.players.len() || !self.is_active(o) && o != i { i } else { o };
        self.entry_of(o)
    }
    pub fn gf_dyn_role(&self, i: usize) -> GfRole {
        self.gf_dyn_entry(i).1
    }

    /// Player::GetStat (Grundwert · Schwierigkeit · Ermüdung)
    pub fn gstat(&self, i: usize, f: fn(&PlayerStats) -> f32) -> f32 {
        let base = f(&super::body::stats_of(&self.players[i]));
        let mut mult = 0.3 + 0.7 * self.difficulty_for(self.players[i].team);
        mult *= 0.7 + 0.3 * self.gfm.pl.get(i).map(|p| p.fatigue_inv).unwrap_or(1.0);
        base * mult
    }
    /// PlayerBase::GetMaxVelocity
    pub fn gmax_vel(&self, i: usize) -> f32 {
        let pace = super::body::stats_of(&self.players[i]).velocity;
        SPRINT_VELOCITY * (0.9 + pace * 0.1)
    }

    /// Mensch steuert diesen Spieler (ExternalControllerActive)
    pub fn is_human(&self, i: usize) -> bool {
        self.controllers.iter().any(|c| c.active == Some(i))
    }
    pub fn human_count(&self, team: u8) -> usize {
        self.controllers.iter().filter(|c| c.team == team).count()
    }

    /// Ball.Predict(ms)
    pub fn bp(&self, ms: i32) -> Vector3 {
        let p = self.ball.predict_ms(ms);
        v3(p.x, p.y, p.z)
    }
    pub fn ball_mov(&self) -> Vector3 {
        v3(self.ball.vel.x, self.ball.vel.y, self.ball.vel.z)
    }
    pub fn ball_avg(&self, ms: u32) -> Vector3 {
        let p = self.ball.average_position(ms);
        v3(p.x, p.y, p.z)
    }

    /// GF boostrandom
    pub fn grand(&mut self, lo: f32, hi: f32) -> f32 {
        self.gfm.rng.range(lo, hi)
    }

    // ------------------------------------------------------------ Lagebild

    /// MentalImage(match)
    pub fn make_image(&self) -> MentalImage {
        let mut players = vec![];
        for i in self.active_all() {
            players.push(PlayerImage {
                player: i,
                position: self.gpos(i),
                direction_vec: self.gdir(i),
                velocity: self.genum(i),
                movement: self.gmov(i),
                role: self.gf_dyn_role(i),
            });
        }
        let ball = (0..BALL_PREDICTION_SIZE_MS / 10).map(|k| self.bp(k * 10)).collect();
        MentalImage { time_ms: self.body.time_ms, players, ball }
    }

    /// Match::GetMentalImage(history_ms) – Index des Bildes
    pub fn image_index(&self, history_ms: i32) -> usize {
        let n = self.gfm.images.len();
        if n == 0 {
            return 0;
        }
        let idx = (history_ms as f32 / 100.0).round() as i64;
        idx.clamp(0, n as i64 - 1) as usize
    }

    /// MentalImage::GetBallPrediction
    pub fn mi_ball(&self, img: usize, time_ms: i32) -> Vector3 {
        let real = self.bp(time_ms);
        let Some(im) = self.gfm.images.get(img) else { return real };
        if im.ball.is_empty() {
            return real;
        }
        let mut index = time_ms as i64 + self.body.time_ms - im.time_ms;
        if index >= BALL_PREDICTION_SIZE_MS as i64 {
            index = BALL_PREDICTION_SIZE_MS as i64 - 10;
        }
        let index = (index / 10).max(0) as usize;
        im.ball[index.min(im.ball.len() - 1)].enforce_maximum_deviation(&real, MAX_DISTANCE_DEVIATION)
    }

    /// MentalImage::GetPlayerImage
    pub fn mi_player(&self, img: usize, p: usize) -> PlayerImage {
        let now = PlayerImage { player: p, position: self.gpos(p), direction_vec: self.gdir(p), velocity: self.genum(p), movement: self.gmov(p), role: self.gf_dyn_role(p) };
        let Some(im) = self.gfm.images.get(img) else { return now };
        let neg = (self.body.time_ms - im.time_ms) as f32 * 0.001;
        match im.players.iter().find(|x| x.player == p) {
            Some(x) => {
                let mut n = *x;
                n.position = (x.position + x.movement * neg).enforce_maximum_deviation(&now.position, MAX_DISTANCE_DEVIATION);
                n.movement = n.movement.enforce_maximum_deviation(&now.movement, MAX_MOVEMENT_DEVIATION);
                n
            }
            None => now,
        }
    }

    /// MentalImage::GetTeamPlayerImages (Position, Bewegung, Rolle)
    pub fn mi_team(&self, img: usize, team: u8) -> Vec<(Vector3, Vector3, GfRole)> {
        let Some(im) = self.gfm.images.get(img) else {
            return self.active(team).into_iter().map(|p| (self.gpos(p), self.gmov(p), self.gf_dyn_role(p))).collect();
        };
        let neg = (self.body.time_ms - im.time_ms) as f32 * 0.001;
        let mut r = vec![];
        for x in &im.players {
            if self.players[x.player].team == team && self.is_active(x.player) {
                let pos = (x.position + x.movement * neg).enforce_maximum_deviation(&self.gpos(x.player), MAX_DISTANCE_DEVIATION);
                let mov = x.movement.enforce_maximum_deviation(&self.gmov(x.player), MAX_MOVEMENT_DEVIATION);
                r.push((pos, mov, x.role));
            }
        }
        r
    }

    // ------------------------------------------------------------ Ballkontakt

    /// Team::SetLastTouchPlayer
    pub fn set_last_touch_player(&mut self, p: usize, tt: TouchType) {
        let team = self.players[p].team;
        // Rückpass-Regel (WKick, GF kennt sie nicht)
        if team < 2 {
            self.gfm.tm[1 - team as usize].backpass = false;
            let gk = self.gf_role(p) == GfRole::Gk;
            let throw_in = self.gfm.in_set_piece && self.gfm.tm[team as usize].set_piece == GameMode::ThrowIn;
            if !gk {
                self.gfm.tm[team as usize].backpass = tt == TouchType::IntentionalKicked || throw_in;
            }
        }
        self.gfm.tm[team as usize].last_touch_player = Some(p);
        let n = self.players.len();
        let no = self.officials.len();
        self.body_ensure(n, no);
        self.body.last_touch_ms[p] = self.body.time_ms;
        self.body.last_touch_type[p] = tt;
        // Match::SetLastTouchTeamID
        self.gfm.last_touch_team_types[touch_index(tt)] = Some(team);
        self.gfm.last_touch_team = Some(team);
        // WKick: Ball-Zuordnung für Statistik/Darstellung/Kommentar
        if tt != TouchType::Accidental {
            self.note_receive(p);
        }
        self.ball.last_touch = Some(p);
        self.ball.last_touch_team = team;
        self.referee_ball_touched();
    }

    /// WKick: Steht der Gegner lange mit dem Ball herum (z. B. der Mensch wartet), läuft ihn der
    /// nächste Spieler an – auch bei schwacher bzw. sehr defensiver KI, nur später. GF wartet in
    /// so einer Lage endlos (keiner fühlt sich zuständig), dann stehen alle nur herum.
    pub(crate) fn press_idle_carrier(&mut self, team: u8) {
        let t = team as usize;
        let Some(c) = self.best_possession_player(1 - team) else {
            self.gfm.tm[t].carrier_idle_ms = 0;
            return;
        };
        let slow = self.gmov(c).length() < 2.5 && self.gfm.retainer != Some(c);
        let dt = (crate::sim::DT * 1000.0) as i64;
        let idle = if slow && self.gfm.tm[1 - t].has_possession { self.gfm.tm[t].carrier_idle_ms + dt } else { 0 };
        self.gfm.tm[t].carrier_idle_ms = idle;
        // nach 1,5 s (starke KI) bis 4 s (schwache), defensive Mannschaften etwas später
        let defensive = 1.0 - self.gfm.tm[t].offensiveness;
        let wait = (1500.0 + (1.0 - self.difficulty_for(team)) * 2500.0 + defensive * 1500.0) as i64;
        if idle > wait && self.body.time_ms % 100 < dt {
            self.apply_team_pressure(team);
        }
        // die eigenen Mitspieler des Ballführers bieten sich an (Lauf in die Tiefe)
        let own = 1 - t;
        if idle > 2000 && self.gfm.tm[own].end_run_ms < self.body.time_ms && self.body.time_ms % 500 < dt {
            self.apply_attacking_run(own as u8, None);
        }
    }

    /// darf der Torwart `k` den Ball gerade nicht in die Hand nehmen (Rückpass)?
    pub fn backpass_forbids(&self, k: usize) -> bool {
        let t = self.players[k].team;
        t < 2 && self.gfm.tm[t as usize].backpass && self.gfm.in_play && self.gf_role(k) == GfRole::Gk
    }

    /// Match::GetLastTouchTeam (Standard: erste Mannschaft)
    pub fn last_touch_team(&self) -> u8 {
        self.gfm.last_touch_team.unwrap_or(0)
    }
    pub fn last_touch_player_g(&self) -> Option<usize> {
        self.gfm.tm[self.last_touch_team() as usize].last_touch_player
    }
    /// PlayerBase::GetLastTouchBias
    pub fn player_last_touch_bias(&self, p: usize, decay_ms: i32, time_ms: Option<i64>) -> f32 {
        if decay_ms <= 0 {
            return 0.0;
        }
        let lt = self.body.last_touch_ms.get(p).copied().unwrap_or(-100_000).max(0);
        let t = time_ms.unwrap_or(self.body.time_ms);
        1.0 - ((t - lt) as f32 / decay_ms as f32).clamp(0.0, 1.0)
    }
    pub fn team_last_touch_bias(&self, team: u8, decay_ms: i32) -> f32 {
        match self.gfm.tm[team as usize].last_touch_player {
            Some(p) => self.player_last_touch_bias(p, decay_ms, None),
            None => 0.0,
        }
    }
    pub fn match_last_touch_bias(&self, decay_ms: i32) -> f32 {
        self.team_last_touch_bias(self.last_touch_team(), decay_ms)
    }

    // ------------------------------------------------------------ Ballbesitz

    /// Player::UpdatePossessionStats
    fn update_possession_stats_player(&mut self, i: usize) {
        let team = self.players[i].team;
        let pos = self.gpos(i);
        let mov = self.gmov(i);
        let maxv = self.gmax_vel(i);
        let mut ttb = (BALL_PREDICTION_SIZE_MS).max((((self.bp(BALL_PREDICTION_SIZE_MS - 10).get_2d() - (pos + mov * 0.2)).length() / (maxv * 0.75)) * 1000.0).round() as i32);
        let mut ttb_opt = ttb;
        let ft = self.gft(i);
        let passing = matches!(ft, FunctionType::ShortPass | FunctionType::LongPass | FunctionType::HighPass | FunctionType::Shot) && !self.touch_pending(i);
        let start = if passing { 500 } else { 0 };
        let precise = self.gfm.tm[team as usize].designated == Some(i);
        let mut refine = false;
        let mut step;
        let mut previous = 0i32;
        let mut ms = start;
        while ms < BALL_PREDICTION_SIZE_MS {
            let b = self.bp(ms);
            if b.c[2] < 1.5 {
                let r = aif::time_needed_for_distance_ms(&pos, &mov, &b.get_2d(), maxv, precise, ms);
                if r.optimistic_ms <= ms && ms < ttb_opt {
                    ttb_opt = ms;
                }
                if r.usual_ms <= ms {
                    if !refine {
                        ms = previous;
                        refine = true;
                    } else {
                        ttb = ms;
                        break;
                    }
                }
            }
            if !refine {
                let bd = (pos - b.get_2d()).length() + 0.2;
                let to_go = ((bd / 50.0) * 1000.0).round() as i32;
                step = to_go.clamp(10, 500);
                step = (step / 10) * 10;
            } else {
                step = 10;
            }
            previous = ms;
            ms += step;
        }
        if self.touch_anim(i) && self.touch_pending(i) {
            let anim_t = (self.touch_frame(i) - self.frame_num(i)) * 10;
            ttb = ttb.min(anim_t);
            ttb_opt = ttb;
        }
        if ttb < DEFAULT_TOUCH_OFFSET_MS {
            ttb = (normalized_clamp(((pos + mov * (DEFAULT_TOUCH_OFFSET_MS as f32 * 0.001)) - self.bp(DEFAULT_TOUCH_OFFSET_MS).get_2d()).length(), 0.0, 0.6) * DEFAULT_TOUCH_OFFSET_MS as f32) as i32;
            ttb_opt = ttb;
        }
        let has = if passing { false } else { aif::has_possession(self, i) };
        let opp = 1 - team;
        let opp_ttb = self.gfm.tm[opp as usize].ttb_ms;
        let opp_has = self.gfm.tm[opp as usize].has_possession;
        let st = &mut self.gfm.pl[i];
        st.ttb_prev_ms = st.ttb_ms;
        st.ttb_ms = ttb;
        st.ttb_opt_ms = ttb_opt;
        st.has_possession = has;
        st.has_best = has && opp_ttb > ttb;
        st.has_unique = has && !opp_has;
        match self.gfm.retainer {
            Some(r) if r == i => {
                st.ttb_ms = 1;
                st.ttb_opt_ms = 1;
                st.desired_ttb_ms = 1;
                st.has_possession = true;
                st.has_best = true;
                st.has_unique = true;
            }
            Some(_) => {
                st.has_possession = false;
                st.has_best = false;
                st.has_unique = false;
            }
            None => {}
        }
    }

    /// Team::UpdatePossessionStats
    pub(crate) fn update_possession_stats(&mut self, team: u8) {
        let act = self.active(team);
        for &i in &act {
            self.update_possession_stats_player(i);
        }
        let mut has = false;
        let mut ttb = 100_000;
        for &i in &act {
            if self.gfm.pl[i].has_possession {
                has = true;
            }
            ttb = ttb.min(self.gfm.pl[i].ttb_ms);
        }
        let t = &mut self.gfm.tm[team as usize];
        t.has_possession = has;
        t.ttb_ms = ttb;
    }

    /// Team::GetBestPossessionPlayer
    pub fn best_possession_player(&self, team: u8) -> Option<usize> {
        self.active(team).into_iter().min_by_key(|&i| self.gfm.pl[i].ttb_ms)
    }
    pub fn team_has_unique(&self, team: u8) -> bool {
        self.gfm.tm[team as usize].has_possession && !self.gfm.tm[1 - team as usize].has_possession
    }
    /// Team::UpdateDesignatedTeamPossessionPlayer
    pub fn update_designated_team(&mut self, team: u8) {
        let b = self.bp(0).get_2d();
        self.gfm.tm[team as usize].designated = aif::closest_player(self, team, &b, false, None, false);
    }
    pub fn designated_team(&self, team: u8) -> usize {
        self.gfm.tm[team as usize]
            .designated
            .filter(|&p| self.is_active(p))
            .or_else(|| self.active(team).first().copied())
            .unwrap_or(0)
    }
    pub fn designated(&self) -> usize {
        self.gfm.designated.filter(|&p| self.is_active(p)).unwrap_or_else(|| self.designated_team(0))
    }

    /// Match::CalculateBestPossessionTeamID
    fn calculate_best_possession_team(&mut self) {
        if let Some(r) = self.gfm.retainer {
            self.gfm.best_team = Some(self.players[r].team);
            return;
        }
        let a = self.gfm.tm[0].ttb_ms;
        let b = self.gfm.tm[1].ttb_ms;
        self.gfm.best_team = if a < b {
            Some(0)
        } else if a > b {
            Some(1)
        } else {
            None
        };
    }

    /// Player::_CalculateTacticalSituation
    fn calculate_tactical_situation(&mut self, i: usize) {
        let team = self.players[i].team;
        let side = self.side(team);
        let img = self.image_index(self.gfm.pl[i].mental_time);
        let pos = self.gpos(i);
        let mut t = 0.5;
        let check = pos + v3(-side, 0.0, 0.0) * SPRINT_VELOCITY * t;
        let fwd_space = aif::calculate_free_space(self, img, team, &check, 5.0, t);
        t = 0.1;
        let check = pos + self.gmov(i) * t;
        let space = aif::calculate_free_space(self, img, team, &check, 5.0, t);
        let mut fwd = 1.0 - ((v3(ph_w() * -side, 0.0, 0.0) - pos).length() / (ph_w() * 2.0)).clamp(0.0, 1.0);
        fwd = fwd.powf(1.5);
        self.gfm.pl[i].tactical = Tactical { forward_space: fwd_space, space, forward: fwd };
    }

    /// Player::GetAverageVelocity
    pub fn avg_velocity(&self, i: usize, period_sec: f32) -> f32 {
        let h = &self.gfm.pl[i].pos_hist;
        let n = h.len();
        if n == 0 {
            return 0.0;
        }
        let mut total = 0.0;
        let mut count = 0usize;
        let mut prev = Vector3::ZERO;
        while count as f32 <= period_sec {
            let p = h[n - 1 - count];
            if count > 0 {
                total += (p - prev).length();
            }
            count += 1;
            if n - count == 0 {
                break;
            }
            prev = p;
        }
        total / period_sec
    }

    /// Player::AllowLastDitch
    pub fn allow_last_ditch(&self, i: usize, including_possession_amount: bool) -> bool {
        let team = self.players[i].team;
        if including_possession_amount && self.gfm.tm[team as usize].possession_amount < 1.0 {
            return true;
        }
        let p = &self.gfm.pl[i];
        (p.ttb_opt_ms as f32 * 1.7 + 800.0) < p.ttb_ms as f32
    }

    /// Ballführer (Darstellung, Statistik, Kamera): GF-Ballbesitz des bestimmten Spielers
    fn update_ball_owner(&mut self) {
        let d = self.gfm.designated;
        self.ball.held = self.gfm.retainer.is_some();
        self.ball.owner = match (self.gfm.retainer, d) {
            (Some(r), _) => Some(r),
            (None, Some(p)) if self.gfm.pl[p].has_possession && self.ball.pos.z < 0.6 => Some(p),
            _ => None,
        };
    }

    // ------------------------------------------------------------ Hauptschritt

    /// Match::ResetSituation
    pub fn reset_situation(&mut self, focus: Vector3) {
        self.gfm.retainer = None;
        self.gfm.goal_scored = false;
        self.gfm.images.clear();
        self.gfm.ball_in_goal = false;
        self.gfm.last_touch_team_types = [None; 4];
        self.gfm.last_touch_team = None;
        self.gfm.last_goal_scorer = None;
        self.gfm.best_team = None;
        self.gfm.side_hist.clear();
        self.gfm.last_body_ball_ms = 0;
        // Ball::ResetSituation
        self.ball.place(glam::Vec2::new(focus.c[0], focus.c[1]));
        self.ball.refresh(&self.env);
        for t in 0..2u8 {
            // Team::ResetSituation
            let first = self.active(t).first().copied();
            let tm = &mut self.gfm.tm[t as usize];
            tm.ttb_ms = 100;
            tm.has_possession = false;
            tm.possession_amount = 1.0;
            tm.fading = 1.0;
            tm.last_touch_player = None;
            team_ai::reset(tm);
            tm.designated = first;
            for i in self.active(t) {
                self.reset_player_situation(i, focus);
            }
        }
        self.gfm.designated = None;
        self.referee_reset_situation();
        self.gfm.cut_seq = self.gfm.cut_seq.wrapping_add(1);
    }

    /// Player::ResetSituation
    fn reset_player_situation(&mut self, i: usize, focus: Vector3) {
        let n = self.players.len();
        let no = self.officials.len();
        self.body_ensure(n, no);
        self.body.last_touch_ms[i] = 0;
        self.body.last_touch_type[i] = TouchType::None;
        let hc_keep = self.gfm.pl[i].hc.clone();
        let st = &mut self.gfm.pl[i];
        st.pos_hist.clear();
        st.has_possession = false;
        st.has_best = false;
        st.has_unique = false;
        st.possession_ms = 0;
        st.ttb_ms = 1000;
        st.ttb_opt_ms = 1000;
        st.desired_ttb_ms = 0;
        st.man_marking = None;
        st.trigger_controlled = false;
        st.tactical = Tactical::default();
        // PlayerController::Reset
        st.last_switch_dur = 0;
        st.last_switch_ms = -10000;
        st.mental_time = 0;
        st.input_dir = v3(0.0, -1.0, 0.0);
        st.input_vel = 0.0;
        st.last_desired_dir = Vector3::ZERO;
        st.last_desired_vel = 0.0;
        st.hc = hc_keep;
        human::reset(&mut st.hc);
        if let Some(mut h) = self.body.players[i].take() {
            let mut w = super::body::world(self);
            h.reset_situation(focus, &mut w);
            self.body.players[i] = Some(h);
        }
    }

    /// Spieler per Teleport hinstellen (Player::ResetPosition)
    pub fn reset_position(&mut self, i: usize, pos: Vector3, focus: Vector3) {
        self.players[i].pos = glam::Vec2::new(pos.c[0], pos.c[1]);
        self.players[i].vel = glam::Vec2::ZERO;
        if let Some(mut h) = self.body.players.get_mut(i).and_then(|h| h.take()) {
            let mut w = super::body::world(self);
            h.reset_position(pos, focus, &mut w);
            let bd = h.body_direction_vec();
            self.players[i].facing = bd.c[1].atan2(bd.c[0]);
            self.body.players[i] = Some(h);
        } else {
            let d = focus - pos;
            self.players[i].facing = d.c[1].atan2(d.c[0]);
        }
    }

    pub(crate) fn gfm_ensure(&mut self) {
        let n = self.players.len();
        if self.gfm.pl.len() < n {
            self.gfm.pl.resize(n, GfPl::default());
        }
        for i in 0..n {
            if self.gfm.pl[i].dyn_entry == usize::MAX {
                self.gfm.pl[i].dyn_entry = i;
            }
        }
    }

    /// Match::Process – ein 10-ms-Schritt (aufgerufen aus bodies_step)
    pub(crate) fn gf_process(&mut self) {
        self.gfm_ensure();
        // von außen gesetzter Ballkontakt (Szenen, Netzwerk-Übernahme)
        if self.gfm.last_touch_team.is_none() {
            if let Some(p) = self.ball.last_touch.filter(|&p| p < self.players.len()) {
                let t = self.players[p].team;
                self.gfm.last_touch_team = Some(t);
                self.gfm.last_touch_team_types[0] = Some(t);
                self.gfm.tm[t as usize].last_touch_player = Some(p);
            }
        }
        if self.gfm.in_play {
            self.check_ball_collisions();
        }
        self.referee_process();
        let previous_ball = self.bp(0);
        let frozen = !self.gfm.in_play && self.gfm.referee.buffer.prepare_ms + 10 < self.body.time_ms;
        if !frozen {
            let mut bev = vec![];
            self.ball.process(&self.env, &mut bev);
            self.ball_events(bev);
        }
        if self.gfm.images.is_empty() || self.body.time_ms % 100 == 0 {
            let im = self.make_image();
            self.gfm.images.insert(0, im);
            self.gfm.images.truncate(3);
        }
        self.update_switch(0);
        self.update_switch(1);
        let first = if self.tick % 2 == 0 { 0u8 } else { 1u8 };
        self.team_process(first);
        self.team_process(1 - first);
        self.officials_process();
        self.update_possession_stats(0);
        self.update_possession_stats(1);
        self.calculate_best_possession_team();
        if self.gfm.retainer.is_none() {
            match self.gfm.best_team {
                Some(bt) => {
                    let cand = self.designated_team(bt);
                    let cur = self.designated();
                    if cand != cur {
                        let dt = self.gfm.pl[cur].ttb_ms;
                        let ct = self.gfm.pl[cand].ttb_ms;
                        let rating = (ct + 10) as f32 / (dt + 10) as f32;
                        if rating < 0.85 || self.gfm.designated.is_none() {
                            self.gfm.designated = Some(cand);
                        }
                    }
                }
                None => {
                    let cur = self.designated();
                    let t = self.players[cur].team;
                    self.gfm.designated = Some(self.designated_team(t));
                }
            }
        } else {
            self.gfm.designated = self.gfm.retainer;
        }
        self.check_humanoid_collisions();
        // Uhr läuft in body.rs (time_ms += 10)
        let mut goal_side = 0.0;
        if self.gfm.in_play {
            for t in 0..2u8 {
                let s = self.side(t);
                if self.check_for_goal(s, previous_ball) {
                    goal_side = s;
                }
            }
        }
        if goal_side != 0.0 {
            self.gfm.ball_in_goal = true;
        }
        if self.gfm.in_play && goal_side != 0.0 && !self.gfm.goal_scored {
            // das Team, dessen Tor auf `goal_side` steht, hat das Tor kassiert
            let conceded = if self.side(0) == goal_side { 0u8 } else { 1u8 };
            let scored = 1 - conceded;
            self.gfm.goal_scored = true;
            self.gfm.last_goal_team = Some(scored);
            let intentional = [self.gfm.last_touch_team_types[0], self.gfm.last_touch_team_types[1]];
            let own_goal = !intentional.contains(&Some(scored));
            self.gfm.last_goal_scorer = if !own_goal { self.gfm.tm[scored as usize].last_touch_player } else { self.gfm.tm[conceded as usize].last_touch_player };
            self.on_goal(scored, own_goal);
        }
        if self.gfm.in_play && self.gfm.best_team.is_some() {
            let v = (self.gfm.tm[0].fading - 0.5) * self.side(0) + (self.gfm.tm[1].fading - 0.5) * self.side(1);
            self.gfm.side_hist.push_back(v);
            if self.gfm.side_hist.len() > 600 {
                self.gfm.side_hist.pop_front();
            }
        }
        // Karte: Schiedsrichter zeigt sie, dann verlängert sich die Vorbereitung
        let b = self.gfm.referee.buffer.clone();
        let ft = self.gfm.referee.foul.foul_type;
        if b.active && (ft == 2 || ft == 3) && b.stop_ms < self.body.time_ms - 1000 && b.prepare_ms > self.body.time_ms {
            if let Some(h) = self.body.officials.first().and_then(|h| h.as_ref()) {
                if h.current_function_type() == FunctionType::Special {
                    // (bei Rot verlängert subs_walk_step: Schnitt erst 3 s nach Beginn des Abgangs)
                    self.alter_set_piece_prepare_time(self.body.time_ms + 1000);
                    // WKick: wer Rot sieht, geht, sobald die Karte gezeigt ist (nicht erst nach der Aufstellung)
                    if let Some(fp) = self.gfm.referee.foul.foul_player {
                        if self.gfm.pl[fp].cards > 1 {
                            let now = self.body.time_ms;
                            let e = &mut self.gfm.pl[fp].card_effective_ms;
                            *e = (*e).min(now + 400);
                        }
                    }
                }
            }
        }
        if self.gfm.in_play && !self.gfm.in_set_piece {
            self.gfm.match_time_ms += 10;
        }
        self.update_ball_owner();
    }

    /// Match::GetAveragePossessionSide
    pub fn average_possession_side(&self, time_ms: i32) -> f32 {
        let h = &self.gfm.side_hist;
        if h.is_empty() {
            return 0.0;
        }
        let mut total = 0.0;
        let mut count = 0;
        for v in h.iter().rev() {
            total += v;
            count += 1;
            if count > time_ms / 10 {
                break;
            }
        }
        total / count as f32
    }

    /// Match::CheckForGoal (Torfläche zwischen den Pfosten unter der Latte, von vorne)
    fn check_for_goal(&self, side: f32, prev: Vector3) -> bool {
        let now = self.bp(0);
        if self.bp(10).c[0].abs() < ph_w() - 1.0 {
            return false;
        }
        let x = (ph_w() + 0.06 + 0.11) * side;
        if prev.c[1].abs() > GOAL_HALF_W && prev.c[0].abs() > ph_w() - 0.06 - 0.11 {
            return false;
        }
        // Strecke prev→now schneidet die Ebene x
        let (a, b) = (prev.c[0] - x, now.c[0] - x);
        if a * side > 0.0 || b * side < 0.0 || (a - b).abs() < 1e-6 {
            return false;
        }
        let t = a / (a - b);
        let y = prev.c[1] + (now.c[1] - prev.c[1]) * t;
        let z = prev.c[2] + (now.c[2] - prev.c[2]) * t;
        y.abs() < GOAL_HALF_W && (0.0..GOAL_H).contains(&z)
    }

    /// Team::Process (Mannschafts-KI, Spieler, Menschen wechseln)
    fn team_process(&mut self, team: u8) {
        let t = team as usize;
        let opp = 1 - t;
        let pa = (self.gfm.tm[opp].ttb_ms + 1500) as f32 / (self.gfm.tm[t].ttb_ms + 1500) as f32;
        self.gfm.tm[t].possession_amount = pa;
        let fading = self.gfm.tm[t].fading;
        let tmp = fading * 0.995 + pa.clamp(0.5, 1.5) * 0.005;
        self.gfm.tm[t].fading += (tmp - fading).clamp(-0.005, 0.005);
        if !self.gfm.in_play || self.gfm.in_set_piece || self.gfm.retainer.is_some() {
            let v = match self.gfm.retainer {
                Some(r) => {
                    if self.players[r].team == team {
                        1.5
                    } else {
                        0.5
                    }
                }
                None => {
                    if self.gfm.best_team == Some(team) {
                        1.5
                    } else {
                        0.5
                    }
                }
            };
            self.gfm.tm[t].fading = v;
            self.gfm.tm[t].possession_amount = v;
        }
        self.human_select_anyone(team);
        if self.gfm.in_play && !self.gfm.in_set_piece {
            self.team_ai_process(team);
            self.press_idle_carrier(team);
            let off = if team == 1 { 200 } else { 0 };
            if (self.body.time_ms + off) % 400 == 0 {
                self.calculate_dynamic_roles(team);
            }
            if (self.body.time_ms + off + 100) % 400 == 0 {
                self.calculate_man_marking(team);
            }
        }
        for i in self.active(team) {
            self.player_process(i);
        }
        if self.gfm.in_play {
            self.human_switch_buttons(team);
        }
        // bestimmter Spieler der Mannschaft (mit Hysterese)
        let Some(best) = self.best_possession_player(team) else { return };
        let des = self.designated_team(team);
        let opp_ms = self.gfm.tm[opp].ttb_ms;
        if des != best {
            let dt = self.gfm.pl[des].ttb_ms;
            let bt = self.gfm.pl[best].ttb_ms;
            let mut r = (bt + 500) as f32 / (dt + 500) as f32;
            if self.gfm.pl[best].has_possession {
                r *= 0.5;
            }
            if self.gfm.pl[des].has_possession {
                r /= 0.5;
            }
            if self.is_human(best) {
                r *= 0.8;
            }
            if self.is_human(des) {
                r /= 0.8;
            }
            if !self.is_human(best) && dt < opp_ms - 100 {
                r += 0.2;
                r *= 1.2;
            }
            if r < 0.8 {
                self.gfm.tm[t].designated = Some(best);
            }
        } else if self.gfm.tm[t].designated.is_none() {
            self.gfm.tm[t].designated = Some(best);
        }
    }

    /// Player::Process
    fn player_process(&mut self, i: usize) {
        {
            let st = &mut self.gfm.pl[i];
            st.desired_ttb_ms = (st.desired_ttb_ms - 10).max(0);
        }
        // Controller::Process (Reaktionszeit fürs Lagebild)
        if self.is_human(i) {
            self.human_process(i);
        } else {
            self.player_controller_process(i);
        }
        if self.gfm.in_play {
            if self.body.time_ms % 1000 == 0 {
                let p = self.gpos(i);
                self.gfm.pl[i].pos_hist.push(p);
                if self.gfm.pl[i].pos_hist.len() > 30 {
                    self.gfm.pl[i].pos_hist.remove(0);
                }
            }
            if self.gfm.pl[i].has_possession {
                self.gfm.pl[i].possession_ms += 10;
            } else {
                self.gfm.pl[i].possession_ms = 0;
            }
            if (self.body.time_ms + i as i64 * 10) % 100 == 0 {
                self.calculate_tactical_situation(i);
            }
        }
        let before = self.gpos(i);
        self.body_process_player(i);
        if self.gfm.in_play {
            let after = self.gpos(i);
            let d = (after - before).length();
            let stamina = super::body::stats_of(&self.players[i]).stamina;
            // GF: · 1/MatchDurationFactor – kurze WKick-Halbzeiten ermüden entsprechend schneller
            let dur = (self.rules.half_minutes.max(0.5) * 2.0 / 90.0).max(0.05);
            let st = &mut self.gfm.pl[i];
            st.fatigue_inv -= d * 0.00003 * (2.0 - stamina) * (1.0 / dur);
            st.fatigue_inv = st.fatigue_inv.clamp(0.01, 1.0);
        }
        let st = &self.gfm.pl[i];
        if st.cards > 1 && st.card_effective_ms <= self.body.time_ms && self.active(self.players[i].team).len() > 1 {
            self.send_off(i);
        }
    }

    /// PlayerController::Process
    pub(crate) fn player_controller_process(&mut self, i: usize) {
        let mut rt = self.controller_reaction_time_ms(i);
        let lt = self.last_touch_player_g();
        if lt == Some(i) && self.body.last_touch_type.get(i).copied() != Some(TouchType::Accidental) {
            rt = 0;
        }
        self.gfm.pl[i].mental_time = rt;
    }

    /// IController::GetReactionTime_ms (+ PlayerController: Schwierigkeit)
    pub fn controller_reaction_time_ms(&self, i: usize) -> i32 {
        let base = (80.0 - self.gstat(i, |s| s.reaction) * 40.0).round() as i32;
        if self.is_human(i) {
            base
        } else {
            base + ((1.0 - self.difficulty_for(self.players[i].team)) * 100.0) as i32
        }
    }

    /// Player::SendOff – WKick: geht vom Platz statt zu verschwinden
    fn send_off(&mut self, i: usize) {
        let team = self.players[i].team;
        self.gfm.pl[i].cards = 0;
        self.sent_off(i);
        for c in self.controllers.iter_mut() {
            if c.active == Some(i) {
                c.active = None;
            }
        }
        self.update_designated_team(team);
    }

    fn ball_events(&mut self, bev: Vec<super::ball::BallEvent>) {
        use super::ball::BallEvent;
        use super::events::GameEvent;
        for e in bev {
            match e {
                BallEvent::Bounce(v) => self.event(GameEvent::Bounce { v }),
                BallEvent::Post => self.event(GameEvent::Post),
                BallEvent::Bar => self.event(GameEvent::Bar),
                BallEvent::Net => self.event(GameEvent::Net),
                BallEvent::Splash(p, v) => self.event(GameEvent::Splash { x: p.x, y: p.y, v }),
            }
        }
    }

    /// Officials::Process
    fn officials_process(&mut self) {
        self.body_process_officials();
    }
}

/// boostrandom-artiger Zufall (eigener Strom, damit das Spiel reproduzierbar bleibt)
#[derive(Clone, Debug)]
pub struct Rng(u64);
impl Rng {
    pub fn new(seed: u64) -> Self {
        Rng(seed.max(1))
    }
    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }
    pub fn uniform(&mut self) -> f32 {
        (self.next() >> 40) as f32 / (1u64 << 24) as f32
    }
    pub fn range(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * self.uniform()
    }
}
