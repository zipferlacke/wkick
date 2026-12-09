//! Spieler- und Mannschafts-KI nach Gameplay Football (Bastiaan Konings Schuiling,
//! gemeinfrei; weitergeführt von Google Research Football, Apache-2.0).
//! Portiert aus `teamAIcontroller.cpp`, `elizacontroller.cpp`, `playercontroller.cpp`,
//! `AIfunctions.cpp`, `strategies/offtheball/*` und dem Ballbesitz-Teil von `team.cpp`/`match.cpp`.
//!
//! Koordinaten wie im Original, nur auf WKick abgebildet:
//! `side` = Seite des eigenen Tors (+1/-1) = `-dir`, `pitchHalfW` = HALF_L, `pitchHalfH` = HALF_W.
//! Geschwindigkeiten in m/s wie im Original (Gehen 3,5 · Traben 5 · Sprint 8).
use super::env::*;
use super::tactics::Role;
use super::util::*;
use super::kick::*;
use super::{Match, Phase};

pub const IDLE_V: f32 = 0.0;
pub const DRIBBLE_V: f32 = 3.5;
pub const WALK_V: f32 = 5.0;
pub const SPRINT_V: f32 = 8.0;
pub const IDLE_DRIBBLE_SWITCH: f32 = 1.8;
pub const DRIBBLE_WALK_SWITCH: f32 = 4.2;
pub const WALK_SPRINT_SWITCH: f32 = 6.0;
/// 4 m bis zum Ziel → 4 · 2,6 m/s
pub const DIST_TO_VEL: f32 = 2.6;

/// Verlauf: ein Eintrag je Simulationsschritt (60 Hz), 6 s
const HIST: usize = 360;

#[derive(Clone, Debug, Default)]
pub struct GfTeam {
    /// kürzeste Zeit eines Spielers zum Ball (s)
    pub ttb: f32,
    /// wer aus der Mannschaft am ehesten an den Ball kommt (mit Hysterese)
    pub designated: Option<usize>,
    pub team_poss: f32,
    /// geglätteter Ballbesitz 0,5 (Gegner) … 1,5 (wir)
    pub fading: f32,
    pub offside_trap_x: f32,
    /// Gegner nach Gefährlichkeit sortiert
    pub danger: Vec<usize>,
    pub run_player: Option<usize>,
    pub run_until: f32,
    pub fwd_support: Option<usize>,
}

#[derive(Clone, Debug, Default)]
pub struct GfState {
    pub ball_hist: Vec<Vec2>,
    pub side_hist: Vec<f32>,
    pub hist_n: usize,
    pub side_n: usize,
    /// Zeit jedes Spielers zum Ball (s)
    pub ttb: Vec<f32>,
    /// Durchschnittstempo der letzten ~10 s (für „Luft holen“)
    pub avg_vel: Vec<f32>,
    pub man_mark: Vec<Option<usize>>,
    /// Formationsplatz, den der Spieler gerade ausfüllt (Spielerindex des Platzinhabers)
    pub dyn_entry: Vec<usize>,
    pub teams: [GfTeam; 2],
    pub best_team: Option<u8>,
    pub designated: Option<usize>,
    /// wie lange der aktuelle Ballführende den Ball schon hat (s)
    pub own_t: f32,
    pub own_last: Option<usize>,
}

/// Kraftfeld-Punkt (anziehend/abstoßend)
#[derive(Clone, Copy)]
struct Spot {
    origin: Vec2,
    repel: bool,
    constant: bool,
    power: f32,
    scale: f32,
    exp: f32,
}

impl Spot {
    fn attract(origin: Vec2, power: f32) -> Self {
        Spot { origin, repel: false, constant: true, power, scale: 1.0, exp: 1.0 }
    }
    fn var(origin: Vec2, repel: bool, power: f32, scale: f32, exp: f32) -> Self {
        Spot { origin, repel, constant: false, power, scale, exp }
    }
}

/// AI_GetForceFieldMovement
fn force_field(field: &[Spot], cur: Vec2, damping: f32) -> Vec2 {
    let mut cum = Vec2::ZERO;
    let mut cum_f = 0.0;
    for s in field {
        let dist = s.origin.distance(cur);
        let mut intensity = if s.constant { 1.0 } else { (1.0 - dist / s.scale).clamp(0.0, 1.0) };
        if !s.constant && s.exp != 1.0 {
            intensity = intensity.powf(s.exp);
        }
        if intensity > 0.0 {
            let mut rel = (s.origin - cur).normalize_or_zero();
            if s.repel {
                rel = -rel;
            } else if dist < damping {
                rel *= dist / damping;
            }
            let f = s.power * intensity;
            cum += rel * f;
            cum_f += f;
        }
    }
    if cum_f == 0.0 {
        Vec2::ZERO
    } else {
        cum / cum_f * SPRINT_V
    }
}

pub fn norm_clamp(v: f32, lo: f32, hi: f32) -> f32 {
    if hi <= lo {
        return 0.0;
    }
    ((v - lo) / (hi - lo)).clamp(0.0, 1.0)
}

/// curve() aus dem Original: weicher S-Verlauf, `strength` 0 = linear
pub fn curve(v: f32, strength: f32) -> f32 {
    let s = -(v * std::f32::consts::PI).cos() * 0.5 + 0.5;
    v * (1.0 - strength) + s * strength
}

/// AI_GetMindSet: 0 = defensiv … 1 = offensiv
pub fn mindset(role: Role, code: &str) -> f32 {
    match role {
        Role::Gk => 0.0,
        Role::Def => {
            if code == "IV" {
                0.0
            } else {
                0.25
            }
        }
        Role::Wb | Role::Dm => 0.25,
        Role::Mid | Role::Wing => 0.5,
        Role::Am => 0.75,
        Role::Fwd => 1.0,
    }
}

/// mixup(): rollenabhängige Verschiebung der Taktikwerte
fn mixup(base: f32, var: &str, role: Role, code: &str) -> f32 {
    let lb_rb = matches!(code, "LV" | "RV") || role == Role::Wb;
    let v = match (role, var) {
        (Role::Def, "offense_width") if code == "IV" => Some(0.2),
        (_, "defense_ownhalf") if lb_rb => Some(-0.075),
        (_, "offense_width") if lb_rb => Some(0.2),
        (_, "offense_ownhalf") if lb_rb => Some(-0.1),
        (Role::Wing, "defense_ownhalf") => Some(-0.05),
        (Role::Wing, "offense_ownhalf") => Some(-0.1),
        (Role::Am, "defense_depth") | (Role::Fwd, "defense_depth") => Some(0.125),
        _ => None,
    };
    match v {
        Some(v) => (base + v).clamp(0.0, 1.0),
        None => base,
    }
}

/// Ungarische Methode (Minimalkosten-Zuordnung), n×n
pub fn hungarian(cost: &[Vec<i64>]) -> Vec<usize> {
    let n = cost.len();
    let inf = i64::MAX / 4;
    let mut u = vec![0i64; n + 1];
    let mut v = vec![0i64; n + 1];
    let mut p = vec![0usize; n + 1];
    let mut way = vec![0usize; n + 1];
    for i in 1..=n {
        p[0] = i;
        let mut j0 = 0;
        let mut minv = vec![inf; n + 1];
        let mut used = vec![false; n + 1];
        loop {
            used[j0] = true;
            let i0 = p[j0];
            let mut delta = inf;
            let mut j1 = 0;
            for j in 1..=n {
                if !used[j] {
                    let cur = cost[i0 - 1][j - 1] - u[i0] - v[j];
                    if cur < minv[j] {
                        minv[j] = cur;
                        way[j] = j0;
                    }
                    if minv[j] < delta {
                        delta = minv[j];
                        j1 = j;
                    }
                }
            }
            for j in 0..=n {
                if used[j] {
                    u[p[j]] += delta;
                    v[j] -= delta;
                } else {
                    minv[j] -= delta;
                }
            }
            j0 = j1;
            if p[j0] == 0 {
                break;
            }
        }
        loop {
            let j1 = way[j0];
            p[j0] = p[j1];
            j0 = j1;
            if j0 == 0 {
                break;
            }
        }
    }
    // Ergebnis: Zeile i → Spalte
    let mut res = vec![0; n];
    for j in 1..=n {
        if p[j] > 0 {
            res[p[j] - 1] = j - 1;
        }
    }
    res
}

