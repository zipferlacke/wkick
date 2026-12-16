//! Personen auf dem Platz, die keine Spieler sind: Ordner und Flitzer.
//!
//! Ordner stehen das ganze Spiel über zwischen Bande und Tribüne (Blick zu den Fans).
//! Ein Flitzer kommt aus dem Unterrang: steigt die Stufen herunter, klettert über die
//! Brüstung, springt herunter, setzt über die Werbebande und läuft im Zickzack übers Feld.
//! Die beiden nächsten Ordner laufen an die Bande, steigen hinterher, stellen ihn und
//! führen ihn im Gehtempo zur nächsten Stadionecke ab – dort ist der Durchgang in die
//! Katakomben. Danach gehen die Ordner zurück auf ihren Posten. Das Spiel ruht, bis der
//! Flitzer hinter der Bande ist.
use super::env::{HALF_L, HALF_W, PITCH_L};
use super::util::*;
use super::Match;
use glam::Vec2;

#[derive(Clone, Debug, Default)]
pub struct Extra {
    /// 0 = Flitzer, 1.. = Ordner
    pub role: u8,
    pub pos: Vec2,
    /// Höhe über dem Boden (Tribünenstufe, Brüstung, Sprung über die Bande)
    pub z: f32,
    pub vel: Vec2,
    pub facing: f32,
    /// Zeit im aktuellen Abschnitt
    pub t: f32,
    pub target: Vec2,
    pub caught: bool,
    /// im Tunnel verschwunden (nur Flitzer)
    pub gone: bool,
    /// Posten des Ordners und Blickrichtung dort (zu den Fans)
    pub post: Vec2,
    pub post_face: f32,
    /// Abschnitt (siehe `Mode`)
    pub mode: u8,
    /// Wegpunkte (Abführen/Zurückgehen)
    pub wp: Vec<Vec2>,
    /// Körperlage aus der GF-Engine (sim/body.rs)
    pub pose: Option<Box<super::body::GfPose>>,
    /// eigene Sonderbewegung (10 Selfie, 11 aufs Handy schauen, 12 Foto) und Restzeit, Pause danach
    pub special: u8,
    pub special_t: f32,
    pub special_cd: f32,
    /// Abführen: links (+1) oder rechts (−1) vom Flitzer
    pub escort_side: f32,
}

/// Abschnitte. Flitzer: Stufen herunter, Brüstung hoch, herunterspringen, zur Bande, Feld,
/// abgeführt. Ordner: Posten, an die Bande, Jagd, Abführen, zurück.
mod mode {
    pub const S_STEPS: u8 = 0;
    pub const S_CLIMB: u8 = 1;
    pub const S_DROP: u8 = 2;
    pub const S_BOARD: u8 = 3;
    pub const S_RUN: u8 = 4;
    pub const S_LED: u8 = 5;
    pub const O_POST: u8 = 10;
    pub const O_ALERT: u8 = 11;
    pub const O_CHASE: u8 = 12;
    pub const O_ESCORT: u8 = 13;
    pub const O_BACK: u8 = 14;
}
use mode::*;

const RUN: f32 = 6.3;
const STEWARD_RUN: f32 = 6.7;
const WALK: f32 = 1.6;
/// Werbebande: Abstand zur Seitenlinie / Torlinie (wie im Stadionmodell)
const BOARD: f32 = 4.5;
const BOARD_END: f32 = 5.0;
/// Unterrang: Vorderkante (Brüstung) und Stufen – wie render/arena.rs
const STAND_X: f32 = HALF_L + 7.0;
const STAND_Y: f32 = HALF_W + 6.5;
const ROW_D: f32 = 0.85;
const ROW_RISE: f32 = 0.5;
const ROW_BASE: f32 = 1.3;
const PARAPET: f32 = ROW_BASE + 1.0;
/// Ordnerposten: Streifen zwischen Bande und Tribüne
const POST_Y: f32 = HALF_W + 5.6;
const POST_X: f32 = HALF_L + 6.1;

