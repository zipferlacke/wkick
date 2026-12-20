//! Körper aller Figuren auf dem Platz = GF-Bewegungsengine (`crate::gf::humanoid`), 1:1.
//!
//! Die Befehle kommen aus dem GF-Spiel (sim/gfm: ElizaController, HumanController,
//! RefereeController), die Figur wählt daraus ihre Bewegung und spielt den Ball selbst – genau
//! wie im Original. Position, Tempo und Blickrichtung kommen ausschließlich aus der Figur.
//!
//! Alles läuft mit 100 Schritten/s (wie GF), die Darstellung mit 60 Bildern – je Bild laufen ein
//! bis zwei Schritte; für die Darstellung wird zwischen den letzten beiden Figurenbildern gemittelt.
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
    /// GF-Spielzeit (ms), +10 je Schritt
    pub time_ms: i64,
    /// letzter Ballkontakt je Spieler (GF-Zeit) und Art
    pub last_touch_ms: Vec<i64>,
    pub last_touch_type: Vec<TouchType>,
    /// Zielrichtung beim Standard (Mensch dreht relativ zur Kamera)
    pub aim: Vec<Option<f32>>,
    /// Flitzer/Ordner: GF-Figur und eine Hilfsperson mit Tempo/Blick (Weg macht extras.rs)
    pub extras: Vec<Option<Humanoid>>,
    extra_people: Vec<Player>,
}

/// Index der Hilfspersonen (Flitzer, Ordner) in der Sicht der GF-Figur
pub const EXTRA_BASE: usize = 2000;

