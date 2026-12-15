//! Körper aller Figuren auf dem Platz = GF-Bewegungsengine (`crate::gf::humanoid`), 1:1.
//!
//! Die Spiel-KI (sim/gf.rs, ai.rs, control.rs, rules.rs) entscheidet wie bisher, *was* ein
//! Spieler will (Laufrichtung/Tempo, Blick, Pass/Schuss, Grätsche, Torwartparade …). Daraus
//! entstehen hier GF-Befehlslisten (wie `ElizaController::RequestCommand` /
//! `PlayerController::_…Command`), und die GF-Figur wählt daraus ihre Bewegung – nach Tempo,
//! Richtung, Fuß, Körperausrichtung und Ballkontakt, genau wie im Original. Position, Tempo und
//! Blickrichtung der Spieler kommen danach ausschließlich aus der Figur.
//!
//! Die Figur läuft mit 100 Bildern/s (wie GF), die Simulation mit 60 – je Simulationsschritt
//! laufen ein bis zwei Figurenbilder. Für die Darstellung wird zwischen den letzten beiden
//! Figurenbildern gemittelt.
//!
//! Ballkontakt: Im Trefferbild der GF-Bewegung führt das Spiel den Kontakt mit seinen eigenen
//! Ballregeln aus (Annahme, Dribbeln, Pass/Schuss, Torwart, Grätsche), bis die GF-Ballphysik
//! portiert ist.
use super::officials::OFFICIAL_BASE;
use super::player::*;
use super::env::{HALF_L, HALF_W};
use super::util::*;
use super::{Match, Phase};
use crate::gf::animation::{BodyPart, Skeleton, JOINT_ORDER};
use crate::gf::defines::*;
use crate::gf::humanoid::{Humanoid, World};
use crate::gf::math::{v3, Vector3, PI};
use glam::{Quat, Vec2, Vec3};

/// Darstellungslage einer Figur (GF-Koordinaten = Spielkoordinaten, z oben)
#[derive(Clone, Debug)]
pub struct GfPose {
    /// Weltlage des GF-Knotens „player“ (x, y, Höhe) – vorheriges und aktuelles Figurenbild
    pub root: [Vec3; 2],
    /// lokale Drehungen der 13 Gelenke (Reihenfolge `JOINT_ORDER`), vorheriges und aktuelles Bild
    pub joints: [[Quat; 13]; 2],
    /// Anteil zwischen vorherigem und aktuellem Bild für die Darstellung
    pub alpha: f32,
    /// Bewegung und Bild (für Netzwerk/Wiederholung)
    pub anim: u32,
    pub frame: i32,
    pub orient: f32,
    pub no_pos: bool,
    /// Blickrichtung des Körpers (Winkel in der Ebene) im aktuellen Bild
    pub facing: f32,
}

impl GfPose {
    /// Gelenk j (Index in JOINT_ORDER) für die Darstellung, gemittelt
    pub fn joint(&self, j: usize) -> Quat {
        self.joints[0][j].slerp(self.joints[1][j], self.alpha)
    }
    pub fn root_pos(&self) -> Vec3 {
        self.root[0].lerp(self.root[1], self.alpha)
    }
}

fn q(q: crate::gf::math::Quaternion) -> Quat {
    Quat::from_xyzw(q.e[0], q.e[1], q.e[2], q.e[3])
}
fn gv(v: Vec2) -> Vector3 {
    v3(v.x, v.y, 0.0)
}
fn gv3(v: Vec3) -> Vector3 {
    v3(v.x, v.y, v.z)
}
fn sv(v: Vector3) -> Vec2 {
    Vec2::new(v.c[0], v.c[1])
}

/// Lage aus einem Skelett lesen
pub fn pose_from_skel(skel: &Skeleton) -> ([Quat; 13], Vec3) {
    let mut j = [Quat::IDENTITY; 13];
    for (k, bp) in JOINT_ORDER.iter().enumerate() {
        j[k] = q(skel.rotation(*bp));
    }
    let p = skel.position(BodyPart::Player);
    (j, Vec3::new(p.c[0], p.c[1], p.c[2]))
}

/// Figuren und Zeitachse der GF-Engine
#[derive(Clone, Default)]
pub struct Bodies {
    pub players: Vec<Option<Humanoid>>,
    pub officials: Vec<Option<Humanoid>>,
    acc: f32,
    /// GF-Spielzeit (ms), +10 je Figurenbild
    pub time_ms: i64,
    /// Ballbahn ab Beginn des Simulationsschritts, 10-ms-Schritte
    path: Vec<Vector3>,
    path_off_ms: i32,
    /// letzter Ballkontakt je Spieler (GF-Zeit) und Art
    pub last_touch_ms: Vec<i64>,
    pub last_touch_type: Vec<TouchType>,
    /// Stolpern schon an die Figur gegeben (je Spieler)
    tripped: Vec<bool>,
    /// gewünschte Sturzart (GF TripMe: 2 stolpern/fallen, 3 umgegrätscht), 0 = nach Tempo
    trip_req: Vec<i32>,
    /// Stoßrichtung (vom Foulenden zum Gefoulten), GF: TripMe(tripVector)
    trip_dir: Vec<Vec2>,
    /// Zeitpunkt des Tors (GF-Zeit) für den Jubel
    pub goal_ms: i64,
    pub was_goal: bool,
    /// letzter Ballkontakt durch die Figur (Trefferbild), für den Rückfall der Spiel-Ballkontakte
    pub gf_touch_ms: Vec<i64>,
    /// GF MentalImage: alle 100 ms die damals vorhergesagte Ballbahn (neueste zuerst, höchstens 3)
    images: Vec<(i64, Vec<Vector3>)>,
    /// Zielrichtung beim Standard / Torwart mit Ball in der Hand (der Körper dreht sich mit
    /// GF-Drehbewegungen dorthin)
    pub aim: Vec<Option<f32>>,
    /// Flitzer/Ordner: GF-Figur und eine Hilfsperson mit Tempo/Blick (Weg macht extras.rs)
    pub extras: Vec<Option<Humanoid>>,
    extra_people: Vec<Player>,
}