/// Durchgänge in die Katakomben: in den vier Ecken des Unterrangs (Mitte der Ecke)
pub fn tunnels() -> [Vec2; 4] {
    [Vec2::new(-STAND_X, -STAND_Y), Vec2::new(STAND_X, -STAND_Y), Vec2::new(-STAND_X, STAND_Y), Vec2::new(STAND_X, STAND_Y)]
}

/// Die Tunnelöffnung steht so weit vor der Tribünenecke (Diagonale), damit sie nicht von den
/// Wänden der Längs-/Stirnseite verdeckt wird
pub const TUNNEL_FRONT: f32 = 1.75;

/// Schon im Tunnel (hinter der Öffnung, nicht mehr zu sehen)?
pub fn in_tunnel(p: Vec2) -> bool {
    tunnels().iter().any(|t| {
        let out = Vec2::new(t.x.signum(), t.y.signum()).normalize();
        p.distance(*t) < 7.0 && (p - *t).dot(out) > -TUNNEL_FRONT + 0.3
    })
}

/// Sprunghöhe beim Übersteigen der Werbebande
fn board_hop(p: Vec2) -> f32 {
    let mut d = f32::MAX;
    if p.x.abs() < PITCH_L * 0.5 + 3.0 {
        d = d.min((p.y.abs() - (HALF_W + BOARD)).abs());
    }
    if p.y.abs() < 35.0 {
        d = d.min((p.x.abs() - (HALF_L + BOARD_END)).abs());
    }
    if d < 0.6 { 0.72 * (1.0 - (d / 0.6).powi(2)) } else { 0.0 }
}

fn behind_boards(p: Vec2) -> bool {
    p.y.abs() > HALF_W + BOARD + 0.3 || p.x.abs() > HALF_L + BOARD_END + 0.3
}

impl Extra {
    /// Gast: Figur, deren Zustand nur aus dem Netzwerk kommt
    pub(crate) fn remote(role: u8) -> Extra {
        Extra { role, escort_side: 1.0, ..Default::default() }
    }
}

impl Match {
    /// Ordner auf ihre Posten (einmal je Spiel; sie bleiben das ganze Spiel über dort)
    pub fn ensure_stewards(&mut self) {
        if self.extras.iter().any(|e| e.role > 0) {
            return;
        }
        let mut posts: Vec<(Vec2, f32)> = vec![];
        for side in [-1.0f32, 1.0] {
            for k in 0..5 {
                let x = -42.0 + k as f32 * 21.0 + side * 3.0;
                posts.push((Vec2::new(x, side * POST_Y), angle_of(Vec2::new(0.0, side))));
            }
            for y in [-14.0f32, 14.0] {
                posts.push((Vec2::new(side * POST_X, y), angle_of(Vec2::new(side, 0.0))));
            }
        }
        for (k, (p, f)) in posts.into_iter().enumerate() {
            self.extras.push(Extra {
                role: k as u8 + 1,
                pos: p,
                z: 0.0,
                vel: Vec2::ZERO,
                facing: f,
                t: k as f32 * 1.7,
                target: p,
                caught: false,
                gone: false,
                post: p,
                post_face: f,
                mode: O_POST,
                wp: vec![],
                pose: None,
                special: 0,
                special_t: 0.0,
                special_cd: 20.0 + k as f32 * 7.3,
                escort_side: 1.0,
            });
        }
    }

