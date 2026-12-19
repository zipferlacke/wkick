//! Spielerzustand: Bewegung, Ausdauer, Verletzungen, Karten.
use super::env::*;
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
    Kick,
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
    /// Gewicht (kg) und Wucht 0..1 – siehe data::Physique
    pub weight: f32,
    pub bulk: f32,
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
    pub intent: Intent,
    /// laufende Bewegung aus der Bewegungsdatenbank (PES-artig)
    pub act: Option<Act>,
    /// Laufbewegung aus der Datenbank (GF-Laufen), wenn keine andere Bewegung läuft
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
    /// Körperlage aus der GF-Engine (sim/body.rs) für die Darstellung
    pub pose: Option<Box<super::body::GfPose>>,
}

impl Player {
    pub fn new(team: u8, def_idx: usize, d: &PlayerDef) -> Self {
        let sk = Skills::from_attr(&d.resolved_attr());
        let ph = d.physique();
        Player {
            weight: ph.weight,
            bulk: ph.bulk,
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
            height: ph.height / 100.0,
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
            intent: Intent::Trap,
            act: None,
            look: None,
            requeue_cd: 0.0,
            cele: 0,
            leaving: false,
            entering: false,
            act_cd: 0.0,
            pose: None,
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

        // Körper (Lage, Tempo, Blickrichtung) kommt aus der GF-Figur (sim/body.rs). Ohne Figur
        // (nur in Hilfsrechnungen): einfach dem Wunsch folgen.
        if self.pose.is_none() {
            let top = self.top_speed(has_ball);
            let want = self.want_vel.clamp_length_max(top);
            self.vel += (want - self.vel).clamp_length_max(12.0 * dt);
            if self.vel.length() > 0.3 {
                self.facing = angle_of(self.vel);
            }
            // Schnelle Richtungswechsel auf rutschigem Rasen → Ausrutschen
        }
        let speed = self.vel.length();
        if surface.grip < 0.92 && speed > 6.0 && matches!(self.state, PState::Normal) && (self.want_vel - self.vel).length() > speed * 0.9 && self.vel.dot(self.want_vel) < 0.0 {
            let p = (0.92 - surface.grip) * 0.04 * (1.3 - self.sk.agility) * 60.0 * dt;
            if rng.chance(p) {
                self.state = PState::Fallen { t: 0.9 };
                event = Some(PlayerEvent::Slipped);
            }
        }

        if self.pose.is_none() {
            self.pos += self.vel * dt;
        }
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
                // wer kräftiger/schwerer ist (und schneller), schiebt den anderen weg
                let si = players[i].sk.strength * 0.7 + players[i].bulk * 0.6 + 0.3 + players[i].vel.length() * 0.05;
                let sj = players[j].sk.strength * 0.7 + players[j].bulk * 0.6 + 0.3 + players[j].vel.length() * 0.05;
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
