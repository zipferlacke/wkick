//! Menschliche Steuerung (Tastatur/Controller, später Touch).
//! Die Eingaben kommen als abstrakter `Pad`-Zustand aus JavaScript.
use super::env::*;
use super::kick::*;
use super::player::*;
use super::tactics::Role;
use super::util::*;
use super::env::Environment;
use super::{Match, Phase, SetPieceKind};

pub const B_PASS: usize = 0;
pub const B_SHOOT: usize = 1;
pub const B_LOB: usize = 2;
pub const B_THROUGH: usize = 3;
pub const B_SPRINT: usize = 4;
pub const B_SWITCH: usize = 5;
/// Zeit bis zur vollen Schuss-/Passkraft (s)
pub const CHARGE_TIME: f32 = 0.5;
pub const B_FINESSE: usize = 6;
/// Trick-Taste: mit Stick zurück = Ball zurückziehen, ohne Stick = hochhalten
pub const B_SKILL: usize = 7;
pub const N_BTN: usize = 8;

/// Eingabezustand eines Spielers. `presses` sind Zähler, die bei jedem
/// Drücken hochzählen – so geht im Netzwerk kein kurzer Tastendruck verloren.
#[derive(Clone, Debug, Default)]
pub struct Pad {
    pub mv: Vec2,
    pub held: u8,
    pub presses: [u8; N_BTN],
    /// rechter Stick: Richtung für Pass/Schuss (0 = Laufrichtung benutzen)
    pub aim: Vec2,
}

impl Pad {
    pub fn is_held(&self, b: usize) -> bool {
        self.held & (1 << b) != 0
    }
    pub fn from_slice(v: &[f32]) -> Pad {
        let mut p = Pad::default();
        if v.len() >= 3 + N_BTN {
            p.mv = Vec2::new(v[0], v[1]);
            if p.mv.length() > 1.0 {
                p.mv = p.mv.normalize();
            }
            p.held = v[2] as u8;
            for b in 0..N_BTN {
                p.presses[b] = v[3 + b] as u8;
            }
            if v.len() >= 5 + N_BTN {
                p.aim = Vec2::new(v[3 + N_BTN], v[4 + N_BTN]);
                if p.aim.length() > 1.0 {
                    p.aim = p.aim.normalize();
                }
            }
        }
        p
    }
}

#[derive(Clone, Debug)]
pub struct HumanCtl {
    pub slot: u8,
    pub team: u8,
    pub active: Option<usize>,
    pub pad: Pad,
    prev: Pad,
    charging: Option<usize>,
    charge: f32,
    switch_cd: f32,
    /// vorgemerkte Aktion für Direktabnahme (Button, Stärke, Restzeit)
    queued: Option<(usize, f32, f32)>,
    last_power: f32,
    last_power_t: f32,
    remote_power: Option<f32>,
    /// Passhilfe: 0 = manuell, 1 = halb, 2 = voll
    pub assist: u8,
    /// Modus „Ball-Taste halten“: nur mit gehaltener Trick-Taste wird der Ball gespielt
    pub hold_ball: bool,
    /// Ball-Taste gedrückt = Ball liegen lassen / Finten, losgelassen = automatisch dribbeln
    pub leave_mode: bool,
}

impl HumanCtl {
    pub fn new(slot: u8, team: u8) -> Self {
        HumanCtl {
            slot,
            team,
            active: None,
            pad: Pad::default(),
            prev: Pad::default(),
            charging: None,
            charge: 0.0,
            switch_cd: 0.0,
            queued: None,
            last_power: 0.0,
            last_power_t: 0.0,
            remote_power: None,
            assist: 1,
            hold_ball: false,
            leave_mode: false,
        }
    }

    pub fn set_remote_power(&mut self, p: f32) {
        self.remote_power = Some(p);
    }

    /// Eingaben als verarbeitet markieren (z. B. während Standards des Gegners)
    pub fn consume_input(&mut self) {
        self.prev = self.pad.clone();
        self.charging = None;
    }

    /// lädt gerade auf (Pass/Schuss/Flanke/Steil)?
    pub fn charging_button(&self) -> Option<usize> {
        self.charging
    }

