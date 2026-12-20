//! `humancontroller.cpp` 1:1 und die Spielerauswahl der Menschen aus `team.cpp`
//! (UpdateSwitch, SelectPlayer, HumanGamersSelectAnyone, Wechsel-Taste).
//!
//! Tastenbelegung WKick → GF: Pass = Kurzpass (in der Abwehr: Druck machen), Schuss = Schuss
//! (Abwehr: Grätsche), Flanke = hoher Ball (Abwehr: Tackling/Druck), Steilpass = langer Ball
//! (Abwehr: Torwart raus), Sprint, Wechsel, Effet = Mitspieler presst, Trick = Dribbeln (langsam,
//! mit Sprint: Ball vorlegen).
use super::aif::*;
use super::*;
use super::eliza::cmd;
use crate::sim::control::*;

pub const H_SHORT: usize = 0;
pub const H_LONG: usize = 1;
pub const H_HIGH: usize = 2;
pub const H_SHOT: usize = 3;
pub const H_SPRINT: usize = 4;
pub const H_DRIBBLE: usize = 5;
pub const H_SWITCH: usize = 6;
pub const H_PRESSURE: usize = 7;
pub const H_SLIDING: usize = 8;
pub const H_TEAMPRESSURE: usize = 9;
pub const H_KEEPERRUSH: usize = 10;

const ANALOG_DEADZONE: f32 = 0.75;
const SHORTPASS_AUTODIR: f32 = 0.4;
const SHORTPASS_AUTOPOW: f32 = 0.7;
const THROUGH_AUTODIR: f32 = 0.2;
const THROUGH_AUTOPOW: f32 = 0.7;
const HIGH_AUTODIR: f32 = 0.2;
const HIGH_AUTOPOW: f32 = 0.5;

/// WKick-Taste → GF-Tastenfunktionen
fn gf_buttons(b: usize) -> &'static [usize] {
    match b {
        B_PASS => &[H_SHORT, H_PRESSURE],
        B_SHOOT => &[H_SHOT, H_SLIDING],
        B_LOB => &[H_HIGH, H_PRESSURE],
        B_THROUGH => &[H_LONG, H_KEEPERRUSH],
        B_SPRINT => &[H_SPRINT],
        B_SWITCH => &[H_SWITCH],
        B_FINESSE => &[H_TEAMPRESSURE],
        B_SKILL => &[H_DRIBBLE],
        _ => &[],
    }
}

/// HumanController::Reset (+ Tastenzustand bleibt)
pub fn reset(h: &mut HumanState) {
    h.action_mode = 0;
    h.gauge_ms = 0;
    h.action_button = H_SHORT;
    h.action_buffer_ms = 0;
    h.feint = false;
    h.steady_direction = v3(0.0, -1.0, 0.0);
    h.previous_direction = v3(0.0, -1.0, 0.0);
}

impl Match {
    /// Tastenzustand der Geräte für diesen 10-ms-Schritt (gehalten = gehalten oder seit dem
    /// letzten Schritt gedrückt; so geht kein kurzer Tastendruck verloren)
    pub(crate) fn hid_tick(&mut self) {
        let mut skip = false;
        for c in self.controllers.iter_mut() {
            c.gf_prev = c.gf_held;
            let mut held = 0u16;
            for b in 0..N_BTN {
                let pressed = c.pad.presses[b] != c.gf_presses[b];
                skip |= pressed && matches!(b, B_PASS | B_SHOOT | B_LOB | B_THROUGH);
                if c.pad.is_held(b) || pressed {
                    for &g in gf_buttons(b) {
                        held |= 1 << g;
                    }
                }
                c.gf_presses[b] = c.pad.presses[b];
            }
            // ein reiner Tastendruck (ohne Halten) zählt einen Schritt als gehalten, dann losgelassen
            c.gf_held = held;
        }
        if skip {
            self.skip_celebration();
        }
    }

    /// WKick: Torjubel mit Pass/Schuss/Flanke/langem Ball überspringen – sofort Schnitt zum Anstoß.
    /// Erst 1 s nach dem Tor, damit ein noch gedrückter Schuss nicht gleich alles wegschneidet.
    fn skip_celebration(&mut self) {
        let b = &self.gfm.referee.buffer;
        let now = self.body.time_ms;
        if b.active && b.desired == GameMode::KickOff && !self.gfm.in_play && now > b.stop_ms + 1000 && b.prepare_ms > now + 50 {
            self.alter_set_piece_prepare_time(now);
        }
    }

