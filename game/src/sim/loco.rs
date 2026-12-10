//! Laufen wie in Gameplay Football (HumanoidBase::SelectAnim / CalculatePhysicsVector).
//!
//! Jeder Spieler läuft immer in einer Bewegung aus der Datenbank (meist 0,25 s lang). Ist sie
//! zu Ende – oder will er deutlich anders laufen –, wird die nächste ausgesucht:
//!
//! 1. Sie muss genau zum jetzigen Zustand passen: gleiche Tempoklasse (Stand, Traben, Laufen,
//!    Sprint) und gleiche Laufrichtung relativ zum Körper (vorwärts, schräg, rückwärts).
//! 2. Von diesen die, deren Ende (Richtung + Tempo) am nächsten an dem liegt, wohin er will.
//! 3. Bei gleichem Ende: Körperausrichtung am Ende passend zur Blickrichtung.
//!
//! Die Bewegung gibt Tempo und Richtung vor; die Physik darf davon nur wenig abweichen
//! (Tempo ±1,6 m/s, Richtung bis 22,5° über die ganze Bewegung). Deshalb passt das, was man
//! sieht (Beine, Körper), immer zu dem, wie der Spieler sich bewegt – kein Rutschen.
use super::anims::{self, rotate, wrap};
use glam::Vec2;
use std::sync::OnceLock;

/// GF-Tempoklassen: Grenzen und Nenntempo (m/s)
pub const IDLE_DRIBBLE: f32 = 1.8;
pub const DRIBBLE_WALK: f32 = 4.2;
pub const WALK_SPRINT: f32 = 6.0;
const ANIM_SPRINT: f32 = 7.0;
/// Bewegung darf so viel langsamer sein als die Animation
const MAX_SLOWER: f32 = 1.6;
/// Richtungskorrektur über eine ganze Bewegung (GF: 0,125 π)
const MAX_SMUGGLE: f32 = 0.125 * std::f32::consts::PI;

pub fn class(v: f32) -> u8 {
    if v < IDLE_DRIBBLE {
        0
    } else if v < DRIBBLE_WALK {
        1
    } else if v < WALK_SPRINT {
        2
    } else {
        3
    }
}

pub fn ranged(c: u8) -> f32 {
    [0.0, 3.5, 5.0, 7.0][c as usize]
}

/// Laufbewegung mit vorberechneten Eckdaten (relativ zur Körperausrichtung am Anfang)
#[derive(Clone, Debug)]
pub struct MoveAnim {
    pub id: u16,
    pub cin: u8,
    /// Laufrichtung am Anfang relativ zum Körper (0 = vorwärts)
    pub in_ang: f32,
    pub cout: u8,
    /// Laufrichtung am Ende (relativ zur Startausrichtung); bei Stand: Körperdrehung
    pub out_ang: f32,
    /// Körperdrehung bis zum Ende
    pub out_body: f32,
    pub dur: f32,
}

pub fn moves() -> &'static [MoveAnim] {
    static M: OnceLock<Vec<MoveAnim>> = OnceLock::new();
    M.get_or_init(|| {
        let mut v = Vec::new();
        for (id, a) in anims::db().list.iter().enumerate() {
            if a.cat != "movement" || a.incoming_special_state.is_some() || a.outgoing_special_state.is_some() {
                continue;
            }
            let vin = Vec2::from(a.vin);
            let vout = Vec2::from(a.vout);
            let cin = class(vin.length());
            let cout = class(vout.length());
            v.push(MoveAnim {
                id: id as u16,
                cin,
                in_ang: if cin > 0 { vin.y.atan2(vin.x) } else { 0.0 },
                cout,
                out_ang: if cout > 0 { vout.y.atan2(vout.x) } else { a.yaw_end() },
                out_body: a.yaw_end(),
                dur: a.dur.max(0.05),
            });
        }
        v
    })
}

pub fn find(id: u16) -> Option<&'static MoveAnim> {
    moves().iter().find(|m| m.id == id)
}

/// Laufende Laufbewegung eines Spielers
#[derive(Clone, Copy, Debug)]
pub struct Loco {
    pub id: u16,
    pub t: f32,
    /// Körperausrichtung am Anfang (Welt)
    pub base_facing: f32,
    /// Richtungskorrektur, verteilt über die Bewegung (rad)
    pub smuggle: f32,
    /// bereits auf die Blickrichtung angewandte Drehung (Animation + Korrektur)
    pub applied: f32,
    /// Wunsch beim Aussuchen (für das Neu-Aussuchen bei deutlicher Änderung)
    pub want_at: Vec2,
}

/// Eingaben für die Auswahl (alles in Welt-Koordinaten)
pub struct Query {
    pub facing: f32,
    pub vel: Vec2,
    pub want: Vec2,
    /// gewünschte Blickrichtung (z. B. zum Ball beim Rückwärtslaufen); None = Laufrichtung
    pub look: Option<f32>,
}