    pub fn charge_display(&self) -> f32 {
        if let Some(p) = self.remote_power {
            return p;
        }
        if self.charging.is_some() {
            self.charge
        } else if self.last_power_t > 0.0 {
            -self.last_power
        } else {
            0.0
        }
    }

    pub(crate) fn pressed(&self, b: usize) -> bool {
        self.pad.presses[b] != self.prev.presses[b]
    }
    fn released(&self, b: usize) -> bool {
        !self.pad.is_held(b)
    }
}

impl Match {
    pub fn set_pad(&mut self, slot: u8, pad: Pad) {
        for c in &mut self.controllers {
            if c.slot == slot {
                c.pad = pad.clone();
            }
        }
    }

    /// Bester Mitspieler zum Wechseln: nah am Ball, bevorzugt in Stick-Richtung.
    fn switch_candidate(&self, team: u8, current: Option<usize>, mv: Vec2) -> Option<usize> {
        let target = if !self.ball_path.is_empty() {
            self.ball_path[self.ball_path.len().min(6) - 1].truncate()
        } else {
            self.ball.xy()
        };
        let bx = self.ball.xy().lerp(target, 0.4);
        self.on_pitch(team)
            .into_iter()
            .filter(|&i| Some(i) != current && !self.players[i].is_gk)
            .min_by(|&a, &b| {
                let sc = |i: usize| {
                    let p = &self.players[i];
                    let d = p.pos.distance(bx);
                    let dirb = if mv.length() > 0.3 {
                        (p.pos - bx).normalize_or_zero().dot(mv) * -6.0
                    } else {
                        0.0
                    };
                    d + dirb
                };
                sc(a).partial_cmp(&sc(b)).unwrap()
            })
    }

    pub fn controllers_step(&mut self, dt: f32) {
        for ci in 0..self.controllers.len() {
            self.controller_tick(ci, dt);
        }
    }

    pub fn controller_tick(&mut self, ci: usize, dt: f32) {
        self.controller_step(ci, dt);
        let c = &mut self.controllers[ci];
        c.prev = c.pad.clone();
    }