    fn ctl_of(&self, i: usize) -> Option<usize> {
        self.controllers.iter().position(|c| c.active == Some(i))
    }
    fn hb(&self, i: usize, b: usize) -> bool {
        self.ctl_of(i).map(|c| self.controllers[c].gf_held & (1 << b) != 0).unwrap_or(false)
    }
    fn hprev(&self, i: usize, b: usize) -> bool {
        self.ctl_of(i).map(|c| self.controllers[c].gf_prev & (1 << b) != 0).unwrap_or(false)
    }
    fn hdir(&self, i: usize) -> Vector3 {
        self.ctl_of(i).map(|c| {
            let m = self.controllers[c].pad.mv;
            v3(m.x, m.y, 0.0)
        }).unwrap_or(Vector3::ZERO)
    }

    /// HumanController::_GetHidInput
    fn hid_input(&self, i: usize) -> (Vector3, f32) {
        let mut d = self.hdir(i);
        let p = self.gpos(i);
        if p.c[0] > ph_w() {
            d.c[0] = d.c[0].min(0.0);
        }
        if p.c[0] < -ph_w() {
            d.c[0] = d.c[0].max(0.0);
        }
        if p.c[1] > ph_h() {
            d.c[1] = d.c[1].min(0.0);
        }
        if p.c[1] < -ph_h() {
            d.c[1] = d.c[1].max(0.0);
        }
        let (mut dir, mut vel);
        if d.length() < ANALOG_DEADZONE {
            dir = self.gdir(i);
            vel = IDLE_VELOCITY;
        } else {
            vel = if self.hb(i, H_SPRINT) {
                SPRINT_VELOCITY
            } else if self.hb(i, H_DRIBBLE) {
                DRIBBLE_VELOCITY
            } else if self.hb(i, H_SWITCH) && self.designated() == i {
                IDLE_VELOCITY
            } else {
                WALK_VELOCITY
            };
            dir = d.normalized();
        }
        let lsb = self.last_switch_bias(i);
        if lsb > 0.0 {
            let sb = lsb.powf(0.7);
            let cur = self.gdir(i) * self.gfvel(i);
            let man = dir * vel;
            let res = cur * sb * 0.5 + man * (1.0 - sb * 0.5);
            dir = res.normalized_or(dir);
            vel = res.length();
        }
        (dir, vel)
    }

    /// Zielen beim Standard / Torwart mit Ball: Stick links/rechts dreht relativ zur Kamera
    fn human_aim(&mut self, i: usize) -> Option<Vector3> {
        let team = self.players[i].team;
        let taker = self.gfm.in_set_piece && self.gfm.tm[team as usize].taker == Some(i);
        if !(taker || self.gfm.retainer == Some(i)) {
            return None;
        }
        let ci = self.ctl_of(i)?;
        let pad = self.controllers[ci].pad.clone();
        let throw_in = self.gfm.tm[team as usize].set_piece == GameMode::ThrowIn && taker;
        let rate = if throw_in { 1.6 } else { 2.2 };
        self.aim_turn(i, &pad, rate, 0.01);
        let mut a = self.aim_angle(i);
        if throw_in {
            // Einwurf nur ins Feld
            let into = if self.gpos(i).c[1] > 0.0 { -std::f32::consts::FRAC_PI_2 } else { std::f32::consts::FRAC_PI_2 };
            let d = crate::sim::util::wrap_angle(a - into).clamp(-1.4, 1.4);
            a = into + d;
            self.set_aim(i, a);
        }
        Some(v3(a.cos(), a.sin(), 0.0))
    }