/// Index der Hilfspersonen (Flitzer, Ordner) in der Sicht der GF-Figur
pub const EXTRA_BASE: usize = 2000;

/// MentalImage::maxDistanceDeviation
const MENTAL_MAX_DEVIATION: f32 = 2.5;

impl Bodies {
    fn ensure(&mut self, n: usize, no: usize) {
        if self.players.len() < n {
            self.players.resize(n, None);
            self.last_touch_ms.resize(n, -100_000);
            self.last_touch_type.resize(n, TouchType::None);
            self.tripped.resize(n, false);
            self.trip_req.resize(n, 0);
            self.trip_dir.resize(n, Vec2::ZERO);
            self.gf_touch_ms.resize(n, -100_000);
            self.aim.resize(n, None);
        }
        if self.officials.len() < no {
            self.officials.resize(no, None);
        }
    }
    pub fn body(&self, i: usize) -> Option<&Humanoid> {
        self.players.get(i).and_then(|b| b.as_ref())
    }
    /// Figur führt gerade eine Ballaktion aus, deren Trefferbild noch kommt
    pub fn touch_pending(&self, i: usize) -> bool {
        self.body(i).map(|h| h.touch_anim() && h.touch_pending()).unwrap_or(false)
    }
}

/// Sicht der GF-Figur auf das Spiel
struct MatchWorld<'a> {
    m: &'a mut Match,
    /// gerade bearbeitete Figur ist ein Offizieller
    official: bool,
}

impl MatchWorld<'_> {
    fn pl(&self, p: usize) -> &Player {
        if p >= EXTRA_BASE {
            &self.m.body.extra_people[p - EXTRA_BASE]
        } else if p >= OFFICIAL_BASE {
            &self.m.officials[p - OFFICIAL_BASE]
        } else {
            &self.m.players[p]
        }
    }
    fn in_play(&self) -> bool {
        matches!(self.m.phase, Phase::Play) && self.m.hold <= 0.0
    }
}

fn stats_of(p: &Player) -> PlayerStats {
    let s = &p.sk;
    PlayerStats {
        balance: s.strength * 0.5 + s.agility * 0.5,
        reaction: if p.is_gk { s.gk_reflexes } else { s.agility * 0.5 + s.vision * 0.5 },
        acceleration: s.accel,
        velocity: s.pace,
        stamina: s.stamina,
        agility: s.agility,
        shotpower: s.shooting,
        standingtackle: s.tackling,
        slidingtackle: s.tackling,
        ballcontrol: s.control,
        dribble: s.dribbling,
        shortpass: s.passing,
        highpass: s.passing * 0.5 + s.curve * 0.5,
        header: s.heading,
        shot: s.shooting,
        volley: s.shooting,
        calmness: 0.5 + s.vision * 0.3,
        workrate: s.stamina,
        resilience: s.strength,
        defensivepositioning: s.marking,
        offensivepositioning: s.vision,
        vision: s.vision,
    }
}