    fn controller_step(&mut self, ci: usize, dt: f32) {
        let team = self.controllers[ci].team;
        {
            let c = &mut self.controllers[ci];
            c.switch_cd = (c.switch_cd - dt).max(0.0);
            c.last_power_t = (c.last_power_t - dt).max(0.0);
            if let Some(q) = &mut c.queued {
                q.2 -= dt;
                if q.2 <= 0.0 {
                    c.queued = None;
                }
            }
        }
        // Torwart hat den Ball in der Hand → der Mensch übernimmt ihn (drehen, abwerfen, abschlagen)
        if self.ball.held {
            if let Some(k) = self.ball.last_touch {
                if self.players[k].team == team && self.players[k].is_gk {
                    let other = self.controllers.iter().enumerate().any(|(j, c)| j != ci && c.team == team && c.active == Some(k));
                    if !other {
                        self.controllers[ci].active = Some(k);
                        self.keeper_hands(ci, k, dt);
                        return;
                    }
                }
            }
        }
        // aktiven Spieler sicherstellen (Torwart nur beim eigenen Abstoß)
        let sp_taker = match self.phase {
            Phase::SetPiece { taker, .. } => taker,
            _ => None,
        };
        let act_ok = self.controllers[ci]
            .active
            .map(|a| {
                self.players[a].on_pitch
                    && self.players[a].team == team
                    && (!self.players[a].is_gk
                        || sp_taker == Some(a)
                        || self.ball.owner == Some(a)
                        || self.pass_target == Some(a))
            })
            .unwrap_or(false);
        if !act_ok {
            let cand = self.switch_candidate(team, None, Vec2::ZERO);
            self.controllers[ci].active = cand;
        }
        // Koop: zwei Menschen im gleichen Team dürfen nicht denselben Spieler haben
        let other_active: Vec<usize> = self
            .controllers
            .iter()
            .enumerate()
            .filter(|(j, c)| *j != ci && c.team == team)
            .filter_map(|(_, c)| c.active)
            .collect();
        if let Some(a) = self.controllers[ci].active {
            if other_active.contains(&a) && self.ball.owner != Some(a) {
                let cand = self
                    .on_pitch(team)
                    .into_iter()
                    .filter(|i| !other_active.contains(i) && !self.players[*i].is_gk)
                    .min_by(|&x, &y| {
                        let bx = self.ball.xy();
                        self.players[x]
                            .pos
                            .distance(bx)
                            .partial_cmp(&self.players[y].pos.distance(bx))
                            .unwrap()
                    });
                self.controllers[ci].active = cand;
            }
        }
        let Some(a) = self.controllers[ci].active else {
            return;
        };
        let pad = self.controllers[ci].pad.clone();
        // der gesteuerte Spieler bewegt sich nur, wenn der Mensch es will
        self.players[a].no_fidget = true;
        let has_ball = self.ball.owner == Some(a);
        let we_have = self.possession_team() == Some(team);
        // Y/Steil gehalten, während der Gegner den Ball hat: Torwart kommt raus
        if pad.is_held(B_THROUGH) && !we_have && self.ball_coming_to(a) == false && !has_ball {
            self.gk_rush[team as usize] = 0.25;
        }

        // Bewegung (bildschirmbezogen: rechts = +x, oben = +y)
        let skill = pad.is_held(B_SKILL);
        let hold_ball = self.controllers[ci].hold_ball;
        let leave_mode = self.controllers[ci].leave_mode;
        if self.players[a].can_act() || matches!(self.players[a].state, PState::Kicking { .. }) {
            let p = &mut self.players[a];
            p.sprint = pad.is_held(B_SPRINT) && (!skill || hold_ball || leave_mode);
            let top = p.top_speed(has_ball);
            let slow = skill && !hold_ball && !leave_mode;
            p.want_vel = pad.mv * top * if slow { 0.5 } else { 1.0 };
            // Absicht beim nächsten Ballkontakt
            let mv = pad.mv;
            let aim = pad.aim;
            let hold_mode = hold_ball;
            p.intent = if leave_mode && skill && aim.length() > 0.4 && aim.normalize().dot(p.facing_dir()) < -0.4 {
                // Taste + rechter Stick zurück: Ball zurückziehen
                Intent::DragBack(aim.length())
            } else if leave_mode && skill {
                // Taste gedrückt: Ball liegen lassen / vorbeilaufen (Finten mit den Aktionstasten)
                Intent::Leave
            } else if leave_mode {
                if mv.length() > 0.25 {
                    Intent::Dribble(mv.normalize(), if pad.is_held(B_SPRINT) { 1.0 } else { 0.25 })
                } else {
                    Intent::Trap
                }
            } else if hold_mode && !skill {
                // Ball-Taste losgelassen: Spieler lässt den Ball in Ruhe
                Intent::Leave
            } else if hold_mode {
                // Ball-Taste gehalten: normales Ballspiel (Trick-Stick auf dem rechten Stick)
                if aim.length() > 0.4 && aim.normalize().dot(p.facing_dir()) < -0.4 {
                    Intent::DragBack(aim.length())
                } else if mv.length() > 0.25 {
                    Intent::Dribble(mv.normalize(), if pad.is_held(B_SPRINT) { 1.0 } else { 0.25 })
                } else {
                    Intent::Trap
                }
            } else if skill && aim.length() > 0.4 {
                // LT + rechter Stick: zurück = Ball zurückziehen (Stärke = Auslenkung), zur Seite = mitnehmen
                if aim.normalize().dot(p.facing_dir()) < -0.4 {
                    Intent::DragBack(aim.length())
                } else {
                    Intent::Dribble(aim.normalize(), 0.1)
                }
            } else if skill {
                if mv.length() > 0.4 && mv.normalize().dot(p.facing_dir()) < -0.4 {
                    Intent::DragBack(mv.length())
                } else if mv.length() < 0.25 {
                    Intent::Juggle
                } else {
                    Intent::Dribble(mv.normalize(), 0.0)
                }
            } else if mv.length() > 0.25 {
                Intent::Dribble(mv.normalize(), if p.sprint { 1.0 } else { 0.25 })
            } else {
                Intent::Trap
            };
        }

        // Pass kommt und der Spieler steuert nicht: er geht dem Ball automatisch entgegen
        // (wie in FIFA/PES); sobald der Stick bewegt wird, bestimmt wieder der Mensch.
        // Mit Stick: er läuft trotzdem den Ball an, der Stick bestimmt die Mitnahme-Richtung
        // (wer deutlich vom Ball weg steuert, darf das).
        if self.pass_target == Some(a) && self.ball.owner.is_none() && self.players[a].can_act() {
            let (_, pt) = self.intercept_time(a);
            let p = &mut self.players[a];
            let to = pt - p.pos;
            let d = to.length();
            let away = pad.mv.length() > 0.2 && d > 0.5 && pad.mv.normalize().dot(to / d) < -0.3;
            if !away {
                let top = p.top_speed(false) * if p.sprint { 1.0 } else { 0.85 };
                p.want_vel = if d > 0.3 { to / d * (d * 2.5).min(top) } else { Vec2::ZERO };
                if pad.mv.length() < 0.2 {
                    p.intent = Intent::Trap;
                }
            }
        }

        let near = self.players[a].foot_point().distance(self.ball.xy()) < 3.0;
        let can_play = has_ball
            || self.ball_coming_to(a)
            || (near && self.ball.owner.is_none() && !self.ball.held);

        // Spielerwechsel
        let want_switch = self.controllers[ci].pressed(B_SWITCH)
            || (!we_have && !can_play && self.controllers[ci].pressed(B_PASS));
        if want_switch && self.controllers[ci].switch_cd <= 0.0 && !has_ball {
            let cand = self.switch_candidate(team, Some(a), pad.mv);
            if let Some(c) = cand {
                if !other_active.contains(&c) {
                    self.controllers[ci].active = Some(c);
                    self.controllers[ci].switch_cd = 0.2;
                }
            }
            return;
        }

        // automatischer Wechsel in der Defensive, wenn der aktive Spieler weit weg ist
        if !we_have && !can_play && self.controllers[ci].switch_cd <= 0.0 && pad.mv.length() < 0.2 {
            let bx = self.ball.xy();
            let d_act = self.players[a].pos.distance(bx);
            if let Some(c) = self.switch_candidate(team, Some(a), Vec2::ZERO) {
                if !other_active.contains(&c)
                    && d_act > 14.0
                    && self.players[c].pos.distance(bx) + 7.0 < d_act
                {
                    self.controllers[ci].active = Some(c);
                    self.controllers[ci].switch_cd = 1.0;
                    return;
                }
            }
        }

        if can_play {
            // Zielrichtung: rechter Stick, sonst Laufrichtung
            let dead = matches!(self.phase, crate::sim::Phase::SetPiece { .. });
            // beim Standard zählt die eingestellte Blickrichtung (WASD dreht sie fein), sonst der Stick
            // (Stick/A-D drehen dort relativ, deshalb immer die Blickrichtung)
            let aim = if dead { self.players[a].facing_dir() } else if pad.aim.length() > 0.35 { pad.aim } else { pad.mv };
            // Abbrechen während des Aufladens (LT antippen) = Finte
            if let Some(b) = self.controllers[ci].charging {
                if self.controllers[ci].pressed(B_SKILL) {
                    self.controllers[ci].charging = None;
                    self.fake(a, b, aim);
                    return;
                }
            }
            // Finten-Modus: Standard → LT gehalten + Aktionstaste;
            // „Ball-Taste halten“ → LT NICHT gehalten + Aktionstaste
            // ruhender Ball (Abstoß, Einwurf, Ecke …): immer echte Aktion, keine Finten
            let feint_mode = !dead && if self.controllers[ci].hold_ball { !skill } else { skill };
            let _ = leave_mode; // im Modus „liegen lassen“: Taste gedrückt + Aktion = Finte (wie Standard)
            if feint_mode {
                for b in [B_PASS, B_SHOOT, B_LOB, B_THROUGH] {
                    if self.controllers[ci].pressed(b) {
                        self.fake(a, b, aim);
                        return;
                    }
                }
            }
            // Aufladen; ausgeführt wird beim (nächsten) Ballkontakt
            for b in [B_PASS, B_SHOOT, B_LOB, B_THROUGH] {
                if self.controllers[ci].pressed(b) && self.controllers[ci].charging.is_none() {
                    self.controllers[ci].charging = Some(b);
                    self.controllers[ci].charge = 0.0;
                }
            }
            if let Some(b) = self.controllers[ci].charging {
                let c = &mut self.controllers[ci];
                // ca. 0,5 s bis volle Kraft
                c.charge = (c.charge + dt / CHARGE_TIME).min(1.0);
                if c.released(b) {
                    let power = c.charge.max(0.04);
                    c.charging = None;
                    c.last_power = power;
                    c.last_power_t = 0.8;
                    let finesse = pad.is_held(B_FINESSE);
                    self.human_action(a, b, power, aim, finesse);
                }
            }
        } else {
            self.controllers[ci].charging = None;
            // Verteidigen
            if self.players[a].can_act() {
                if self.controllers[ci].pressed(B_LOB) {
                    self.try_tackle(a, false);
                } else if self.controllers[ci].pressed(B_SHOOT) {
                    let dir = if pad.mv.length() > 0.3 {
                        pad.mv.normalize()
                    } else {
                        self.players[a].facing_dir()
                    };
                    self.start_slide(a, dir);
                } else if self.controllers[ci].pressed(B_FINESSE) {
                    // Mitspieler presst mit
                    self.teams[team as usize].press_call = 3.0;
                }
            }

        }
    }