    /// HumanController::Process
    pub(crate) fn human_process(&mut self, i: usize) {
        self.player_controller_process(i);
        let (cur, _) = self.hid_input(i);
        {
            let h = &mut self.gfm.pl[i].hc;
            h.previous_direction = cur;
            h.steady_direction = cur;
        }
        let s = self.situation(i);
        let team = self.players[i].team;
        let taker = self.gfm.tm[team as usize].taker == Some(i);
        let h = self.gfm.pl[i].hc.clone();
        let mut am = h.action_mode;
        let mut ab = h.action_button;
        let mut feint = h.feint;
        if am == 0 && (!self.gfm.in_set_piece || taker) {
            let mut ctx = s.possession_amount - 1.0;
            if self.designated() == i {
                ctx = 1.0;
            } else {
                if self.hb(i, H_SHORT) {
                    ctx += 0.15;
                }
                if self.hb(i, H_LONG) {
                    ctx += 0.15;
                }
                if self.hb(i, H_SHOT) {
                    ctx += 0.15;
                }
                if self.hb(i, H_PRESSURE) {
                    ctx -= 0.15;
                }
                if self.hb(i, H_SLIDING) {
                    ctx -= 0.15;
                }
                if self.hb(i, H_TEAMPRESSURE) {
                    ctx -= 0.15;
                }
                if self.bp(0).c[2] > 1.5 {
                    ctx += 0.2;
                }
            }
            let new = |m: &Match, b: usize| m.hb(i, b) && !m.hprev(i, b);
            if ctx < 0.0 {
                let allow = !self.gfm.in_set_piece;
                for b in [H_PRESSURE, H_SLIDING, H_TEAMPRESSURE, H_KEEPERRUSH] {
                    if new(self, b) && allow {
                        am = 1;
                        ab = b;
                    }
                }
            } else {
                let throw_in = taker && self.gfm.tm[team as usize].set_piece == GameMode::ThrowIn;
                // WKick: Trick-Taste gehalten + Pass/Schuss = Finte (nur im Spiel, nicht beim Standard)
                // (beim Hochhalten ist Schuss/Pass keine Finte, sondern nimmt den Ball aus der Luft)
                let trick = self.hb(i, H_DRIBBLE) && !self.gfm.in_set_piece && self.gfm.retainer != Some(i) && !self.gfm.pl[i].hc.juggling;
                // Trick-Taste + Flanke = Lupfer, + langer Ball = Beinschuss, + Pass nach hinten = Hackenpass
                // (human_tricks); Pass sonst und Schuss = Finte
                let back = self.hdir(i).length() > ANALOG_DEADZONE && self.hdir(i).normalized0().dot(&self.gdir(i)) < -0.5;
                for b in [H_SHORT, H_LONG, H_HIGH, H_SHOT] {
                    let allowed = !(throw_in && (b == H_HIGH || b == H_SHOT));
                    let is_trick = trick && (b == H_HIGH || b == H_LONG || (b == H_SHORT && back));
                    if new(self, b) && allowed && !is_trick {
                        am = 2;
                        ab = b;
                        feint = trick;
                    }
                }
            }
        }
        let held = self.hb(i, ab);
        let h = &mut self.gfm.pl[i].hc;
        h.action_mode = am;
        h.action_button = ab;
        h.feint = feint && am == 2;
        if am == 2 {
            if held {
                h.gauge_ms = (h.gauge_ms + 10).clamp(10, 1000);
                h.action_buffer_ms = 0;
            } else {
                h.action_buffer_ms += 10;
            }
        }
        if self.hb(i, H_SWITCH) && s.has_possession {
            self.apply_attacking_run(team, None);
        }
        self.human_tricks(i);
    }