/// Beste Laufbewegung (GF SelectAnim für Bewegungen) + Richtungskorrektur
pub fn select(q: &Query) -> Option<(u16, f32)> {
    let ms = moves();
    let speed = q.vel.length();
    let cin = class(speed);
    let mv_rel = if cin > 0 { wrap(q.vel.y.atan2(q.vel.x) - q.facing) } else { 0.0 };
    let ws = q.want.length();
    // kleine Wege (z. B. die letzten Meter zum Ball): Anlaufbewegung statt Stehen –
    // die Physik bremst sie auf das gewünschte Tempo herunter (Trippelschritte)
    let cw = if ws > 0.6 { class(ws).max(1) } else { class(ws) };
    // gewünschte Bewegung relativ zum Körper, Länge = Nenntempo der Klasse (wie GF)
    let wdir_rel = if ws > 0.3 { wrap(q.want.y.atan2(q.want.x) - q.facing) } else { 0.0 };
    let dm = if cw > 0 || ws > 0.3 { Vec2::from_angle(wdir_rel) * ranged(cw) } else { Vec2::ZERO };
    let look_rel = q.look.map(|l| wrap(l - q.facing));

    // 1. passender Anfang: gleiche Tempoklasse, gleiche Laufrichtung zum Körper (GF: strikt)
    // Abbremsen höchstens eine Tempostufe je Bewegung (aus dem Sprint nicht in 0,25 s zum Stand –
    // das schafft kein Mensch, der Körper würde unter der Pose weiterrutschen)
    let min_out = if cin >= 2 { cin - 1 } else { 0 };
    let fits = |m: &MoveAnim, tol: f32| m.cin == cin && m.cout >= min_out && (cin == 0 || wrap(m.in_ang - mv_rel).abs() < tol);
    let mut cands: Vec<&MoveAnim> = ms.iter().filter(|m| fits(m, 0.42)).collect();
    if cands.is_empty() {
        cands = ms.iter().filter(|m| fits(m, 1.0)).collect();
    }
    if cands.is_empty() {
        // nach Stößen o. Ä.: nächstliegender Anfang
        let best = ms
            .iter()
            .filter(|m| m.cin == cin && m.cout >= min_out)
            .min_by(|a, b| wrap(a.in_ang - mv_rel).abs().partial_cmp(&wrap(b.in_ang - mv_rel).abs()).unwrap());
        cands = best.into_iter().collect();
    }
    if cands.is_empty() {
        cands = ms.iter().filter(|m| m.cin == 0 && m.cout == 0).take(1).collect();
    }
    if cands.is_empty() {
        return None;
    }
    // 2. Ende möglichst nah am Wunsch (GF GetMovementSimilarity)
    let sim = |m: &MoveAnim| -> f32 {
        let od = Vec2::from_angle(m.out_ang);
        let om = od * ranged(m.cout);
        let mut v = (dm - om).length();
        if ws > 0.3 {
            v -= Vec2::from_angle(wdir_rel).dot(od).abs() * 4.0;
        }
        v
    };
    let best = cands.iter().min_by(|a, b| sim(a).partial_cmp(&sim(b)).unwrap()).copied()?;
    // gleiches „Ende“ (Tempoklasse + Richtung) behalten
    let same: Vec<&MoveAnim> = cands
        .iter()
        .copied()
        .filter(|m| m.cout == best.cout && (m.cout == 0 || wrap(m.out_ang - best.out_ang).abs() < 0.2))
        .collect();
    // 3. Körperausrichtung am Ende: zur Blickrichtung (sonst in Laufrichtung)
    let want_body = |m: &MoveAnim| -> f32 {
        match look_rel {
            Some(l) => l,
            None if m.cout > 0 => m.out_ang,
            None if ws > 0.3 => wdir_rel,
            None => 0.0,
        }
    };
    let body_cost = |m: &MoveAnim| -> f32 {
        let mut c = wrap(m.out_body - want_body(m)).abs();
        // Stand ohne Wunsch: ruhig stehen (keine Drehung), kurze Bewegungen
        if m.cout == 0 && ws < 0.3 {
            c += m.out_body.abs() * 0.5;
        }
        c + (wrap(m.in_ang - mv_rel).abs()) * 0.3 + m.dur * 0.2
    };
    let pick = same.iter().min_by(|a, b| body_cost(a).partial_cmp(&body_cost(b)).unwrap()).copied().unwrap_or(best);

    // Richtungskorrektur (GF „rotation smuggle“): Rest zum Wunsch, höchstens 22,5°
    let smuggle = if pick.cout > 0 && ws > 0.3 {
        let d = wrap(wdir_rel - pick.out_ang);
        if d.abs() <= std::f32::consts::FRAC_PI_2 {
            d.clamp(-MAX_SMUGGLE, MAX_SMUGGLE)
        } else {
            0.0
        }
    } else {
        // im Stand: zur Blickrichtung eindrehen (Drehschritte, etwas schneller erlaubt)
        let target = look_rel.unwrap_or(if ws > 0.3 { wdir_rel } else { pick.out_body });
        wrap(target - pick.out_body).clamp(-2.0 * MAX_SMUGGLE, 2.0 * MAX_SMUGGLE)
    };
    Some((pick.id, smuggle))
}