impl World for MatchWorld<'_> {
    fn ball_predict(&self, ms: i32) -> Vector3 {
        let b = &self.m.body;
        let k = ((ms.max(0) + b.path_off_ms) / 10) as usize;
        if b.path.is_empty() {
            return gv3(self.m.ball.pos);
        }
        if k == 0 {
            return gv3(self.m.ball.pos);
        }
        b.path[(k - 1).min(b.path.len() - 1)]
    }
    fn ball_movement(&self) -> Vector3 {
        gv3(self.m.ball.vel)
    }
    /// Match::GetMentalImage(reaktionszeit)->GetBallPrediction(ms)
    fn mental_ball_prediction(&self, image_time_ms: i32, ms: i32) -> Vector3 {
        let real = self.ball_predict(ms);
        let b = &self.m.body;
        if b.images.is_empty() {
            return real;
        }
        let k = ((image_time_ms as f32 / 100.0).round() as usize).min(b.images.len() - 1);
        let (stamp, pred) = &b.images[k];
        if pred.is_empty() {
            return real;
        }
        let mut index = ms as i64 + b.time_ms - stamp;
        if index >= pred.len() as i64 * 10 {
            index = pred.len() as i64 * 10 - 10;
        }
        let index = (index / 10).max(0) as usize;
        pred[index.min(pred.len() - 1)].enforce_maximum_deviation(&real, MENTAL_MAX_DEVIATION)
    }
    fn ball_touch(&mut self, t: Vector3) {
        if self.m.ball.held {
            self.m.ball.vel = Vec3::ZERO;
            return;
        }
        self.m.ball.vel = Vec3::new(t.c[0], t.c[1], t.c[2]);
    }
    fn ball_set_rotation(&mut self, _x: f32, _y: f32, _z: f32, _b: f32) {}
    fn ball_set_position(&mut self, pos: Vector3) {
        if self.m.ball.held {
            self.m.ball.pos = Vec3::new(pos.c[0], pos.c[1], pos.c[2].max(0.2));
        }
    }
    fn ball_retainer(&self) -> Option<usize> {
        if self.m.ball.held {
            self.m.ball.last_touch
        } else {
            None
        }
    }
    fn set_ball_retainer(&mut self, _p: Option<usize>) {}
    fn actual_time_ms(&self) -> i64 {
        self.m.body.time_ms
    }
    fn is_in_play(&self) -> bool {
        self.in_play()
    }
    fn is_in_set_piece(&self) -> bool {
        matches!(self.m.phase, Phase::SetPiece { .. })
    }
    fn designated_possession_player(&self) -> Option<usize> {
        self.m.gf.designated
    }
    fn team_designated_possession_player(&self, team: u8) -> Option<usize> {
        if team > 1 {
            return None;
        }
        self.m.gf.teams[team as usize].designated
    }
    fn last_touch_team(&self) -> Option<u8> {
        self.m.ball.last_touch.map(|_| self.m.ball.last_touch_team)
    }
    fn team_last_touch_bias(&self, team: u8, decay_ms: i32) -> f32 {
        if team > 1 {
            return 0.0;
        }
        match self.team_last_touch_player(team) {
            Some(p) => self.last_touch_bias(p, decay_ms, None),
            None => 0.0,
        }
    }
    fn team_last_touch_player(&self, team: u8) -> Option<usize> {
        if team > 1 {
            return None;
        }
        let b = &self.m.body;
        (0..b.last_touch_ms.len())
            .filter(|&i| i < self.m.players.len() && self.m.players[i].team == team && b.last_touch_ms[i] > -100_000)
            .max_by_key(|&i| b.last_touch_ms[i])
    }
    fn team_best_possession_player(&self, team: u8) -> Option<usize> {
        self.team_designated_possession_player(team)
    }
    fn team_dynamic_side(&self, team: u8) -> f32 {
        if team > 1 {
            return -1.0;
        }
        self.m.gf_side(team)
    }
    fn set_last_touch_player(&mut self, p: usize, tt: TouchType) {
        if p >= OFFICIAL_BASE {
            return;
        }
        self.m.touch_by(p);
        self.m.body.last_touch_type[p] = tt;
    }
    fn select_player(&mut self, _team: u8, _p: usize) {}
    fn pitch_half_w(&self) -> f32 {
        HALF_L
    }
    fn pitch_half_h(&self) -> f32 {
        HALF_W
    }
    fn team_of(&self, p: usize) -> u8 {
        self.pl(p).team
    }
    fn player_position(&self, p: usize) -> Vector3 {
        gv(self.pl(p).pos)
    }
    fn player_movement(&self, p: usize) -> Vector3 {
        gv(self.pl(p).vel)
    }
    fn player_direction_vec(&self, p: usize) -> Vector3 {
        let pl = self.pl(p);
        let d = if pl.vel.length() > 0.5 { pl.vel.normalize() } else { pl.facing_dir() };
        gv(d)
    }
    fn player_body_direction_vec(&self, p: usize) -> Vector3 {
        gv(self.pl(p).facing_dir())
    }
    fn stats(&self, p: usize) -> PlayerStats {
        stats_of(self.pl(p))
    }
    fn max_velocity(&self, p: usize) -> f32 {
        let pl = self.pl(p);
        let own = self.m.ball.owner == Some(p);
        // Sprint aus der Spielerwertung (Ausdauer, Verletzung), mindestens das GF-Lauftempo
        let mut s = pl.clone();
        s.sprint = true;
        s.top_speed(own).clamp(WALK_SPRINT_SWITCH + 0.5, 10.0)
    }
    fn height(&self, p: usize) -> f32 {
        self.pl(p).height
    }
    fn has_possession(&self, p: usize) -> bool {
        if p >= OFFICIAL_BASE {
            return false;
        }
        if self.m.ball.owner == Some(p) {
            return true;
        }
        self.m.gf.designated == Some(p) && self.pl(p).pos.distance(self.m.ball.xy()) < 1.2 && self.m.ball.pos.z < 1.0
    }
    fn is_goalkeeper(&self, p: usize) -> bool {
        self.pl(p).is_gk
    }
    /// IController::GetReactionTime_ms (+ PlayerController: KI-Stärke, hier mittel)
    fn reaction_time_ms(&self, p: usize) -> i32 {
        let st = stats_of(self.pl(p));
        (80.0 - st.reaction * 40.0).round() as i32 + 50
    }
    fn controller_float_velocity(&self, p: usize) -> f32 {
        self.pl(p).want_vel.length()
    }
    fn allow_last_ditch(&self, _p: usize, _include_pre_touch: bool) -> bool {
        false
    }
    fn last_touch_bias(&self, p: usize, decay_ms: i32, time_ms: Option<i64>) -> f32 {
        if p >= OFFICIAL_BASE || decay_ms <= 0 {
            return 0.0;
        }
        let b = &self.m.body;
        let lt = b.last_touch_ms.get(p).copied().unwrap_or(-100_000);
        if lt <= -100_000 {
            return 0.0;
        }
        let t = time_ms.unwrap_or(b.time_ms);
        let d = (t - lt).max(0) as f32;
        1.0 - (d / decay_ms as f32).clamp(0.0, 1.0)
    }
    fn last_touch_time_ms(&self, p: usize) -> i64 {
        self.m.body.last_touch_ms.get(p).copied().unwrap_or(-100_000)
    }
    fn last_touch_type(&self, p: usize) -> TouchType {
        self.m.body.last_touch_type.get(p).copied().unwrap_or(TouchType::None)
    }
    fn closest_opponent_distance(&self, p: usize) -> f32 {
        if p >= OFFICIAL_BASE {
            return 100.0;
        }
        let me = self.pl(p);
        self.m
            .players
            .iter()
            .filter(|o| o.on_pitch && o.team != me.team)
            .map(|o| o.pos.distance(me.pos))
            .fold(100.0, f32::min)
    }
    fn time_needed_to_get_to_ball_ms(&self, p: usize) -> i32 {
        if p >= OFFICIAL_BASE {
            return 100_000;
        }
        (self.m.gf.ttb.get(p).copied().unwrap_or(10.0) * 1000.0) as i32
    }
    fn desired_time_to_ball_ms(&self, _p: usize) -> i32 {
        0
    }
    fn external_controller_direction(&self, _p: usize) -> Option<Vector3> {
        None
    }
    fn request_command(&mut self, p: usize, queue: &mut PlayerCommandQueue) {
        if p >= EXTRA_BASE {
            let person = self.m.body.extra_people[p - EXTRA_BASE].clone();
            // eigene Sonderbewegung (Selfie, Handy, Foto) – gleiche Auswahl wie GF-Sonderbewegungen
            if person.hold_plan >= 10 {
                queue.push(PlayerCommand {
                    desired_function_type: FunctionType::Special,
                    use_special_var1: true,
                    special_var1: person.hold_plan as i32,
                    use_desired_movement: false,
                    use_desired_look_at: false,
                    ..Default::default()
                });
            }
            queue.push(self.m.movement_command(&person, true));
        } else if p >= OFFICIAL_BASE {
            self.m.official_commands(p - OFFICIAL_BASE, queue);
        } else {
            self.m.player_commands(p, queue);
        }
    }
    fn ai_get_pass(&mut self, _p: usize, _ft: FunctionType, d: Vector3, pw: f32, _a: f32, _b: f32, t: Option<usize>) -> (Vector3, f32, Option<usize>) {
        (d, pw, t)
    }
    fn ai_get_shot_direction(&mut self, _p: usize, d: Vector3, _a: f32) -> Vector3 {
        d
    }
    fn random(&mut self, min: f32, max: f32) -> f32 {
        if self.official {
            self.m.officials_rng.range(min, max)
        } else {
            self.m.rng.range(min, max)
        }
    }
    fn trigger_controlled_ball_collision(&mut self, _p: usize) {}
    fn take_controlled_ball_collision(&mut self, _p: usize) -> bool {
        false
    }
    fn on_touch(&mut self, p: usize, ft: FunctionType, cmd: &PlayerCommand) -> bool {
        if p >= OFFICIAL_BASE {
            return true;
        }
        self.m.gf_touch(p, ft, cmd);
        true
    }
}