    /// WKick-Tricks (Eingabe): Trick-Taste halten +
    /// - Stick antippen: vor = Übersteiger (abwechselnd), seitlich = Körpertäuschung zu der Seite,
    ///   schräg zurück = Roulette zu der Seite, zurück = Ball zurückziehen
    /// - Flanke = Lupfer, langer Ball = Beinschuss, Pass mit Stick zurück = Hackenpass
    /// - Trick-Taste zweimal drücken (und halten) = Hochhalten, mit Stick im Gehen
    fn human_tricks(&mut self, i: usize) {
        let now = self.body.time_ms;
        let held = self.hb(i, H_DRIBBLE) && self.gfm.in_play && !self.gfm.in_set_piece && self.gfm.retainer.is_none();
        let stick = self.hdir(i);
        let mag = stick.length();
        let fwd = self.gdir(i).get_2d().normalized_or(v3(0.0, -1.0, 0.0));
        let me = self.gpos(i);
        let ball = self.bp(0);
        let rel = ball.get_2d() - me;
        // auch im Zweikampf (der Gegner kann näher am Ball sein)
        let close = rel.length() < 1.8 && ball.c[2] < 1.2;
        let ball_left = fwd.c[0] * rel.c[1] - fwd.c[1] * rel.c[0] > 0.0;
        let new = |m: &Match, b: usize| m.hb(i, b) && !m.hprev(i, b);
        let tap = new(self, H_DRIBBLE);
        let (b_high, b_long, b_short) = (new(self, H_HIGH), new(self, H_LONG), new(self, H_SHORT));
        let slow = self.gmov(i).length() < 2.5;
        let mut h = self.gfm.pl[i].hc.clone();
        let prev = h.stick_prev;
        h.stick_prev = mag;
        if tap {
            if now - h.trick_tap_ms < 350 && close && ball.c[2] < 0.3 && slow {
                h.juggling = true;
                h.juggle_n = 0;
            }
            h.trick_tap_ms = now;
        }
        if !held || !(rel.length() < 2.0 && self.designated() == i) {
            h.juggling = false;
        }
        let mut want: Option<(u8, bool)> = None;
        // Antippen = Stick kurz ganz raus und wieder loslassen (bis 0,35 s); nur Halten ist normales Dribbeln
        let mut flick = None;
        if mag >= ANALOG_DEADZONE {
            if prev < 0.5 {
                h.flick_ms = now;
                h.flick_fwd = fwd;
            }
            if h.flick_ms >= 0 {
                h.flick_dir = stick;
            }
        }
        if h.flick_ms >= 0 && now - h.flick_ms > 350 {
            h.flick_ms = -1;
        } else if h.flick_ms >= 0 && mag < 0.5 && prev >= 0.5 {
            flick = Some((h.flick_dir, h.flick_fwd));
            h.flick_ms = -1;
        }
        if held && close && !h.juggling {
            // gerade per Taste einen Trick gewünscht (z. B. Hackenpass mit Stick zurück): Loslassen zählt nicht
            let flick = if now - h.trick_req_ms < 450 && h.trick_req_ms > 0 { None } else { flick };
            if let Some((stick, fwd)) = flick {
                let sd = stick.get_2d().normalized0();
                let cross = fwd.c[0] * sd.c[1] - fwd.c[1] * sd.c[0];
                let left = cross > 0.0;
                let deg = fwd.dot(&sd).clamp(-1.0, 1.0).acos().to_degrees();
                want = Some(if deg < 30.0 {
                    h.trick_alt = !h.trick_alt;
                    (TRICK_STEPOVER, h.trick_alt)
                } else if deg < 110.0 {
                    // Bewegung ist „rechts antäuschen, links weg“; gespiegelt für rechts weg
                    (TRICK_BODYFEINT, !left)
                } else if deg < 155.0 {
                    (TRICK_ROULETTE, !left)
                } else {
                    (TRICK_DRAGBACK, ball_left)
                });
            }
            let back = mag >= ANALOG_DEADZONE && stick.normalized0().dot(&fwd) < -0.5;
            if b_high {
                want = Some((TRICK_CHIP, ball_left));
            } else if b_long {
                want = Some((TRICK_NUTMEG, ball_left));
            } else if b_short && back {
                want = Some((TRICK_HEEL, ball_left));
            }
        }
        if h.juggling {
            // Ball liegt: hochholen; Ball fällt: weiter hochhalten (abwechselnd links/rechts)
            let vz = (self.bp(10).c[2] - ball.c[2]) * 100.0;
            if ball.c[2] < 0.2 && self.ball.vel.length() < 2.0 && h.juggle_n == 0 {
                want = Some((TRICK_FLICKUP, ball_left));
            } else if ball.c[2] > 0.15 && vz < 0.0 {
                let walk = mag >= ANALOG_DEADZONE;
                want = Some((if walk { TRICK_JUGGLEWALK } else { TRICK_JUGGLE }, ball_left));
            }
        }
        if std::env::var("WKICK_TRICK_DEBUG").is_ok() && (tap || b_high || b_long || b_short || flick.is_some()) {
            eprintln!("{:6} ms trick-eingabe p{i}: want {want:?} held {held} des {} close {close} rel {:.2} z {:.2} jug {}", now, self.designated(), rel.length(), ball.c[2], h.juggling);
        }
        if let Some((t, m)) = want {
            h.trick_req = t;
            h.trick_mirror = m;
            h.trick_req_ms = now;
        } else if h.trick_req != 0 && now - h.trick_req_ms > 700 {
            h.trick_req = 0;
        }
        self.gfm.pl[i].hc = h;
    }