    /// Flitzer starten (Spiel ruht, bis er hinter der Bande ist)
    pub fn start_streaker(&mut self) {
        self.ensure_stewards();
        if self.hold > 0.0 || self.extras.iter().any(|e| e.role == 0) {
            return;
        }
        let side = if self.rng.chance(0.5) { 1.0 } else { -1.0 };
        let sx = (self.rng.f32() - 0.5) * 50.0;
        // ein paar Reihen hinter der Brüstung im Unterrang
        let row = 4.0;
        let from = Vec2::new(sx, side * (STAND_Y + row * ROW_D + ROW_D * 0.5));
        let to = Vec2::new(-sx * 0.6 + (self.rng.f32() - 0.5) * 20.0, -side * HALF_W * 0.25);
        self.extras.push(Extra {
            role: 0,
            pos: from,
            z: ROW_BASE + row * ROW_RISE,
            vel: Vec2::ZERO,
            facing: angle_of(Vec2::new(0.0, -side)),
            t: 0.0,
            target: to,
            caught: false,
            gone: false,
            post: from,
            post_face: 0.0,
            mode: S_STEPS,
            wp: vec![],
            pose: None,
            special: 0,
            special_t: 0.0,
            special_cd: 0.0,
            escort_side: 1.0,
        });
        // die beiden nächsten Ordner auf dieser Seite werden aufmerksam
        let mut near: Vec<usize> = (0..self.extras.len()).filter(|&i| self.extras[i].role > 0 && self.extras[i].post.y * side > HALF_W).collect();
        near.sort_by(|&a, &b| (self.extras[a].pos.x - sx).abs().partial_cmp(&(self.extras[b].pos.x - sx).abs()).unwrap());
        for (n, &i) in near.iter().take(2).enumerate() {
            let e = &mut self.extras[i];
            e.mode = O_ALERT;
            e.t = -0.6 - n as f32 * 0.5; // Reaktionszeit
            // ein paar Schritte Richtung Flitzer, an die Bande – zu weit weg, um ihn gleich zu fassen
            e.target = Vec2::new(e.post.x + (sx - e.post.x) * 0.12, side * (HALF_W + BOARD + 0.9));
        }
        // Höchstdauer als Sicherheit – normal endet die Pause, wenn er hinter der Bande ist
        self.interrupt("streaker", 120.0);
    }

