//! Kompakter Spielzustand für das Netzwerk (Host → Gast) als f32-Array.
use super::ball::Ball;
use super::player::*;
use super::util::*;
use super::{Match, Phase, SetPieceKind};

const VERSION: f32 = 3.0;
const HEADER: usize = 24;
const PER_PLAYER: usize = 16;
/// v3: nach den Spielern – Schiedsrichter/Linienrichter (wie Spieler, Index ab OFFICIAL_BASE),
/// Kameraschnitt, Standard-Ansicht, Unterbrechung, Karte, Flitzer/Ordner
const PER_EXTRA: usize = 12;
use super::officials::{CardShow, OFFICIAL_BASE};

fn pose_vals(p: &Option<Box<super::body::GfPose>>) -> [f32; 3] {
    p.as_ref().map(|q| [q.anim as f32, q.frame as f32, q.orient]).unwrap_or([-1.0, 0.0, 0.0])
}

fn hold_code(k: Option<&'static str>) -> f32 {
    match k {
        Some("streaker") => 1.0,
        Some("pyro") => 2.0,
        Some(_) => 3.0,
        None => 0.0,
    }
}

impl Match {
    pub fn snapshot(&self) -> Vec<f32> {
        // auf dem Platz + wer gerade vom Platz geht oder hereinkommt, dann die Offiziellen
        let mut on = self.all_on_pitch();
        let walking: Vec<usize> = (0..self.players.len()).filter(|&i| (self.players[i].leaving || self.players[i].entering) && !on.contains(&i)).collect();
        on.extend(walking);
        on.extend((0..self.officials.len()).map(|k| OFFICIAL_BASE + k));
        let mut v =
            Vec::with_capacity(HEADER + on.len() * PER_PLAYER + 1 + self.controllers.len() * 4);
        let (sp_kind, sp_team) = match &self.phase {
            Phase::SetPiece { kind, team, .. } => (kind.code() as f32, *team as f32),
            Phase::Goal { team, .. } => (-1.0, *team as f32),
            _ => (-1.0, -1.0),
        };
        let b = &self.ball;
        v.extend_from_slice(&[
            VERSION,
            (self.tick % 1_000_000) as f32,
            self.phase.code() as f32,
            self.clock,
            self.half as f32,
            self.teams[0].score as f32,
            self.teams[1].score as f32,
            sp_kind,
            sp_team,
            self.added_minutes as f32,
            self.env.wetness,
            self.env.snow,
            b.pos.x,
            b.pos.y,
            b.pos.z,
            b.vel.x,
            b.vel.y,
            b.vel.z,
            b.spin.x,
            b.spin.y,
            b.spin.z,
            if b.held { 1.0 } else { 0.0 } + if self.paused { 2.0 } else { 0.0 },
            self.teams[0].dir,
            on.len() as f32,
        ]);
        for i in on {
            let p = if i >= OFFICIAL_BASE { &self.officials[i - OFFICIAL_BASE] } else { &self.players[i] };
            let inj = match p.injury {
                Injury::None => 0.0,
                Injury::Knock { .. } => 1.0,
                Injury::Hurt => 2.0,
                Injury::Serious => 3.0,
            };
            v.extend_from_slice(&[
                i as f32,
                p.pos.x,
                p.pos.y,
                p.vel.x,
                p.vel.y,
                p.facing,
                p.z,
                p.state.code() as f32,
                p.stamina,
                p.max_stamina,
                inj + p.yellow as f32 * 10.0
                    + if self.ball.owner == Some(i) {
                        100.0
                    } else {
                        0.0
                    },
                p.anim,
                // GF-Figur: Bewegung, Bild, Ausrichtung (der Gast stellt die Lage daraus her)
                p.pose.as_ref().map(|q| q.anim as f32).unwrap_or(-1.0),
                p.pose.as_ref().map(|q| q.frame as f32).unwrap_or(0.0),
                p.pose.as_ref().map(|q| q.orient).unwrap_or(0.0),
                (p.leaving as u8 + 2 * p.entering as u8 + 4 * p.red as u8 + 8 * p.on_pitch as u8) as f32,
            ]);
        }
        v.push(self.controllers.len() as f32);
        for c in &self.controllers {
            v.extend_from_slice(&[
                c.slot as f32,
                c.team as f32,
                c.active.map(|a| a as f32).unwrap_or(-1.0),
                c.charge_display(),
            ]);
        }
        // v3-Anhang
        let cs = self.card_show.as_ref();
        v.extend_from_slice(&[
            self.cut_seq() as f32,
            self.sp_view_alt as u8 as f32,
            hold_code(self.hold_kind),
            cs.map(|c| c.offender as f32).unwrap_or(-1.0),
            cs.map(|c| if c.color == "red" { 2.0 } else { 1.0 }).unwrap_or(0.0),
            cs.map(|c| c.t).unwrap_or(0.0),
            self.extras.len() as f32,
        ]);
        for e in &self.extras {
            let [a, f, o] = pose_vals(&e.pose);
            v.extend_from_slice(&[e.role as f32, e.pos.x, e.pos.y, e.z, e.vel.x, e.vel.y, e.facing, e.gone as u8 as f32, a, f, o, e.special as f32]);
        }
        v
    }