    /// HumanController::RequestCommand
    pub(crate) fn human_request_command(&mut self, i: usize, q: &mut PlayerCommandQueue) {
        let team = self.players[i].team;
        let img = self.image_index(self.gfm.pl[i].mental_time);
        self.gfm.pl[i].desired_ttb_ms = 0;
        let (mut dir, mut vel) = self.hid_input(i);
        // WKick-Trick gewünscht: abbremsen, damit der Ball für die Trickbewegung passend am Fuß liegt
        if self.gfm.pl[i].hc.trick_req != 0 && vel > IDLE_VELOCITY {
            vel = vel.min(1.9);
        }
        if let Some(a) = self.human_aim(i) {
            dir = a;
        }
        self.gfm.pl[i].input_dir = dir;
        self.gfm.pl[i].input_vel = vel;
        let s = self.situation(i);
        let ft = self.gft(i);
        let tp = self.touch_pending(i);
        let in_sp = self.gfm.in_set_piece;
        let taker = self.gfm.tm[team as usize].taker == Some(i);
        let mut h = self.gfm.pl[i].hc.clone();
        let reset = |h: &mut HumanState| {
            h.action_mode = 0;
            h.gauge_ms = 0;
            h.action_buffer_ms = 0;
            h.feint = false;
            h.shot_release_ms = -1;
        };
        if h.action_mode == 2 && matches!(ft, FunctionType::ShortPass | FunctionType::LongPass | FunctionType::HighPass | FunctionType::Shot) && !tp {
            reset(&mut h);
        }
        if h.action_mode == 1 && matches!(ft, FunctionType::Sliding | FunctionType::Interfere) && !tp {
            reset(&mut h);
        }
        if h.action_mode == 2 && (h.action_button == H_SHOT || h.action_button == H_HIGH) && self.hb(i, H_SHORT) && !in_sp {
            reset(&mut h);
        }
        // WKick-Trick gewünscht: zuerst versuchen (die Bewegung startet, sobald der Ball passt)
        if h.action_mode == 2 {
            h.trick_req = 0;
        }
        if h.trick_req != 0 && self.gfm.in_play && !in_sp && self.gfm.retainer.is_none() {
            let mut c = cmd(FunctionType::BallControl);
            c.trick = h.trick_req;
            c.trick_mirror = h.trick_mirror;
            c.use_desired_movement = true;
            c.desired_direction = self.gdir(i).get_2d().normalized_or(v3(0.0, -1.0, 0.0));
            c.desired_velocity_float = DRIBBLE_VELOCITY;
            c.touch_info.input_direction = dir;
            q.push(c);
        }
        // Hochhalten + Schuss/Pass: Hochhalten endet, die Aktion nimmt den Ball aus der Luft
        if h.juggling && h.action_mode == 2 {
            h.juggling = false;
        }
        if h.juggling && self.gfm.in_play && !in_sp {
            // beim Hochhalten keine normale Ballannahme – nur stehen/gehen und den Ball im Blick
            let mut c = cmd(FunctionType::Movement);
            c.use_desired_movement = true;
            c.desired_direction = dir;
            c.desired_velocity_float = if self.hdir(i).length() >= ANALOG_DEADZONE { 1.3 } else { IDLE_VELOCITY };
            c.use_desired_look_at = true;
            c.desired_look_at = self.gpos(i) + self.gdir(i) * 10.0;
            q.push(c);
            self.gfm.pl[i].hc = h;
            return;
        }
        // WKick: Mensch steuert den Torwart – Paraden macht er weiter selbst (wie die GF-KI),
        // laufen, rauskommen, Abwurf und Abschlag steuert der Mensch
        // Rückpass: kein Aufnehmen/Fangen – der Torwart nimmt den Ball wie ein Feldspieler an
        if self.gf_role(i) == GfRole::Gk && self.gfm.in_play && !in_sp && self.gfm.retainer != Some(i) && !self.backpass_forbids(i) {
            self.keeper_deflect_command(i, q, false);
        }
        let st = self.gfm.pl[i].clone();
        if h.action_mode == 2 && !in_sp && (h.action_buffer_ms > 2000 || st.ttb_ms > st.ttb_prev_ms + 700 || ft == FunctionType::Interfere) {
            reset(&mut h);
        }
        if h.action_mode == 1 && h.action_buffer_ms > 1000 {
            reset(&mut h);
        }
        if h.action_mode == 2 && std::env::var("WKICK_VOLLEY_DEBUG").is_ok() {
            eprintln!("{} ms p{i} am2 btn {} held {} poss {} buf {} gauge {}", self.body.time_ms, h.action_button, self.hb(i, h.action_button), self.gfm.pl[i].has_possession, h.action_buffer_ms, h.gauge_ms);
        }
        if h.action_mode == 2 {
            let held = self.hb(i, h.action_button);
            if !held || h.gauge_ms > 500 || h.feint || (!st.has_possession && !in_sp && h.action_buffer_ms > 0) {
                let base = 60;
                let gf = ((h.gauge_ms - base) as f32 * (1.0 / (1000 - base) as f32)).clamp(0.0, 1.0);
                let lvl = self.ctl_of(i).map(|c| self.controllers[c].assist).unwrap_or(1);
                let scale = |d: f32| match lvl {
                    0 => d * 0.25,
                    2 => 1.0,
                    _ => d,
                };
                let mut c = PlayerCommand { use_desired_movement: false, use_desired_look_at: false, ..Default::default() };
                let mut push = true;
                if in_sp && taker && self.gfm.tm[team as usize].set_piece == GameMode::KickOff {
                    c.desired_function_type = FunctionType::ShortPass;
                    let target = self.gpos(i) + self.gdir(i) * 1.0;
                    let forced = closest_player(self, team, &target, false, Some(i), false);
                    let (d, p, t) = get_pass(self, i, FunctionType::ShortPass, &self.gdir(i), 0.1, 1.0, 1.0, forced);
                    c.touch_info.forced_target_player = forced;
                    c.touch_info.desired_direction = d;
                    c.touch_info.desired_power = p;
                    c.touch_info.target_player = t;
                } else {
                    let (ftype, pw, adb, apb) = match h.action_button {
                        H_SHORT => (FunctionType::ShortPass, gf.powf(0.7), SHORTPASS_AUTODIR, SHORTPASS_AUTOPOW),
                        H_LONG => (FunctionType::LongPass, gf.powf(0.65), THROUGH_AUTODIR, THROUGH_AUTOPOW),
                        H_HIGH => (FunctionType::HighPass, gf.powf(0.55), HIGH_AUTODIR, HIGH_AUTOPOW),
                        H_SHOT => (FunctionType::Shot, gf.powf(0.6), 1.0, 0.0),
                        _ => {
                            push = false;
                            (FunctionType::ShortPass, 0.0, 0.0, 0.0)
                        }
                    };
                    c.desired_function_type = ftype;
                    let ipw = pw.clamp(0.01, 1.0);
                    c.touch_info.input_direction = dir;
                    c.touch_info.input_power = ipw;
                    if ftype == FunctionType::Shot {
                        c.desired_velocity_float = vel;
                        c.touch_info.auto_direction_bias = 1.0;
                        c.touch_info.desired_direction = shot_direction(self, i, &dir, scale(1.0).min(1.0));
                        c.touch_info.desired_power = ipw;
                    } else if push {
                        let (adb, apb) = (scale(adb), scale(apb));
                        c.touch_info.auto_direction_bias = adb;
                        c.touch_info.auto_power_bias = apb;
                        let (d, p, t) = get_pass(self, i, ftype, &dir, ipw, adb, apb, None);
                        c.touch_info.desired_direction = d;
                        c.touch_info.desired_power = p;
                        c.touch_info.target_player = t;
                    }
                }
                if push && h.feint {
                    // Finte: Ausholbewegung wie beim echten Pass/Schuss (mittlere Kraft), Abbruch vor dem Kontakt
                    c.modifier |= crate::gf::humanoid::MODIFIER_FEINT;
                    c.touch_info.input_power = 0.6;
                    c.touch_info.desired_power = c.touch_info.desired_power.max(0.5);
                }
                if push && c.desired_function_type == FunctionType::Shot && h.shot_release_ms < 0 {
                    h.shot_release_ms = self.body.time_ms;
                }
                if push {
                    q.push(c);
                }
            }
        } else if h.action_mode == 1 {
            if self.hb(i, h.action_button) {
                match h.action_button {
                    H_SLIDING => {
                        let mut c = PlayerCommand { desired_function_type: FunctionType::Sliding, ..Default::default() };
                        c.use_desired_movement = true;
                        c.desired_direction = dir;
                        c.desired_velocity_float = vel;
                        c.use_desired_look_at = true;
                        c.desired_look_at = self.gpos(i) + self.gmov(i) * 0.1 + dir * 10.0;
                        q.push(c);
                    }
                    H_TEAMPRESSURE => self.apply_team_pressure(team),
                    H_KEEPERRUSH => self.apply_keeper_rush(team),
                    _ => {}
                }
            } else {
                h.action_mode = 0;
            }
        }
        self.gfm.pl[i].hc = h.clone();
        let retainer = self.gfm.retainer == Some(i);
        if (in_sp && taker && (h.action_mode != 2 || self.hb(i, h.action_button) || retainer)) || (in_sp && !taker && self.gfm.retainer.is_none()) {
            self.set_piece_command(i, q);
            return;
        }
        let save_dir = self.gfm.pl[i].input_dir;
        let save_vel = self.gfm.pl[i].input_vel;
        if self.gfm.in_play && !in_sp {
            let idle_turn = self.hb(i, H_DRIBBLE);
            let knock = self.hb(i, H_DRIBBLE) && self.hb(i, H_SPRINT);
            if h.action_mode == 2 {
                let mut dot = self.gdir(i).dot(&save_dir) * 0.5 + 0.5;
                dot = dot.max(0.0);
                if self.genum(i) != Velocity::Idle {
                    self.gfm.pl[i].input_dir = self.gdir(i).normalized_or(save_dir);
                }
                dot = dot.powf(1.5) * 0.8 + 0.2;
                dot *= 0.9;
                self.gfm.pl[i].input_vel = self.gfvel(i) * dot;
            }
            // Schuss gedrückt und Ball in der Luft: nicht annehmen, sondern auf den Volley warten
            let volley_wait = h.action_mode == 2 && h.action_button == H_SHOT && self.bp(0).c[2] > 0.3;
            if !volley_wait {
                self.ball_control_command(i, &s, q, idle_turn, knock, true, false);
                self.trap_command(i, &s, q, idle_turn, knock);
            }
            self.gfm.pl[i].input_dir = save_dir;
            self.gfm.pl[i].input_vel = save_vel;
            let any = self.hb(i, H_PRESSURE);
            self.interfere_command(i, &s, q, any);
        }
        let mut force_magnet = false;
        let mut extra_haste = false;
        if h.action_mode != 2 && self.hb(i, H_PRESSURE) {
            force_magnet = true;
            extra_haste = true;
        }
        if h.action_mode == 2 {
            force_magnet = true;
            extra_haste = true;
        }
        self.movement_command_gf(i, &s, q, force_magnet, extra_haste);
        if let Some(c) = q.last_mut() {
            if self.gfm.in_play && !in_sp && self.hb(i, H_DRIBBLE) && self.hb(i, H_SPRINT) && !s.has_best {
                c.desired_direction = save_dir;
                c.desired_velocity_float = save_vel;
            }
        }
        let _ = img;
    }

