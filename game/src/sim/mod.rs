//! Die Spielsimulation. Unabhängig von Bevy – läuft beim Host (bzw. lokal)
//! und ist komplett testbar.
pub mod act;
pub mod ai;
pub mod anims;
pub mod loco;
pub mod ball;
pub mod control;
pub mod env;
pub mod extras;
pub mod gf;
pub mod officials;
pub mod events;
pub mod kick;
pub mod player;
pub mod rules;
pub mod scenes;
pub mod snapshot;
pub mod tactics;
pub mod testbot;
pub mod touch;
pub mod util;

use crate::data::*;
use ball::*;
use control::*;
use env::*;
use events::GameEvent;
use player::*;
use serde::Serialize;
use tactics::*;
use util::*;

pub const DT: f32 = 1.0 / 60.0;
pub const HALF_GAME_SECONDS: f32 = 45.0 * 60.0;

#[derive(Clone, Debug, Default, Serialize)]
pub struct TeamStats {
    pub shots: u16,
    pub on_target: u16,
    pub passes: u16,
    pub passes_ok: u16,
    pub fouls: u16,
    pub corners: u16,
    pub offsides: u16,
    pub yellow: u16,
    pub red: u16,
    pub possession_ticks: u32,
}

#[derive(Clone, Debug)]
pub struct TeamState {
    pub setup: TeamSetup,
    /// globale Spielerindizes des ganzen Kaders
    pub members: Vec<usize>,
    pub slots: Vec<Slot>,
    /// globaler Index je Formations-Slot (None = Platz leer, z. B. Rote Karte)
    pub lineup: Vec<Option<usize>>,
    pub bench: Vec<usize>,
    pub subs_used: i32,
    pub tactics: Tactics,
    /// +1 = spielt Richtung +x
    pub dir: f32,
    pub score: u8,
    pub stats: TeamStats,
    pub cpu: bool,
    /// Mensch hat "Mitspieler pressen" angefordert
    pub press_call: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SetPieceKind {
    KickOff,
    ThrowIn,
    GoalKick,
    Corner,
    FreeKick,
    IndirectFreeKick,
    Penalty,
}

impl SetPieceKind {
    pub fn name(&self) -> &'static str {
        match self {
            SetPieceKind::KickOff => "kick_off",
            SetPieceKind::ThrowIn => "throw_in",
            SetPieceKind::GoalKick => "goal_kick",
            SetPieceKind::Corner => "corner",
            SetPieceKind::FreeKick => "free_kick",
            SetPieceKind::IndirectFreeKick => "indirect_free_kick",
            SetPieceKind::Penalty => "penalty",
        }
    }
    pub fn code(&self) -> u8 {
        *self as u8
    }
    pub fn from_code(c: u8) -> SetPieceKind {
        use SetPieceKind::*;
        [
            KickOff,
            ThrowIn,
            GoalKick,
            Corner,
            FreeKick,
            IndirectFreeKick,
            Penalty,
        ][(c as usize).min(6)]
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Phase {
    /// Standardsituation wird vorbereitet / wartet auf Ausführung
    SetPiece {
        kind: SetPieceKind,
        team: u8,
        spot: Vec2,
        t: f32,
        taker: Option<usize>,
        ai_delay: f32,
    },
    Play,
    Goal {
        team: u8,
        t: f32,
    },
    HalfTime {
        t: f32,
    },
    FullTime,
}

impl Phase {
    pub fn code(&self) -> u8 {
        match self {
            Phase::SetPiece { .. } => 0,
            Phase::Play => 1,
            Phase::Goal { .. } => 2,
            Phase::HalfTime { .. } => 3,
            Phase::FullTime => 4,
        }
    }
}

#[derive(Clone, Debug)]
pub struct PendingSub {
    pub team: u8,
    pub off: usize,
    pub on: usize,
}

#[derive(Clone, Debug, serde::Deserialize)]
#[serde(tag = "t", rename_all = "snake_case")]
pub enum Command {
    Substitute { team: u8, off: usize, on: usize },
    CancelSubs { team: u8 },
    SetTactics { team: u8, tactics: Tactics },
    SetFormation { team: u8, formation: String },
    SwapSlots { team: u8, a: usize, b: usize },
    SetRules { rules: Rules },
    /// Passhilfe eines Spielers ändern: "manual" | "semi" | "auto"
    SetAssist { slot: u8, assist: String },
    /// Modus „Ball-Taste halten“ ein/aus
    SetBallMode {
        slot: u8,
        hold: bool,
        #[serde(default)]
        mode: Option<String>,
    },
    /// Spielunterbrechung (Flitzer, Pyro) überspringen – zählt, wenn alle Plätze zugestimmt haben
    SkipInterruption { slot: u8 },
}

pub struct Match {
    pub cfg: MatchConfig,
    pub rules: Rules,
    pub env: Environment,
    pub ball: Ball,
    pub players: Vec<Player>,
    pub teams: [TeamState; 2],
    pub phase: Phase,
    /// Spielzeit in Sekunden (0..2700 pro Halbzeit, inkl. Nachspielzeit darüber hinaus)
    pub clock: f32,
    pub half: u8,
    pub added_minutes: u32,
    added_announced: bool,
    pub rng: Rng,
    pub controllers: Vec<HumanCtl>,
    pub events: Vec<GameEvent>,
    pub tick: u64,
    pub pending_subs: Vec<PendingSub>,
    /// vorausberechnete Ballbahn (für KI), alle 0.1 s
    pub ball_path: Vec<Vec3>,
    /// Gameplay-Football-KI: Ballbesitz, Formation, Deckung
    pub gf: gf::GfState,
    /// Schiedsrichter und Linienrichter (Darstellungs-Index ab officials::OFFICIAL_BASE)
    pub officials: Vec<Player>,
    pub card_show: Option<officials::CardShow>,
    pub officials_rng: Rng,
    /// Abseits: Spieler, die beim letzten Pass im Abseits standen
    pub offside_marks: Vec<usize>,
    pub offside_team: Option<u8>,
    /// Passempfänger des letzten Passes
    pub pass_target: Option<usize>,
    pub pass_from: Option<usize>,
    pub ai_timers: Vec<f32>,
    /// Freilaufen: gewählter Punkt und Zeit bis zur Neubewertung je Spieler
    pub ai_spot: Vec<(Vec2, f32)>,
    pub gk_hold_t: f32,
    /// Schütze beim Standard schon einmal ins Feld gedreht
    pub sp_aimed: bool,
    /// Kamera beim Standard: andere Ansicht gewählt (hoch ↔ hinter dem Schützen)
    pub sp_view_alt: bool,
    /// Einwurf-Bewegung läuft (Werfer, Restzeit) – für die Darstellung
    pub throw_anim: Option<(usize, f32)>,
    /// Grund für das nächste Foul (Anzeige)
    pub foul_reason: &'static str,
    /// Entwickler-Zähler (Bewegungen gestartet/getroffen/verfehlt)
    pub dbg: [u32; 8],
    /// geglättete Ballposition (≈1,5 s): danach verschiebt sich der Mannschaftsblock
    pub ball_avg: Vec2,
    /// Mensch hält „Torwart raus“ (Restzeit je Team)
    pub gk_rush: [f32; 2],
    /// Vorteil läuft (Team, Restzeit)
    pub advantage: Option<(u8, f32)>,
    pub stoppage_counter: f32,
    /// Spielunterbrechung (Flitzer, Pyro auf dem Platz): Restzeit in s, Art, Zustimmungen zum Überspringen (Bitmaske Plätze)
    pub hold: f32,
    pub hold_kind: Option<&'static str>,
    /// Szenen-Regie (Tests/Aufnahmen): drückt in jedem Schritt die Tasten (scenes.rs)
    pub director: Option<Box<scenes::Director>>,
    /// Abstoß: angesagte Seite für den langen Ball (−1/+1, 0 = keine)
    pub gk_side: f32,
    /// Flitzer/Ordner auf dem Platz (extras.rs)
    pub extras: Vec<extras::Extra>,
    /// Standard: vom Menschen gerufener Mitspieler und sein Ziel
    pub sp_call: Option<(usize, Vec2)>,
    pub skip_votes: u32,
    pub paused: bool,
    /// true = nur Anzeige (Gast im Online-Spiel)
    pub remote: bool,
    pub loose_t: f32,
    pub last_kick_power: f32,
    /// Torwart-Hechtsprung: (Spieler, Zielpunkt, Zeitpunkt)
    pub gk_dive: Option<(usize, Vec3, f32)>,
    pub penalty_shootout: bool,
    /// Grätschen, die in diesem Tick den Ball zuerst gespielt haben
    pub slide_won: Vec<usize>,
}

impl Match {
    pub fn new(cfg: MatchConfig) -> Self {
        let seed = if cfg.seed == 0 { 0x5eed_1234 } else { cfg.seed };
        let mut rng = Rng::new(seed);
        let env = Environment::new(&cfg.weather, &mut rng);
        let mut players = vec![];
        let mk_team =
            |setup: &TeamSetup, team: u8, dir: f32, players: &mut Vec<Player>| -> TeamState {
                let base = players.len();
                for (i, d) in setup.players.iter().enumerate() {
                    players.push(Player::new(team, i, d));
                }
                let slots = formation(&setup.formation);
                let mut lineup = vec![None; 11];
                for (s, &pi) in setup.starting.iter().take(11).enumerate() {
                    if pi < setup.players.len() {
                        lineup[s] = Some(base + pi);
                    }
                }
                // fehlende Startspieler auffüllen
                let mut used: Vec<usize> = lineup.iter().flatten().cloned().collect();
                for s in 0..11 {
                    if lineup[s].is_none() {
                        if let Some(i) = (0..setup.players.len())
                            .map(|i| base + i)
                            .find(|g| !used.contains(g))
                        {
                            lineup[s] = Some(i);
                            used.push(i);
                        }
                    }
                }
                let bench: Vec<usize> = setup
                    .bench
                    .iter()
                    .filter(|&&i| i < setup.players.len())
                    .map(|&i| base + i)
                    .filter(|g| !used.contains(g))
                    .collect();
                TeamState {
                    setup: setup.clone(),
                    members: (base..base + setup.players.len()).collect(),
                    slots,
                    lineup,
                    bench,
                    subs_used: 0,
                    tactics: setup.tactics.clone(),
                    dir,
                    score: 0,
                    stats: TeamStats::default(),
                    cpu: true,
                    press_call: 0.0,
                }
            };
        let t0 = mk_team(&cfg.home, 0, 1.0, &mut players);
        let t1 = mk_team(&cfg.away, 1, -1.0, &mut players);
        let n = players.len();
        let mut m = Match {
            rules: cfg.rules.clone(),
            env,
            ball: Ball::new(),
            players,
            teams: [t0, t1],
            phase: Phase::Play,
            clock: 0.0,
            half: 1,
            added_minutes: 0,
            added_announced: false,
            rng,
            controllers: vec![],
            events: vec![],
            tick: 0,
            pending_subs: vec![],
            ball_path: vec![],
            gf: gf::GfState::default(),
            officials: vec![],
            card_show: None,
            officials_rng: Rng::new(4711),
            offside_marks: vec![],
            offside_team: None,
            pass_target: None,
            pass_from: None,
            ai_timers: vec![0.0; n],
            ai_spot: Vec::new(),
            gk_hold_t: 0.0,
            sp_aimed: false,
            sp_view_alt: false,
            throw_anim: None,
            foul_reason: "",
            dbg: [0; 8],
            ball_avg: Vec2::ZERO,
            gk_rush: [0.0; 2],
            advantage: None,
            stoppage_counter: 0.0,
            paused: false,
            hold: 0.0,
            hold_kind: None,
            extras: Vec::new(),
            gk_side: 0.0,
            director: None,
            sp_call: None,
            skip_votes: 0,
            remote: false,
            loose_t: 0.0,
            last_kick_power: 0.0,
            gk_dive: None,
            penalty_shootout: false,
            slide_won: vec![],
            cfg,
        };
        for t in 0..2 {
            for s in 0..11 {
                if let Some(g) = m.teams[t].lineup[s] {
                    m.players[g].on_pitch = true;
                    m.players[g].slot = s;
                }
            }
        }
        for c in m.cfg.controllers.clone() {
            if c.team < 2 {
                let mut h = HumanCtl::new(c.slot, c.team);
                h.assist = match c.assist.as_deref() {
                    Some("manual") => 0,
                    Some("auto") => 2,
                    _ => 1,
                };
                h.hold_ball = c.hold_ball.unwrap_or(false);
                match c.ball_mode.as_deref() {
                    Some("hold") => h.hold_ball = true,
                    Some("leave") => {
                        h.hold_ball = false;
                        h.leave_mode = true;
                    }
                    Some(_) => h.hold_ball = false,
                    None => {}
                }
                m.controllers.push(h);
                m.teams[c.team as usize].cpu = false;
            }
        }
        m.start_kickoff(0);
        m
    }

    // ---------------------------------------------------------------- Hilfen

    pub fn on_pitch(&self, team: u8) -> Vec<usize> {
        self.teams[team as usize]
            .lineup
            .iter()
            .flatten()
            .cloned()
            .filter(|&i| self.players[i].on_pitch)
            .collect()
    }

    pub fn all_on_pitch(&self) -> Vec<usize> {
        let mut v = self.on_pitch(0);
        v.extend(self.on_pitch(1));
        v
    }

    /// Wo ein hoher Ball (Abstoß, Flanke, langer Ball) aufkommt – für die Markierung.
    pub fn landing_point(&self) -> Option<Vec2> {
        if self.ball.held || (self.ball.pos.z < 0.6 && self.ball.vel.z < 2.0) {
            return None;
        }
        // erster Bodenkontakt: Bahn fällt und ist (fast) unten bzw. steigt danach wieder (Aufsprung
        // zwischen zwei Stützstellen) – sonst springt die Markierung zwischen 1. und 2. Aufsetzer
        let path = self.ball.predict(&self.env, 6.0, 0.03);
        let mut prev = self.ball.pos;
        let mut up = self.ball.pos.z > 0.3;
        for (k, b) in path.iter().enumerate() {
            if b.z > 0.3 {
                up = true;
            }
            let falling = b.z < prev.z;
            let next_up = path.get(k + 1).map(|n| n.z > b.z).unwrap_or(false);
            if up && falling && (b.z <= env::BALL_R + 0.15 || next_up) {
                return Some(b.truncate());
            }
            prev = *b;
        }
        None
    }

    pub fn keeper(&self, team: u8) -> Option<usize> {
        let t = &self.teams[team as usize];
        t.slots
            .iter()
            .position(|s| s.role == Role::Gk)
            .and_then(|s| t.lineup[s])
            .filter(|&i| self.players[i].on_pitch)
    }

    pub fn slot_of(&self, idx: usize) -> Slot {
        let p = &self.players[idx];
        self.teams[p.team as usize].slots[p.slot.min(10)]
    }

    pub fn goal_pos(&self, team_attacking: u8) -> Vec2 {
        Vec2::new(self.teams[team_attacking as usize].dir * HALF_L, 0.0)
    }

    pub fn own_goal(&self, team: u8) -> Vec2 {
        Vec2::new(-self.teams[team as usize].dir * HALF_L, 0.0)
    }

    pub fn possession_team(&self) -> Option<u8> {
        if let Some(o) = self.ball.owner {
            return Some(self.players[o].team);
        }
        if self.ball.held {
            return self.ball.last_touch.map(|i| self.players[i].team);
        }
        None
    }

    pub fn minute(&self) -> u32 {
        let base = if self.half == 2 {
            HALF_GAME_SECONDS
        } else {
            0.0
        };
        ((base + self.clock) / 60.0) as u32 + 1
    }

    pub fn time_scale(&self) -> f32 {
        HALF_GAME_SECONDS / (self.rules.half_minutes.max(0.5) * 60.0)
    }

    pub fn human_slot_of(&self, idx: usize) -> Option<u8> {
        self.controllers
            .iter()
            .find(|c| c.active == Some(idx))
            .map(|c| c.slot)
    }

    pub fn event(&mut self, e: GameEvent) {
        self.events.push(e);
    }

    pub fn difficulty_for(&self, team: u8) -> f32 {
        // Mensch-Teams: KI-Mitspieler auf mittlerem Niveau
        if self.teams[team as usize].cpu {
            self.cfg.difficulty
        } else {
            0.65
        }
    }

    // ------------------------------------------------------------ Hauptschleife

    /// Spielunterbrechung beginnen (Flitzer, Pyrotechnik auf dem Platz)
    pub fn interrupt(&mut self, kind: &'static str, seconds: f32) {
        if self.hold > 0.0 {
            return;
        }
        self.hold = seconds;
        self.hold_kind = Some(kind);
        self.skip_votes = 0;
        self.event(GameEvent::Interruption { kind, seconds });
    }

    fn end_interruption(&mut self, skipped: bool) {
        if skipped || self.hold <= 0.0 || self.hold_kind != Some("streaker") {
            self.extras_skip();
        }
        for p in self.players.iter_mut() {
            p.hold_plan = 0;
            p.hold_t = 0.0;
        }
        self.hold = 0.0;
        self.hold_kind = None;
        self.skip_votes = 0;
        self.event(GameEvent::Resume { skipped });
    }

    pub fn step(&mut self, dt: f32) {
        if self.paused || self.remote {
            return;
        }
        if let Some(mut d) = self.director.take() {
            for (slot, pad) in d.tick(self, dt) {
                self.set_pad(slot, pad);
            }
            self.director = Some(d);
        }
        self.officials_step(dt);
        // Ordner (immer am Rand) und Flitzer
        self.extras_step(dt);
        if self.hold > 0.0 {
            self.hold -= dt;
            // Spiel ruht, aber niemand erstarrt: Flitzer/Ordner laufen, Spieler schauen zu
            if self.hold > 0.0 {
                self.hold_players_step(dt);
            }
            if self.hold <= 0.0 && self.hold_kind.is_some() {
                self.end_interruption(false);
            }
            return;
        }
        self.tick += 1;
        let scale = self.time_scale();
        let game_dt = dt * scale;
        self.env.update(dt, game_dt, &mut self.rng);
        for t in 0..2 {
            self.teams[t].press_call = (self.teams[t].press_call - dt).max(0.0);
            self.gk_rush[t] = (self.gk_rush[t] - dt).max(0.0);
        }
        self.subs_walk_step(dt);
        if let Some((i, r)) = self.throw_anim {
            self.throw_anim = if r - dt > 0.0 { Some((i, r - dt)) } else { None };
        }

        match self.phase.clone() {
            Phase::Play => {
                self.clock += game_dt;
                self.play_step(dt, game_dt);
                self.check_half_end();
            }
            Phase::SetPiece { .. } => {
                self.clock += game_dt * 0.5;
                // Darstellungen (Stolpern, Grätsche, Jubel) laufen weiter – sonst friert die Pose ein
                // und der Körper rutscht mit dem letzten Tempo weiter über den Platz
                self.show_step(dt);
                self.setpiece_step(dt, game_dt);
            }
            Phase::Goal { team, t } => {
                let nt = t + dt;
                self.phase = Phase::Goal { team, t: nt };
                self.ball_physics(dt);
                self.celebrate_step(dt, team, nt);
                if nt > 6.5 {
                    if !self.check_half_end() {
                        // kein Schnitt: die Spieler gehen/traben zurück in ihre Hälfte
                        self.start_kickoff_walk(1 - team, false);
                    }
                }
            }
            Phase::HalfTime { t } => {
                let nt = t + dt;
                self.phase = Phase::HalfTime { t: nt };
                if nt > 3.0 {
                    self.start_second_half();
                }
            }
            Phase::FullTime => {}
        }
        let ctl_team = self.possession_team();
        if let Some(t) = ctl_team {
            self.teams[t as usize].stats.possession_ticks += 1;
        }
    }

    fn play_step(&mut self, dt: f32, game_dt: f32) {
        // Ballbahn alle 6 Ticks neu vorhersagen
        if self.tick % 6 == 0 || self.ball_path.is_empty() {
            self.ball_path = self.ball.predict(&self.env, 3.0, 0.1);
        }
        // Mannschaften verschieben ruhig mit dem Ball (nicht bei jedem Ballkontakt zucken)
        let k = 1.0 - (-dt / 1.4).exp();
        self.ball_avg = self.ball_avg.lerp(self.ball.xy(), k);
        self.controllers_step(dt);
        self.ai_step(dt);
        self.act_step(dt);
        self.players_step(dt, game_dt);
        self.ball_step(dt);
        self.rules_step(dt);
    }

    fn players_step(&mut self, dt: f32, game_dt: f32) {
        let owner = self.ball.owner;
        let mut evs = vec![];
        for i in 0..self.players.len() {
            if !self.players[i].on_pitch {
                continue;
            }
            let has = owner == Some(i);
            if let Some(e) = self.players[i].update(&self.env, dt, game_dt, has, &mut self.rng) {
                evs.push((i, e));
            }
        }
        for (i, e) in evs {
            match e {
                PlayerEvent::Slipped => {
                    if self.ball.owner == Some(i) {
                        self.ball.owner = None;
                    }
                    let name = self.players[i].name.clone();
                    self.event(GameEvent::Slip { player: name });
                }
                PlayerEvent::MuscleInjury => {
                    if self.rules.injuries {
                        let sev = if self.rng.chance(0.35) {
                            Injury::Serious
                        } else {
                            Injury::Hurt
                        };
                        self.injure(i, sev);
                    }
                }
            }
        }
        let contacts = resolve_collisions(&mut self.players);
        self.handle_body_contacts(contacts);
    }

    pub fn ball_physics(&mut self, dt: f32) {
        let mut bev = vec![];
        self.ball.step(&self.env, dt, &mut bev);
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

    pub fn in_own_box(&self, i: usize, pt: Vec2) -> bool {
        let goal = self.own_goal(self.players[i].team);
        (pt.x - goal.x).abs() < BOX_L && pt.y.abs() < BOX_HALF_W && pt.x.signum() == goal.x.signum()
    }

    pub fn in_box_of(&self, defending_team: u8, pt: Vec2) -> bool {
        let goal = self.own_goal(defending_team);
        (pt.x - goal.x).abs() < BOX_L && pt.y.abs() < BOX_HALF_W && pt.x.signum() == goal.x.signum()
    }

    /// Torjubel: Schütze sprintet zur Eckfahne und jubelt (GF-Jubel), Mitspieler laufen zu ihm,
    /// die Gegner bleiben enttäuscht stehen. Alles über echte Laufbewegungen – kein Rutschen.
    fn celebrate_step(&mut self, dt: f32, team: u8, t: f32) {
        let scorer = self.ball.last_touch.filter(|&s| self.players[s].team == team && self.players[s].on_pitch);
        let corner_of = |p: Vec2| Vec2::new(p.x.signum() * (HALF_L - 3.0), p.y.signum().max(-1.0) * (HALF_W - 3.0));
        let sc_pos = scorer.map(|s| self.players[s].pos);
        let target = sc_pos.map(corner_of);
        for i in self.all_on_pitch() {
            let busy = self.players[i].act.is_some();
            let cele = self.players[i].cele;
            let p = &mut self.players[i];
            p.sprint = false;
            if p.team == team {
                let goal_to = if Some(i) == scorer { target.unwrap_or(p.pos) } else { sc_pos.unwrap_or(p.pos) };
                let d = goal_to - p.pos;
                let near = if Some(i) == scorer { 8.0 } else { 3.0 };
                if cele == 0 && !busy && d.length() > near && t < 5.0 {
                    p.want_vel = d.normalize() * if Some(i) == scorer { 7.5 } else { 6.0 };
                    p.sprint = true;
                } else {
                    p.want_vel = Vec2::ZERO;
                    if let Some(sp) = sc_pos {
                        if Some(i) != scorer {
                            p.look = Some(angle_of(sp - p.pos));
                        }
                    }
                }
            } else {
                // Gegner: stehen bleiben, enttäuscht
                p.want_vel = Vec2::ZERO;
            }
        }
        // Jubel-Bewegungen starten
        for i in self.all_on_pitch() {
            let p = &self.players[i];
            if p.cele > 0 || p.act.is_some() || !matches!(p.state, PState::Normal) {
                continue;
            }
            if p.team == team {
                let fast = p.vel.length() > 5.0;
                let near_target = if Some(i) == scorer {
                    target.map(|c| c.distance(p.pos) < 9.0).unwrap_or(true)
                } else {
                    sc_pos.map(|c| c.distance(p.pos) < 3.5).unwrap_or(true)
                };
                // Jubelbewegung passend zum Tempo: aus vollem Lauf die mit Abbremsen, sonst erst
                // auslaufen lassen und im Stand jubeln (sonst rutscht der Körper unter der Pose)
                let v = p.vel.length();
                if (near_target || t > 4.0) && (fast || v < 1.2) {
                    let name = if fast { "celebration/happy_extreme" } else { "celebration/happy_normal" };
                    self.show_named(i, name);
                    self.players[i].cele = 1;
                } else if near_target || t > 4.0 {
                    self.players[i].want_vel = Vec2::ZERO;
                }
            } else if t > 0.6 + (i % 5) as f32 * 0.3 && p.vel.length() < 1.2 && self.rng.chance(0.5) {
                self.show_named(i, "celebration/sad_normal");
                self.players[i].cele = 1;
            } else if t > 2.5 {
                self.players[i].cele = 1;
            }
        }
        self.show_step(dt);
        let on = self.all_on_pitch();
        let Match { players, env, rng, .. } = self;
        for i in on {
            let _ = players[i].update(env, dt, 0.0, false, rng);
        }
        let _ = player::resolve_collisions(&mut self.players);
    }

    // ------------------------------------------------------- Phasen / Anstoß

    pub fn start_kickoff(&mut self, team: u8) {
        self.start_kickoff_walk(team, true);
    }

    /// Anstoß; `place`: Spieler sofort hinstellen (Spielbeginn, nach der Pause), sonst laufen sie hin
    pub fn start_kickoff_walk(&mut self, team: u8, place: bool) {
        self.ball.place(Vec2::ZERO);
        self.ball.last_touch_team = team;
        self.offside_marks.clear();
        self.offside_team = None;
        self.pass_target = None;
        self.advantage = None;
        if !place {
            for i in self.all_on_pitch() {
                self.players[i].cele = 0;
            }
            self.set_piece(SetPieceKind::KickOff, team, Vec2::ZERO);
            return;
        }
        // Spieler sofort in Grundordnung stellen
        for i in self.all_on_pitch() {
            let s = self.slot_of(i);
            let dir = self.teams[self.players[i].team as usize].dir;
            let mut p = from_rel(0.04 + s.u * 0.45, s.v * 0.8, dir);
            if self.players[i].team != team && p.length() < CIRCLE_R + 1.0 {
                p = p.normalize_or(Vec2::new(-dir, 0.0)) * (CIRCLE_R + 1.0);
            }
            self.players[i].pos = p;
            self.players[i].vel = Vec2::ZERO;
            self.players[i].state = PState::Normal;
            self.players[i].cele = 0;
            self.players[i].act = None;
            self.players[i].loco = None;
            self.players[i].facing = if dir > 0.0 { 0.0 } else { std::f32::consts::PI };
        }
        self.set_piece(SetPieceKind::KickOff, team, Vec2::ZERO);
    }

    fn start_second_half(&mut self) {
        self.half = 2;
        self.clock = 0.0;
        self.added_minutes = 0;
        self.added_announced = false;
        for t in 0..2 {
            self.teams[t].dir *= -1.0;
        }
        // Halbzeitpause: etwas Erholung
        for p in &mut self.players {
            p.stamina = 1.0;
            p.max_stamina = (p.max_stamina + 0.08).min(1.0);
        }
        self.event(GameEvent::SecondHalf);
        self.event(GameEvent::Whistle { kind: "short" });
        self.start_kickoff(1);
    }

    /// Prüft Halbzeit/Spielende. Gibt true zurück, wenn eine Halbzeit endete.
    fn check_half_end(&mut self) -> bool {
        if !self.added_announced && self.clock >= HALF_GAME_SECONDS - 30.0 {
            self.added_announced = true;
            self.added_minutes =
                (1.0 + self.stoppage_counter + self.rng.range(0.0, 1.5)).min(6.0) as u32;
            self.stoppage_counter = 0.0;
            let m = self.added_minutes;
            self.event(GameEvent::AddedTime { minutes: m });
        }
        if self.clock >= HALF_GAME_SECONDS + self.added_minutes as f32 * 60.0 {
            // nicht mitten in einer Torchance abpfeifen
            if let Phase::Play = self.phase {
                let bx = self.ball.pos.x.abs();
                if bx > HALF_L - 20.0
                    && self.clock < HALF_GAME_SECONDS + self.added_minutes as f32 * 60.0 + 20.0
                {
                    return false;
                }
            }
            self.ball.owner = None;
            self.ball.held = false;
            if self.half == 1 {
                self.event(GameEvent::Whistle { kind: "long" });
                self.event(GameEvent::HalfTime);
                self.phase = Phase::HalfTime { t: 0.0 };
                self.execute_pending_subs(true);
            } else {
                self.event(GameEvent::Whistle { kind: "end" });
                let s = [self.teams[0].score, self.teams[1].score];
                self.event(GameEvent::FullTime { score: s });
                self.phase = Phase::FullTime;
            }
            return true;
        }
        false
    }

    // ------------------------------------------------------------- Befehle

    pub fn command(&mut self, cmd: Command) -> Result<(), String> {
        match cmd {
            Command::SkipInterruption { slot } => {
                if self.hold <= 0.0 {
                    return Ok(());
                }
                self.skip_votes |= 1 << slot;
                let need = self.controllers.iter().fold(0u32, |a, c| a | 1 << c.slot);
                if need == 0 || self.skip_votes & need == need {
                    self.end_interruption(true);
                }
                Ok(())
            }
            Command::Substitute { team, off, on } => {
                let t = &self.teams[team as usize];
                if !t.bench.contains(&on) {
                    return Err("Spieler ist nicht auf der Bank".into());
                }
                if !t.lineup.contains(&Some(off)) {
                    return Err("Spieler ist nicht auf dem Platz".into());
                }
                if self.players[off].red {
                    return Err("Rot-gesperrte Spieler können nicht ersetzt werden".into());
                }
                let queued = self.pending_subs.iter().filter(|s| s.team == team).count() as i32;
                if self.rules.max_subs >= 0 && t.subs_used + queued >= self.rules.max_subs {
                    return Err("Keine Wechsel mehr übrig".into());
                }
                if self.pending_subs.iter().any(|s| s.off == off || s.on == on) {
                    return Err("Wechsel ist schon vorgemerkt".into());
                }
                self.pending_subs.push(PendingSub { team, off, on });
                let (a, b) = (
                    self.players[off].name.clone(),
                    self.players[on].name.clone(),
                );
                self.event(GameEvent::SubQueued {
                    team,
                    off: a,
                    on: b,
                });
                if !matches!(self.phase, Phase::Play) {
                    self.execute_pending_subs(false);
                }
                Ok(())
            }
            Command::CancelSubs { team } => {
                self.pending_subs.retain(|s| s.team != team);
                Ok(())
            }
            Command::SetTactics { team, tactics } => {
                self.teams[team as usize].tactics = tactics;
                Ok(())
            }
            Command::SetFormation { team, formation: f } => {
                if !FORMATIONS.contains(&f.as_str()) {
                    return Err("Unbekannte Formation".into());
                }
                let t = &mut self.teams[team as usize];
                t.slots = formation(&f);
                t.setup.formation = f;
                Ok(())
            }
            Command::SwapSlots { team, a, b } => {
                if a > 10 || b > 10 || a == b {
                    return Err("Ungültige Positionen".into());
                }
                let t = &mut self.teams[team as usize];
                t.lineup.swap(a, b);
                for s in [a, b] {
                    if let Some(g) = t.lineup[s] {
                        self.players[g].slot = s;
                    }
                }
                Ok(())
            }
            Command::SetRules { rules } => {
                self.rules = rules;
                Ok(())
            }
            Command::SetBallMode { slot, hold, mode } => {
                let leave = mode.as_deref() == Some("leave");
                for c in &mut self.controllers {
                    if c.slot == slot {
                        c.leave_mode = leave;
                    }
                }
                for c in &mut self.controllers {
                    if c.slot == slot {
                        c.hold_ball = hold;
                    }
                }
                Ok(())
            }
            Command::SetAssist { slot, assist } => {
                let lvl = match assist.as_str() {
                    "manual" => 0,
                    "auto" => 2,
                    _ => 1,
                };
                for c in &mut self.controllers {
                    if c.slot == slot {
                        c.assist = lvl;
                    }
                }
                Ok(())
            }
        }
    }

    pub fn execute_pending_subs(&mut self, all: bool) {
        let _ = all;
        let subs = std::mem::take(&mut self.pending_subs);
        for s in subs {
            let t = s.team as usize;
            let Some(slot) = self.teams[t].lineup.iter().position(|&g| g == Some(s.off)) else {
                continue;
            };
            if !self.teams[t].bench.contains(&s.on) {
                continue;
            }
            self.teams[t].lineup[slot] = Some(s.on);
            self.teams[t].bench.retain(|&b| b != s.on);
            self.teams[t].subs_used += 1;
            self.stoppage_counter += 0.3;
            // Ausgewechselter geht vom Platz (nächster Punkt der Seitenlinie), der Neue wartet an
            // der Mittellinie vor der Bank, bis der andere draußen ist
            self.players[s.off].on_pitch = false;
            self.players[s.off].leaving = true;
            self.players[s.off].act = None;
            if self.ball.owner == Some(s.off) {
                self.ball.owner = None;
            }
            let waiting = self.players.iter().filter(|p| p.entering).count() as f32;
            let p = &mut self.players[s.on];
            p.on_pitch = true;
            p.entering = true;
            p.slot = slot;
            p.pos = Vec2::new(-1.2 + waiting * 1.4, -HALF_W - 1.8);
            p.vel = Vec2::ZERO;
            p.facing = std::f32::consts::FRAC_PI_2;
            p.loco = None;
            p.act = None;
            p.state = PState::Normal;
            for c in &mut self.controllers {
                if c.active == Some(s.off) {
                    c.active = Some(s.on);
                }
            }
            let (a, b) = (
                self.players[s.off].name.clone(),
                self.players[s.on].name.clone(),
            );
            self.event(GameEvent::Sub {
                team: s.team,
                off: a,
                on: b,
            });
        }
    }

    /// Eingewechselter wartet noch an der Seitenlinie (der Ausgewechselte ist noch auf dem Platz)
    pub fn sub_waiting(&self, i: usize) -> bool {
        let p = &self.players[i];
        p.entering && self.players.iter().any(|o| o.leaving && o.team == p.team)
    }

    /// Auswechslung zu Fuß: der Ausgewechselte geht zur nächsten Seitenlinie (Gehtempo),
    /// der Eingewechselte betritt den Platz erst, wenn er draußen ist.
    fn subs_walk_step(&mut self, dt: f32) {
        let mut any_leaving = [false, false];
        for i in 0..self.players.len() {
            if !self.players[i].leaving {
                continue;
            }
            let p = &self.players[i];
            any_leaving[p.team as usize] = true;
            let red = p.red;
            // Platzverweis: wartet auf die Karte, dann mit gesenktem Kopf zur nächsten Ecke in die Katakomben
            let waiting = red && self.card_show.as_ref().map(|c| c.offender == i).unwrap_or(false);
            let exit = if red {
                let t = extras::tunnels();
                let tun = *t.iter().min_by(|a, b| a.distance(p.pos).partial_cmp(&b.distance(p.pos)).unwrap()).unwrap();
                let corner = Vec2::new(tun.x.signum() * (HALF_L + 1.5), tun.y.signum() * (HALF_W + 1.5));
                let inside = tun + Vec2::new(tun.x.signum(), tun.y.signum()).normalize() * 3.5;
                if p.pos.x.abs() < HALF_L + 1.0 && p.pos.y.abs() < HALF_W + 1.0 {
                    corner
                } else if p.pos.distance(tun) > 0.8 && (p.pos - tun).dot(inside - tun) < 0.0 {
                    tun
                } else {
                    inside
                }
            } else {
                // nächster Punkt außerhalb des Felds (Seiten- oder Torlinie)
                let to_side = HALF_W - p.pos.y.abs();
                let to_end = HALF_L - p.pos.x.abs();
                if to_side <= to_end {
                    Vec2::new(p.pos.x, p.pos.y.signum() * (HALF_W + 2.5))
                } else {
                    Vec2::new(p.pos.x.signum() * (HALF_L + 2.5), p.pos.y)
                }
            };
            let d = exit - p.pos;
            let ref_pos = self.officials.first().map(|o| o.pos);
            let pm = &mut self.players[i];
            pm.want_vel = if waiting || d.length() <= 0.3 { Vec2::ZERO } else { d.normalize() * if red { 1.4 } else { 1.7 } };
            pm.sprint = false;
            if waiting {
                if let Some(rp) = ref_pos {
                    pm.look = Some(angle_of(rp - pm.pos));
                }
            }
            let arrived = if red { d.length() < 0.5 && pm.pos.distance(exit) < 0.5 && (pm.pos.x.abs() > HALF_L + 5.0) } else { d.length() < 0.4 };
            if arrived {
                pm.leaving = false;
                continue;
            }
            let Match { players, env, rng, .. } = self;
            let _ = players[i].update(env, dt, 0.0, false, rng);
        }
        for i in 0..self.players.len() {
            let p = &mut self.players[i];
            if !p.entering {
                continue;
            }
            if p.pos.y.abs() < HALF_W - 1.0 && p.pos.x.abs() < HALF_L {
                p.entering = false;
                continue;
            }
            if any_leaving[p.team as usize] {
                // wartet an der Linie, schaut aufs Feld
                p.want_vel = Vec2::ZERO;
                p.look = Some(std::f32::consts::FRAC_PI_2 * if p.pos.y < 0.0 { 1.0 } else { -1.0 });
            }
        }
    }

    pub fn injure(&mut self, i: usize, sev: Injury) {
        self.players[i].apply_injury(sev);
        self.stoppage_counter += 0.4;
        let s = match sev {
            Injury::Knock { .. } => "knock",
            Injury::Hurt => "hurt",
            Injury::Serious => "serious",
            Injury::None => return,
        };
        let (team, name) = (self.players[i].team, self.players[i].name.clone());
        self.event(GameEvent::Injury {
            team,
            player: name,
            idx: i,
            severity: s,
        });
    }

    // ------------------------------------------------------------ Anzeige

    pub fn hud(&self) -> Hud {
        let (sp_kind, sp_team) = match &self.phase {
            Phase::SetPiece { kind, team, .. } => (Some(kind.name()), Some(*team)),
            _ => (None, None),
        };
        Hud {
            possession: self.possession_team(),
            phase: self.phase.code(),
            half: self.half,
            minute: self.minute(),
            second: (self.clock % 60.0) as u32,
            added: self.added_minutes,
            score: [self.teams[0].score, self.teams[1].score],
            set_piece: sp_kind,
            set_piece_team: sp_team,
            controllers: self
                .controllers
                .iter()
                .map(|c| {
                    let a = c.active.map(|i| &self.players[i]);
                    HudCtl {
                        slot: c.slot,
                        team: c.team,
                        name: a.map(|p| p.name.clone()).unwrap_or_default(),
                        number: a.map(|p| p.number).unwrap_or(0),
                        stamina: a.map(|p| p.stamina).unwrap_or(0.0),
                        max_stamina: a.map(|p| p.max_stamina).unwrap_or(0.0),
                        power: c.charge_display(),
                    }
                })
                .collect(),
            subs_left: [0, 1].map(|t| {
                if self.rules.max_subs < 0 {
                    -1
                } else {
                    (self.rules.max_subs - self.teams[t].subs_used).max(0)
                }
            }),
            wind: [self.env.wind.x, self.env.wind.y],
            wetness: self.env.wetness,
            paused: self.paused,
            stats: [self.teams[0].stats.clone(), self.teams[1].stats.clone()],
        }
    }

    pub fn roster(&self) -> Roster {
        let pinfo = |i: usize| {
            let p = &self.players[i];
            RosterPlayer {
                idx: i,
                name: p.name.clone(),
                number: p.number,
                pos: p.pos_code.clone(),
                stamina: p.stamina,
                max_stamina: p.max_stamina,
                injury: match p.injury {
                    Injury::None => 0,
                    Injury::Knock { .. } => 1,
                    Injury::Hurt => 2,
                    Injury::Serious => 3,
                },
                yellow: p.yellow,
                red: p.red,
                on_pitch: p.on_pitch,
                goals: p.goals,
                ovr: ((p.base_sk.pace
                    + p.base_sk.passing
                    + p.base_sk.shooting
                    + p.base_sk.dribbling
                    + p.base_sk.tackling
                    + p.base_sk.strength)
                    / 6.0
                    * 99.0) as u8,
            }
        };
        Roster {
            teams: [0, 1].map(|t| {
                let ts = &self.teams[t];
                RosterTeam {
                    name: ts.setup.name.clone(),
                    short: ts.setup.short.clone(),
                    formation: ts.setup.formation.clone(),
                    tactics: ts.tactics.clone(),
                    slots: ts.slots.iter().map(|s| s.code.to_string()).collect(),
                    lineup: ts.lineup.iter().map(|o| o.map(pinfo)).collect(),
                    bench: ts.bench.iter().map(|&i| pinfo(i)).collect(),
                    subbed_off: ts
                        .members
                        .iter()
                        .filter(|&&i| {
                            !self.players[i].on_pitch
                                && !ts.bench.contains(&i)
                                && !ts.lineup.contains(&Some(i))
                        })
                        .map(|&i| pinfo(i))
                        .collect(),
                    subs_used: ts.subs_used,
                    pending: self
                        .pending_subs
                        .iter()
                        .filter(|s| s.team as usize == t)
                        .map(|s| [s.off, s.on])
                        .collect(),
                    kit: ts.setup.kit.clone(),
                    gk_kit: ts.setup.gk_kit.clone(),
                }
            }),
            rules: self.rules.clone(),
            puddles: self.env.puddles.clone(),
        }
    }
}

#[derive(Serialize)]
pub struct HudCtl {
    pub slot: u8,
    pub team: u8,
    pub name: String,
    pub number: u8,
    pub stamina: f32,
    pub max_stamina: f32,
    pub power: f32,
}

#[derive(Serialize)]
pub struct Hud {
    pub phase: u8,
    pub half: u8,
    pub minute: u32,
    pub second: u32,
    pub added: u32,
    pub score: [u8; 2],
    pub set_piece: Option<&'static str>,
    pub set_piece_team: Option<u8>,
    pub controllers: Vec<HudCtl>,
    pub subs_left: [i32; 2],
    pub wind: [f32; 2],
    pub wetness: f32,
    pub paused: bool,
    pub stats: [TeamStats; 2],
    /// Team am Ball (für kontextabhängige Tastenhilfe)
    pub possession: Option<u8>,
}

#[derive(Serialize)]
pub struct RosterPlayer {
    pub idx: usize,
    pub name: String,
    pub number: u8,
    pub pos: String,
    pub stamina: f32,
    pub max_stamina: f32,
    pub injury: u8,
    pub yellow: u8,
    pub red: bool,
    pub on_pitch: bool,
    pub goals: u8,
    pub ovr: u8,
}

#[derive(Serialize)]
pub struct RosterTeam {
    pub name: String,
    pub short: String,
    pub formation: String,
    pub tactics: Tactics,
    pub slots: Vec<String>,
    pub lineup: Vec<Option<RosterPlayer>>,
    pub bench: Vec<RosterPlayer>,
    pub subbed_off: Vec<RosterPlayer>,
    pub subs_used: i32,
    pub pending: Vec<[usize; 2]>,
    pub kit: Kit,
    pub gk_kit: Kit,
}

#[derive(Serialize)]
pub struct Roster {
    pub teams: [RosterTeam; 2],
    pub rules: Rules,
    pub puddles: Vec<Puddle>,
}