    /// Gast übernimmt den Zustand des Hosts (nur Anzeige).
    pub fn apply_snapshot(&mut self, v: &[f32]) -> bool {
        if v.len() < HEADER || v[0] != VERSION {
            return false;
        }
        self.tick = v[1] as u64;
        let phase_code = v[2] as u8;
        self.clock = v[3];
        self.half = v[4] as u8;
        self.teams[0].score = v[5] as u8;
        self.teams[1].score = v[6] as u8;
        let spk = v[7];
        let spt = v[8];
        self.added_minutes = v[9] as u32;
        self.env.wetness = v[10];
        self.env.snow = v[11];
        self.phase = match phase_code {
            0 => Phase::SetPiece {
                kind: SetPieceKind::from_code(spk.max(0.0) as u8),
                team: spt.max(0.0) as u8,
                spot: Vec2::new(v[12], v[13]),
                t: 0.0,
                taker: None,
                ai_delay: 0.0,
            },
            1 => Phase::Play,
            2 => Phase::Goal {
                team: spt.max(0.0) as u8,
                t: 0.0,
            },
            3 => Phase::HalfTime { t: 0.0 },
            _ => Phase::FullTime,
        };
        let b: &mut Ball = &mut self.ball;
        b.pos = Vec3::new(v[12], v[13], v[14]);
        b.vel = Vec3::new(v[15], v[16], v[17]);
        b.spin = Vec3::new(v[18], v[19], v[20]);
        let flags = v[21] as u32;
        b.held = flags & 1 != 0;
        self.paused = flags & 2 != 0;
        let d0 = v[22];
        if d0 != self.teams[0].dir {
            self.teams[0].dir = d0;
            self.teams[1].dir = -d0;
        }
        let n = v[23] as usize;
        for p in &mut self.players {
            p.on_pitch = false;
            p.leaving = false;
            p.entering = false;
        }
        if self.officials.is_empty() {
            self.officials_init();
        }
        self.ball.owner = None;
        let mut o = HEADER;
        for _ in 0..n {
            if o + PER_PLAYER > v.len() {
                return false;
            }
            let i = v[o] as usize;
            let nofs = self.officials.len();
            let np = self.players.len();
            let slot = if i >= OFFICIAL_BASE { (i - OFFICIAL_BASE < nofs).then(|| &mut self.officials[i - OFFICIAL_BASE]) } else { (i < np).then(|| &mut self.players[i]) };
            let flags = v[o + PER_PLAYER - 1] as u32;
            if let Some(p) = slot {
                p.on_pitch = flags & 8 != 0 || i >= OFFICIAL_BASE;
                p.leaving = flags & 1 != 0;
                p.entering = flags & 2 != 0;
                p.red = flags & 4 != 0;
                p.pos = Vec2::new(v[o + 1], v[o + 2]);
                p.vel = Vec2::new(v[o + 3], v[o + 4]);
                p.facing = v[o + 5];
                p.z = v[o + 6];
                p.state = match v[o + 7] as u8 {
                    1 => PState::Kicking { t: 0.1 },
                    2 => PState::Tackle { t: 0.1 },
                    3 => PState::Slide {
                        t: 0.1,
                        dir: Vec2::new(p.facing.cos(), p.facing.sin()),
                    },
                    4 => PState::Fallen { t: 0.1 },
                    5 => PState::Dive {
                        t: 0.1,
                        dir: Vec2::ZERO,
                        height: p.z,
                    },
                    6 => PState::Jump { t: 0.1 },
                    7 => PState::Celebrate { t: 0.1 },
                    _ => PState::Normal,
                };
                p.stamina = v[o + 8];
                p.max_stamina = v[o + 9];
                let f = v[o + 10] as u32;
                p.injury = match f % 10 {
                    1 => Injury::Knock { remaining: 1.0 },
                    2 => Injury::Hurt,
                    3 => Injury::Serious,
                    _ => Injury::None,
                };
                p.yellow = ((f / 10) % 10) as u8;
                p.anim = v[o + 11];
                let anim = v[o + PER_PLAYER - 4];
                p.act = None;
                p.pose = if anim < 0.0 {
                    None
                } else {
                    super::body::pose_from_anim(anim as u32, v[o + PER_PLAYER - 3] as i32, v[o + PER_PLAYER - 2], p.pos, true).map(Box::new)
                };
                if f >= 100 && i < OFFICIAL_BASE {
                    self.ball.owner = Some(i);
                }
            }
            o += PER_PLAYER;
        }
        if o < v.len() {
            let nc = v[o] as usize;
            o += 1;
            for _ in 0..nc {
                if o + 4 > v.len() {
                    break;
                }
                let slot = v[o] as u8;
                let team = v[o + 1] as u8;
                let active = if v[o + 2] >= 0.0 {
                    Some(v[o + 2] as usize)
                } else {
                    None
                };
                if let Some(c) = self.controllers.iter_mut().find(|c| c.slot == slot) {
                    c.active = active;
                    c.team = team;
                    c.set_remote_power(v[o + 3]);
                } else {
                    let mut c = super::control::HumanCtl::new(slot, team);
                    c.active = active;
                    self.controllers.push(c);
                }
                o += 4;
            }
        }
        // v3-Anhang
        if o + 7 <= v.len() {
            self.gfm.cut_seq = v[o] as u32;
            self.sp_view_alt = v[o + 1] != 0.0;
            self.hold_kind = match v[o + 2] as u8 {
                1 => Some("streaker"),
                2 => Some("pyro"),
                3 => Some("other"),
                _ => None,
            };
            self.card_show = if v[o + 3] >= 0.0 {
                Some(CardShow { offender: v[o + 3] as usize, color: if v[o + 4] >= 2.0 { "red" } else { "yellow" }, t: v[o + 5], started: true, shown_gf: false })
            } else {
                None
            };
            let ne = v[o + 6] as usize;
            o += 7;
            self.extras.truncate(ne);
            for k in 0..ne {
                if o + PER_EXTRA > v.len() {
                    return false;
                }
                let x = &v[o..o + PER_EXTRA];
                if k >= self.extras.len() {
                    self.extras.push(super::extras::Extra::remote(x[0] as u8));
                }
                let e = &mut self.extras[k];
                e.role = x[0] as u8;
                e.pos = Vec2::new(x[1], x[2]);
                e.z = x[3];
                e.vel = Vec2::new(x[4], x[5]);
                e.facing = x[6];
                e.gone = x[7] != 0.0;
                e.special = x[11] as u8;
                e.pose = if x[8] < 0.0 { None } else { super::body::pose_from_anim(x[8] as u32, x[9] as i32, x[10], e.pos, true).map(Box::new) };
                o += PER_EXTRA;
            }
        }
        true
    }
}