    // ------------------------------------------------------------ Spielerauswahl (team.cpp)

    /// HumanGamer::SetSelectedPlayer
    fn set_selected(&mut self, ci: usize, p: Option<usize>) {
        let old = self.controllers[ci].active;
        if old == p {
            return;
        }
        self.controllers[ci].active = p;
        if let Some(o) = old {
            // Controller->Reset des KI-Spielers
            self.gfm.pl[o].last_desired_dir = Vector3::ZERO;
            self.gfm.pl[o].last_desired_vel = 0.0;
        }
        if let Some(n) = p {
            reset(&mut self.gfm.pl[n].hc);
            self.gfm.pl[n].last_switch_ms = self.body.time_ms;
            self.gfm.pl[n].last_switch_dur = 300;
        }
    }

    fn team_ctls(&self, team: u8) -> Vec<usize> {
        (0..self.controllers.len()).filter(|&c| self.controllers[c].team == team).collect()
    }

    /// Team::SelectPlayer
    fn select_player(&mut self, team: u8, p: usize) {
        if self.selectable(p) {
            self.gfm.tm[team as usize].main_selected = Some(p);
            if !self.is_human(p) {
                let ctls = self.team_ctls(team);
                if !ctls.is_empty() {
                    let pr = &mut self.gfm.tm[team as usize].switch_priority;
                    if pr.len() != ctls.len() {
                        *pr = (0..ctls.len()).collect();
                    }
                    let first = pr.pop_front().unwrap_or(0);
                    pr.push_back(first);
                    let ci = ctls[first.min(ctls.len() - 1)];
                    self.set_selected(ci, Some(p));
                }
            }
        }
        self.gfm.tm[team as usize].designated = Some(p);
    }