impl Match {
    /// GF-Befehlsliste für einen Spieler (ElizaController::RequestCommand, mit den Entscheidungen
    /// der Spiel-KI als Eingabe)
    fn player_commands(&mut self, i: usize, q: &mut PlayerCommandQueue) {
        let p = self.players[i].clone();
        let pos = gv(p.pos);
        let in_play = matches!(self.phase, Phase::Play) && self.hold <= 0.0;
        // nach dem Tor: GF-Jubel (ElizaController::_AddCelebration)
        if let Phase::Goal { team, .. } = self.phase {
            self.celebration_commands(i, team, q);
            return;
        }
        if in_play {
            let ball = self.ball.pos;
            let near = p.pos.distance(ball.truncate()) < 12.0;
            // Grätsche (rules::start_slide)
            if let PState::Slide { dir, .. } = p.state {
                q.push(PlayerCommand {
                    desired_function_type: FunctionType::Sliding,
                    use_desired_movement: true,
                    desired_direction: gv(dir),
                    desired_velocity_float: SPRINT_VELOCITY,
                    use_desired_look_at: true,
                    desired_look_at: pos + gv(p.vel) * 0.1 + gv(dir) * 10.0,
                    ..Default::default()
                });
            }
            // Torwartparade (rules: Dive) – _KeeperDeflectCommand
            if p.is_gk && (matches!(p.state, PState::Dive { .. }) || self.gk_must_save(i)) && !self.ball.held {
                q.push(PlayerCommand {
                    desired_function_type: FunctionType::Deflect,
                    use_desired_movement: false,
                    use_desired_look_at: false,
                    ..Default::default()
                });
            }
            // Pass/Schuss/Flanke (ElizaController::_AddPass / Schuss)
            if let Some((req, _)) = p.pending {
                if near {
                    let ft = match req.kind {
                        super::kick::KickKind::Pass | super::kick::KickKind::Through => FunctionType::ShortPass,
                        super::kick::KickKind::Lob | super::kick::KickKind::Clear => FunctionType::HighPass,
                        super::kick::KickKind::Shot => FunctionType::Shot,
                        _ => FunctionType::ShortPass,
                    };
                    let dir = (req.target - ball.truncate()).normalize_or(p.facing_dir());
                    let mut c = PlayerCommand {
                        desired_function_type: ft,
                        use_desired_movement: false,
                        use_desired_look_at: false,
                        ..Default::default()
                    };
                    c.touch_info.input_direction = gv(dir);
                    c.touch_info.desired_direction = gv(dir);
                    c.touch_info.input_power = if req.power > 0.0 { req.power } else { 0.5 };
                    c.touch_info.desired_power = c.touch_info.input_power;
                    c.touch_info.auto_direction_bias = 1.0;
                    c.touch_info.auto_power_bias = 1.0;
                    c.touch_info.forced_target_player = req.receiver;
                    c.touch_info.target_player = req.receiver;
                    q.push(c);
                }
            }
            let designated = self.gf.designated == Some(i);
            let owner = self.ball.owner == Some(i);
            if !self.ball.held && (designated || owner) && near {
                let (dir, v) = match p.intent {
                    Intent::Dribble(d, _) => (d, p.want_vel.length().max(if p.want_vel.length() > 0.3 { DRIBBLE_VELOCITY } else { 0.0 })),
                    _ => (p.want_vel.normalize_or(p.facing_dir()), p.want_vel.length()),
                };
                let v = v.min(p.top_speed(true));
                // _BallControlCommand
                if p.intent != Intent::Leave {
                    q.push(PlayerCommand {
                        desired_function_type: FunctionType::BallControl,
                        use_desired_movement: true,
                        desired_direction: gv(dir),
                        desired_velocity_float: v,
                        use_desired_look_at: true,
                        desired_look_at: pos + gv(p.vel) * 0.2 + gv(dir) * 10.0,
                        ..Default::default()
                    });
                }
                // _TrapCommand
                if !owner && self.ball.vel.truncate().length() >= 2.0 && p.intent != Intent::Leave {
                    q.push(PlayerCommand {
                        desired_function_type: FunctionType::Trap,
                        use_desired_movement: true,
                        desired_direction: gv(dir),
                        desired_velocity_float: v,
                        use_desired_look_at: true,
                        desired_look_at: pos + gv(p.vel) * 0.3 + gv(dir) * 10.0,
                        ..Default::default()
                    });
                }
            }
            // stehendes Tackling (rules::try_tackle) – _InterfereCommand
            if matches!(p.state, PState::Tackle { t } if t > 0.3) {
                let to = (ball.truncate() - p.pos).normalize_or(p.facing_dir());
                q.push(PlayerCommand {
                    desired_function_type: FunctionType::Interfere,
                    use_desired_movement: true,
                    strict_movement: StrictMovement::False,
                    desired_direction: gv(to),
                    desired_velocity_float: p.vel.length(),
                    ..Default::default()
                });
            }
        }
        q.push(self.movement_command(&p, in_play));
    }