    fn ball_coming_to(&self, a: usize) -> bool {
        if self.ball.owner.is_some() {
            return false;
        }
        if self.pass_target == Some(a) {
            return true;
        }
        let p = self.players[a].pos;
        self.ball_path
            .iter()
            .take(8)
            .any(|b| b.truncate().distance(p) < 1.6 && b.z < 2.2)
    }

    /// Torwart mit Ball in der Hand: Richtung mit dem Stick/den Tasten drehen,
    /// Pass = Abwurf (zum Mitspieler in Blickrichtung), Flanke/Schuss = Abschlag (Weite über Drückdauer).
    fn keeper_hands(&mut self, ci: usize, k: usize, dt: f32) {
        let pad = self.controllers[ci].pad.clone();
        self.players[k].want_vel = Vec2::ZERO;
        self.aim_turn(k, &pad, 2.4, dt);
        for b in [B_PASS, B_SHOOT, B_LOB, B_THROUGH] {
            if self.controllers[ci].pressed(b) && self.controllers[ci].charging.is_none() {
                self.controllers[ci].charging = Some(b);
                self.controllers[ci].charge = 0.0;
            }
        }
        let Some(b) = self.controllers[ci].charging else { return };
        let c = &mut self.controllers[ci];
        c.charge = (c.charge + dt / CHARGE_TIME).min(1.0);
        if !c.released(b) {
            return;
        }
        let power = c.charge.max(0.05);
        c.charging = None;
        c.last_power = power;
        c.last_power_t = 0.8;
        let p = self.players[k].clone();
        let dir = p.facing_dir();
        let req = if b == B_PASS || b == B_THROUGH {
            let dist = 12.0 + power * 28.0;
            let r = self.pass_receiver(k, dir, dist + 8.0, 0.75);
            let target = r.map(|r| self.players[r].pos + self.players[r].vel * 0.4).unwrap_or(p.pos + dir * dist);
            let mut req = KickReq::new(KickKind::GkThrow, target);
            req.receiver = r;
            req
        } else {
            let dist = 25.0 + power * 40.0;
            let r = self.pass_receiver(k, dir, dist + 10.0, 0.8);
            let target = match r {
                Some(r) if self.players[r].pos.distance(p.pos + dir * dist) < 15.0 => self.players[r].pos,
                _ => p.pos + dir * dist,
            };
            let mut req = KickReq::new(KickKind::GkPunt, target);
            req.receiver = r;
            req.power = power;
            req
        };
        self.ball.held = false;
        self.kick(k, req);
    }