/// Taktikwerte des Originals (baseTeamTactics), leicht nach WKick-Taktik verschoben
struct LiveTactics {
    off_depth: f32,
    def_depth: f32,
    off_width: f32,
    def_width: f32,
    off_ownhalf: f32,
    def_ownhalf: f32,
    off_mid: f32,
    def_mid: f32,
    off_mid_str: f32,
    def_mid_str: f32,
    off_side_str: f32,
    def_side_str: f32,
    off_micro: f32,
    def_micro: f32,
}

impl Match {
    pub fn gf_side(&self, team: u8) -> f32 {
        -self.teams[team as usize].dir
    }

    pub fn gf_time(&self) -> f32 {
        self.tick as f32 / 60.0
    }

    /// Ball vorhergesagt in `s` Sekunden (Bodenposition)
    pub fn gf_ball_pred(&self, s: f32) -> Vec2 {
        if s <= 0.0 || self.ball_path.is_empty() {
            return self.ball.xy();
        }
        let k = ((s / 0.1).round() as usize).clamp(1, self.ball_path.len()) - 1;
        self.ball_path[k].truncate()
    }

    pub fn gf_ball_avg_pub(&self, secs: f32) -> Vec2 {
        self.gf_ball_avg(secs)
    }

    fn gf_ball_avg(&self, secs: f32) -> Vec2 {
        let g = &self.gf;
        let n = ((secs * 60.0) as usize).clamp(1, g.hist_n.min(HIST).max(1));
        if g.hist_n == 0 {
            return self.ball.xy();
        }
        let mut s = Vec2::ZERO;
        for k in 0..n {
            let idx = (g.hist_n - 1 - k) % HIST;
            s += g.ball_hist[idx];
        }
        s / n as f32
    }

    fn gf_avg_poss_side(&self) -> f32 {
        let g = &self.gf;
        let n = g.side_n.min(HIST);
        if n == 0 {
            return 0.0;
        }
        g.side_hist.iter().take(n).sum::<f32>() / n as f32
    }

    fn gf_tactics(&self, team: u8) -> LiveTactics {
        let t = &self.teams[team as usize].tactics;
        // WKick-Regler (0..1, 0,5 = neutral) verschieben die Grundwerte des Originals
        let ment = t.mentality - 0.5;
        let line = t.line_height - 0.5;
        let width = t.width - 0.5;
        LiveTactics {
            off_depth: 0.9,
            def_depth: (0.75 - line * 0.1).clamp(0.5, 1.0),
            off_width: (0.9 + width * 0.2).clamp(0.5, 1.0),
            def_width: (0.8 + width * 0.1).clamp(0.5, 1.0),
            off_ownhalf: (0.52 - ment * 0.1).clamp(0.3, 0.7),
            def_ownhalf: (0.54 - line * 0.12 - ment * 0.04).clamp(0.3, 0.75),
            off_mid: (0.6 + ment * 0.3).clamp(0.0, 1.0),
            def_mid: (0.5 + line * 0.3).clamp(0.0, 1.0),
            off_mid_str: 0.35,
            def_mid_str: 0.35,
            off_side_str: 0.1,
            def_side_str: 0.4,
            off_micro: 0.7,
            def_micro: 0.8,
        }
    }

    /// Formationsplatz (x: -1 hinten … 1 vorne, y: -1 … 1 wie im Original) und Rolle
    pub fn gf_entry(&self, i: usize, dynamic: bool) -> (Vec2, Role, &'static str) {
        let owner = if dynamic { self.gf.dyn_entry.get(i).copied().unwrap_or(i) } else { i };
        let s = self.slot_of(owner);
        (Vec2::new(s.u * 2.0 - 1.0, -s.v), s.role, s.code)
    }

    pub fn gf_mindset(&self, i: usize) -> f32 {
        let (_, r, c) = self.gf_entry(i, true);
        mindset(r, c)
    }