    /// Torwart muss reagieren: Ball fliegt in den eigenen Strafraum aufs Tor (Torwart-Strategie)
    fn gk_must_save(&self, k: usize) -> bool {
        let p = &self.players[k];
        let own = self.own_goal(p.team);
        let b = self.ball.pos;
        let v = self.ball.vel;
        if v.truncate().length() < 8.0 || (v.x * own.x.signum()) <= 0.0 || self.ball.last_touch_team == p.team {
            return false;
        }
        b.truncate().distance(p.pos) < 14.0 && (b.x - own.x).abs() < 18.0
    }

    /// _MovementCommand: Laufrichtung/Tempo aus der KI, Blick wie in GF (zum Ball, je nach Tempo)
    fn movement_command(&self, p: &Player, in_play: bool) -> PlayerCommand {
        let pos = gv(p.pos);
        let own = self.ball.owner.map(|o| std::ptr::eq(&self.players[o], p)).unwrap_or(false);
        let mut want = p.want_vel;
        if !in_play && !matches!(self.phase, Phase::Play) {
            want = self.steer_around(p, want);
        }
        let raw = want.length().min(p.top_speed(own));
        // KI-Tempo wie ein Gamepad gerastert (GF: „emulate controller quantization“); Gehtempo
        // bleibt erhalten – dafür gibt es die eigenen Gehbewegungen
        let walk = raw >= crate::gf::humanoid::WKICK_WALK_MIN && raw < IDLE_DRIBBLE_SWITCH;
        let v = if walk { raw.min(1.7) } else { crate::gf::defines::range_velocity(raw) };
        let dir = if want.length() > 0.05 { gv(want.normalize()) } else { gv(p.facing_dir()) };
        // beim Gehen schaut man, wohin man geht (außer der Blick ist ausdrücklich gewünscht und passt)
        let look_wish = p.look.map(|a| v3(a.cos(), a.sin(), 0.0)).filter(|l| !walk || l.dot(&dir) > 0.5);
        let look_dir = match look_wish {
            Some(l) => l,
            None if walk => dir,
            None => {
                // defaultLookDirection: zum Ball drehen, je schneller desto weniger
                let speed = p.vel.length();
                let dvf = 1.0 - normalized(v.min(speed), IDLE_DRIBBLE_SWITCH, SPRINT_VELOCITY).powf(0.5) * 0.3;
                let focus = gv3(self.ball.pos).get_2d() + gv(if speed > 0.5 { p.vel.normalize() } else { p.facing_dir() }) * 0.5;
                let to = (focus - pos).normalized_or(dir);
                let ang = to.angle2d_to(&dir);
                dir.rotated2d(ang * dvf.powf(0.7))
            }
        };
        let mut c = PlayerCommand {
            desired_function_type: FunctionType::Movement,
            use_desired_movement: true,
            desired_direction: dir,
            desired_velocity_float: v,
            use_desired_look_at: true,
            desired_look_at: pos + look_dir * 10.0,
            ..Default::default()
        };
        if !walk && c.desired_velocity_float < IDLE_DRIBBLE_SWITCH {
            c.desired_direction = look_dir;
        }
        c
    }

    /// Außerhalb des Spiels nicht durch andere hindurchlaufen: um Mitspieler/Gegner herumgehen
    /// (eigene Ergänzung – in GF stoßen die Figuren nur zusammen)
    fn steer_around(&self, p: &Player, want: Vec2) -> Vec2 {
        let sp = want.length();
        if sp < 0.5 {
            return want;
        }
        let dir = want / sp;
        let mut side = 0.0f32;
        for o in self.players.iter().filter(|o| o.on_pitch) {
            let d = o.pos - p.pos;
            let dist = d.length();
            if dist < 0.05 || dist > 3.0 {
                continue;
            }
            let ahead = d.dot(dir);
            if ahead <= 0.0 {
                continue;
            }
            let lat = dir.perp_dot(d);
            if lat.abs() > 1.1 {
                continue;
            }
            // je näher und je mittiger, desto stärker zur Seite
            let w = (1.0 - dist / 3.0) * (1.0 - lat.abs() / 1.1);
            side += -lat.signum().max(-1.0) * w * if lat == 0.0 { 1.0 } else { 1.0 };
        }
        if side == 0.0 {
            return want;
        }
        let ang = side.clamp(-1.0, 1.0) * 0.9;
        rotate(dir, ang) * sp
    }

    /// ElizaController::_AddCelebration
    fn celebration_commands(&mut self, i: usize, scoring_team: u8, q: &mut PlayerCommandQueue) {
        let p = self.players[i].clone();
        let pos = gv(p.pos);
        let team = p.team;
        let scorer = self.ball.last_touch.filter(|&s| self.players[s].team == scoring_team);
        let last_touch_of_team = if team == scoring_team { scorer } else { None };
        let x_side = if self.ball.pos.x > 0.0 { 1.0 } else { -1.0 };
        let mut y_side = self.gf_side(team);
        if let Some(lt) = last_touch_of_team {
            y_side = if self.players[lt].pos.y > 0.0 { 1.0 } else { -1.0 };
        }
        let mut cele_pos = v3(HALF_L * x_side, HALF_W * y_side, 0.0);
        let mut dir = (cele_pos - pos).normalized_or(gv(p.facing_dir()));
        let mut vel = clamp_velocity((cele_pos - pos).length() / 4.0);
        let mut look = pos + gv(p.facing_dir()) * 1000.0;
        let cele_type;
        let mut made_goal = 1;
        if team != scoring_team {
            cele_type = 2;
            vel = IDLE_VELOCITY;
        } else {
            cele_type = 1;
            if scorer == Some(i) {
                made_goal = 2;
                vel = SPRINT_VELOCITY;
            } else if let Some(s) = last_touch_of_team {
                let sp = gv(self.players[s].pos);
                if (sp - pos).length() < 20.0 {
                    cele_pos = sp;
                    dir = ((sp * 0.5 + cele_pos * 0.5) - pos).normalized_or(dir);
                    vel = clamp_velocity((sp - pos).length() / 2.0);
                } else {
                    vel = IDLE_VELOCITY;
                }
                look = pos + gv(self.players[s].facing_dir()) * 100.0;
            }
        }
        let since = self.body.time_ms - self.body.goal_ms;
        if since > 2000 && since < 4000 {
            q.push(PlayerCommand {
                desired_function_type: FunctionType::Special,
                use_special_var1: true,
                special_var1: cele_type,
                use_special_var2: true,
                special_var2: made_goal,
                use_desired_movement: false,
                use_desired_look_at: false,
                ..Default::default()
            });
        }
        // nicht durch Mitspieler hindurch zum Torschützen
        let mv = self.steer_around(&p, sv(dir) * vel);
        let (d2, v2) = if mv.length() > 0.01 { (gv(mv.normalize()), vel) } else { (dir, vel) };
        q.push(PlayerCommand {
            desired_function_type: FunctionType::Movement,
            use_desired_movement: true,
            desired_direction: d2,
            desired_velocity_float: v2,
            use_desired_look_at: true,
            desired_look_at: look,
            ..Default::default()
        });
    }