    /// Pass/Schuss/Flanke/Steilpass des menschlichen Spielers.
    /// Der Ball geht in Stick-Richtung; die Passhilfe korrigiert nur leicht
    /// (halb) oder spielt direkt zum Mitspieler (voll). Ausgeführt wird beim
    /// Ballkontakt – wer zu früh drückt, trifft den Ball eben in der Luft.
    pub fn human_action(&mut self, i: usize, b: usize, power: f32, mv: Vec2, finesse: bool) {
        let p = self.players[i].clone();
        let team = p.team;
        let aim = if mv.length() > 0.25 {
            mv.normalize()
        } else {
            // beim Standard/Abwurf zählt die Zielrichtung (der Körper dreht noch hinterher)
            let a = self.aim_angle(i);
            Vec2::new(a.cos(), a.sin())
        };
        let assist = self
            .controllers
            .iter()
            .find(|c| c.active == Some(i))
            .map(|c| c.assist)
            .unwrap_or(1);
        let sp_kind = if let Phase::SetPiece { kind, .. } = self.phase {
            Some(kind)
        } else {
            None
        };

        if sp_kind == Some(SetPieceKind::ThrowIn) {
            let dist = if b == B_LOB {
                12.0 + power * 16.0
            } else {
                6.0 + power * 12.0
            };
            let r = self.pass_receiver_pref(i, aim, dist);
            let (target, recv) = self.assisted_target(i, aim, dist, r, assist, false);
            let mut req = KickReq::new(KickKind::Throw, target);
            req.receiver = recv;
            req.target_z = 0.5;
            self.act(i, req);
            return;
        }

        let req = match b {
            B_SHOOT => {
                let goal = self.goal_pos(team);
                let to_goal = (goal - p.pos).normalize_or_zero();
                let lateral = Vec2::new(-to_goal.y, to_goal.x);
                let off = if mv.length() > 0.25 {
                    mv.normalize().dot(lateral)
                } else {
                    0.0
                };
                let ty = (goal.y + lateral.y * off * (GOAL_HALF_W - 0.45))
                    .clamp(-GOAL_HALF_W + 0.3, GOAL_HALF_W - 0.3);
                let mut req = KickReq::new(KickKind::Shot, Vec2::new(goal.x, ty));
                req.target_z = 0.35 + power * 1.3;
                req.power = power;
                req.finesse = finesse;
                if finesse && matches!(self.phase, crate::sim::Phase::SetPiece { .. }) {
                    req.curl = if p.left_foot { -1.0 } else { 1.0 };
                }
                req
            }
            B_LOB => {
                // Flanke/hoher Ball: Weite kommt allein aus der Drückdauer,
                // die Richtung rastet (mit Passhilfe) auf einen Mitspieler ein
                let dist = 8.0 + power * 52.0;
                let r = self.pass_receiver(i, aim, dist, 0.75);
                let dir = match r {
                    Some(r) if assist >= 1 => (self.players[r].pos + self.players[r].vel * 0.9 - p.pos).normalize_or(aim),
                    _ => aim,
                };
                let target = p.pos + dir * dist;
                let mut req = KickReq::new(KickKind::Lob, target);
                req.receiver = r;
                req.target_z = if self.in_box_of(1 - team, target) { 1.7 } else { 0.9 };
                req.finesse = finesse;
                if finesse && matches!(self.phase, crate::sim::Phase::SetPiece { .. }) {
                    req.curl = if p.left_foot { -1.0 } else { 1.0 };
                }
                req
            }
            B_THROUGH => {
                // Steilpass: Kraft wie beim Schuss vom Spieler, Richtung in den Lauf
                let speed = 4.0 + 26.0 * power.powf(1.15);
                let reach = reach_of(&self.env, speed);
                let r = self.pass_receiver(i, aim, reach, 0.7);
                let dir = match r {
                    Some(r) if assist >= 1 => {
                        let rp = &self.players[r];
                        let fwd = Vec2::new(self.teams[team as usize].dir, 0.0);
                        let run = if rp.vel.length() > 2.0 { rp.vel.normalize() } else { fwd };
                        (rp.pos + run * (3.0 + reach * 0.25) - p.pos).normalize_or(aim)
                    }
                    _ => aim,
                };
                let mut req = KickReq::new(KickKind::Through, p.pos + dir * reach.max(3.0));
                req.receiver = r;
                req.power = power;
                req.speed = speed;
                req.finesse = finesse;
                if finesse && matches!(self.phase, crate::sim::Phase::SetPiece { .. }) {
                    req.curl = if p.left_foot { -1.0 } else { 1.0 };
                }
                req
            }
            _ => {
                // Pass: Richtung grob mit dem Stick, gespielt wird zum Mitspieler in diesem Bereich.
                // Kurz tippen = ganz schwach (Ball bleibt fast liegen), lange drücken = scharf.
                // Ist keiner nah genug, geht der Pass ins Leere.
                let raw_speed = 1.8 + 25.0 * power.powf(1.4);
                let reach = reach_of(&self.env, raw_speed);
                let r = self.pass_receiver(i, aim, (reach * 1.4).max(10.0), 0.64);
                match r {
                    Some(r) => {
                        let rp = &self.players[r];
                        let to = rp.pos + rp.vel * 0.45;
                        let needed = super::kick::pass_speed_for(&self.env, p.pos, to, 10.0);
                        // Passhilfe gleicht die Stärke teilweise aus
                        let blend = [0.2, 0.7, 0.9][assist.min(2) as usize];
                        let mut req = KickReq::new(KickKind::Pass, to);
                        req.receiver = Some(r);
                        req.power = power;
                        // mit Passhilfe kommt auch ein angetippter Pass sicher an
                        let min_ok = if assist >= 1 {
                            super::kick::pass_speed_for(&self.env, p.pos, to, 5.5)
                        } else {
                            1.5
                        };
                        req.speed = lerp(raw_speed, needed, blend).max(min_ok);
                        req.finesse = finesse;
                        if finesse && matches!(self.phase, crate::sim::Phase::SetPiece { .. }) {
                            req.curl = if p.left_foot { -1.0 } else { 1.0 };
                        }
                        req
                    }
                    None => {
                        let mut req = KickReq::new(KickKind::Pass, p.pos + aim * reach.max(2.0));
                        req.power = power;
                        req.speed = raw_speed;
                        req.finesse = finesse;
                        if finesse && matches!(self.phase, crate::sim::Phase::SetPiece { .. }) {
                            req.curl = if p.left_foot { -1.0 } else { 1.0 };
                        }
                        req
                    }
                }
            }
        };
        self.act(i, req);
    }