    /// Ordner und Flitzer bewegen (läuft immer – auch während des Spiels stehen die Ordner da)
    pub(crate) fn extras_step(&mut self, dt: f32) {
        self.ensure_stewards();
        let si = self.extras.iter().position(|e| e.role == 0);
        let runner = si.map(|i| (self.extras[i].pos, self.extras[i].mode, self.extras[i].vel));
        let caught = si.map(|i| self.extras[i].caught).unwrap_or(false);
        let chasers: Vec<Vec2> = self.extras.iter().filter(|e| e.mode == O_CHASE).map(|e| e.pos).collect();
        let mut caught_now = false;
        for e in self.extras.iter_mut() {
            e.t += dt;
            e.special_cd = (e.special_cd - dt).max(0.0);
            if e.special_t > 0.0 {
                e.special_t -= dt;
                if e.special_t <= 0.0 {
                    e.special = 0;
                }
            }
            let mut want = Vec2::ZERO;
            let mut look: Option<f32> = None;
            let mut z_set: Option<f32> = None;
            let mut max_acc = 9.0;
            match e.mode {
                S_STEPS => {
                    // Stufen herunter Richtung Brüstung
                    let side = e.pos.y.signum();
                    let front = side * (STAND_Y + 0.35);
                    want = Vec2::new(0.0, front - e.pos.y).clamp_length_max(1.6);
                    let row = ((e.pos.y.abs() - STAND_Y) / ROW_D).floor().clamp(0.0, 21.0);
                    let zt = ROW_BASE + row * ROW_RISE;
                    z_set = Some(e.z + (zt - e.z) * (dt * 10.0).min(1.0));
                    if (e.pos.y - front).abs() < 0.1 {
                        e.mode = S_CLIMB;
                        e.t = 0.0;
                    }
                }
                S_CLIMB => {
                    // auf die Brüstung steigen
                    let u = (e.t / 1.1).min(1.0);
                    let side = e.pos.y.signum();
                    e.pos.y = side * (STAND_Y + 0.35 - 0.35 * u);
                    e.vel = Vec2::ZERO;
                    e.z = ROW_BASE + (PARAPET - ROW_BASE) * (u * u * (3.0 - 2.0 * u)) + (u * std::f32::consts::PI).sin() * 0.25;
                    if u >= 1.0 {
                        e.mode = S_DROP;
                        e.t = 0.0;
                    }
                    continue;
                }
                S_DROP => {
                    // herunterspringen
                    let u = (e.t / 0.55).min(1.0);
                    let side = e.pos.y.signum();
                    e.pos.y = side * (STAND_Y - 0.9 * u);
                    e.vel = Vec2::new(0.0, -side * 1.6);
                    e.z = PARAPET * (1.0 - u * u) + u * (1.0 - u) * 0.6;
                    if u >= 1.0 {
                        e.mode = S_BOARD;
                        e.t = 0.0;
                        e.z = 0.0;
                    }
                    continue;
                }
                S_BOARD | S_RUN => {
                    if e.mode == S_BOARD {
                        // gerade zur Bande und drüber
                        want = Vec2::new((e.target.x - e.pos.x).signum() * 1.2, -e.pos.y.signum() * 6.0).normalize() * 5.5;
                        z_set = Some(board_hop(e.pos));
                        if e.pos.y.abs() < HALF_W + 1.5 {
                            e.mode = S_RUN;
                            e.t = 0.0;
                        }
                    } else {
                        // Zickzack zum Ziel; kommt ein Ordner nah: Haken schlagen (weg von ihm)
                        let wig = Vec2::new(0.0, (e.t * 1.6).sin() * 0.5);
                        let mut d = e.target + wig - e.pos;
                        if d.length() < 2.0 {
                            e.target = Vec2::new((-e.target.x * 0.8).clamp(-HALF_L + 8.0, HALF_L - 8.0), -e.target.y.signum() * 14.0);
                            d = e.target - e.pos;
                        }
                        let mut dir = d.normalize_or_zero();
                        if let Some(s) = chasers.iter().min_by(|a, b| a.distance(e.pos).partial_cmp(&b.distance(e.pos)).unwrap()) {
                            let away = e.pos - *s;
                            if away.length() < 4.0 {
                                dir = (dir + away.normalize_or_zero() * 1.3).normalize_or_zero();
                            }
                        }
                        if e.pos.y.abs() > HALF_W - 2.0 && dir.y * e.pos.y > 0.0 {
                            dir.y = -dir.y;
                        }
                        if e.pos.x.abs() > HALF_L - 2.0 && dir.x * e.pos.x > 0.0 {
                            dir.x = -dir.x;
                        }
                        // wird mit der Zeit müde
                        want = dir * RUN * (1.12 - (e.t / 12.0).min(0.32));
                        z_set = Some(0.0);
                        // einmal stehen bleiben und ein Selfie machen, wenn kein Ordner in der Nähe ist
                        // gleich nach dem Sprung aufs Feld, solange kein Ordner direkt dran ist
                        let free = chasers.iter().all(|s| s.distance(e.pos) > 2.0);
                        if e.special == 0 && e.special_cd <= 0.0 && e.t > 0.3 && free {
                            // Selfie oder Foto von den Fans (abwechselnd nach Lage auf dem Platz)
                            e.special = if e.pos.x > 0.0 { 10 } else { 12 };
                            e.special_t = 2.6;
                            e.special_cd = 1000.0;
                        }
                        if e.special == 10 || e.special == 12 {
                            want = Vec2::ZERO;
                            look = Some(e.facing);
                        }
                    }
                }
                S_LED => {
                    // zügig vom Platz, dann zwischen den Ordnern zur Ecke, in den Tunnel
                    if let Some(&w) = e.wp.first() {
                        let d = w - e.pos;
                        let pace = if behind_boards(e.pos) { WALK } else { 3.0 };
                        want = d.normalize_or_zero() * pace;
                        if d.length() < 0.5 {
                            e.wp.remove(0);
                        }
                    } else {
                        e.gone = true;
                    }
                    z_set = Some(board_hop(e.pos));
                    max_acc = 5.0;
                }
                O_POST => {
                    // steht, Blick zu den Fans, gelegentlich ein Schritt/Blick zur Seite oder aufs Spiel
                    let d = e.post - e.pos;
                    want = if d.length() > 0.25 { d.normalize() * (d.length() * 1.5).min(WALK) } else { Vec2::ZERO };
                    let sway = (e.t * 0.11 + e.role as f32).sin() * 0.55;
                    let glance = ((e.t * 0.05 + e.role as f32 * 0.37).sin() > 0.93) as i32 as f32 * std::f32::consts::PI;
                    look = Some(e.post_face + sway + glance);
                    z_set = Some(0.0);
                    // ab und zu aufs Handy schauen
                    if e.special == 0 && e.special_cd <= 0.0 && d.length() < 0.5 {
                        e.special = 11;
                        e.special_t = 3.2;
                        e.special_cd = 35.0 + (e.role as f32 * 13.7) % 40.0;
                    }
                    if e.special == 11 {
                        look = Some(e.facing);
                    }
                }
                O_ALERT => {
                    if e.t < 0.0 {
                        if let Some((rp, _, _)) = runner {
                            look = Some(angle_of(rp - e.pos));
                        }
                    } else {
                        let d = e.target - e.pos;
                        want = if d.length() > 0.3 { d.normalize() * (d.length() * 2.0).min(STEWARD_RUN * 0.8) } else { Vec2::ZERO };
                        if let Some((rp, m, _)) = runner {
                            if d.length() < 1.0 {
                                look = Some(angle_of(rp - e.pos));
                            }
                            if m >= S_BOARD {
                                e.mode = O_CHASE;
                                e.t = 0.0;
                            }
                        }
                    }
                    z_set = Some(board_hop(e.pos));
                }
                O_CHASE => {
                    if let Some((rp, _, rv)) = runner {
                        if caught {
                            // schon gestellt: die beiden Abführenden sind gewählt, die anderen gehen zurück
                            e.mode = O_BACK;
                            e.wp.clear();
                        } else {
                            let lead = rp + rv * (e.pos.distance(rp) / STEWARD_RUN).min(0.6);
                            let d = lead - e.pos;
                            if rp.distance(e.pos) < 1.0 && rp.y.abs() < HALF_W + 1.0 {
                                caught_now = true;
                            }
                            // erst über die Bande, dann auf Touren
                            want = d.normalize_or_zero() * STEWARD_RUN * (0.7 + 0.3 * (e.t / 5.0).min(1.0));
                        }
                    } else {
                        e.mode = O_BACK;
                    }
                    z_set = Some(board_hop(e.pos));
                }
                O_ESCORT => {
                    match runner {
                        Some((rp, _, rv)) => {
                            // links/rechts neben dem Flitzer, halten ihn an den Armen
                            let fwd = rv.normalize_or(Vec2::X);
                            let side = Vec2::new(-fwd.y, fwd.x) * 0.62 * e.escort_side;
                            let spot = rp + side - fwd * 0.1;
                            let d = spot - e.pos;
                            want = rv + d * 4.0;
                            want = want.clamp_length_max(STEWARD_RUN);
                            look = Some(angle_of(fwd));
                            max_acc = 14.0;
                        }
                        None => {
                            e.mode = O_BACK;
                        }
                    }
                    z_set = Some(board_hop(e.pos));
                }
                O_BACK => {
                    if e.wp.is_empty() && (e.pos.y.abs() > STAND_Y - 0.3 || e.pos.x.abs() > STAND_X - 0.3) {
                        // aus dem Tunnel: erst vor die Tribüne, dann am Rand entlang zum Posten
                        let t = tunnels();
                        let tun = *t.iter().min_by(|a, b| a.distance(e.pos).partial_cmp(&b.distance(e.pos)).unwrap()).unwrap();
                        e.wp = vec![tun - Vec2::new(tun.x.signum(), tun.y.signum()) * 0.9, e.post];
                    }
                    if e.wp.is_empty() {
                        // erst in den Streifen hinter der Bande, dann am Rand entlang zum Posten
                        let strip = if e.post.y.abs() > HALF_W { Vec2::new(e.pos.x, e.post.y) } else { Vec2::new(e.post.x, e.pos.y) };
                        e.wp = if behind_boards(e.pos) { vec![e.post] } else { vec![strip, e.post] };
                    }
                    if let Some(&w) = e.wp.first() {
                        let d = w - e.pos;
                        want = d.normalize_or_zero() * (d.length() * 1.5).min(WALK * 1.1);
                        if d.length() < 0.3 {
                            e.wp.remove(0);
                        }
                    }
                    if e.wp.is_empty() {
                        e.mode = O_POST;
                    }
                    z_set = Some(board_hop(e.pos));
                }
                _ => {}
            }
            // Beschleunigen/Bremsen wie ein Mensch
            e.vel += (want - e.vel).clamp_length_max(max_acc * dt);
            e.pos += e.vel * dt;
            if let Some(z) = z_set {
                e.z = z;
            }
            if let Some(l) = look {
                if e.vel.length() < 0.6 {
                    e.facing = wrap_angle(e.facing + wrap_angle(l - e.facing).clamp(-3.0 * dt, 3.0 * dt));
                    continue;
                }
            }
            if e.vel.length() > 0.4 {
                let t = angle_of(e.vel);
                e.facing = wrap_angle(e.facing + wrap_angle(t - e.facing).clamp(-8.0 * dt, 8.0 * dt));
            }
        }
        if caught_now {
            // auf dem kürzesten Weg vom Platz (über die Bande), damit es schnell weitergeht –
            // hinter der Bande dann am Rand entlang zum Tunnel in der nächsten Ecke
            let rp = runner.map(|r| r.0).unwrap_or(Vec2::ZERO);
            let to_side = HALF_W - rp.y.abs();
            let to_end = HALF_L - rp.x.abs();
            let (over, strip) = if to_side <= to_end {
                let sy = if rp.y >= 0.0 { 1.0 } else { -1.0 };
                let x = rp.x.clamp(-PITCH_L * 0.5 + 2.0, PITCH_L * 0.5 - 2.0);
                (Vec2::new(x, sy * (HALF_W + BOARD - 0.6)), Vec2::new(x, sy * POST_Y))
            } else {
                let sx = if rp.x >= 0.0 { 1.0 } else { -1.0 };
                // nicht durchs Tor: neben dem Pfosten vorbei
                let y = if rp.y.abs() < 6.0 { rp.y.signum() * 8.0 + if rp.y == 0.0 { 8.0 } else { 0.0 } } else { rp.y.clamp(-30.0, 30.0) };
                (Vec2::new(sx * (HALF_L + BOARD_END - 0.6), y), Vec2::new(sx * POST_X, y))
            };
            let t = tunnels();
            let tun = *t.iter().min_by(|a, b| a.distance(strip).partial_cmp(&b.distance(strip)).unwrap()).unwrap();
            let out = Vec2::new(tun.x.signum(), tun.y.signum()).normalize();
            let mouth = tun - out * (TUNNEL_FRONT + 0.4);
            // im Streifen bis vor die Ecke, dann in den Tunnel
            let along = if strip.y.abs() > HALF_W { Vec2::new(mouth.x, strip.y) } else { Vec2::new(strip.x, mouth.y) };
            let inside = tun + out * 3.5;
            // die beiden nächsten Ordner führen ab (einer links, einer rechts), die anderen gehen zurück
            let rp = self.extras.iter().find(|e| e.role == 0).map(|e| e.pos).unwrap_or(Vec2::ZERO);
            let mut near: Vec<(f32, u8)> = self.extras.iter().filter(|e| e.role != 0 && (e.mode == O_CHASE || e.mode == O_ALERT)).map(|e| (e.pos.distance(rp), e.role)).collect();
            near.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
            let escorts: Vec<u8> = near.iter().take(2).map(|x| x.1).collect();
            for e in self.extras.iter_mut() {
                if e.role == 0 {
                    e.caught = true;
                    e.mode = S_LED;
                    e.t = 0.0;
                    e.wp = vec![over, strip, along, mouth, inside];
                } else if let Some(k) = escorts.iter().position(|r| *r == e.role) {
                    e.mode = O_ESCORT;
                    e.escort_side = if k == 0 { 1.0 } else { -1.0 };
                } else if e.mode == O_CHASE || e.mode == O_ALERT {
                    e.mode = O_BACK;
                    e.wp.clear();
                }
            }
            self.event(super::events::GameEvent::Message { text: "Die Ordner haben den Flitzer gestellt.".into() });
        }
        // Flitzer im Tunnel: weg; Ordner gehen zurück auf ihren Posten
        if self.extras.iter().any(|e| e.role == 0 && e.gone) {
            self.extras.retain(|e| e.role != 0);
            for e in self.extras.iter_mut() {
                if e.mode == O_ESCORT {
                    e.mode = O_BACK;
                    e.wp.clear();
                }
            }
        }
        // Spiel geht weiter, sobald der Flitzer hinter der Bande ist
        let off = self.extras.iter().find(|e| e.role == 0).map(|e| e.caught && behind_boards(e.pos)).unwrap_or(true);
        if off && self.hold_kind == Some("streaker") {
            self.end_interruption(false);
        }
    }