    /// Schiedsrichter/Linienrichter: Bewegung aus officials.rs, Karte zeigen als GF-Bewegung
    fn official_commands(&mut self, k: usize, q: &mut PlayerCommandQueue) {
        let p = self.officials[k].clone();
        if k == 0 {
            if let Some(cs) = &self.card_show {
                if cs.started && !cs.shown_gf {
                    q.push(PlayerCommand {
                        desired_function_type: FunctionType::Special,
                        use_special_var1: true,
                        special_var1: 3,
                        use_desired_movement: false,
                        use_desired_look_at: false,
                        ..Default::default()
                    });
                }
            }
        }
        q.push(self.movement_command(&p, true));
    }

    /// Ballkontakt im Trefferbild der GF-Bewegung → Ballregeln des Spiels
    fn gf_touch(&mut self, i: usize, ft: FunctionType, cmd: &PlayerCommand) {
        self.body.gf_touch_ms[i] = self.body.time_ms;
        let reach = self.players[i].pos.distance(self.ball.xy()) < 1.6 && self.ball.pos.z < 2.6;
        if !reach || self.ball.held && ft != FunctionType::Deflect {
            return;
        }
        match ft {
            FunctionType::Deflect => {
                if self.players[i].is_gk {
                    self.keeper_contact(i);
                } else {
                    self.deflect(i, 0.6);
                }
            }
            FunctionType::Sliding => {
                if self.players[i].touch_cd <= 0.0 {
                    self.contact(i);
                }
            }
            FunctionType::Interfere => {
                if self.players[i].touch_cd <= 0.0 {
                    self.contact(i);
                }
            }
            FunctionType::ShortPass | FunctionType::LongPass | FunctionType::HighPass | FunctionType::Shot => {
                if self.check_offside_touch(i) {
                    return;
                }
                if let Some((mut req, ttl)) = self.players[i].pending.take() {
                    // seit dem Tastendruck ist der Mitspieler weitergelaufen: Ziel mitführen
                    if let Some(r) = req.receiver {
                        use super::kick::KickKind as K;
                        if matches!(req.kind, K::Pass | K::Through | K::Lob) && r < self.players.len() {
                            let elapsed = (0.9 - ttl).clamp(0.0, 0.9);
                            req.target += self.players[r].vel * elapsed;
                        }
                    }
                    if self.ball.pos.z < 1.5 {
                        self.kick(i, req);
                    } else {
                        self.header(i, Some(req));
                    }
                } else {
                    self.contact(i);
                }
            }
            FunctionType::Trap => {
                if self.check_offside_touch(i) {
                    return;
                }
                self.trap(i, 1.0);
            }
            FunctionType::BallControl => {
                if self.check_offside_touch(i) {
                    return;
                }
                let d = sv(cmd.desired_direction).normalize_or(self.players[i].facing_dir());
                let push = match self.players[i].intent {
                    Intent::Dribble(_, push) => push,
                    _ => normalized(cmd.desired_velocity_float, DRIBBLE_VELOCITY, SPRINT_VELOCITY) * 0.6,
                };
                if self.ball.owner == Some(i) || self.ball.vel.truncate().length() < 2.5 {
                    self.dribble_touch(i, d, push);
                } else {
                    self.trap(i, 1.0);
                }
            }
            _ => {}
        }
    }

    /// Sturz einer Figur anfordern (Foul): GF-Sturzart
    pub(crate) fn request_trip(&mut self, i: usize, kind: i32, push: Vec2) {
        let n = self.players.len();
        let no = self.officials.len();
        self.body.ensure(n, no);
        self.body.trip_req[i] = kind;
        self.body.trip_dir[i] = push;
        self.body.tripped[i] = false;
    }

    /// Zielen (Standard, Torwart mit Ball): Zielrichtung drehen, der Körper folgt über GF-Bewegungen
    pub(crate) fn aim_turn(&mut self, i: usize, pad: &super::control::Pad, rate: f32, dt: f32) {
        let n = self.players.len();
        let no = self.officials.len();
        self.body.ensure(n, no);
        let mut a = self.body.aim[i].unwrap_or(self.players[i].facing);
        super::control::turn_relative(&mut a, pad, rate, dt);
        self.body.aim[i] = Some(a);
        self.players[i].look = Some(a);
    }

    /// Zielrichtung (Standard/Torwart mit Ball), sonst Blickrichtung
    pub fn aim_angle(&self, i: usize) -> f32 {
        self.body.aim.get(i).copied().flatten().unwrap_or(self.players[i].facing)
    }

    pub(crate) fn set_aim(&mut self, i: usize, a: f32) {
        let n = self.players.len();
        let no = self.officials.len();
        self.body.ensure(n, no);
        self.body.aim[i] = Some(a);
        self.players[i].look = Some(a);
    }

    /// Ballkontakt durch das Spiel (touch_by) für die GF-Figur merken
    pub(crate) fn body_note_touch(&mut self, i: usize) {
        let n = self.players.len();
        let no = self.officials.len();
        self.body.ensure(n, no);
        self.body.last_touch_ms[i] = self.body.time_ms;
    }