    fn gf_closest(&self, team: u8, pos: Vec2, except: Option<usize>, n: usize) -> Vec<usize> {
        let mut v: Vec<(f32, usize)> = self
            .on_pitch(team)
            .into_iter()
            .filter(|&j| Some(j) != except)
            .map(|j| (self.players[j].pos.distance_squared(pos), j))
            .collect();
        v.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap().then(a.1.cmp(&b.1)));
        v.into_iter().take(n).map(|x| x.1).collect()
    }

    fn gf_has_possession(&self, i: usize) -> bool {
        self.ball.owner == Some(i)
            || (self.ball.owner.is_none() && self.ball.pos.z < 1.2 && self.players[i].pos.distance(self.ball.xy()) < 0.9)
    }

    /// Zeit zum Ball je Spieler, Ballbesitz-Werte, wer zum Ball geht (team.cpp / match.cpp)
    pub fn gf_update(&mut self, dt: f32) {
        let n = self.players.len();
        let g = &mut self.gf;
        if g.ttb.len() != n {
            g.ttb = vec![3.0; n];
            g.avg_vel = vec![0.0; n];
            g.man_mark = vec![None; n];
            g.dyn_entry = (0..n).collect();
            g.ball_hist = vec![Vec2::ZERO; HIST];
            g.side_hist = vec![0.0; HIST];
            for t in 0..2 {
                g.teams[t].fading = 1.0;
                g.teams[t].team_poss = 1.0;
            }
        }
        let b = self.ball.xy();
        let owner = self.ball.owner;
        let g = &mut self.gf;
        if owner.is_some() && owner == g.own_last {
            g.own_t += dt;
        } else {
            g.own_t = 0.0;
            g.own_last = owner;
        }
        g.ball_hist[g.hist_n % HIST] = b;
        g.hist_n += 1;
        // Durchschnittstempo der letzten ~10 s
        let k = (dt / 10.0).min(1.0);
        for i in 0..n {
            let v = self.players[i].vel.length();
            self.gf.avg_vel[i] += (v - self.gf.avg_vel[i]) * k;
        }
        // Zeit zum Ball (alle 3 Schritte reicht)
        if self.tick % 3 == 0 || self.gf.hist_n < 3 {
            for i in 0..n {
                let t = if self.players[i].on_pitch { self.intercept_time(i).0 } else { 99.0 };
                self.gf.ttb[i] = if self.ball.owner == Some(i) { 0.0 } else { t };
            }
        }
        let in_play = matches!(self.phase, Phase::Play);
        let retainer = if self.ball.held { self.ball.last_touch } else { None };
        for t in 0..2u8 {
            let mates = self.on_pitch(t);
            let ttb = mates.iter().map(|&j| self.gf.ttb[j]).fold(99.0, f32::min);
            self.gf.teams[t as usize].ttb = ttb;
        }
        for t in 0..2u8 {
            let me = self.gf.teams[t as usize].ttb;
            let opp = self.gf.teams[1 - t as usize].ttb;
            let tp = (opp + 1.5) / (me + 1.5);
            let gt = &mut self.gf.teams[t as usize];
            gt.team_poss = tp;
            // je 10 ms: 0,5 % Richtung Ziel, höchstens 0,005 – hier auf dt umgerechnet
            let steps = dt / 0.01;
            let target = tp.clamp(0.5, 1.5);
            let a = 1.0 - 0.995f32.powf(steps);
            let want = gt.fading + (target - gt.fading) * a;
            gt.fading += (want - gt.fading).clamp(-0.005 * steps, 0.005 * steps);
        }
        // Besitz eindeutig (Ball gehalten, Standard): sofort
        let best_team = if let Some(r) = retainer {
            Some(self.players[r].team)
        } else if let Some(o) = self.ball.owner {
            Some(self.players[o].team)
        } else {
            let (a, b) = (self.gf.teams[0].ttb, self.gf.teams[1].ttb);
            if (a - b).abs() < 0.01 {
                None
            } else if a < b {
                Some(0)
            } else {
                Some(1)
            }
        };
        self.gf.best_team = best_team;
        if !in_play || retainer.is_some() {
            for t in 0..2u8 {
                let gt = &mut self.gf.teams[t as usize];
                let v = if best_team == Some(t) { 1.5 } else { 0.5 };
                gt.fading = v;
                gt.team_poss = v;
            }
        }
        // bester Spieler je Team mit Hysterese (Team::UpdatePossessionStats … timeRating < 0,8)
        for t in 0..2u8 {
            let mates = self.on_pitch(t);
            if mates.is_empty() {
                continue;
            }
            let best = *mates
                .iter()
                .min_by(|&&a, &&b| self.gf.ttb[a].partial_cmp(&self.gf.ttb[b]).unwrap().then(a.cmp(&b)))
                .unwrap();
            let cur = self.gf.teams[t as usize].designated.filter(|c| mates.contains(c));
            let opp_t = self.gf.teams[1 - t as usize].ttb;
            let new = match cur {
                None => best,
                Some(c) if c == best => c,
                Some(c) => {
                    let ct = self.gf.ttb[c];
                    let bt = self.gf.ttb[best];
                    let mut rating = (bt + 0.5) / (ct + 0.5);
                    if self.gf_has_possession(best) {
                        rating *= 0.5;
                    }
                    if self.gf_has_possession(c) {
                        rating /= 0.5;
                    }
                    if ct < opp_t - 0.1 {
                        rating += 0.2;
                        rating *= 1.2;
                    }
                    if rating < 0.8 {
                        best
                    } else {
                        c
                    }
                }
            };
            self.gf.teams[t as usize].designated = Some(new);
        }
        // wer insgesamt zum Ball geht
        self.gf.designated = if let Some(r) = retainer {
            Some(r)
        } else if let Some(o) = self.ball.owner {
            Some(o)
        } else if let Some(bt) = best_team {
            let cand = self.gf.teams[bt as usize].designated;
            match (self.gf.designated.filter(|&d| self.players[d].on_pitch), cand) {
                (Some(d), Some(c)) if d != c => {
                    let r = (self.gf.ttb[c] + 0.01) / (self.gf.ttb[d] + 0.01);
                    if r < 0.85 {
                        Some(c)
                    } else {
                        Some(d)
                    }
                }
                (None, c) => c,
                (d, _) => d,
            }
        } else {
            self.gf.designated.and_then(|d| self.gf.teams[self.players[d].team as usize].designated)
        };
        // Ballbesitz-Seite (Mittel über 6 s)
        if in_play && best_team.is_some() {
            let mut sv = 0.0;
            for t in 0..2u8 {
                sv += (self.gf.teams[t as usize].fading - 0.5) * self.gf_side(t);
            }
            let g = &mut self.gf;
            g.side_hist[g.side_n % HIST] = sv;
            g.side_n += 1;
        }
        if in_play {
            for t in 0..2u8 {
                self.gf_team_process(t);
            }
            // Rollen tauschen / Manndeckung: alle 0,5 s
            if self.tick % 30 == 0 {
                for t in 0..2u8 {
                    self.gf_dynamic_roles(t);
                    self.gf_man_marking(t);
                }
            }
        }
    }

    /// AI_GetOffsideLine: Abseitslinie, die die Spieler von `team` bilden (vorletzter Mann, Ball)
    pub fn gf_offside_line(&self, team: u8, future: f32) -> f32 {
        let side = self.gf_side(team);
        let xs: Vec<f32> = self
            .on_pitch(team)
            .iter()
            .map(|&j| self.players[j].pos.x + self.players[j].vel.x * future)
            .collect();
        if xs.is_empty() {
            return 0.0;
        }
        let deepest = xs.iter().enumerate().max_by(|a, b| (a.1 * side).partial_cmp(&(b.1 * side)).unwrap()).map(|x| x.0).unwrap();
        let mut line = 0.0f32;
        for (k, &x) in xs.iter().enumerate() {
            if k != deepest && x * side > line * side {
                line = x;
            }
        }
        let bx = self.ball.xy().x;
        if bx * side > line * side {
            line = bx;
        }
        if line * side < 0.0 {
            line = 0.0;
        }
        line.clamp(-HALF_L, HALF_L)
    }

    /// TeamAIController::Process – Abseitsfalle, Gefährlichkeit, Läufe in die Tiefe, Unterstützung
    fn gf_team_process(&mut self, team: u8) {
        let side = self.gf_side(team);
        let opp_team = 1 - team;
        let offensiveness = 0.5 + (self.teams[team as usize].tactics.mentality - 0.5) * 0.6;
        let start = 30.0 + 20.0 * offensiveness;
        let force = 6.0;
        let mut deepest = (HALF_L - start) * side;
        let mut abx = self.ball.xy().x * side;
        let off_x = 20.0 + 10.0 * (1.0 - offensiveness);
        let bias = norm_clamp(abx, HALF_L - start - off_x, HALF_L - force);
        abx += off_x * (1.0 - bias);
        let abx = abx * side;
        if abx * side > deepest * side {
            deepest = abx;
        }
        let fut = self.gf_ball_pred(0.7).x;
        if fut * side > deepest * side {
            deepest = fut;
        }
        if let Some(o) = self.gf.teams[opp_team as usize].designated {
            let op = &self.players[o];
            let caution = 4.0 * side;
            if (op.pos.x + op.vel.x * 0.15 + caution) * side > deepest * side {
                deepest = op.pos.x + op.vel.x * 0.1 + caution;
            }
        }
        let line = self.gf_offside_line(team, 0.0);
        let slack = 4.0;
        if line * side - slack > deepest * side {
            deepest = line - slack * side;
        }
        // gefährlichste Gegner
        let danger_pos = Vec2::new((HALF_L - 2.0) * side, 0.0) * 0.8 + self.gf_ball_pred(0.1) * 0.2;
        let opp_des = self.gf.teams[opp_team as usize].designated;
        let mut info: Vec<(f32, usize)> = self
            .on_pitch(opp_team)
            .into_iter()
            .map(|j| {
                let mut d = 1.0 - norm_clamp(self.players[j].pos.distance(danger_pos), 0.0, HALF_L * 2.0);
                d *= 0.95;
                if Some(j) == opp_des {
                    d += 0.05;
                }
                (d, j)
            })
            .collect();
        info.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap().then(a.1.cmp(&b.1)));
        let now = self.gf_time();
        // Lauf in die Tiefe (alle 0,5 s prüfen)
        let mut run = None;
        if self.tick % 30 == 0 && self.gf.teams[team as usize].run_until <= now && self.gf.best_team == Some(team) {
            if let Some(pp) = self.gf.teams[team as usize].designated {
                let focus = self.players[pp].pos + Vec2::new(-side * 26.0, 0.0);
                if let Some(&r) = self.gf_closest(team, focus, Some(pp), 1).first() {
                    if !self.players[r].is_gk && self.players[r].human.is_none() {
                        let dist = self.players[r].pos.distance(self.players[pp].pos);
                        let dist_r = (1.0 - norm_clamp(dist, 0.0, 40.0)).powf(0.5);
                        let spot = self.players[r].pos * Vec2::new(1.0, 0.8) + Vec2::new(side * 10.0, 0.0);
                        let mut dens = 1.0;
                        for o in self.gf_closest(opp_team, spot, None, 4) {
                            let od = self.players[o].pos.distance(spot);
                            dens -= curve(1.0 - norm_clamp(od, 0.0, 15.0), 1.0).powf(0.5) * 0.3;
                        }
                        if dist_r * dens >= 0.5 && self.players[r].sprint_energy > 0.4 {
                            run = Some(r);
                        }
                    }
                }
            }
        }
        let fwd_support = if self.tick % 90 == 0 {
            self.gf.teams[team as usize].designated.and_then(|pp| {
                let pos = self.players[pp].pos + Vec2::new(-side * 1.5, 0.0);
                self.gf_closest(team, pos, Some(pp), 1).first().copied()
            })
        } else {
            self.gf.teams[team as usize].fwd_support
        };
        let gt = &mut self.gf.teams[team as usize];
        gt.offside_trap_x = deepest;
        gt.danger = info.into_iter().map(|x| x.1).collect();
        if let Some(r) = run {
            gt.run_player = Some(r);
            // ApplyAttackingRun: 3 s
            gt.run_until = now + 3.0;
        }
        gt.fwd_support = fwd_support;
    }

    /// TeamAIController::GetAdaptedFormationPosition
    pub fn gf_formation_pos(&self, i: usize, dynamic: bool) -> Vec2 {
        let team = self.players[i].team;
        let side = self.gf_side(team);
        let (entry, role, code) = self.gf_entry(i, dynamic);
        let lt = self.gf_tactics(team);
        let ment = mindset(role, code);
        let focal = self.gf.designated.map(|d| self.players[d].pos).unwrap_or(self.ball.xy());
        let urgency = 1.0 - norm_clamp(focal.distance(self.players[i].pos), 2.0, 30.0);
        let ball_x = self.gf_ball_avg(3.5 * (1.0 - urgency * 0.7)).x;
        let ball_y = self.gf_ball_avg(4.0 * (1.0 - urgency * 0.5)).y;

        let off_depth = mixup(lt.off_depth, "offense_depth", role, code);
        let def_depth = mixup(lt.def_depth, "defense_depth", role, code);
        let off_width = mixup(lt.off_width, "offense_width", role, code);
        let def_width = mixup(lt.def_width, "defense_width", role, code);
        let off_own = mixup(lt.off_ownhalf, "offense_ownhalf", role, code);
        let def_own = mixup(lt.def_ownhalf, "defense_ownhalf", role, code);
        let offensiveness = 0.5 + (self.teams[team as usize].tactics.mentality - 0.5) * 0.6;
        let off_side_str = (lt.off_side_str + (-0.5 + ment) * 0.2 - 0.3 + offensiveness * 0.3).clamp(0.0, 1.0);
        let def_side_str = (lt.def_side_str + (0.5 - ment) * 0.2 - 0.3 + (1.0 - offensiveness) * 0.3).clamp(0.0, 1.0);

        let fading = self.gf.teams[team as usize].fading;
        let amount_bias = norm_clamp(fading - 0.5, 0.3, 0.7);
        let ball_bias = norm_clamp((ball_x / HALF_L) * -side, -0.7, 0.7);
        let bbb = (1.0 - (amount_bias * 2.0 - 1.0).abs()) * 0.6;
        let mut pb = amount_bias * (1.0 - bbb) + ball_bias * bbb;
        pb = (pb + (offensiveness - 0.5) * 0.3).clamp(0.0, 1.0);

        let avg3 = self.gf_ball_avg(3.0);
        let avg2 = self.gf_ball_avg(2.0);
        let focal = avg3 * pb + (avg2 * 0.5 + focal * 0.5) * (1.0 - pb);

        let depth = 0.45;
        let width = 0.95;
        let a_depth = depth * (off_depth * pb + def_depth * (1.0 - pb));
        let a_width = width * (off_width * pb + def_width * (1.0 - pb));
        let offset_x = HALF_L * side * ((off_own * 2.0 - 1.0) * pb + (def_own * 2.0 - 1.0) * (1.0 - pb));
        let side_str = off_side_str * pb + def_side_str * (1.0 - pb);
        let side_focus = pb * 2.0 - 1.0;
        let side_x = 0.2 * side_focus * -side * HALF_L + 0.8 * -self.gf_avg_poss_side() * HALF_L;
        let mut center_x = (ball_x * (1.0 - side_str) + side_x * side_str + offset_x).clamp(-HALF_L, HALF_L);
        let mut center_y = ball_y.clamp(-HALF_W, HALF_W);
        center_x *= (1.0 - a_depth) * 0.95 + 0.05;
        center_y *= (1.0 - a_width) * 0.9 + 0.1;
        let mut back = center_x - a_depth * HALF_L * -side;
        let front = center_x + a_depth * HALF_L * -side;
        let low = center_y - a_width * HALF_W;
        let high = center_y + a_width * HALF_W;
        let trap = self.gf.teams[team as usize].offside_trap_x;
        if back * side > trap * side {
            back = trap.clamp(-HALF_L, HALF_L);
        }
        let y_focus = ball_y;
        let y_str = 0.5 * pb + 0.2 * (1.0 - pb);
        let def_pos = Vec2::new(
            (focal.x + side * 2.0).clamp(-HALF_L, (back * side).max(-HALF_L)),
            focal.y * 0.9,
        );
        // clamp mit Seite: im Original clamp(x, -pitchHalfW, backXBound*side)
        let micro = Vec2::new((focal.x - side).clamp(-HALF_L, HALF_L), focal.y * 0.9) * pb + def_pos * (1.0 - pb);
        let mut micro_str = lt.off_micro * pb + lt.def_micro * (1.0 - pb);
        let msb = norm_clamp((ball_x / HALF_L) * -side, -0.7, 0.7) * 0.7 + 0.3;
        let auto_micro = msb.powf(0.8) * pb + (1.0 - msb).powf(0.6) * (1.0 - pb);
        micro_str *= 0.2 + 0.8 * auto_micro;
        let manual_mid = lt.off_mid * pb + lt.def_mid * (1.0 - pb);
        let auto_mid = norm_clamp((ball_x / HALF_L) * -side, -0.8, 0.8);
        let mid_focus = manual_mid * 0.7 + auto_mid * 0.3;
        let mid_str = lt.off_mid_str * pb + lt.def_mid_str * (1.0 - pb);

        // AI_GetAdaptedFormationPosition
        let mut pos = entry;
        if mid_str > 0.0 {
            let f = mid_focus * 2.0 - 1.0;
            let mut sb = (1.0 - (pos.x * 1.2).abs()).clamp(0.0, 1.0);
            sb = curve(sb, 1.0) * mid_str;
            pos.x = pos.x * (1.0 - sb) + f * sb;
        }
        pos.x = back + (pos.x * 0.5 + 0.5) * (front - back);
        pos.y = low + (pos.y * -side * 0.5 + 0.5) * (high - low);
        let pure = pos;
        if y_str > 0.0 {
            let d = ((y_focus - pos.y).abs() / (high - low).abs().max(0.01)).clamp(0.0, 1.0);
            let mut b = 1.0 - d;
            b *= 0.2 + 0.8 * y_focus.abs() / HALF_W;
            b *= y_str;
            pos.y = pos.y * (1.0 - b) + y_focus * b;
        }
        if micro_str > 0.0 {
            let dist = ((micro - pure) * Vec2::new(1.0, 0.8)).length() / 50.0;
            if dist < 1.0 {
                let mut mb = 1.0 - dist;
                mb = curve(mb, 0.3);
                mb += (1.0 - norm_clamp((dist - 0.15).abs(), 0.0, 0.25)) * 0.1;
                mb = mb.clamp(0.0, 1.0) * micro_str;
                let mp = Vec2::new(micro.x, micro.y * 0.6 + pos.y * 0.4);
                pos = pos * (1.0 - mb) + mp * mb;
            }
        }
        Vec2::new(pos.x.clamp(-HALF_L, HALF_L), pos.y.clamp(-HALF_W, HALF_W))
    }

    /// CalculateDynamicRoles: wer füllt welchen Formationsplatz (Positionstausch)
    fn gf_dynamic_roles(&mut self, team: u8) {
        let players: Vec<usize> = self.on_pitch(team).into_iter().filter(|&j| !self.players[j].is_gk).collect();
        let n = players.len();
        if n == 0 {
            return;
        }
        let forms: Vec<Vec2> = players.iter().map(|&j| self.gf_formation_pos(j, false)).collect();
        let dist: Vec<Vec<f32>> = players
            .iter()
            .map(|&x| {
                let p = self.players[x].pos + self.players[x].vel * 0.5;
                forms.iter().map(|f| p.distance(*f)).collect()
            })
            .collect();
        // kleinste Schwelle, bei der jeder einen Platz unter ihr bekommt, dann Summe minimieren
        let mut all: Vec<i64> = dist.iter().flatten().map(|d| (d * 10.0).round() as i64).collect();
        all.sort();
        all.dedup();
        let mut chosen: Option<Vec<usize>> = None;
        let last = *all.last().unwrap();
        for thr in all.iter().copied().skip(n.saturating_sub(1)).step_by(5).chain(std::iter::once(last)) {
            let cost: Vec<Vec<i64>> = dist
                .iter()
                .map(|row| row.iter().map(|d| {
                    let c = (d * 10.0).round() as i64;
                    if c > thr { 50000 } else { c }
                }).collect())
                .collect();
            let a = hungarian(&cost);
            let total: i64 = a.iter().enumerate().map(|(r, &c)| cost[r][c]).sum();
            if total < 50000 {
                chosen = Some(a);
                break;
            }
        }
        if let Some(a) = chosen {
            for (r, &c) in a.iter().enumerate() {
                self.gf.dyn_entry[players[r]] = players[c];
            }
        }
    }

    /// CalculateMarkingQuality
    fn gf_marking_quality(&self, i: usize, o: usize) -> f32 {
        let team = self.players[i].team;
        let side = self.gf_side(team);
        let op = self.players[o].pos + self.players[o].vel * 0.1;
        let pp = self.players[i].pos + self.players[i].vel * 0.1;
        let goal = Vec2::new(HALF_L * side, 0.0);
        let to_goal = goal - pp;
        let len = to_goal.length().clamp(4.0, 14.0);
        let tg = to_goal.normalize_or(Vec2::new(side, 0.0));
        let safety = -tg * 0.5;
        let v0 = pp + safety + rotate(tg, -0.5 * std::f32::consts::PI) * len;
        let v1 = pp + safety + rotate(tg, 0.5 * std::f32::consts::PI) * len;
        let (d, u) = point_line_u(op, v0, v1);
        // „richtige Seite“: Gegner weiter vom eigenen Tor weg als die Linie
        let right_side = (op - (pp + safety)).dot(tg) < 0.0;
        let mut ad = d;
        if right_side {
            ad = (d - 2.0).abs();
        }
        let f1 = norm_clamp(ad, 0.0, 60.0).powf(0.5);
        let f2 = (u * 2.0 - 1.0).abs().clamp(0.0, 1.0).powf(0.5);
        let mut r = (1.0 - f1 * 0.5 - f2 * 0.5).clamp(0.0, 1.0);
        if !right_side {
            r *= 0.6;
        }
        let od = 1.0 - norm_clamp(pp.distance(op), 0.0, HALF_L * 2.0);
        r * 0.8 + od * 0.2
    }

    /// CalculateManMarking: die drei gefährlichsten Gegner bekommen je einen Bewacher
    fn gf_man_marking(&mut self, team: u8) {
        let mut players: Vec<usize> = self.on_pitch(team).into_iter().filter(|&j| !self.players[j].is_gk).collect();
        for &j in &players {
            self.gf.man_mark[j] = None;
        }
        let danger = self.gf.teams[team as usize].danger.clone();
        for &o in danger.iter().take(3) {
            let best = players
                .iter()
                .enumerate()
                .map(|(k, &j)| (self.gf_marking_quality(j, o), k))
                .max_by(|a, b| a.0.partial_cmp(&b.0).unwrap().then(b.1.cmp(&a.1)));
            if let Some((_, k)) = best {
                let j = players.remove(k);
                self.gf.man_mark[j] = Some(o);
            }
            if players.is_empty() {
                break;
            }
        }
    }

    /// ApplyOffsideTrap (weiche Variante)
    pub fn gf_apply_offside_trap(&self, team: u8, pos: &mut Vec2) {
        let side = self.gf_side(team);
        let half = 2.0;
        let abs_x = pos.x * side;
        let trap = self.gf.teams[team as usize].offside_trap_x * side;
        if abs_x > trap - half {
            let front = trap - half;
            let f = ((abs_x - front) / (half * 2.0)).clamp(0.0, 1.0);
            pos.x = (front + half * f) * side;
        }
    }

    /// GetSupportPosition_ForceField: anbieten, Räume öffnen, Passwege frei halten
    pub fn gf_support_pos(&self, i: usize, base: Vec2, make_run: bool) -> Vec2 {
        let team = self.players[i].team;
        let side = self.gf_side(team);
        let Some(dp) = self.gf.teams[team as usize].designated else { return base };
        let cur = self.players[i].pos + self.players[i].vel * 0.1;
        let main = self.players[dp].pos + self.players[dp].vel * 0.1;
        let (_, role, code) = self.gf_entry(i, true);
        let ment = mindset(role, code);
        let mut opp_w = 0.3;
        opp_w *= match role {
            Role::Def | Role::Wb => 2.2,
            Role::Dm => 2.0,
            Role::Mid | Role::Wing => 1.6,
            Role::Am => 1.2,
            _ => 1.0,
        };
        let mate_w = 0.4;
        let ball_w = 1.0;
        let flock_w = 0.45;
        let web = 0.75;
        let offside_x = self.gf_offside_line(1 - team, 0.24);
        let fading = self.gf.teams[team as usize].fading;
        let mut field = vec![];
        {
            let mut origin = base;
            if self.gf.teams[team as usize].fwd_support == Some(i) {
                origin.x += -side * (0.3 + 0.7 * ment) * 12.0;
            } else {
                let lane_y = -main.y.signum() * 8.0;
                let amount = 22.0 * curve(1.0 - norm_clamp((lane_y - cur.y).abs(), 0.0, 30.0), 1.0);
                origin.x += -side * ment.powf(1.5) * amount;
            }
            let mut s = Spot::attract(origin, 0.7);
            s.power *= 0.3 + 0.7 * norm_clamp(origin.distance(cur), 0.0, 20.0);
            field.push(s);
        }
        if make_run {
            field.push(Spot::attract(Vec2::new(-side * HALF_L, cur.y * 0.5), 2.0));
        }
        let near_o = self.gf_closest(1 - team, main * 0.3 + cur * 0.7, None, 3);
        for o in near_o {
            let op = self.players[o].pos + self.players[o].vel * 0.1;
            let origin = op + (op - main).normalize_or_zero() * 2.0;
            let (mut pw, mut sc) = (opp_w, 5.0);
            if make_run {
                sc = 2.0;
                pw *= 0.5;
            }
            field.push(Spot::var(origin, true, pw, sc, 0.7));
        }
        if fading >= 1.02 {
            for m in self.gf_closest(team, cur, None, 6) {
                if m != i {
                    let mp = self.players[m].pos + self.players[m].vel * 0.1;
                    field.push(Spot::var(mp, true, mate_w, 14.0 * web, 1.0));
                }
            }
        }
        if i != dp && fading >= 1.06 {
            for t in [0.2, 0.35, 0.5, 0.65] {
                field.push(Spot::var(self.gf_ball_pred(t), true, ball_w, 2.0, 0.5));
            }
        }
        if i != dp {
            field.push(Spot::var(main, false, flock_w, 28.0 * web, 1.0));
            field.push(Spot::var(main, true, flock_w, 16.0 * web, 1.0));
        }
        let mut p = cur + force_field(&field, cur, 7.0);
        // nie ins Abseits laufen
        let margin = 0.08;
        if p.x * -side > offside_x * -side - margin {
            p.x = offside_x - margin * -side;
        }
        Vec2::new(p.x.clamp(-HALF_L, HALF_L), p.y.clamp(-HALF_W, HALF_W))
    }

    /// AddDefensiveComponent: zwischen Gegner und Schusspunkt bleiben (Manndeckung)
    pub fn gf_defensive_component(&self, i: usize, pos: &mut Vec2, bias: f32, forced: Option<usize>) {
        let team = self.players[i].team;
        let Some(o) = forced.or(self.gf.man_mark.get(i).copied().flatten()) else { return };
        if self.players[i].is_gk {
            return;
        }
        let side = self.gf_side(team);
        let op = self.players[o].pos + self.players[o].vel * 0.5;
        let shoot = if Some(o) == self.gf.designated { 24.0 } else { 8.0 };
        let goal = Vec2::new(HALF_L * side, 0.0);
        let to_goal_d = goal.distance(op);
        let mut thr_d = (to_goal_d - shoot).clamp(0.4, HALF_L);
        let mut sp = op + (goal - op).normalize_or_zero() * thr_d;
        let trap = self.gf.teams[team as usize].offside_trap_x;
        if sp.x * side > trap * side {
            // Schnittpunkt Gegner→Tor mit der Abseitslinie
            let dx = goal.x - op.x;
            if dx.abs() > 0.01 {
                let t = ((trap - op.x) / dx).clamp(0.0, 1.0);
                sp = op + (goal - op) * t;
                thr_d = sp.distance(op);
            }
        }
        let mut defend = *pos;
        let me_to = sp - *pos;
        let me_d = me_to.length();
        let slack = me_d - (thr_d - 4.0);
        if slack > 0.0 {
            defend = *pos + me_to.normalize_or_zero() * slack.clamp(0.0, me_d);
        }
        let actual = self.players[i].pos + self.players[i].vel * 0.14;
        let a_slack = sp.distance(actual) - thr_d;
        if a_slack > 0.0 {
            defend += (goal - defend).normalize_or_zero() * a_slack * 0.7;
        }
        *pos = *pos * (1.0 - bias) + defend * bias;
    }

    /// GetDefendPosition: Abfangpunkt auf der Linie Gegner–Tor
    pub fn gf_defend_position(&self, i: usize, o: usize, extra: f32) -> Vec2 {
        let team = self.players[i].team;
        let side = self.gf_side(team);
        let goal = Vec2::new(HALF_L * side, 0.0);
        let op = self.players[o].pos;
        let me = self.players[i].pos;
        let mid = (me + op) * 0.5;
        let perp = rotate(me - mid, 0.5 * std::f32::consts::PI);
        // Schnitt der Mittelsenkrechten (mid + s·perp) mit op + u·(goal-op)
        let d1 = goal - op;
        let cross = d1.x * perp.y - d1.y * perp.x;
        let mut u = if cross.abs() < 1e-5 {
            0.0
        } else {
            let w = mid - op;
            (w.x * perp.y - w.y * perp.x) / cross
        };
        u = u.clamp(0.0, 1.0);
        let n = d1.normalize_or_zero();
        op + d1 * u + n * SPRINT_V * 0.1 + self.players[o].vel * 0.14 + n * extra
    }

    /// GetLazyVelocity: weit weg vom Geschehen und je nach Rolle nicht voll laufen; kurzfristig
    /// außer Atem nach vielen Sprints
    pub fn gf_lazy_velocity(&self, i: usize, v: f32) -> f32 {
        let team = self.players[i].team;
        let p = &self.players[i];
        let mut a = v;
        if a > SPRINT_V {
            a = SPRINT_V + (a - SPRINT_V) * 0.1;
        }
        let fat_inv = p.stamina.clamp(0.0, 1.0);
        let start = 20.0 * (fat_inv * 0.8 + 0.2);
        let end = 65.0 * (fat_inv * 0.5 + 0.5);
        let opp = self.gf.teams[1 - team as usize].designated.map(|o| self.players[o].pos).unwrap_or(self.ball.xy());
        let action_d = p.pos.distance(opp);
        let tp = (self.gf.teams[team as usize].fading - 0.5).clamp(0.0, 1.0);
        let ment = self.gf_mindset(i);
        let by_role = ment + tp * (1.0 - ment * 2.0);
        let by_pos = norm_clamp(action_d, start, end);
        let lazy = by_pos * (0.5 + by_role * 0.5);
        let mut r = a * (1.0 - lazy);
        if v >= DRIBBLE_V && r < DRIBBLE_V {
            r = DRIBBLE_V;
        }
        let mut breath = 1.0 - norm_clamp(self.gf.avg_vel.get(i).copied().unwrap_or(0.0), IDLE_V, SPRINT_V);
        let work = 0.5 + (p.sk.stamina - 0.5) * 0.6;
        breath = breath.powf(0.8 - work * 0.2);
        breath = (breath * 1.2).clamp(0.0, 1.0);
        breath = breath * lazy + (1.0 - lazy);
        r.min(SPRINT_V * breath)
    }

    /// Feldspieler ohne Ball: Strategie (Abwehr/Mittelfeld/Angriff) wie default_def/mid/off
    pub fn gf_strategy(&self, i: usize) -> (Vec2, f32) {
        let team = self.players[i].team;
        let (_, role, code) = self.gf_entry(i, false);
        let ment = mindset(role, code);
        // 0 = Abwehr, 1 = Mittelfeld, 2 = Sturm
        let kind = match role {
            Role::Def | Role::Wb => 0,
            Role::Fwd => 2,
            _ => 1,
        };
        let st = self.gf_formation_pos(i, false);
        let dy = self.gf_formation_pos(i, true);
        let des = self.gf.designated.map(|d| self.players[d].pos).unwrap_or(self.ball.xy());
        let action = norm_clamp(self.players[i].pos.distance(des), 15.0, 20.0);
        let k = [1.0, 0.9, 0.8][kind];
        let spb = curve(k * action, 1.0);
        let mut pos = st * spb + dy * (1.0 - spb);
        let fading = self.gf.teams[team as usize].fading;
        let (lo, hi, run_thr): (f32, f32, f32) = [(0.2, 0.9, 2.0), (0.1, 0.7, 0.9), (0.1, 0.6, 0.7)][kind];
        let attack = norm_clamp(fading - 0.5, lo, hi);
        // Läufe: im Original nur ab attackBias > 0,9/0,7 – bei normalisiertem Wert also bei sicherem Besitz
        let gt = &self.gf.teams[team as usize];
        let make_run = kind > 0 && attack >= run_thr.min(0.99) && gt.run_player == Some(i) && gt.run_until > self.gf_time();
        let sup = self.gf_support_pos(i, pos, make_run);
        pos = pos * (1.0 - attack) + sup * attack;
        let dyn_ment = self.gf_mindset(i);
        let off = [1.9, 1.5, 1.3][kind];
        let bias = (off - dyn_ment - fading).clamp(0.0, 1.0).powf(0.7);
        self.gf_defensive_component(i, &mut pos, bias, None);
        if kind < 2 {
            self.gf_apply_offside_trap(team, &mut pos);
        }
        let _ = ment;
        let d = pos.distance(self.players[i].pos);
        let v = self.gf_lazy_velocity(i, d * DIST_TO_VEL).clamp(0.0, SPRINT_V);
        (pos, v)
    }

    /// Jagen (elizacontroller): gehört der Spieler zu den zwei Nächsten am ballführenden Gegner
    /// und ist der nah genug (Schwelle je nach Rolle, Ermüdung, Schwierigkeit)?
    pub fn gf_is_hunter(&self, i: usize) -> bool {
        let team = self.players[i].team;
        if self.gf.best_team == Some(team) || self.players[i].is_gk {
            return false;
        }
        let Some(o) = self.gf.teams[1 - team as usize].designated else { return false };
        // Manndecker jagen nicht – außer der ballführende Gegner ist sein Mann
        if self.gf.man_mark[i].is_some() && self.gf.man_mark[i] != Some(o) {
            return false;
        }
        let p = &self.players[i];
        let op = &self.players[o];
        let ment = self.gf_mindset(i);
        let mut thr = 10.0 + (1.0 - ment) * 10.0;
        let fat_inv = p.stamina.clamp(0.0, 1.0);
        thr *= 0.5 * fat_inv + 0.5 * (1.0 - norm_clamp(self.gf.avg_vel[i], IDLE_V, SPRINT_V));
        thr *= 0.3 + self.difficulty_for(team) * 0.7;
        let d = (op.pos + op.vel * 0.12).distance(p.pos + p.vel * 0.04);
        d < thr && self.gf_closest(team, op.pos + op.vel * 0.1, None, 2).contains(&i)
    }

    /// Abfangpunkt eines Jägers, wenn er sich bewegen muss (NeedDefendingMovement)
    pub fn gf_hunter_target(&self, i: usize) -> Option<Vec2> {
        let team = self.players[i].team;
        if !self.gf_is_hunter(i) {
            return None;
        }
        let o = self.gf.teams[1 - team as usize].designated?;
        let p = &self.players[i];
        let def = self.gf_defend_position(i, o, 0.0);
        // NeedDefendingMovement: nur wenn nötig (Ziel zu weit seitlich im Verhältnis zur Tiefe)
        let side = self.gf_side(team);
        let deep = ((def.x - p.pos.x) * -side).max(0.0) - 0.5;
        let wide = (def.y - p.pos.y).abs();
        if wide > deep * 0.8 {
            Some(def)
        } else {
            None
        }
    }

    /// AI_CalculateFreeSpace
    fn gf_free_space(&self, team: u8, focus: Vec2, safe: f32, t: f32) -> f32 {
        let mut s = 0.0;
        for o in self.on_pitch(1 - team) {
            if self.players[o].is_gk {
                continue;
            }
            let mut op = self.players[o].pos + self.players[o].vel * 0.2;
            let mut mv = (focus - op).normalize_or_zero() * SPRINT_V * (t - 0.2).max(0.0);
            if mv.length() > (focus - op).length() {
                mv = focus - op;
            }
            op += mv;
            s += 1.0 - op.distance(focus).clamp(0.0, safe) / safe;
        }
        1.0 - norm_clamp(s, 0.0, 2.5)
    }

    /// _CalculateTacticalSituation → (Vorwärts-Raum, Raum, Tornähe)
    fn gf_tactical(&self, i: usize) -> (f32, f32, f32) {
        let team = self.players[i].team;
        let side = self.gf_side(team);
        let p = &self.players[i];
        let fwd = self.gf_free_space(team, p.pos + Vec2::new(-side, 0.0) * SPRINT_V * 0.5, 5.0, 0.5);
        let space = self.gf_free_space(team, p.pos + p.vel * 0.1, 5.0, 0.1);
        let fr = (1.0 - (Vec2::new(HALF_L * -side, 0.0) - p.pos).length() / (HALF_L * 2.0)).clamp(0.0, 1.0).powf(1.5);
        (fwd, space, fr)
    }

    pub fn gf_tactical_pub(&self, i: usize) -> (f32, f32, f32) {
        self.gf_tactical(i)
    }

    /// _GetPassingOdds(target)
    fn gf_odds_to(&self, i: usize, target: Vec2, high: bool, ball_mult: f32) -> f32 {
        let team = self.players[i].team;
        let origin = self.players[i].pos + self.players[i].vel * 0.12;
        let mut danger = 0.0;
        for o in self.on_pitch(1 - team) {
            let op = self.players[o].pos + self.players[o].vel * 0.2;
            let ab = target - origin;
            let len2 = ab.length_squared().max(1e-4);
            let u = (op - origin).dot(ab) / len2;
            if u >= 0.0 && u <= 1.2 {
                if !high || u < 0.2 || u > 0.65 {
                    let cu = u.clamp(0.0, 1.0);
                    let inter = origin + ab * cu;
                    let od = op.distance(origin + ab * u);
                    let opp_t = (od + 1.0) / SPRINT_V;
                    let pen = if high && u > 0.5 { 2.5 } else { 0.0 };
                    let mut ball_t = 0.7 + (inter - origin).length() * u * 0.03 + pen;
                    ball_t /= ball_mult;
                    danger += (ball_t - opp_t + 0.5).clamp(0.0, 1.0);
                }
            }
        }
        if high {
            danger += 0.4;
        }
        1.0 - norm_clamp(danger, 0.0, 1.0)
    }

    /// _GetPassingOdds(player): 0 = kurz, 1 = lang (in den Lauf), 2 = hoch
    fn gf_odds_mate(&self, i: usize, j: usize, kind: u8) -> (f32, Vec2) {
        let team = self.players[i].team;
        let side = self.gf_side(team);
        let d0 = self.players[j].pos.distance(self.players[i].pos);
        if kind == 2 && d0 < 10.0 {
            return (0.0, self.players[j].pos);
        }
        let est = 0.7 + d0 * 0.03;
        let mut target = self.players[j].pos + self.players[j].vel * est.clamp(0.0, 0.5);
        if kind == 1 {
            target += Vec2::new(-side * d0 * 0.2, 0.0);
        }
        (self.gf_odds_to(i, target, kind == 2, 1.0), target)
    }

    /// AI_GetBestDribbleMovement → (Richtung, Tempo)
    pub fn gf_dribble(&self, i: usize) -> (Vec2, f32) {
        let team = self.players[i].team;
        let side = self.gf_side(team);
        let p = &self.players[i];
        let my = p.pos;
        let ment = self.gf_mindset(i);
        let dribble_off = self.teams[team as usize].tactics.mentality;
        let off_f = 0.7 + dribble_off * 0.05 + ment * 0.05;
        let near_back = (my.x.abs() / HALF_L).clamp(0.0, 1.0);
        let center_inv = (1.0 - near_back.powf(2.0)) * 0.5;
        let goal = Vec2::new(-side * HALF_L, my.y * (1.0 - 0.5) * center_inv);
        let mut field = vec![];
        for o in self.gf_closest(1 - team, my, None, 5) {
            let op = self.players[o].pos + self.players[o].vel * 0.25;
            field.push(Spot::var(op, true, 2.0, 10.0, 1.0));
        }
        let sy = if my.y >= 0.0 { 1.0 } else { -1.0 };
        let sx = if my.x >= 0.0 { 1.0 } else { -1.0 };
        field.push(Spot::var(Vec2::new(my.x, (HALF_W + 5.0) * sy), true, 4.0, 20.0, 0.7));
        field.push(Spot::var(Vec2::new((HALF_L + 5.0) * sx, my.y), true, 4.0, 20.0, 0.7));
        field.push(Spot::attract(goal, off_f));
        let mv = force_field(&field, my + p.vel * 0.25, 1.0);
        let dir = mv.normalize_or(p.facing_dir());
        let v = range_velocity((mv.length() * DIST_TO_VEL).clamp(IDLE_V, SPRINT_V));
        (dir, v)
    }

    /// GetOnTheBallCommands: Pass (taktisch besser stehender Mitspieler, sichere Passbahn),
    /// Befreiungsschlag, Schuss, sonst Dribbling. Rückgabe: true = Aktion ausgelöst.
    pub fn gf_on_the_ball(&mut self, i: usize) -> bool {
        let team = self.players[i].team;
        let side = self.gf_side(team);
        let p = self.players[i].clone();
        let ment = self.gf_mindset(i);
        let moved = norm_clamp((self.ball.vel.truncate() - p.vel).length(), 0.0, 10.0);
        let one_touch_hard = moved - p.sk.passing * moved * 0.8;
        let held_t = if self.ball.owner == Some(i) { self.gf.own_t } else { 0.0 };
        let long_poss = norm_clamp(held_t, 0.0, 5.0).powf(2.0);
        let (wfs, ws, wf) = (0.4, 0.3, 2.0 + ment * 6.0);
        let tw1 = wfs + ws + wf;
        let improve = 0.06 * (1.0 - ment);
        let w_diff = 1.0 + ment.powf(2.0) * 10.0;
        let w_pass = 1.0;
        let pass_min = 0.2 * (1.0 - ment) - long_poss * 0.1;
        let tw2 = w_diff + w_pass;
        let pass_thr = 0.1 - long_poss * 0.05;
        let (a, b, c) = self.gf_tactical(i);
        let my_rating = (a * wfs + b * ws + c * wf) / tw1;
        let offside_line = self.gf_offside_line(1 - team, 0.0);
        let mut best: Option<(f32, usize, u8, Vec2, f32)> = None;
        // KI-Fehleinschätzung je nach Schwierigkeit
        let noise_amp = (1.0 - self.difficulty_for(team)) * 0.04;
        for j in self.on_pitch(team) {
            if j == i {
                continue;
            }
            // Abseits: nicht anspielen
            if self.rules.offside && self.players[j].pos.x * -side > offside_line * -side + 0.2 && self.players[j].pos.x * -side > 0.0 {
                continue;
            }
            let (a, b, c) = self.gf_tactical(j);
            let mut r = (a * wfs + b * ws + c * wf) / tw1;
            if self.players[j].is_gk {
                r *= 0.7;
            }
            r += self.rng_peek(i, j) * noise_amp;
            if r > my_rating + improve {
                let diff = r - my_rating;
                let (os, ts) = self.gf_odds_mate(i, j, 0);
                let (ol, tl) = self.gf_odds_mate(i, j, 1);
                let (oh, th) = self.gf_odds_mate(i, j, 2);
                let (odds, kind, target) = if os >= ol && os >= oh {
                    (os, 0, ts)
                } else if ol >= oh {
                    (ol, 1, tl)
                } else {
                    (oh, 2, th)
                };
                let total = (diff * w_diff + odds * w_pass - one_touch_hard) / tw2;
                if total > best.map(|x| x.0).unwrap_or(0.0) && total > pass_thr && odds > pass_min {
                    best = Some((total, j, kind, target, odds));
                }
            }
        }
        // Panik (Abwehr nah am eigenen Tor, kein sicherer Pass, Gegner kommt)
        if ment < 0.25 && !p.is_gk {
            let panic = 1.0 - ment * 2.0;
            let close = 1.0 - norm_clamp(p.pos.distance(Vec2::new(HALF_L * side, 0.0)), 2.0, 16.0);
            let opp_t = self.gf.teams[1 - team as usize].ttb;
            let my_t = self.gf.ttb[i];
            let amount = (opp_t + 0.2) / (my_t + 0.2);
            if (best.is_none() || best.map(|b| b.4).unwrap_or(0.0) < panic * close) && amount < 0.9 + panic * close * 0.8 {
                let ys = if p.facing_dir().y >= 0.0 { 1.0 } else { -1.0 };
                let away = ((p.facing_dir() * Vec2::new(0.8, 1.0)).normalize_or_zero() + Vec2::new(-side * 0.7, ys * 0.5)).normalize_or(Vec2::new(-side, 0.0));
                let mut req = KickReq::new(KickKind::Clear, p.pos + away * 35.0);
                req.power = 0.7;
                self.act(i, req);
                return true;
            }
        }
        if let Some((_, j, kind, target, _)) = best {
            let (kk, tz) = match kind {
                0 => (KickKind::Pass, 0.0),
                1 => (KickKind::Through, 0.0),
                _ => (KickKind::Lob, if self.in_box_of(1 - team, target) { 1.7 } else { 0.8 }),
            };
            let mut req = KickReq::new(kk, target);
            req.receiver = Some(j);
            req.target_z = tz;
            self.act(i, req);
            return true;
        }
        // Schuss?
        let goal_x = HALF_L * -side;
        let goal_dist = norm_clamp(Vec2::new(goal_x, 0.0).distance(p.pos), 0.0, 32.0);
        let ideal = curve(1.0 - norm_clamp(Vec2::new((HALF_L - 7.0) * -side, 0.0).distance(p.pos), 0.0, 16.0), 1.0);
        if ideal > 0.1 {
            let gx = (HALF_L + 1.0) * -side;
            let o1 = self.gf_odds_to(i, Vec2::new(gx, -3.6), false, 3.0);
            let o2 = self.gf_odds_to(i, Vec2::new(gx, 0.0), false, 3.0);
            let o3 = self.gf_odds_to(i, Vec2::new(gx, 3.6), false, 3.0);
            let (mut odds, mut y) = (o2, 0.0);
            if o1 > odds {
                odds = o1;
                y = -3.5;
            }
            if o3 > odds {
                odds = o3;
                y = 3.5;
            }
            let odds = odds.powf(0.5);
            if odds + self.rng.range(0.0, 0.5) > 0.5 {
                let sk = p.sk.shooting;
                let ty = (y + self.rng.range(-1.0 + sk, 1.0 - sk)).clamp(-GOAL_HALF_W + 0.25, GOAL_HALF_W - 0.25);
                let mut req = KickReq::new(KickKind::Shot, Vec2::new(HALF_L * -side, ty));
                req.power = self.rng.range(0.7 * (0.6 + goal_dist * 0.4), 0.6 + goal_dist * 0.4);
                req.target_z = 0.35 + req.power * 1.3 * self.rng.range(0.4, 1.0);
                self.act(i, req);
                return true;
            }
        }
        false
    }

    /// GoalieDefaultStrategy: Winkel verkürzen (auf der Halbierenden zwischen Ball und den Pfosten),
    /// bei Gefahr herauskommen, auf den Ball auf dem Weg ins Tor einstellen
    pub fn gf_goalie(&self, i: usize) -> (Vec2, f32) {
        let team = self.players[i].team;
        let side = self.gf_side(team);
        let p = &self.players[i];
        let goal = Vec2::new(HALF_L * side, 0.0);
        let ball = self.gf_ball_pred(0.6 + self.gf.ttb[i] * 0.2);
        let mut target = Vec2::new((HALF_L - 10.0) * side, 0.0);
        let mut maxv = SPRINT_V;
        if ball.x * side > 0.0 {
            // Ball auf dem Weg ins Tor? (Bahn kreuzt die Torlinie zwischen den Pfosten)
            let panic = 1.02 + (1.0 - p.sk.gk_positioning) * 0.5;
            let b0 = self.ball.xy();
            let b1 = self.gf_ball_pred(0.8);
            let mut bound: Option<f32> = None;
            if self.gf_ball_pred(3.0).x * side > HALF_L && p.pos.distance(self.gf_ball_pred(0.25)) < 32.0 {
                let d = b1 - b0;
                if d.x.abs() > 1e-3 {
                    let t = (HALF_L * side - b0.x) / d.x;
                    let y = b0.y + d.y * t;
                    if y.abs() <= 3.7 * panic {
                        bound = Some(y);
                    }
                }
            }
            if let Some(by) = bound {
                // auf die Ballbahn
                let a = self.gf_ball_pred(0.01);
                let mut over = Vec2::new(HALF_L * side, by);
                over += (a - over).normalize_or_zero() * 0.4;
                let ab = over - a;
                let u = ((p.pos + p.vel * 0.05 - a).dot(ab) / ab.length_squared().max(1e-4)).clamp(0.0, 1.0);
                target = a + ab * u;
                target.x = target.x.clamp(-HALF_L + 0.2, HALF_L - 0.2);
            } else {
                let post1 = Vec2::new(HALF_L * side, 3.7) - ball;
                let post2 = Vec2::new(HALF_L * side, -3.7) - ball;
                let ang = wrap_angle(angle_of(post1) - angle_of(post2));
                let middle = rotate(post2, ang * 0.5).normalize_or(Vec2::new(side, 0.0));
                // Schnitt mit Linie x = (HALF_L - 0,7)·side
                let bx = (HALF_L - 0.7) * side;
                let t = if middle.x.abs() > 1e-4 { (bx - ball.x) / middle.x } else { 0.0 };
                let mut v1 = ball + middle * t;
                v1.y = v1.y.clamp(-3.7, 3.7);
                let mut v0 = ball;
                let fading = self.gf.teams[team as usize].fading;
                let mut away_bias = 0.3 * norm_clamp(fading, 1.0, 1.5);
                if fading < 1.0 {
                    if let Some(o) = self.gf.teams[1 - team as usize].designated {
                        let op = self.players[o].pos + self.players[o].vel * 0.32;
                        v0 = if self.ball.owner == Some(o) { op * 0.4 + ball * 0.6 } else { op * 0.6 + ball * 0.4 };
                        let thr = 20.0;
                        let og = goal.distance(op);
                        let otd = (og - thr * norm_clamp(og, 0.0, thr * 2.0)).clamp(0.0, HALF_L);
                        let sp = op + (goal - op).normalize_or_zero() * otd;
                        let mate_d = self
                            .gf_closest(team, sp, Some(i), 1)
                            .first()
                            .map(|&m| sp.distance(self.players[m].pos + self.players[m].vel * 0.24))
                            .unwrap_or(9999.0);
                        if mate_d > otd + 1.0 {
                            away_bias = 1.0;
                            if let Some(&h) = self.gf_closest(1 - team, goal, Some(o), 1).first() {
                                let hp = self.players[h].pos + self.players[h].vel * 0.32;
                                let hthr = 24.0;
                                let hg = goal.distance(hp);
                                let htd = (hg - hthr * norm_clamp(hg, 0.0, hthr * 2.0)).clamp(0.0, HALF_L);
                                let hsp = hp + (goal - hp).normalize_or_zero() * htd;
                                let mh = self
                                    .gf_closest(team, hsp, Some(i), 1)
                                    .first()
                                    .map(|&m| hsp.distance(self.players[m].pos + self.players[m].vel * 0.24))
                                    .unwrap_or(9999.0);
                                let sec = if mh > htd { norm_clamp(mh - htd, 0.0, 2.0) } else { 0.0 };
                                let ratio = (1.0 - norm_clamp(htd / (otd + 1e-4), 1.0, 1.5)) * 0.7;
                                away_bias = (1.0 - sec * ratio).clamp(0.0, 1.0);
                            }
                        }
                    }
                }
                if self.gk_rush[team as usize] > 0.0 {
                    away_bias = 1.0;
                }
                let dist = (v0.distance(v1) - 0.5).max(0.0);
                let off = (dist * away_bias).clamp(0.7, HALF_L);
                // höchstens bis an den Strafraum heraus (außer vom Menschen angefordert)
                let max_out = if self.gk_rush[team as usize] > 0.0 { HALF_L } else { 15.0 };
                target = v1 + (v0 - v1).normalize_or_zero() * off.min(max_out);
                // zurück ins Tor: langsamer (Körper zum Ball)
                let ab = v0 - v1;
                let u = (p.pos - v1).dot(ab) / ab.length_squared().max(1e-4);
                let line_d = (p.pos - (v1 + ab * u)).length();
                if target.distance(goal) < p.pos.distance(goal) && line_d < 1.0 && u > 0.0 {
                    maxv = WALK_V;
                }
                target.x = target.x.clamp(-HALF_L + 0.2, HALF_L - 0.2);
            }
        }
        let v = (target.distance(p.pos) * DIST_TO_VEL).clamp(IDLE_V, maxv);
        (target, v)
    }

    /// stabile kleine Zufallsabweichung je Paar (ändert sich jede Sekunde), ohne den RNG zu verbrauchen
    fn rng_peek(&self, i: usize, j: usize) -> f32 {
        let mut h = (self.tick / 60).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ ((i as u64) << 32) ^ (j as u64);
        h ^= h >> 29;
        h = h.wrapping_mul(0xBF58_476D_1CE4_E5B9);
        h ^= h >> 32;
        (h % 2001) as f32 / 1000.0 - 1.0
    }
}

/// RangeVelocity: Tempo auf die Stufen Stehen/Gehen/Traben/Sprint
pub fn range_velocity(v: f32) -> f32 {
    if v < IDLE_DRIBBLE_SWITCH {
        IDLE_V
    } else if v < DRIBBLE_WALK_SWITCH {
        DRIBBLE_V
    } else if v < WALK_SPRINT_SWITCH {
        WALK_V
    } else {
        SPRINT_V
    }
}

/// Abstand Punkt–Gerade (durch a, b) und Lage u (0 = a, 1 = b)
fn point_line_u(p: Vec2, a: Vec2, b: Vec2) -> (f32, f32) {
    let ab = b - a;
    let len2 = ab.length_squared().max(1e-6);
    let u = (p - a).dot(ab) / len2;
    (p.distance(a + ab * u), u)
}