    /// Team::HumanGamersSelectAnyone
    pub(crate) fn human_select_anyone(&mut self, team: u8) {
        if !self.gfm.in_play {
            return;
        }
        let b = self.bp(0).get_2d();
        for ci in self.team_ctls(team) {
            let cur = self.controllers[ci].active.filter(|&p| self.is_active(p));
            if cur.is_none() {
                if let Some(p) = closest_player(self, team, &b, true, None, true) {
                    self.set_selected(ci, Some(p));
                } else {
                    self.controllers[ci].active = None;
                }
            }
        }
    }

    /// Team::UpdateSwitch
    pub(crate) fn update_switch(&mut self, team: u8) {
        let ctls = self.team_ctls(team);
        if ctls.is_empty() || !self.gfm.in_play || self.lock_selection {
            return;
        }
        if ctls.len() > 1 {
            let pr = &mut self.gfm.tm[team as usize].switch_priority;
            if pr.len() != ctls.len() {
                *pr = (0..ctls.len()).collect();
            }
            let my = pr[0];
            if self.controllers[ctls[my.min(ctls.len() - 1)]].active == Some(self.designated()) {
                let pr = &mut self.gfm.tm[team as usize].switch_priority;
                pr.pop_front();
                pr.push_back(my);
            }
        }
        // WKick: Torwart mit Ball in der Hand → Mensch übernimmt ihn (Abwurf/Abschlag selbst)
        if let Some(r) = self.gfm.retainer.filter(|&r| self.players[r].team == team && !self.is_human(r)) {
            self.select_player(team, r);
            return;
        }
        // WKick: Mensch steuert den Torwart, Gegner bedroht das Tor → nicht automatisch wegwechseln
        if ctls.iter().any(|&c| self.controllers[c].active.map(|p| self.gf_role(p) == GfRole::Gk).unwrap_or(false))
            && self.keeper_danger(team)
            && (self.gfm.last_touch_team != Some(team) || self.gfm.best_team != Some(team))
        {
            return;
        }
        // Rückpass zum eigenen Torwart: Mensch übernimmt den Torwart, sobald er der nächste am Ball ist
        if self.gfm.tm[team as usize].backpass {
            if let Some(k) = self.keeper_of(team).filter(|&k| !self.is_human(k)) {
                let des = self.designated_team(team);
                let ttb_k = self.gfm.pl[k].ttb_ms;
                let human_ttb = ctls.iter().filter_map(|&c| self.controllers[c].active).map(|p| self.gfm.pl[p].ttb_ms).min().unwrap_or(10000);
                if des == k || ttb_k + 300 < human_ttb {
                    self.select_player(team, k);
                    return;
                }
            }
        }
        let des = self.designated_team(team);
        let human_ttb = ctls.iter().filter_map(|&c| self.controllers[c].active).map(|p| self.gfm.pl[p].ttb_ms).min().unwrap_or(10000);
        if !self.is_human(des) && 3 * self.gfm.pl[des].ttb_ms < human_ttb && self.gf_role(des) != GfRole::Gk {
            self.select_player(team, des);
        }
        let des = self.designated_team(team);
        if !self.is_human(des) && (self.gfm.pl[des].has_unique || self.gfm.in_set_piece) && self.gf_role(des) != GfRole::Gk {
            self.select_player(team, des);
        }
    }