    /// Figuren weiterlaufen lassen (100 Hz) und Spieler/Offizielle danach setzen
    pub fn bodies_step(&mut self, dt: f32) {
        let n = self.players.len();
        let no = self.officials.len();
        self.body.ensure(n, no);
        if let Phase::Goal { .. } = self.phase {
            if !self.body.was_goal {
                self.body.goal_ms = self.body.time_ms;
                self.body.was_goal = true;
            }
        } else {
            self.body.was_goal = false;
        }
        // Zielen nur beim Standard bzw. mit dem Ball in der Hand; Blick dorthin halten
        let aiming = matches!(self.phase, Phase::SetPiece { .. });
        for i in 0..n {
            if let Some(a) = self.body.aim[i] {
                let holds = self.ball.held && self.ball.last_touch == Some(i);
                if aiming || holds {
                    if self.players[i].look.is_none() {
                        self.players[i].look = Some(a);
                    }
                } else {
                    self.body.aim[i] = None;
                }
            }
        }
        // Ballbahn für die Figuren (10-ms-Schritte, 3 s)
        self.body.path = self.ball.predict(&self.env, 3.0, 0.01).into_iter().map(gv3).collect();
        self.body.path_off_ms = 0;
        let anims = crate::gf::anims();
        // neue Figuren, Versetzungen von außen (Anstoß, Standards, Einwechslung)
        for i in 0..n {
            let p = &self.players[i];
            let show = p.on_pitch || p.leaving || p.entering;
            if !show {
                self.body.players[i] = None;
                self.players[i].pose = None;
                continue;
            }
            let pos = gv(p.pos);
            let focus = pos + gv(p.facing_dir()) * 10.0;
            match self.body.players[i].take() {
                None => {
                    let h = {
                        let mut w = MatchWorld { m: self, official: false };
                        Humanoid::new(anims.clone(), i, w.m.players[i].height, &mut w, pos, focus)
                    };
                    self.body.players[i] = Some(h);
                }
                Some(mut h) => {
                    let d = (pos - h.position()).get_2d();
                    if d.length() > 1.5 {
                        let mut w = MatchWorld { m: self, official: false };
                        h.reset_position(pos, focus, &mut w);
                    } else if d.length() > 0.0005 {
                        h.offset_position(d);
                    }
                    self.body.players[i] = Some(h);
                }
            }
            // Foul/Stolpern: Figur fällt (Humanoid::TripMe) – anfordern, bis die GF-Sturzbewegung läuft
            let fallen = matches!(self.players[i].state, PState::Fallen { .. });
            let (ft, sliding) = self.body.players[i].as_ref().map(|h| (h.current_function_type(), h.current_function_type() == FunctionType::Sliding)).unwrap_or((FunctionType::None, false));
            if !fallen {
                self.body.tripped[i] = false;
                self.body.trip_req[i] = 0;
                self.body.trip_dir[i] = Vec2::ZERO;
            } else if ft == FunctionType::Trip {
                self.body.tripped[i] = true;
            } else if !self.body.tripped[i] && !sliding && ft != FunctionType::Deflect {
                let p = &self.players[i];
                let push = self.body.trip_dir[i];
                let dir = if push.length() > 0.1 { push.normalize() } else if p.vel.length() > 0.5 { p.vel.normalize() } else { p.facing_dir() };
                let req = self.body.trip_req[i];
                let tt = if req > 0 { req } else if p.vel.length() > 4.0 { 3 } else { 2 };
                let mut h = self.body.players[i].take().unwrap();
                {
                    let w = MatchWorld { m: self, official: false };
                    h.trip_me(gv(dir), tt, &w);
                }
                self.body.players[i] = Some(h);
            }
        }
        for k in 0..no {
            let p = &self.officials[k];
            let pos = gv(p.pos);
            let focus = pos + gv(p.facing_dir()) * 10.0;
            match self.body.officials[k].take() {
                None => {
                    let h = {
                        let mut w = MatchWorld { m: self, official: true };
                        Humanoid::new(anims.clone(), OFFICIAL_BASE + k, w.m.officials[k].height, &mut w, pos, focus)
                    };
                    self.body.officials[k] = Some(h);
                }
                Some(mut h) => {
                    let d = (pos - h.position()).get_2d();
                    if d.length() > 1.5 {
                        let mut w = MatchWorld { m: self, official: true };
                        h.reset_position(pos, focus, &mut w);
                    } else if d.length() > 0.0005 {
                        h.offset_position(d);
                    }
                    self.body.officials[k] = Some(h);
                }
            }
        }
        // Flitzer/Ordner: Hilfsperson aus dem Weg von extras.rs, Figur dorthin nachführen
        let ne = self.extras.len();
        if self.body.extras.len() != ne {
            self.body.extras.resize(ne, None);
        }
        if let Some(tpl) = self.officials.first().cloned() {
            self.body.extra_people.resize(ne, tpl);
        }
        for k in 0..ne.min(self.body.extra_people.len()) {
            let e = self.extras[k].clone();
            {
                let ep = &mut self.body.extra_people[k];
                ep.pos = e.pos;
                ep.want_vel = if e.gone { Vec2::ZERO } else { e.vel };
                ep.sprint = e.vel.length() > WALK_SPRINT_SWITCH;
                ep.look = if e.vel.length() < 0.6 { Some(e.facing) } else { None };
                ep.height = if e.role == 0 { 1.80 } else { 1.86 };
                ep.on_pitch = true;
                ep.facing = e.pose.as_ref().map(|p| p.facing).unwrap_or(e.facing);
                ep.hold_plan = if e.special_t > 0.0 { e.special } else { 0 };
            }
            let pos = gv(e.pos);
            let focus = pos + v3(e.facing.cos(), e.facing.sin(), 0.0) * 10.0;
            match self.body.extras[k].take() {
                None => {
                    let h = {
                        let mut w = MatchWorld { m: self, official: true };
                        Humanoid::new(anims.clone(), EXTRA_BASE + k, if e.role == 0 { 1.80 } else { 1.86 }, &mut w, pos, focus)
                    };
                    self.body.extras[k] = Some(h);
                }
                Some(mut h) => {
                    let d = (pos - h.position()).get_2d();
                    if d.length() > 1.5 {
                        let mut w = MatchWorld { m: self, official: true };
                        h.reset_position(pos, focus, &mut w);
                    } else if d.length() > 0.0005 {
                        h.offset_position(d);
                    }
                    self.body.extras[k] = Some(h);
                }
            }
        }
        self.body.acc += dt;
        while self.body.acc >= 0.01 - 1e-6 {
            self.body.acc -= 0.01;
            self.body.time_ms += 10;
            // Match::Process: alle 100 ms ein neues Bild für die KI
            if self.body.images.is_empty() || self.body.time_ms % 100 == 0 {
                let off = (self.body.path_off_ms / 10) as usize;
                let mut pred: Vec<Vector3> = vec![gv3(self.ball.pos)];
                pred.extend(self.body.path.iter().skip(off).copied());
                self.body.images.insert(0, (self.body.time_ms, pred));
                self.body.images.truncate(3);
            }
            for i in 0..n {
                let Some(mut h) = self.body.players[i].take() else { continue };
                {
                    let mut w = MatchWorld { m: self, official: false };
                    h.process(&mut w);
                    h.calculate_geom_offsets(&w);
                }
                h.fetch_put_buffers();
                self.sync_from_body(i, &h, false);
                self.body.players[i] = Some(h);
            }
            for k in 0..no {
                let Some(mut h) = self.body.officials[k].take() else { continue };
                {
                    let mut w = MatchWorld { m: self, official: true };
                    h.process(&mut w);
                    h.calculate_geom_offsets(&w);
                }
                h.fetch_put_buffers();
                if let Some(cs) = self.card_show.as_mut() {
                    if k == 0 && cs.started && h.current_function_type() == FunctionType::Special {
                        cs.shown_gf = true;
                    }
                }
                self.sync_from_body(k, &h, true);
                self.body.officials[k] = Some(h);
            }
            for k in 0..ne {
                let Some(mut h) = self.body.extras[k].take() else { continue };
                {
                    let mut w = MatchWorld { m: self, official: true };
                    h.process(&mut w);
                    h.calculate_geom_offsets(&w);
                }
                h.fetch_put_buffers();
                // Weg bleibt bei extras.rs; die Figur liefert Haltung und Blickrichtung
                let ep = &mut self.body.extra_people[k];
                ep.pos = sv(h.position());
                let bd = h.body_direction_vec();
                let facing = bd.c[1].atan2(bd.c[0]);
                let (j, root) = pose_from_skel(&h.skel);
                let ex = &mut self.extras[k];
                set_pose(&mut ex.pose, j, root, facing, &h);
                self.body.extras[k] = Some(h);
            }
            self.body.path_off_ms += 10;
        }
        let alpha = (self.body.acc / 0.01).clamp(0.0, 1.0);
        for p in self.players.iter_mut().chain(self.officials.iter_mut()) {
            if let Some(pose) = p.pose.as_mut() {
                pose.alpha = alpha;
            }
        }
        for e in self.extras.iter_mut() {
            if let Some(pose) = e.pose.as_mut() {
                pose.alpha = alpha;
            }
        }
    }