pub fn start(id: u16, smuggle: f32, facing: f32, want: Vec2) -> Loco {
    Loco { id, t: 0.0, base_facing: facing, smuggle, applied: 0.0, want_at: want }
}

/// GF „StretchSprintTo“: Sprint-Animationen auf das eigene Höchsttempo strecken
fn stretch_sprint(v: f32, top: f32) -> f32 {
    if v < WALK_SPRINT || top <= ANIM_SPRINT {
        return v;
    }
    WALK_SPRINT + (v - WALK_SPRINT) * (top - WALK_SPRINT) / (ANIM_SPRINT - WALK_SPRINT)
}

/// Ein Schritt: Tempo/Richtung aus der Bewegung, etwas zum Wunsch hin angepasst.
/// Gibt (neue Geschwindigkeit, Drehung der Blickrichtung in diesem Schritt) zurück.
pub fn step(l: &mut Loco, vel: Vec2, want: Vec2, top: f32, dt: f32) -> (Vec2, f32) {
    let info = anims::get(l.id);
    let dur = info.dur.max(0.05);
    // Schrittfrequenz passend zum echten Tempo: ist der Spieler langsamer als die Animation,
    // läuft sie langsamer ab (sonst trippeln die Beine viel zu schnell)
    let t_now = l.t.min(dur);
    let (a0, a1) = ((t_now - 0.02).max(0.0), (t_now + 0.02).min(dur));
    let anim_speed = if a1 > a0 { ((info.root(a1) - info.root(a0)) / (a1 - a0)).length() } else { 0.0 };
    let rate = if anim_speed > 1.5 { (vel.length() / anim_speed).clamp(0.35, 1.15) } else { 1.0 };
    l.t += dt * rate;
    let t = l.t.min(dur);
    let fb = (t / dur).clamp(0.0, 1.0);
    let h = 0.02;
    let (t0, t1) = ((t - h).max(0.0), (t + h).min(dur));
    let av_rel = if t1 > t0 { (info.root(t1) - info.root(t0)) / (t1 - t0) } else { Vec2::ZERO };
    let av = rotate(av_rel, l.base_facing);
    let avl = stretch_sprint(av.length(), top);
    let cur = vel.length();
    let ds = want.length().min(top);
    let mut max_faster = 0.0;
    if cur > avl && av.length() > 0.05 && want.length() > 0.05 {
        max_faster = (1.0 - fb).min(cur - avl) * av.normalize().dot(want.normalize()).max(0.0);
    }
    let spd = ds.clamp((avl - MAX_SLOWER).max(0.0), avl + max_faster);
    let dir = if av.length() > 0.05 { rotate(av.normalize(), l.smuggle * fb) } else { Vec2::ZERO };
    let target = dir * spd;
    // weiche Übergänge (GF begrenzt die Änderung je Schritt)
    let max_dv = 28.0 * dt;
    let dv = (target - vel).clamp_length_max(max_dv);
    let rel_now = info.yaw_at(t) + l.smuggle * fb;
    let dturn = rel_now - l.applied;
    l.applied = rel_now;
    (vel + dv, dturn)
}

/// Tempo, das die Bewegung gerade vorgibt (Laufweg der Wurzel)
pub fn anim_speed(l: &Loco) -> f32 {
    let info = anims::get(l.id);
    let dur = info.dur.max(0.05);
    let t = l.t.min(dur);
    let (a0, a1) = ((t - 0.02).max(0.0), (t + 0.02).min(dur));
    if a1 > a0 { ((info.root(a1) - info.root(a0)) / (a1 - a0)).length() } else { 0.0 }
}

pub fn done(l: &Loco) -> bool {
    l.t >= anims::get(l.id).dur.max(0.05) - 1e-4
}

/// Wunsch hat sich deutlich geändert → neu aussuchen lohnt (GF „ReQueue“)
pub fn wants_requeue(l: &Loco, want: Vec2) -> bool {
    let a = l.want_at;
    let (la, lb) = (a.length(), want.length());
    if class(la) != class(lb) && (la - lb).abs() > 1.0 {
        return true;
    }
    if la > 0.5 && lb > 0.5 && a.normalize().dot(want.normalize()) < 0.75 {
        return true;
    }
    false
}

/// Ende-Merkmal einer Bewegung (GF „quadrant“): gleiche Klasse + ähnliche Richtung = gleich
pub fn same_quadrant(a: u16, b: u16) -> bool {
    match (find(a), find(b)) {
        (Some(x), Some(y)) => x.cout == y.cout && (x.cout == 0 || wrap(x.out_ang - y.out_ang).abs() < 0.3),
        _ => false,
    }
}