    /// Wechsel-Taste (Team::Process)
    pub(crate) fn human_switch_buttons(&mut self, team: u8) {
        if self.lock_selection {
            return;
        }
        for ci in self.team_ctls(team) {
            let c = &self.controllers[ci];
            let pressed = c.gf_held & (1 << H_SWITCH) != 0 && c.gf_prev & (1 << H_SWITCH) == 0;
            if !pressed {
                continue;
            }
            let Some(sel) = c.active else { continue };
            // WKick: Gefahr am eigenen Tor → Wechsel-Taste nimmt den Torwart
            if self.gf_role(sel) != GfRole::Gk && self.keeper_danger(team) && self.gfm.retainer.is_none() {
                if let Some(k) = self.keeper_of(team).filter(|&k| !self.is_human(k)) {
                    self.gfm.tm[team as usize].main_selected = Some(k);
                    self.set_selected(ci, Some(k));
                    continue;
                }
            }
            let best = self.best_possession_player(team);
            let des = self.designated_team(team);
            if (!(Some(sel) == best && sel == des) || self.gfm.tm[team as usize].possession_amount < 1.0) && !self.gfm.pl[sel].has_unique {
                let mut target = if !self.is_human(des) && self.gfm.best_team == Some(team) {
                    Some(des)
                } else if best.map(|b| !self.is_human(b)).unwrap_or(false) && self.gfm.best_team == Some(team) {
                    best
                } else {
                    best_switch_target(self, team).filter(|&t| !self.is_human(t))
                };
                if target.map(|t| self.gf_role(t) == GfRole::Gk).unwrap_or(false) && !self.gfm.tm[team as usize].backpass {
                    target = None;
                }
                if let Some(t) = target {
                    if self.selectable(t) {
                        self.gfm.tm[team as usize].main_selected = Some(t);
                        self.set_selected(ci, Some(t));
                    }
                }
            }
        }
    }

    /// Nach der Standard-Vorbereitung: Mensch der ausführenden Mannschaft bekommt den Schützen
    pub(crate) fn human_select_for_set_piece(&mut self, kick_team: u8) {
        for team in 0..2u8 {
            let ctls = self.team_ctls(team);
            if ctls.is_empty() {
                continue;
            }
            let b = self.bp(0).get_2d();
            let first = if team == kick_team { self.gfm.tm[team as usize].taker.filter(|&t| self.selectable(t)) } else { None };
            let mut used = vec![];
            for (k, ci) in ctls.into_iter().enumerate() {
                let p = if k == 0 && first.is_some() {
                    first
                } else {
                    closest_players(self, team, &b, false, 6, true).into_iter().find(|p| !used.contains(p) && Some(*p) != first)
                };
                if let Some(p) = p {
                    used.push(p);
                    self.controllers[ci].active = None;
                    self.set_selected(ci, Some(p));
                    if team == kick_team && Some(p) == first {
                        let d = (b - self.gpos(p)).normalized_or(self.gdir(p));
                        self.set_aim(p, d.c[1].atan2(d.c[0]));
                    }
                }
            }
        }
    }
}