    fn sync_from_body(&mut self, i: usize, h: &Humanoid, official: bool) {
        let p = if official { &mut self.officials[i] } else { &mut self.players[i] };
        let pos = h.position();
        p.pos = sv(pos);
        p.vel = sv(h.movement());
        let bd = h.body_direction_vec();
        p.facing = bd.c[1].atan2(bd.c[0]);
        let (j, root) = pose_from_skel(&h.skel);
        let facing = p.facing;
        set_pose(&mut p.pose, j, root, facing, h);
        // Höhe des Körpers (Sprung/Hechten) für Kopfball/Torwart
        p.z = (root.z).max(0.0);
        let _ = PI;
    }
}

fn set_pose(slot: &mut Option<Box<GfPose>>, j: [Quat; 13], root: Vec3, facing: f32, h: &Humanoid) {
    let (anim, frame, orient, no_pos) = (h.apply.anim as u32, h.apply.frame_num, h.apply.orientation, h.apply.no_pos);
    match slot.as_mut() {
        Some(pose) => {
            pose.root[0] = pose.root[1];
            pose.joints[0] = pose.joints[1];
            pose.root[1] = root;
            pose.joints[1] = j;
            pose.anim = anim;
            pose.frame = frame;
            pose.orient = orient;
            pose.no_pos = no_pos;
            pose.facing = facing;
        }
        None => {
            *slot = Some(Box::new(GfPose { root: [root; 2], joints: [j; 2], alpha: 1.0, anim, frame, orient, no_pos, facing }));
        }
    }
}

/// Lage aus Bewegung + Bild ohne Glättung (Netzwerk/Wiederholung)
pub fn pose_from_anim(anim: u32, frame: i32, orient: f32, root_xy: Vec2, no_pos: bool) -> Option<GfPose> {
    let anims = crate::gf::anims();
    if anim as usize >= anims.animations.len() {
        return None;
    }
    let a = anims.anim(anim as usize);
    let mut skel = Skeleton::player_object();
    skel.nodes[BodyPart::Player as usize].absolute = true;
    let mut offs = crate::gf::animation::empty_offsets();
    a.apply(&mut skel, frame.clamp(0, a.frame_count() - 1), -1, false, 0.0, gv(root_xy), orient, &mut offs, None, 10, no_pos);
    let (j, mut root) = pose_from_skel(&skel);
    if no_pos {
        root.x = root_xy.x;
        root.y = root_xy.y;
    }
    let bd = skel.derived_rotation(BodyPart::Body) * v3(0.0, -1.0, 0.0);
    let facing = bd.c[1].atan2(bd.c[0]);
    Some(GfPose { root: [root; 2], joints: [j; 2], alpha: 1.0, anim, frame, orient, no_pos, facing })
}

fn normalized(v: f32, lo: f32, hi: f32) -> f32 {
    ((v - lo) / (hi - lo)).clamp(0.0, 1.0)
}