impl Bodies {
    fn ensure(&mut self, n: usize, no: usize) {
        if self.players.len() < n {
            self.players.resize(n, None);
            self.last_touch_ms.resize(n, -100_000);
            self.last_touch_type.resize(n, TouchType::None);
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
pub struct MatchWorld<'a> {
    m: &'a mut Match,
    /// gerade bearbeitete Figur ist ein Offizieller/Hilfsperson
    official: bool,
}

pub fn world(m: &mut Match) -> MatchWorld<'_> {
    MatchWorld { m, official: false }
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
    fn is_player(&self, p: usize) -> bool {
        p < OFFICIAL_BASE && p < self.m.players.len()
    }
}

pub fn stats_of(p: &Player) -> PlayerStats {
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
        self.m.bp(ms)
    }
    fn ball_movement(&self) -> Vector3 {
        gv3(self.m.ball.vel)
    }
    /// Match::GetMentalImage(reaktionszeit)->GetBallPrediction(ms)
    fn mental_ball_prediction(&self, image_time_ms: i32, ms: i32) -> Vector3 {
        let k = self.m.image_index(image_time_ms);
        self.m.mi_ball(k, ms)
    }
    fn ball_touch(&mut self, t: Vector3) {
        self.m.gf_ball_touch(t);
    }
    fn ball_set_rotation(&mut self, x: f32, y: f32, z: f32, b: f32) {
        self.m.ball.set_rotation(x, y, z, b);
        self.m.ball.refresh(&self.m.env);
    }
    fn ball_set_position(&mut self, pos: Vector3) {
        self.m.ball.set_position(Vec3::new(pos.c[0], pos.c[1], pos.c[2]));
        self.m.ball.refresh(&self.m.env);
    }
    fn ball_retainer(&self) -> Option<usize> {
        self.m.gfm.retainer
    }
    fn backpass_forbids(&self, p: usize) -> bool {
        self.is_player(p) && self.m.backpass_forbids(p)
    }
    fn set_ball_retainer(&mut self, p: Option<usize>) {
        self.m.gfm.retainer = p;
        self.m.ball.held = p.is_some();
        if let Some(k) = p {
            if self.is_player(k) && self.m.players[k].is_gk {
                let (team, keeper) = (self.m.players[k].team, self.m.players[k].name.clone());
                self.m.event(super::events::GameEvent::Save { team, keeper, caught: true });
            }
        }
    }
    fn actual_time_ms(&self) -> i64 {
        self.m.body.time_ms
    }
    fn is_in_play(&self) -> bool {
        self.m.gfm.in_play
    }
    fn is_in_set_piece(&self) -> bool {
        self.m.gfm.in_set_piece
    }
    fn designated_possession_player(&self) -> Option<usize> {
        Some(self.m.designated())
    }
    fn team_designated_possession_player(&self, team: u8) -> Option<usize> {
        if team > 1 {
            return None;
        }
        Some(self.m.designated_team(team))
    }
    fn last_touch_team(&self) -> Option<u8> {
        self.m.gfm.last_touch_team
    }
    fn team_last_touch_bias(&self, team: u8, decay_ms: i32) -> f32 {
        if team > 1 {
            return 0.0;
        }
        self.m.team_last_touch_bias(team, decay_ms)
    }
    fn team_last_touch_player(&self, team: u8) -> Option<usize> {
        if team > 1 {
            return None;
        }
        self.m.gfm.tm[team as usize].last_touch_player
    }
    fn team_best_possession_player(&self, team: u8) -> Option<usize> {
        if team > 1 {
            return None;
        }
        self.m.best_possession_player(team)
    }
    fn team_dynamic_side(&self, team: u8) -> f32 {
        if team > 1 {
            return -1.0;
        }
        self.m.side(team)
    }
    fn set_last_touch_player(&mut self, p: usize, tt: TouchType) {
        if !self.is_player(p) {
            return;
        }
        self.m.set_last_touch_player(p, tt);
    }
    fn select_player(&mut self, team: u8, p: usize) {
        if team > 1 || !self.is_player(p) {
            return;
        }
        self.m.select_player_pub(team, p);
    }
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
        if self.is_player(p) {
            self.m.gpos(p)
        } else {
            gv(self.pl(p).pos)
        }
    }
    fn player_movement(&self, p: usize) -> Vector3 {
        if self.is_player(p) {
            self.m.gmov(p)
        } else {
            gv(self.pl(p).vel)
        }
    }
    fn player_direction_vec(&self, p: usize) -> Vector3 {
        if self.is_player(p) {
            return self.m.gdir(p);
        }
        let pl = self.pl(p);
        let d = if pl.vel.length() > 0.5 { pl.vel.normalize() } else { pl.facing_dir() };
        gv(d)
    }
    fn player_body_direction_vec(&self, p: usize) -> Vector3 {
        if self.is_player(p) {
            if let Some(h) = self.m.hum(p) {
                return h.body_direction_vec();
            }
        }
        gv(self.pl(p).facing_dir())
    }
    fn stats(&self, p: usize) -> PlayerStats {
        if !self.is_player(p) {
            return stats_of(self.pl(p));
        }
        // Player::GetStat: Grundwert · Schwierigkeit · Ermüdung
        let mut st = stats_of(self.pl(p));
        let mut mult = 0.3 + 0.7 * self.m.difficulty_for(self.m.players[p].team);
        mult *= 0.7 + 0.3 * self.m.gfm.pl.get(p).map(|x| x.fatigue_inv).unwrap_or(1.0);
        st.scale(mult);
        st
    }
    fn max_velocity(&self, p: usize) -> f32 {
        if self.is_player(p) {
            return self.m.gmax_vel(p);
        }
        let pace = stats_of(self.pl(p)).velocity;
        SPRINT_VELOCITY * (0.9 + pace * 0.1)
    }
    fn height(&self, p: usize) -> f32 {
        self.pl(p).height
    }
    fn has_possession(&self, p: usize) -> bool {
        self.is_player(p) && self.m.gfm.pl.get(p).map(|x| x.has_possession).unwrap_or(false)
    }
    fn is_goalkeeper(&self, p: usize) -> bool {
        self.is_player(p) && self.m.gf_role(p) == crate::sim::gfm::GfRole::Gk
    }
    fn takes_part(&self, p: usize) -> bool {
        !self.is_player(p) || self.m.is_active(p)
    }
    fn reaction_time_ms(&self, p: usize) -> i32 {
        if self.is_player(p) {
            self.m.controller_reaction_time_ms(p)
        } else {
            60
        }
    }
    fn controller_float_velocity(&self, p: usize) -> f32 {
        if !self.is_player(p) {
            return self.pl(p).want_vel.length();
        }
        self.m.controller_float_velocity(p)
    }
    fn allow_last_ditch(&self, p: usize, include_pre_touch: bool) -> bool {
        self.is_player(p) && self.m.allow_last_ditch(p, include_pre_touch)
    }
    fn last_touch_bias(&self, p: usize, decay_ms: i32, time_ms: Option<i64>) -> f32 {
        if !self.is_player(p) {
            return 0.0;
        }
        self.m.player_last_touch_bias(p, decay_ms, time_ms)
    }
    fn last_touch_time_ms(&self, p: usize) -> i64 {
        self.m.body.last_touch_ms.get(p).copied().unwrap_or(-100_000)
    }
    fn last_touch_type(&self, p: usize) -> TouchType {
        self.m.body.last_touch_type.get(p).copied().unwrap_or(TouchType::None)
    }
    fn closest_opponent_distance(&self, p: usize) -> f32 {
        if !self.is_player(p) {
            return 100.0;
        }
        let team = self.m.players[p].team;
        let me = self.m.gpos(p);
        self.m.active(1 - team).into_iter().map(|o| (self.m.gpos(o) - me).length()).fold(100.0, f32::min)
    }
    fn time_needed_to_get_to_ball_ms(&self, p: usize) -> i32 {
        if !self.is_player(p) {
            return 100_000;
        }
        self.m.gfm.pl.get(p).map(|x| x.ttb_ms).unwrap_or(1000)
    }
    fn desired_time_to_ball_ms(&self, p: usize) -> i32 {
        if !self.is_player(p) {
            return 0;
        }
        self.m.gfm.pl.get(p).map(|x| x.desired_ttb_ms).unwrap_or(0)
    }
    /// HumanController::GetDirection
    fn external_controller_direction(&self, p: usize) -> Option<Vector3> {
        if !self.is_player(p) || !self.m.is_human(p) {
            return None;
        }
        let d = self.m.gfm.pl[p].input_dir;
        Some(d.normalized_or(self.m.gdir(p)))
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
            self.m.referee_commands(p - OFFICIAL_BASE, queue);
        } else if !self.m.is_active(p) || self.m.hold > 0.0 {
            // geht vom Platz / kommt herein: Weg aus mod.rs (Wechsel, Platzverweis)
            let person = self.m.players[p].clone();
            queue.push(self.m.movement_command(&person, false));
        } else if self.m.is_human(p) {
            self.m.human_request_command(p, queue);
        } else {
            self.m.eliza_request_command(p, queue);
        }
    }
    fn ai_get_pass(&mut self, p: usize, ft: FunctionType, d: Vector3, pw: f32, a: f32, b: f32, t: Option<usize>) -> (Vector3, f32, Option<usize>) {
        if !self.is_player(p) {
            return (d, pw, t);
        }
        crate::sim::gfm::aif::get_pass(self.m, p, ft, &d, pw, a, b, t)
    }
    fn ai_get_shot_direction(&mut self, p: usize, d: Vector3, a: f32) -> Vector3 {
        if !self.is_player(p) {
            return d;
        }
        crate::sim::gfm::aif::shot_direction(self.m, p, &d, a)
    }
    fn random(&mut self, min: f32, max: f32) -> f32 {
        if self.official {
            self.m.officials_rng.range(min, max)
        } else {
            self.m.gfm.rng.range(min, max)
        }
    }
    fn trigger_controlled_ball_collision(&mut self, p: usize) {
        if self.is_player(p) {
            self.m.gfm.pl[p].trigger_controlled = true;
        }
    }
    fn take_controlled_ball_collision(&mut self, p: usize) -> bool {
        if !self.is_player(p) {
            return false;
        }
        std::mem::take(&mut self.m.gfm.pl[p].trigger_controlled)
    }
    /// Ballkontakt im Trefferbild: GF führt ihn aus; WKick meldet Pass/Schuss für Kommentar/Statistik
    fn on_trick_start(&mut self, p: usize, trick: u8, fake: Vector3) {
        if !self.is_player(p) {
            return;
        }
        {
            let h = &mut self.m.gfm.pl[p].hc;
            h.trick_req = 0;
            if matches!(trick, crate::gf::defines::TRICK_JUGGLE | crate::gf::defines::TRICK_JUGGLEWALK | crate::gf::defines::TRICK_FLICKUP) {
                h.juggle_n += 1;
            }
        }
        // Gegner in der Nähe fallen auf die Täuschung herein (wie bei der Finte: Zufall nach
        // Verteidigung, Dribbling, Schwierigkeit) und machen einen Schritt in die falsche Richtung
        if fake.length() > 0.1 {
            let me = self.m.gpos(p);
            let team = self.m.players[p].team;
            let now = self.m.body.time_ms;
            for o in self.m.active_all() {
                let near = self.m.players[o].team != team && self.m.gpos(o).distance(&me) < 4.5 && !self.m.is_human(o);
                if near && std::env::var("WKICK_TRICK_DEBUG").is_ok() {
                    eprintln!("trick {trick}: Gegner {o} {:.1} m, fällt rein: {}", self.m.gpos(o).distance(&me), self.m.feint_bites(o, p));
                }
                if near && self.m.feint_bites(o, p) {
                    self.m.gfm.pl[o].bait = Some((now + 700, fake.normalized0()));
                }
            }
        }
        let pl = &self.m.players[p];
        let ev = super::events::GameEvent::Trick { team: pl.team, player: pl.name.clone(), name: crate::gf::defines::TRICK_NAMES[trick as usize].to_string() };
        self.m.event(ev);
    }
    fn shot_timing_error(&self, p: usize, anim_ms: i64) -> f32 {
        if !self.is_player(p) || !self.m.is_human(p) {
            return 0.0;
        }
        let r = self.m.gfm.pl[p].hc.shot_release_ms;
        if r < 0 {
            return 0.0;
        }
        let waited = self.m.body.time_ms - r - anim_ms;
        ((waited as f32 - 60.0) / 400.0).clamp(0.0, 1.0)
    }
    fn on_trick_touch(&mut self, p: usize, _trick: u8, through: bool) {
        if through && self.is_player(p) {
            let opp = 1 - self.m.players[p].team;
            let now = self.m.body.time_ms;
            self.m.gfm.nutmeg = Some((now + 450, opp));
            // getunnelter Gegner muss sich erst umdrehen
            let me = self.m.gpos(p);
            for o in self.m.active_all() {
                if self.m.players[o].team == opp && self.m.gpos(o).distance(&me) < 3.0 && !self.m.is_human(o) {
                    self.m.gfm.pl[o].bait = Some((now + 650, Vector3::ZERO));
                }
            }
        }
    }
    fn on_feint(&mut self, p: usize) {
        if self.is_player(p) {
            // Aktion ist erledigt (sonst würde der Mensch-Controller sie gleich noch einmal auslösen)
            crate::sim::gfm::human::reset(&mut self.m.gfm.pl[p].hc);
            let pl = &self.m.players[p];
            let ev = super::events::GameEvent::Feint { team: pl.team, player: pl.name.clone() };
            self.m.event(ev);
        }
    }
    fn on_touch(&mut self, p: usize, ft: FunctionType, cmd: &PlayerCommand) -> bool {
        if !self.is_player(p) {
            return true;
        }
        // Beinschuss: der getunnelte Gegner kommt nicht an den flachen Ball
        if let Some((until, t)) = self.m.gfm.nutmeg {
            if self.m.body.time_ms < until && self.m.players[p].team == t && self.m.ball.pos.z < 0.6 {
                return true;
            }
        }
        self.m.note_kick(p, ft, cmd);
        false
    }
}

