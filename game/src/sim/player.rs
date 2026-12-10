//! Spielerzustand: Bewegung, Ausdauer, Verletzungen, Karten.
use super::env::*;
use super::kick::KickReq;
use super::util::*;
use crate::data::{Attr, PlayerDef};

/// Spielerwerte normalisiert auf 0..1
#[derive(Clone, Debug, Default)]
pub struct Skills {
    pub pace: f32,
    pub accel: f32,
    pub stamina: f32,
    pub strength: f32,
    pub agility: f32,
    pub passing: f32,
    pub vision: f32,
    pub shooting: f32,
    pub curve: f32,
    pub dribbling: f32,
    pub control: f32,
    pub tackling: f32,
    pub marking: f32,
    pub heading: f32,
    pub aggression: f32,
    pub injury_prone: f32,
    pub weak_foot: f32,
    pub gk_diving: f32,
    pub gk_handling: f32,
    pub gk_positioning: f32,
    pub gk_reflexes: f32,
}

impl Skills {
    pub fn from_attr(a: &Attr) -> Self {
        let n = |v: u8| v as f32 / 99.0;
        Skills {
            pace: n(a.pace),
            accel: n(a.accel),
            stamina: n(a.stamina),
            strength: n(a.strength),
            agility: n(a.agility),
            passing: n(a.passing),
            vision: n(a.vision),
            shooting: n(a.shooting),
            curve: n(a.curve),
            dribbling: n(a.dribbling),
            control: n(a.control),
            tackling: n(a.tackling),
            marking: n(a.marking),
            heading: n(a.heading),
            aggression: n(a.aggression),
            injury_prone: n(a.injury_prone),
            weak_foot: (a.weak_foot.clamp(1, 5) as f32 - 1.0) / 4.0,
            gk_diving: n(a.gk_diving),
            gk_handling: n(a.gk_handling),
            gk_positioning: n(a.gk_positioning),
            gk_reflexes: n(a.gk_reflexes),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Injury {
    None,
    /// leichter Schlag: humpelt eine Weile
    Knock {
        remaining: f32,
    },
    /// spielt angeschlagen weiter (Werte reduziert)
    Hurt,
    /// muss raus
    Serious,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PState {
    Normal,
    /// Schuss-/Passbewegung
    Kicking {
        t: f32,
    },
    /// Stehendes Tackling
    Tackle {
        t: f32,
    },
    /// Grätsche
    Slide {
        t: f32,
        dir: Vec2,
    },
    /// liegt am Boden
    Fallen {
        t: f32,
    },
    /// Torwart-Hechtsprung
    Dive {
        t: f32,
        dir: Vec2,
        height: f32,
    },
    /// Kopfball-Sprung
    Jump {
        t: f32,
    },
    Celebrate {
        t: f32,
    },
}

impl PState {
    pub fn code(&self) -> u8 {
        match self {
            PState::Normal => 0,
            PState::Kicking { .. } => 1,
            PState::Tackle { .. } => 2,
            PState::Slide { .. } => 3,
            PState::Fallen { .. } => 4,
            PState::Dive { .. } => 5,
            PState::Jump { .. } => 6,
            PState::Celebrate { .. } => 7,
        }
    }
    pub fn busy(&self) -> bool {
        !matches!(self, PState::Normal)
    }
}

/// Was der Spieler beim nächsten Ballkontakt tun will.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Intent {
    /// Ball annehmen / stoppen
    Trap,
    /// Ball in Richtung vortreiben (Richtung, Vorlage-Stärke 0..1)
    Dribble(Vec2, f32),
    /// Ball mit der Sohle zurückziehen (Stärke 0..1)
    DragBack(f32),
    /// Ball hochhalten / anlupfen
    Juggle,
    /// wegschlagen, egal wohin (Notfall)
    Clear,
    /// Ball bewusst nicht berühren (Modus „Ball-Taste halten“, Taste losgelassen)
    Leave,
}

/// Was eine laufende Bewegung (aus der Bewegungsdatenbank) bewirkt
#[derive(Clone, Copy, Debug)]
pub enum ActKind {
    /// Drehung, Antritt, Abbremsen – ohne Ball
    Move,
    /// mit Ball am Fuß: Drehung/Mitnahme mit Kontakt
    Carry,
    /// Pass/Schuss/Flanke: beim Kontakt wird geschossen
    Kick(super::kick::KickReq),
    /// Ballannahme
    Trap,
    /// nur Darstellung (Zweikampf, Grätsche, Stolpern, Jubel) – Simulation läuft wie gehabt
    Show,
}

/// Laufende Bewegung: Spieler folgt Laufweg und Drehung der Animation, Kontakt zum Trefferzeitpunkt.
#[derive(Clone, Copy, Debug)]
pub struct Act {
    pub id: u16,
    pub t: f32,
    pub rate: f32,
    /// Startpunkt und -ausrichtung der Bewegung
    pub base: Vec2,
    pub base_facing: f32,
    /// Versatz, der bis zum Kontakt eingearbeitet wird (Spieler trifft den Ball genau)
    pub offset: Vec2,
    pub kind: ActKind,
    pub touched: bool,
    /// Laufweg/Drehung steuern den Spieler (sonst nur Animation)
    pub driven: bool,
}

#[derive(Clone, Debug)]
pub struct Player {
    pub team: u8,
    pub def_idx: usize,
    pub name: String,
    pub number: u8,
    pub pos_code: String,
    pub is_gk: bool,
    pub left_foot: bool,
    pub height: f32,
    pub sk: Skills,
    pub base_sk: Skills,

    pub pos: Vec2,
    pub vel: Vec2,
    pub facing: f32,
    pub z: f32,
    /// gewünschte Geschwindigkeit (KI/Mensch setzen das)
    pub want_vel: Vec2,
    pub sprint: bool,

    /// kurzfristige Ausdauer (Sprints), 0..1
    pub stamina: f32,
    /// Sprint-Reserve (0..1): ein voller Sprint hält ~6–8 s, Erholung dauert ~30 s
    pub sprint_energy: f32,
    /// langfristige Ermüdung über das Spiel, Obergrenze für `stamina`
    pub max_stamina: f32,
    pub injury: Injury,
    pub yellow: u8,
    pub red: bool,
    pub on_pitch: bool,
    /// Formations-Slot (0..10) wenn auf dem Platz
    pub slot: usize,
    pub state: PState,
    /// Zeit, bis der Spieler den Ball wieder berühren kann
    pub touch_cd: f32,
    pub human: Option<u8>,
    /// Laufanimation
    pub anim: f32,
    pub fouls: u8,
    pub goals: u8,
    /// Merker: KI soll einen Lauf in die Tiefe machen
    pub run_target: Option<Vec2>,
    pub run_t: f32,
    /// Pause bis zum nächsten Lauf in die Tiefe
    pub run_cd: f32,
    /// wie lange er den Ballführenden schon stellt (verzögern statt reingehen)
    pub jockey_t: f32,
    /// schlendert gerade (eigene Geh-Aufnahme statt GF-Laufbewegung)
    pub strolling: bool,
    /// Bewegung im Stand (nie wie angewurzelt): Ankerpunkt, Ziel-Versatz, Zeit bis zum Wechsel
    pub fid_anchor: Option<Vec2>,
    pub fid_off: Vec2,
    pub fid_t: f32,
    /// in diesem Bild nicht herumtrippeln (Mensch steuert, Schütze am Ball)
    pub no_fidget: bool,
    /// Unterbrechung: was er gerade macht (0 = noch nichts, 1 = Gruppe, 2 = trinken, 3 = Torwart am Tor)
    pub hold_plan: u8,
    pub hold_spot: Vec2,
    pub hold_t: f32,
    /// vorgemerkter Schuss/Pass, wird beim nächsten Ballkontakt ausgeführt (mit Restzeit)
    pub pending: Option<(KickReq, f32)>,
    pub intent: Intent,
    /// laufende Bewegung aus der Bewegungsdatenbank (PES-artig)
    pub act: Option<Act>,
    /// Laufbewegung aus der Datenbank (GF-Laufen), wenn keine andere Bewegung läuft
    pub loco: Option<super::loco::Loco>,
    /// gewünschte Blickrichtung für dieses Bild (z. B. zum Ball); wird nach update gelöscht
    pub look: Option<f32>,
    pub requeue_cd: f32,
    /// Jubel/Enttäuschung nach einem Tor schon gezeigt
    pub cele: u8,
    /// Auswechslung: geht gerade vom Platz bzw. wartet an der Seitenlinie / kommt herein
    pub leaving: bool,
    pub entering: bool,
    /// Pause bis zur nächsten Dreh-/Antrittsbewegung (keine Ketten)
    pub act_cd: f32,
}

impl Player {
    pub fn new(team: u8, def_idx: usize, d: &PlayerDef) -> Self {
        let sk = Skills::from_attr(&d.resolved_attr());
        Player {
            team,
            def_idx,
            name: d.name.clone(),
            number: d.number,
            pos_code: d.pos.clone(),
            is_gk: d.pos == "TW",
            left_foot: d
                .foot
                .as_deref()
                .map(|f| f.starts_with('L') || f.starts_with('l'))
                .unwrap_or(false),
            height: d.height.map(|h| h as f32 / 100.0).unwrap_or(1.82),
            base_sk: sk.clone(),
            sk,
            pos: Vec2::ZERO,
            vel: Vec2::ZERO,
            facing: 0.0,
            z: 0.0,
            want_vel: Vec2::ZERO,
            sprint: false,
            stamina: 1.0,
            sprint_energy: 1.0,
            max_stamina: 1.0,
            injury: Injury::None,
            yellow: 0,
            red: false,
            on_pitch: false,
            slot: 0,
            state: PState::Normal,
            touch_cd: 0.0,
            human: None,
            anim: 0.0,
            fouls: 0,
            goals: 0,
            run_target: None,
            run_t: 0.0,
            run_cd: 0.0,
            jockey_t: 0.0,
            strolling: false,
            fid_anchor: None,
            fid_off: Vec2::ZERO,
            fid_t: 0.0,
            no_fidget: false,
            hold_plan: 0,
            hold_spot: Vec2::ZERO,
            hold_t: 0.0,
            pending: None,
            intent: Intent::Trap,
            act: None,
            loco: None,
            look: None,
            requeue_cd: 0.0,
            cele: 0,
            leaving: false,
            entering: false,
            act_cd: 0.0,
        }
    }

    /// Mittelpunkt der Fuß-Reichweite (etwas vor dem Körper)
    pub fn foot_point(&self) -> Vec2 {
        self.pos + self.facing_dir() * 0.32
    }

    pub fn facing_dir(&self) -> Vec2 {
        Vec2::new(self.facing.cos(), self.facing.sin())
    }

    /// Ermüdungsfaktor für Fähigkeiten (1 = frisch)
    pub fn fatigue_factor(&self) -> f32 {
        0.78 + 0.22 * self.stamina.min(self.max_stamina)
    }

    pub fn top_speed(&self, with_ball: bool) -> f32 {
        let mut v = 5.6 + self.sk.pace * 3.9;
        v *= 0.82 + 0.18 * self.stamina;
        v *= 0.9 + 0.1 * self.max_stamina;
        if with_ball {
            // mit Ball langsamer – im Sprint deutlich (sonst läuft man jedem davon)
            v *= if self.sprint { 0.8 + 0.08 * self.sk.dribbling } else { 0.88 + 0.06 * self.sk.dribbling };
        }
        match self.injury {
            Injury::Knock { .. } => v *= 0.72,
            Injury::Hurt => v *= 0.85,
            Injury::Serious => v *= 0.4,
            Injury::None => {}
        }
        let jog = v * 0.72;
        if !self.sprint {
            return jog;
        }
        // Sprint nur mit Reserve: ist sie leer, bleibt nur noch zügiges Laufen
        let e = (self.sprint_energy / 0.35).clamp(0.0, 1.0);
        jog + (v - jog) * e * e * (3.0 - 2.0 * e)
    }

    pub fn can_act(&self) -> bool {
        self.on_pitch && !self.state.busy()
    }

    /// Bewegung, Ausdauer und Zustände aktualisieren.
    /// `game_dt` = vergangene Spielzeit (für Langzeit-Ermüdung).
    pub fn update(
        &mut self,
        env: &Environment,
        dt: f32,
        game_dt: f32,
        has_ball: bool,
        rng: &mut Rng,
    ) -> Option<PlayerEvent> {
        let mut event = None;
        let surface = env.surface_at(self.pos);
        self.touch_cd = (self.touch_cd - dt).max(0.0);
        self.act_cd = (self.act_cd - dt).max(0.0);
        if let Some((_, ttl)) = &mut self.pending {
            *ttl -= dt;
            if *ttl <= 0.0 {
                self.pending = None;
            }
        }

        // Zustandsmaschine
        match &mut self.state {
            PState::Kicking { t }
            | PState::Tackle { t }
            | PState::Jump { t }
            | PState::Celebrate { t } => {
                *t -= dt;
                if *t <= 0.0 {
                    self.state = PState::Normal;
                }
            }
            PState::Fallen { t } => {
                *t -= dt;
                self.vel *= (-4.0 * dt).exp();
                if *t <= 0.0 {
                    self.state = PState::Normal;
                }
            }
            PState::Slide { t, dir } => {
                *t -= dt;
                // auf nassem Rasen rutscht man weiter
                let fr = lerp(5.0, 2.6, env.wetness) + env.snow * 3.0;
                let sp = (self.vel.length() - fr * dt).max(0.0);
                self.vel = *dir * sp;
                if *t <= 0.0 {
                    self.state = PState::Fallen { t: 0.45 };
                }
            }
            PState::Dive { t, .. } => {
                *t -= dt;
                self.vel *= (-2.5 * dt).exp();
                if *t <= 0.0 {
                    self.state = PState::Fallen { t: 0.5 };
                    self.z = 0.0;
                }
            }
            PState::Normal => {}
        }

        if let Injury::Knock { remaining } = &mut self.injury {
            *remaining -= game_dt;
            if *remaining <= 0.0 {
                self.injury = Injury::None;
            }
        }

        self.strolling = false;
        let driven = self.act.map(|a| a.driven).unwrap_or(false);
        let show = self.act.filter(|a| matches!(a.kind, ActKind::Show));
        if driven {
            // Bewegung aus der Animation: Laufweg/Drehung setzt act_step direkt
            self.vel = self.want_vel;
            self.loco = None;
        } else if let Some(a) = show.filter(|_| !matches!(self.state, PState::Slide { .. } | PState::Dive { .. })) {
            // Darstellung (Zweikampf, Stolpern, Jubel): der Körper folgt genau der Bewegung –
            // Laufweg und Drehung aus der Animation, kein Rutschen in einer Pose
            let info = super::anims::get(a.id);
            let h = 0.02;
            let t = a.t.min(info.dur);
            let (t0, t1) = ((t - h).max(0.0), (t + h).min(info.dur));
            let rv = if t1 > t0 { (info.root(t1) - info.root(t0)) / (t1 - t0) } else { Vec2::ZERO };
            let target = super::anims::rotate(rv, a.base_facing);
            self.vel += (target - self.vel).clamp_length_max(30.0 * dt);
            self.facing = wrap_angle(a.base_facing + info.yaw_at(t));
            self.loco = None;
        } else if matches!(
            self.state,
            PState::Normal | PState::Kicking { .. } | PState::Tackle { .. } | PState::Jump { .. }
        ) {
            let top = self.top_speed(has_ball);
            let mut want = self.want_vel.clamp_length_max(top);
            if !matches!(self.state, PState::Normal) {
                want *= 0.35;
            }
            // Beschleunigen: wie in GF über die Übergangsbewegungen (Stand → Dribbeln → Laufen →
            // Sprint, je 0,25 s) – keine zusätzliche Bremse, sonst laufen die Beine schneller als der Körper
            // langsamer als ein Schritt geht nicht (Stand-Animation bewegt sich nicht):
            // kleine Wege also mit echten kleinen Schritten
            let wl = want.length();
            if wl > 0.3 && wl < 0.9 {
                want = want / wl * 0.9;
            }
            // Niemand steht wie angewurzelt: kleine Schritte, Gewicht verlagern, wieder zurück
            if want.length() < 0.35 && !has_ball && !self.no_fidget && matches!(self.state, PState::Normal) {
                let anchor = *self.fid_anchor.get_or_insert(self.pos);
                self.fid_t -= dt;
                if self.fid_t <= 0.0 {
                    if rng.chance(0.62) {
                        self.fid_off = self.fid_off * 0.5;
                        self.fid_t = rng.range(1.5, 3.5);
                    } else {
                        let a = rng.range(0.0, std::f32::consts::TAU);
                        self.fid_off = Vec2::new(a.cos(), a.sin()) * rng.range(0.35, 1.0);
                        self.fid_t = rng.range(1.2, 2.4);
                    }
                }
                let to = anchor + self.fid_off - self.pos;
                if to.length() > 0.25 {
                    // unter ~0,6 m/s gibt es keinen Schritt (Stand-Animation) – also kleine, echte Schritte
                    want = to.normalize() * (to.length() * 1.6).clamp(0.9, 1.3);
                }
            } else {
                self.fid_anchor = None;
            }
            self.no_fidget = false;
            // Schnelle Richtungswechsel auf rutschigem Rasen → Ausrutschen
            let speed = self.vel.length();
            if surface.grip < 0.92 && speed > 6.0 && (want - self.vel).length() > speed * 0.9 && self.vel.dot(want) < 0.0 {
                let p = (0.92 - surface.grip) * 0.04 * (1.3 - self.sk.agility) * 60.0 * dt;
                if rng.chance(p) {
                    self.state = PState::Fallen { t: 0.9 };
                    event = Some(PlayerEvent::Slipped);
                }
            }
            // Schlendern (Unterbrechung, Positionskorrektur, Gewicht verlagern): GF kennt kein Gehen
            // unter Dribbeltempo – die Beine würden im Dribbeltakt unter einem langsamen Körper
            // laufen. Hier übernimmt die eigene Geh-Aufnahme (Motion Capture, ~1,5 m/s).
            let stroll = !has_ball && matches!(self.state, PState::Normal) && want.length() < 1.6 && self.vel.length() < 2.2;
            self.strolling = stroll;
            if stroll {
                self.loco = None;
                let dv = (want - self.vel).clamp_length_max(3.5 * dt);
                self.vel += dv;
                let tgt = self.look.or(if self.vel.length() > 0.3 { Some(angle_of(self.vel)) } else { None });
                if let Some(a) = tgt {
                    self.facing = wrap_angle(self.facing + wrap_angle(a - self.facing).clamp(-2.5 * dt, 2.5 * dt));
                }
            } else {
                // Laufen wie in GF: immer eine passende Bewegung aus der Datenbank
                self.requeue_cd = (self.requeue_cd - dt).max(0.0);
                let need = self.loco.map(|l| super::loco::done(&l)).unwrap_or(true);
                let requeue = !need
                    && self.requeue_cd <= 0.0
                    && self.loco.map(|l| {
                        let dur = super::anims::get(l.id).dur;
                        l.t > 0.04 && dur - l.t > 0.08 && super::loco::wants_requeue(&l, want)
                    }).unwrap_or(false)
                    // aufgehalten (Gedränge, Mauer, angekommen): Beine nicht weiterlaufen lassen
                    || !need && self.loco.map(|l| l.t > 0.06 && super::loco::anim_speed(&l) > 2.0 && self.vel.length() < super::loco::anim_speed(&l) * 0.45).unwrap_or(false);
                if need || requeue {
                    let q = super::loco::Query { facing: self.facing, vel: self.vel, want, look: self.look };
                    if let Some((id, sm)) = super::loco::select(&q) {
                        let take = need || self.loco.map(|l| {
                            // nur wechseln, wenn die neue Bewegung woanders hinführt (GF: anderer „Quadrant“)
                            let (Some(a), Some(b)) = (super::loco::find(l.id), super::loco::find(id)) else { return true };
                            let wa = l.base_facing + a.out_ang + l.smuggle;
                            let wb = self.facing + b.out_ang + sm;
                            a.cout != b.cout || (b.cout > 0 && wrap_angle(wa - wb).abs() > 0.35)
                        }).unwrap_or(true);
                        if take {
                            self.loco = Some(super::loco::start(id, sm, self.facing, want));
                            if requeue {
                                self.requeue_cd = 0.22;
                            }
                        } else if let Some(l) = &mut self.loco {
                            l.want_at = want;
                            self.requeue_cd = 0.1;
                        }
                    }
                }
                if let Some(l) = &mut self.loco {
                    let (v, dturn) = super::loco::step(l, self.vel, want, top, dt);
                    self.vel = v;
                    self.facing = wrap_angle(self.facing + dturn);
                }
            }
        } else {
            self.loco = None;
        }
        self.look = None;

        self.pos += self.vel * dt;
        // Spielfeldbegrenzung (Werbebanden)
        self.pos.x = self.pos.x.clamp(-HALF_L - 4.0, HALF_L + 4.0);
        self.pos.y = self.pos.y.clamp(-HALF_W - 4.0, HALF_W + 4.0);

        let speed = self.vel.length();
        self.anim += speed * dt * 1.6;

        // Ausdauer
        let heat = env.heat_factor();
        let sprinting = self.sprint && speed > 6.0;
        // Sprint-Reserve: schnell leer, langsam wieder voll (im Stehen/Gehen am schnellsten)
        if speed > 6.3 {
            self.sprint_energy -= dt * (0.17 - self.sk.stamina * 0.05) * heat;
        } else if speed > 4.5 {
            self.sprint_energy += dt * 0.008;
        } else if speed > 2.0 {
            self.sprint_energy += dt * 0.022 * (0.6 + 0.4 * self.max_stamina);
        } else {
            self.sprint_energy += dt * 0.035 * (0.6 + 0.4 * self.max_stamina);
        }
        self.sprint_energy = self.sprint_energy.clamp(0.0, 1.0);
        if sprinting {
            self.stamina -= dt * 0.03 * (1.35 - self.sk.stamina * 0.7) * heat;
        } else if speed > 3.5 {
            self.stamina += dt * 0.006;
        } else {
            self.stamina += dt * 0.022;
        }
        // Langzeit-Ermüdung, abhängig von Laufleistung und Spielzeit
        let load = if sprinting {
            2.2
        } else if speed > 3.5 {
            1.0
        } else {
            0.35
        };
        self.max_stamina -= game_dt / 5400.0 * 0.32 * load * (1.25 - self.sk.stamina * 0.55) * heat;
        self.max_stamina = self.max_stamina.clamp(0.3, 1.0);
        self.stamina = self.stamina.clamp(0.0, self.max_stamina);

        // Verletzung ohne Gegnereinwirkung (Muskel) – selten, häufiger bei Erschöpfung
        if sprinting && self.injury == Injury::None {
            let p = game_dt / 5400.0
                * 0.04
                * (1.0 - self.max_stamina)
                * (0.3 + self.sk.injury_prone)
                * heat;
            if rng.chance(p) {
                event = Some(PlayerEvent::MuscleInjury);
            }
        }
        event
    }

    pub fn apply_injury(&mut self, inj: Injury) {
        match inj {
            Injury::Hurt => {
                self.sk.pace *= 0.85;
                self.sk.accel *= 0.85;
                self.sk.agility *= 0.85;
                self.sk.shooting *= 0.92;
            }
            Injury::Serious => {
                self.sk.pace *= 0.5;
                self.sk.accel *= 0.5;
            }
            _ => {}
        }
        // schwerere Verletzung überschreibt leichtere
        let rank = |i: &Injury| match i {
            Injury::None => 0,
            Injury::Knock { .. } => 1,
            Injury::Hurt => 2,
            Injury::Serious => 3,
        };
        if rank(&inj) >= rank(&self.injury) {
            self.injury = inj;
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PlayerEvent {
    Slipped,
    MuscleInjury,
}

/// Spieler stoßen sich gegenseitig weg (Körperkontakt, Stärke zählt).
pub fn resolve_collisions(players: &mut [Player]) -> Vec<(usize, usize, f32)> {
    let mut contacts = vec![];
    let n = players.len();
    for i in 0..n {
        if !players[i].on_pitch {
            continue;
        }
        for j in (i + 1)..n {
            if !players[j].on_pitch {
                continue;
            }
            let d = players[j].pos - players[i].pos;
            let dist = d.length();
            let min = 0.62;
            if dist < min && dist > 1e-4 {
                let nrm = d / dist;
                let overlap = min - dist;
                let si = players[i].sk.strength + 0.3 + players[i].vel.length() * 0.05;
                let sj = players[j].sk.strength + 0.3 + players[j].vel.length() * 0.05;
                let wi = sj / (si + sj);
                let wj = si / (si + sj);
                players[i].pos -= nrm * overlap * wi;
                players[j].pos += nrm * overlap * wj;
                let rel = (players[j].vel - players[i].vel).dot(nrm);
                if rel < 0.0 {
                    players[i].vel += nrm * rel * wi * 0.6;
                    players[j].vel -= nrm * rel * wj * 0.6;
                }
                contacts.push((i, j, -rel));
            }
        }
    }
    contacts
}
