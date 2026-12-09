//! Kompakter Spielzustand für das Netzwerk (Host → Gast) als f32-Array.
use super::ball::Ball;
use super::player::*;
use super::util::*;
use super::{Match, Phase, SetPieceKind};

const VERSION: f32 = 1.0;
const HEADER: usize = 24;
const PER_PLAYER: usize = 14;

impl Match {
    pub fn snapshot(&self) -> Vec<f32> {
        let on = self.all_on_pitch();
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
            let p = &self.players[i];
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
                // laufende Bewegung (Datenbank): id·4 + Zeit, -1 = keine
                p.act.map(|a| a.id as f32 * 4.0 + a.t.min(3.99)).unwrap_or(-1.0),
                // Laufbewegung (GF-Laufen): id·4 + Zeit, -1 = keine
                p.loco.map(|l| l.id as f32 * 4.0 + l.t.min(3.99)).unwrap_or(-1.0),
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
        }
        self.ball.owner = None;
        let mut o = HEADER;
        for _ in 0..n {
            if o + PER_PLAYER > v.len() {
                return false;
            }
            let i = v[o] as usize;
            if i < self.players.len() {
                let p = &mut self.players[i];
                p.on_pitch = true;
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
                if f >= 100 {
                    self.ball.owner = Some(i);
                }
                p.anim = v[o + 11];
            }
            if i < self.players.len() {
                let lv = v[o + PER_PLAYER - 1];
                self.players[i].loco = if lv < 0.0 {
                    None
                } else {
                    let id = (lv / 4.0).floor();
                    Some(super::loco::Loco {
                        id: id as u16,
                        t: lv - id * 4.0,
                        base_facing: self.players[i].facing,
                        smuggle: 0.0,
                        applied: 0.0,
                        want_at: Vec2::ZERO,
                    })
                };
                let a = v[o + PER_PLAYER - 2];
                self.players[i].act = if a < 0.0 {
                    None
                } else {
                    let id = (a / 4.0).floor();
                    Some(super::player::Act {
                        id: id as u16,
                        t: a - id * 4.0,
                        rate: 1.0,
                        base: self.players[i].pos,
                        base_facing: self.players[i].facing,
                        offset: Vec2::ZERO,
                        kind: super::player::ActKind::Show,
                        touched: true,
                        driven: false,
                    })
                };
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
        true
    }
}