impl Match {
    /// _MovementCommand: Laufrichtung/Tempo aus der KI, Blick wie in GF (zum Ball, je nach Tempo)
    pub(crate) fn movement_command(&self, p: &Player, in_play: bool) -> PlayerCommand {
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
    pub(crate) fn steer_around(&self, p: &Player, want: Vec2) -> Vec2 {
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

    pub(crate) fn body_ensure(&mut self, n: usize, no: usize) {
        self.body.ensure(n, no);
    }

    /// GF Ball::Touch (+ Lagebild-Ballbahn und Ballbesitz neu)
    pub(crate) fn gf_ball_touch(&mut self, t: Vector3) {
        self.ball.touch(Vec3::new(t.c[0], t.c[1], t.c[2]));
        self.ball.refresh(&self.env);
        if !self.gfm.images.is_empty() {
            let ball: Vec<Vector3> = (0..crate::sim::gfm::BALL_PREDICTION_SIZE_MS / 10).map(|k| self.bp(k * 10)).collect();
            self.gfm.images[0].ball = ball;
        }
        self.update_possession_stats(0);
        self.update_possession_stats(1);
    }

    /// eine Figur 100 Hz weiter (Player::Process → Humanoid::Process)
    pub(crate) fn body_process_player(&mut self, i: usize) {
        let Some(mut h) = self.body.players.get_mut(i).and_then(|h| h.take()) else { return };
        {
            let mut w = MatchWorld { m: self, official: false };
            h.process(&mut w);
            h.calculate_geom_offsets(&w);
        }
        h.fetch_put_buffers();
        self.sync_from_body(i, &h, false);
        self.body.players[i] = Some(h);
    }

    pub(crate) fn body_process_officials(&mut self) {
        for k in 0..self.officials.len().min(self.body.officials.len()) {
            let Some(mut h) = self.body.officials[k].take() else { continue };
            {
                let mut w = MatchWorld { m: self, official: true };
                h.process(&mut w);
                h.calculate_geom_offsets(&w);
            }
            h.fetch_put_buffers();
            if k == 0 {
                let special = h.current_function_type() == FunctionType::Special;
                if let Some(cs) = self.card_show.as_mut() {
                    if special {
                        cs.started = true;
                        cs.shown_gf = true;
                    }
                }
            }
            self.sync_from_body(k, &h, true);
            self.body.officials[k] = Some(h);
        }
    }

    /// Figuren weiterlaufen lassen (100 Hz): je 10 ms ein `Match::Process` (sim/gfm)
    pub fn bodies_step(&mut self, dt: f32) {
        let n = self.players.len();
        let no = self.officials.len();
        self.body.ensure(n, no);
        self.gfm_ensure();
        // Zielen nur beim Standard bzw. mit dem Ball in der Hand
        for i in 0..n {
            if self.body.aim[i].is_some() {
                let taker = self.gfm.in_set_piece && self.gfm.tm[self.players[i].team as usize].taker == Some(i);
                let prepared = !self.gfm.in_play && self.gfm.referee.buffer.active && self.gfm.referee.buffer.prepare_ms <= self.body.time_ms;
                if !(taker || prepared || self.gfm.retainer == Some(i)) {
                    self.body.aim[i] = None;
                }
            }
        }
        let anims = crate::gf::anims();
        // neue Figuren; Versetzungen von außen (Szenen, Einwechslung an der Linie)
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
                Some(h) => {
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
            self.hid_tick();
            // Match::Process
            self.gf_process();
            // nicht aktive, sichtbare Spieler (gehen vom Platz / kommen herein)
            for i in 0..n {
                let p = &self.players[i];
                if (p.leaving || p.entering) && !self.is_active(i) {
                    self.body_process_player(i);
                }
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
            self.body.time_ms += 10;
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