    /// Zielpunkt je nach Passhilfe.
    fn assisted_target(
        &self,
        i: usize,
        aim: Vec2,
        dist: f32,
        r: Option<usize>,
        assist: u8,
        lofted: bool,
    ) -> (Vec2, Option<usize>) {
        let p = &self.players[i];
        let free = p.pos + aim * dist;
        let Some(r) = r else { return (free, None) };
        let rp = &self.players[r];
        let lead = if lofted { rp.vel * 0.9 } else { rp.vel * 0.45 };
        let to = rp.pos + lead;
        let ang = (to - p.pos)
            .normalize_or_zero()
            .dot(aim)
            .clamp(-1.0, 1.0)
            .acos();
        match assist {
            2 => (to, Some(r)),
            1 if ang < 0.22 => {
                // Richtung auf den Mitspieler einrasten, Stärke bleibt vom Spieler
                let d = (to - p.pos).normalize_or(aim);
                let len = lerp(dist, p.pos.distance(to), 0.6);
                (p.pos + d * len, Some(r))
            }
            _ => (free, if ang < 0.35 { Some(r) } else { None }),
        }
    }

    /// Mitspieler im Bereich der Stick-Richtung suchen (Kegel mit Mindest-cos `min_cos`),
    /// bevorzugt nahe Spieler genau in Richtung; weiter weg als `max_dist` zählt nicht.
    pub fn pass_receiver(&self, i: usize, aim: Vec2, max_dist: f32, min_cos: f32) -> Option<usize> {
        let p = &self.players[i];
        let aim = aim.normalize_or(p.facing_dir());
        self.on_pitch(p.team)
            .into_iter()
            .filter(|&j| j != i)
            .filter_map(|j| {
                let q = &self.players[j];
                let d = q.pos - p.pos;
                let dist = d.length();
                if dist < 2.0 || dist > max_dist {
                    return None;
                }
                let cos = d.normalize().dot(aim);
                if cos < min_cos {
                    return None;
                }
                let gk_pen = if self.slot_of(j).role == Role::Gk { 10.0 } else { 0.0 };
                let score = (1.0 - cos) * 45.0 + dist * 0.25 + gk_pen;
                Some((j, score))
            })
            .min_by(|a, b| a.1.partial_cmp(&b.1).unwrap())
            .map(|x| x.0)
    }