    /// Unterbrechung übersprungen: Flitzer weg, Ordner sofort zurück auf ihre Posten
    pub(crate) fn extras_skip(&mut self) {
        self.extras.retain(|e| e.role != 0);
        for e in self.extras.iter_mut() {
            e.pos = e.post;
            e.vel = Vec2::ZERO;
            e.z = 0.0;
            e.facing = e.post_face;
            e.mode = O_POST;
            e.wp.clear();
        }
    }

    /// Spieler während einer Unterbrechung: Sie gehen in kleinen Gruppen zusammen und reden,
    /// manche holen sich an der Seitenlinie etwas zu trinken, Torhüter gehen zu ihrer Flasche am
    /// Tor. Wer in der Nähe des Flitzers ist, schaut zu und weicht aus.
    pub(crate) fn hold_players_step(&mut self, dt: f32) {
        let focus = self.extras.iter().find(|e| e.role == 0 && !e.gone).map(|e| e.pos);
        let movers: Vec<(Vec2, Vec2)> = self.extras.iter().filter(|e| !e.gone && !behind_boards(e.pos)).map(|e| (e.pos, e.vel)).collect();
        let on = self.all_on_pitch();
        // Pläne verteilen (einmal je Unterbrechung)
        if on.iter().any(|&i| self.players[i].hold_plan == 0) {
            for team in 0..2u8 {
                let mut free: Vec<usize> = on.iter().copied().filter(|&i| self.players[i].team == team && self.players[i].hold_plan == 0).collect();
                // Torhüter: zum eigenen Tor (Trinkflasche im Netz)
                for &i in &free {
                    if self.players[i].is_gk {
                        let g = self.own_goal(team);
                        let p = &mut self.players[i];
                        p.hold_plan = 3;
                        p.hold_spot = g + Vec2::new(-g.x.signum() * 0.8, if p.pos.y >= 0.0 { 3.0 } else { -3.0 });
                    }
                }
                free.retain(|&i| self.players[i].hold_plan == 0);
                // ein, zwei holen sich was zu trinken (nächste Seitenlinie)
                let n_drink = 1 + (self.rng.f32() * 2.0) as usize;
                free.sort_by(|&a, &b| {
                    let da = HALF_W - self.players[a].pos.y.abs();
                    let db = HALF_W - self.players[b].pos.y.abs();
                    da.partial_cmp(&db).unwrap()
                });
                for &i in free.iter().take(n_drink) {
                    let p = &mut self.players[i];
                    p.hold_plan = 2;
                    p.hold_spot = Vec2::new(p.pos.x, p.pos.y.signum() * (HALF_W + 0.8));
                    p.hold_t = 0.0;
                }
                free.retain(|&i| self.players[i].hold_plan == 0);
                // der Rest bleibt grob, wo er war, und schaut zu – keine gebildeten Gruppen. Ein paar
                // gehen ein paar Schritte Richtung Geschehen (aber nicht zum Flitzer hin)
                for &i in &free {
                    let pp = self.players[i].pos;
                    let toward = focus.map(|f| (f - pp).normalize_or_zero()).unwrap_or(Vec2::ZERO);
                    let away_from_f = focus.map(|f| f.distance(pp) < 10.0).unwrap_or(false);
                    let spot = if away_from_f {
                        pp - toward * self.rng.range(2.0, 4.0)
                    } else if self.rng.chance(0.35) {
                        pp + rotate(toward, self.rng.range(-0.6, 0.6)) * self.rng.range(2.0, 6.0)
                    } else {
                        pp
                    };
                    let p = &mut self.players[i];
                    p.hold_plan = 1;
                    p.hold_spot = Vec2::new(spot.x.clamp(-HALF_L + 1.0, HALF_L - 1.0), spot.y.clamp(-HALF_W + 1.0, HALF_W - 1.0));
                }
            }
        }
        for &i in &on {
            let p = &mut self.players[i];
            let target = p.hold_spot;
            if p.hold_plan == 2 {
                // trinken: an der Linie kurz stehen, dann zurück zu den anderen
                if p.pos.distance(target) < 0.6 {
                    p.hold_t += dt;
                    if p.hold_t > 6.0 {
                        p.hold_plan = 1;
                        p.hold_spot = Vec2::new(p.pos.x * 0.95, p.pos.y.signum() * (HALF_W - 6.0));
                    }
                }
            }
            // wer im Weg des Flitzers/der Ordner ist, geht zur Seite
            let mut dodge = Vec2::ZERO;
            for (ep, ev) in &movers {
                let d = p.pos - *ep;
                if d.length() < 3.5 && ev.length() > 2.0 && ev.normalize().dot(-d.normalize_or_zero()) > 0.6 {
                    let side = Vec2::new(-ev.y, ev.x).normalize_or_zero();
                    dodge += if side.dot(d) >= 0.0 { side } else { -side } * 2.5;
                }
            }
            let to = target - p.pos;
            // angekommen: ab jetzt nur noch kleine Schritte um den Platz (siehe Player::update)
            if to.length() < 0.4 {
                p.hold_t = p.hold_t.max(0.0) + 0.0001;
            }
            let arrived = p.hold_t > 0.0 && p.hold_plan == 1;
            let walk = if to.length() > 0.3 && !(arrived && to.length() < 2.0) {
                to.normalize() * (to.length() * 1.2).min(1.5)
            } else {
                Vec2::ZERO
            };
            p.want_vel = walk + dodge;
            p.sprint = false;
            // Blick: alle verfolgen den Flitzer
            if let Some(f) = focus {
                p.look = Some(angle_of(f - p.pos));
            }
        }
        // in der Gruppe: zueinander schauen (Mitte aus den Plätzen der Gruppe)
        for &i in &on {
            if self.players[i].hold_plan != 1 || focus.map(|f| f.distance(self.players[i].pos) < 18.0).unwrap_or(false) {
                continue;
            }
            let me = self.players[i].hold_spot;
            let mates: Vec<Vec2> = on.iter().filter(|&&j| j != i && self.players[j].hold_plan == 1 && self.players[j].hold_spot.distance(me) < 2.5).map(|&j| self.players[j].hold_spot).collect();
            if !mates.is_empty() {
                let c = mates.iter().fold(Vec2::ZERO, |a, b| a + *b) / mates.len() as f32;
                self.players[i].look = Some(angle_of(c - self.players[i].pos));
            }
        }
        let Match { players, env, rng, .. } = self;
        for i in on {
            let _ = players[i].update(env, dt, 0.0, false, rng);
        }
        let _ = super::player::resolve_collisions(&mut self.players);
    }
}