    /// Finte: Ausholbewegung ohne Ballkontakt. Nahe Gegner fallen evtl. darauf herein.
    pub fn fake(&mut self, i: usize, b: usize, aim: Vec2) {
        let name = self.players[i].name.clone();
        let team = self.players[i].team;
        self.players[i].state = PState::Kicking { t: 0.22 };
        if aim.length() > 0.3 {
            self.players[i].facing = angle_of(aim);
        }
        let kind = match b {
            B_SHOOT => "Schussfinte",
            B_LOB => "Flankenfinte",
            _ => "Passfinte",
        };
        self.event(super::events::GameEvent::Message { text: format!("{name}: {kind}") });
        let pos = self.players[i].pos;
        let trick = self.players[i].sk.dribbling;
        for o in self.on_pitch(1 - team) {
            let op = &self.players[o];
            let d = op.pos.distance(pos);
            if d > 4.5 || op.is_gk || !op.can_act() {
                continue;
            }
            let bite = 0.25 + (1.0 - op.sk.marking) * 0.35 + trick * 0.25 - (d / 4.5) * 0.2;
            if self.rng.chance(bite) {
                let block = (pos - op.pos).normalize_or_zero();
                if b == B_SHOOT && self.rng.chance(0.55) {
                    // wirft sich in den vermeintlichen Schuss
                    self.start_slide(o, block);
                } else {
                    let op = &mut self.players[o];
                    op.state = PState::Tackle { t: 0.7 };
                    op.vel = block * 3.0;
                }
            }
        }
    }

    /// Mitspieler in Zielrichtung (alte Variante, für Einwurf/KI)
    pub fn pass_receiver_pref(&self, i: usize, aim: Vec2, pref_dist: f32) -> Option<usize> {
        let p = &self.players[i];
        self.on_pitch(p.team)
            .into_iter()
            .filter(|&j| j != i)
            .filter_map(|j| {
                let q = &self.players[j];
                let d = q.pos - p.pos;
                let dist = d.length();
                if dist < 2.0 {
                    return None;
                }
                let cos = d.normalize().dot(aim);
                if cos < 0.55 {
                    return None;
                }
                let gk_pen = if self.slot_of(j).role == Role::Gk {
                    8.0
                } else {
                    0.0
                };
                let score = (1.0 - cos) * 40.0 + (dist - pref_dist).abs() * 0.35 + gk_pen;
                Some((j, score))
            })
            .min_by(|a, b| a.1.partial_cmp(&b.1).unwrap())
            .map(|x| x.0)
    }
}

/// Wie weit rollt ein flach gespielter Ball mit dieser Startgeschwindigkeit (grob, Platzmitte)?
pub fn reach_of(env: &Environment, v0: f32) -> f32 {
    let s = env.surface_at(Vec2::ZERO);
    let a = s.roll_decel + s.roll_quad * (v0 * 0.5).powi(2);
    v0 * v0 / (2.0 * a.max(0.1))
}

/// Drehen bei Standards / Torwart mit Ball in der Hand: Die Kamera steht dann hinter
/// dem Spieler, also lenken links/rechts (A/D bzw. Stick seitlich) relativ –
/// solange gehalten wird, dreht er sich weiter (frei im Kreis).
pub fn turn_relative(facing: &mut f32, pad: &Pad, rate: f32, dt: f32) {
    let x = if pad.aim.length() > 0.35 { pad.aim.x } else { pad.mv.x };
    if x.abs() > 0.15 {
        *facing = crate::sim::util::wrap_angle(*facing - x.clamp(-1.0, 1.0) * rate * dt);
    }
}

/// Blickrichtung gleichmäßig zur Wunschrichtung drehen (höchstens `step` rad).
pub fn turn_towards(facing: &mut f32, want: f32, step: f32) {
    let mut d = want - *facing;
    while d > std::f32::consts::PI {
        d -= std::f32::consts::TAU;
    }
    while d < -std::f32::consts::PI {
        d += std::f32::consts::TAU;
    }
    *facing += d.clamp(-step, step);
}
