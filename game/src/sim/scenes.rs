//! Spielszenen zum Prüfen (Tests und Aufnahmen mit WKICK_SCENE): jede Szene stellt eine
//! Situation her und spielt sie mit einem „Regie-Bot“ durch, der wie ein Mensch Tasten drückt.
//! Die Tests in tests/scene_test.rs prüfen danach, ob der Ablauf plausibel war.
use super::control::*;
use super::env::{GOAL_HALF_W, HALF_L, HALF_W};
use super::player::PState;
use super::{Match, SetPieceKind};
use crate::data::*;
use glam::Vec2;

fn demo_team(id: &str, shirt: &str, ovr: u8) -> TeamSetup {
    let pos = [
        "TW", "LV", "IV", "IV", "RV", "LM", "ZM", "ZM", "RM", "ST", "ST", "TW", "IV", "ZM", "LA", "ST", "RV", "ZDM",
    ];
    let players = pos
        .iter()
        .enumerate()
        .map(|(i, p)| PlayerDef {
            name: format!("{} {}", id, i + 1),
            number: (i + 1) as u8,
            pos: p.to_string(),
            alt_pos: vec![],
            foot: None,
            height: None,
            ovr: Some(ovr),
            attr: None,
            look: None,
        })
        .collect();
    let kit = |c: &str| Kit {
        shirt: c.into(),
        shorts: "#ffffff".into(),
        socks: c.into(),
        sleeves: None,
        pattern: None,
        pattern_color: None,
    };
    TeamSetup {
        id: id.into(),
        name: id.into(),
        short: id.chars().take(3).collect(),
        season: "2024".into(),
        kit: kit(shirt),
        gk_kit: kit("#2a2a2a"),
        players,
        starting: (0..11).collect(),
        bench: (11..18).collect(),
        formation: "4-4-2".into(),
        tactics: Tactics::default(),
    }
}

/// Standardspiel für Tests/Szenen: Heim (rot) gegen Gast (blau), klares Wetter.
/// `human`: Platz 0 steuert die Heimmannschaft (sonst Computer gegen Computer).
pub fn config(seed: u64, human: bool) -> MatchConfig {
    config_n(seed, if human { 1 } else { 0 })
}

/// `humans`: 0 = Computer gegen Computer, 1 = Platz 0 steuert Heim, 2 = zusätzlich Platz 1 den Gast
pub fn config_n(seed: u64, humans: u8) -> MatchConfig {
        MatchConfig {
        home: demo_team("Heim", "#c8102e", 80),
        away: demo_team("Gast", "#1d4ed8", 78),
        rules: Rules::default(),
        weather: WeatherConfig { kind: WeatherKind::Clear, intensity: 0.5, wind_speed: 3.0, ..Default::default() },
        seed,
        difficulty: 0.5,
        controllers: (0..humans)
            .map(|k| ControllerAssign {
                slot: k,
                team: k,
                assist: Some("semi".into()),
                hold_ball: None,
                ball_mode: Some("leave".into()),
            })
            .collect(),
        training: None,
    }
}

pub fn new_match(seed: u64, human: bool) -> Match {
    Match::new(config(seed, human))
}

/// Alle Szenen (Name, Beschreibung)
pub const SCENES: &[(&str, &str)] = &[
    ("goalkick_side", "Abstoß: Mannschaft verschiebt auf eine Seite, Torwart schlägt den Ball dorthin, Kopfball-/Annahme-Duell"),
    ("buildup", "Spielaufbau im Mittelfeld mit Pässen und Dribbling"),
    ("throwin_free", "Einwurf: Mitspieler laufen sich frei, Einwurf zum freien Mann"),
    ("substitution", "Doppelwechsel: zwei Spieler gehen an der Mittellinie runter, zwei kommen"),
    ("streaker", "Flitzer läuft übers Feld, Ordner fangen ihn und führen ihn ab"),
    ("attack_goal", "Dribbling vor dem Strafraum, Doppelpass, Schuss ins Tor"),
    ("attack_save", "Dribbling vor dem Strafraum, Pass, Schuss – Torwart hält"),
    ("duel_clean", "Zweikampf: sauberes Tackling, Ball geht an den Gegner"),
    ("feint_shot", "Schussfinte (Trick-Taste + Schuss): Verteidiger grätscht ins Leere, dann Schuss aufs Tor"),
    ("tricks", "Tricks der Reihe nach: Übersteiger, Körpertäuschung, Zurückziehen, Roulette, Hackenpass, Lupfer"),
    ("trick_duel", "Übersteiger gegen einen Verteidiger: er fällt darauf herein, Angreifer geht auf der anderen Seite vorbei"),
    ("nutmeg", "Beinschuss (Trick-Taste + langer Ball): Ball durch die Beine, außen herum laufen, Ball wieder holen"),
    ("juggle", "Hochhalten: Trick-Taste zweimal drücken und halten, erst im Stand, dann im Gehen"),
    ("juggle_volley", "Hochhalten, dann im richtigen Moment Schuss: Volley aufs Tor"),
    ("cross_volley", "Flanke von außen, der Stürmer nimmt den Ball direkt (Volley)"),
    ("backpass", "Rückpass zum Torwart: Steuerung wechselt auf ihn, er darf den Ball nicht in die Hand nehmen"),
    ("keeper_out", "Torwart selbst steuern: Wechsel-Taste bei Gefahr, rauslaufen und Winkel verkürzen"),
    ("duel_yellow", "Zweikampf: Grätsche von hinten in die Beine – Foul, Freistoß (Gelb nur bei harter Grätsche)"),
    ("duel_red", "Zweikampf: Notbremse – Stürmer allein aufs Tor, von hinten umgegrätscht: Rot, Gang in die Kabine"),
];

/// Szene einrichten (nach Match::new). Gibt false zurück, wenn es die Szene nicht gibt.
pub fn setup(m: &mut Match, scene: &str) -> bool {
    let dir = m.teams[0].dir;
    // Vorführszenen: alle gleich gebaut, damit der Ablauf nicht vom (zufälligen) Körperbau abhängt
    for p in m.players.iter_mut() {
        p.bulk = 0.4;
    }
    match scene {
        "throwin" => {
            m.gf_play_now();
            m.set_piece_direct(SetPieceKind::ThrowIn, 0, Vec2::new(-8.0 * dir, 34.0));
        }
        "goalkick" => {
            m.gf_play_now();
            m.set_piece_direct(SetPieceKind::GoalKick, 0, Vec2::new(-dir * 47.0, 6.0));
        }
        "freekick" => {
            m.gf_play_now();
            m.set_piece_direct(SetPieceKind::FreeKick, 0, Vec2::new(dir * 30.0, -4.0));
        }
        "freekick_far" => {
            m.gf_play_now();
            m.set_piece_direct(SetPieceKind::FreeKick, 0, Vec2::new(-dir * 5.0, 12.0));
        }
        "corner" => {
            m.gf_play_now();
            m.set_piece_direct(SetPieceKind::Corner, 0, Vec2::new(dir * 52.5, 34.0));
        }
        "keeper" => {
            m.gf_play_now();
            let k = m.keeper(0).unwrap();
            m.players[k].pos = Vec2::new(-dir * 48.0, 2.0);
            m.give_keeper_ball(k);
        }
        "defend" => {
            m.gf_play_now();
            let o = m.teams[1].lineup[9].unwrap();
            m.players[o].pos = Vec2::new(-dir * 15.0, 5.0);
            m.ball.place(m.players[o].foot_point());
            m.ball.last_touch = Some(o);
            m.ball.last_touch_team = 1;
        }
        "play" => {}
        _ => return false,
    }
    true
}


// --------------------------------------------------------------------------- Regie

/// Spielt eine Szene durch: richtet sie ein und drückt – wo nötig – Tasten wie ein Mensch.
pub struct Director {
    pub scene: String,
    pub t: f32,
    stage: u32,
    stage_t: f32,
    pr: [[u8; N_BTN]; 2],
    /// beteiligte Spieler (je nach Szene: Angreifer, Mitspieler, Verteidiger …)
    pub cast: Vec<usize>,
    pub log: Vec<String>,
    started: bool,
    sub: u8,
    /// Stick-Richtung für das Antippen (beim Start festgehalten – der Spieler dreht sich dabei)
    flick: Vec2,
}

/// Wie viele gesteuerte Plätze die Szene braucht (0 = nur Computer)
pub fn humans_for(scene: &str) -> u8 {
    match scene {
        "attack_goal" | "attack_save" | "feint_shot" | "keeper_out" | "tricks" | "trick_duel" | "nutmeg" | "juggle" | "juggle_volley" | "cross_volley" => 1,
        "duel_clean" | "duel_yellow" | "duel_red" => 2,
        "throwin" | "goalkick" | "freekick" | "freekick_far" | "corner" | "keeper" | "defend" | "play" | "backpass" => 1,
        _ => 0,
    }
}

/// Seed je Szene (die Simulation ist deterministisch – so ist jede Szene reproduzierbar)
pub fn seed_for(scene: &str) -> u64 {
    // zum Ausprobieren anderer Abläufe: WKICK_SEED_TRY=7 cargo test --test scene_test
    if let Some(v) = std::env::var("WKICK_SEED_TRY").ok().and_then(|v| v.parse().ok()) {
        return v;
    }
    match scene {
        "attack_goal" => 16,
        "attack_save" => 3,
        "duel_clean" => 2,
        "duel_yellow" => 2,
        "duel_red" => 2,
        "throwin_free" => 1,
        _ => 42,
    }
}

pub fn scene_match(scene: &str) -> Match {
    Match::new(config_n(seed_for(scene), humans_for(scene)))
}

/// Trick-Szenen: Angreifer mit Ball 30 m vor dem Tor, alle anderen (außer keep) mindestens 18 m weg
fn trick_setup(m: &mut Match, a: usize, keep: &[usize]) {
    let dir = m.teams[0].dir;
    let gx = dir * HALF_L;
    m.gf_play_now();
    let mut all = keep.to_vec();
    all.push(a);
    place_rest_far(m, &all);
    m.players[a].pos = Vec2::new(gx - dir * 30.0, 1.0);
    m.players[a].facing = if dir > 0.0 { 0.0 } else { std::f32::consts::PI };
    let bxy = m.players[a].pos;
    for i in m.all_on_pitch() {
        if !all.contains(&i) && m.players[i].pos.distance(bxy) < 16.0 {
            let away = (m.players[i].pos - bxy).normalize_or(Vec2::Y);
            m.players[i].pos = bxy + away * 18.0;
            m.players[i].pos.y = m.players[i].pos.y.clamp(-HALF_W + 1.0, HALF_W - 1.0);
        }
    }
    if let Some(k) = m.keeper(1) {
        m.players[k].pos = Vec2::new(gx - dir * 1.5, 0.0);
    }
    m.ball.place(m.players[a].foot_point());
    m.ball.last_touch = Some(a);
    m.ball.last_touch_team = 0;
    m.controllers[0].active = Some(a);
    m.lock_selection = true;
}

/// Trick-Eingaben der Showcase-Szene: (Notiz, Stick relativ zur Blickrichtung (vor, links), Taste)
const TRICK_SCRIPT: &[(&str, f32, f32, Option<usize>)] = &[
    ("Übersteiger", 1.0, 0.0, None),
    ("Übersteiger (andere Seite)", 1.0, 0.0, None),
    ("Körpertäuschung nach links", 0.0, 1.0, None),
    ("Körpertäuschung nach rechts", 0.0, -1.0, None),
    ("Ball zurückziehen", -1.0, 0.0, None),
    ("Roulette nach links", -0.6, 0.8, None),
    ("Lupfer", 0.0, 0.0, Some(B_LOB)),
    ("Hackenpass", -1.0, 0.0, Some(B_PASS)),
];

fn place_rest_far(m: &mut Match, keep: &[usize]) {
    // alle anderen in ihre Grundordnung (Anstoß-Aufstellung), Torhüter ins Tor
    for i in m.all_on_pitch() {
        if keep.contains(&i) {
            continue;
        }
        let p = &mut m.players[i];
        p.vel = glam::Vec2::ZERO;
        p.state = PState::Normal;
        p.act = None;
    }
}

impl Director {
    pub fn new(scene: &str) -> Director {
        Director { scene: scene.into(), t: 0.0, stage: 0, stage_t: 0.0, pr: [[0; N_BTN]; 2], cast: vec![], log: vec![], started: false, sub: 0, flick: Vec2::ZERO }
    }

    fn next(&mut self, note: &str) {
        self.stage += 1;
        self.stage_t = 0.0;
        self.log.push(format!("{:5.2} s: {note}", self.t));
    }

    fn press(&mut self, slot: usize, b: usize) {
        self.pr[slot][b] = self.pr[slot][b].wrapping_add(1);
    }

    fn pad(&self, slot: usize, mv: Vec2, held: u8) -> Pad {
        Pad { mv: mv.clamp_length_max(1.0), held, presses: self.pr[slot], aim: Vec2::ZERO }
    }

    /// Szene einrichten (einmal, vor dem ersten Schritt)
    pub fn start(&mut self, m: &mut Match) {
        if self.started {
            return;
        }
        self.started = true;
        let dir = m.teams[0].dir;
        if setup(m, &self.scene) {
            return;
        }
        match self.scene.as_str() {
            "goalkick_side" => {
                m.gf_play_now();
                m.set_piece_direct(SetPieceKind::GoalKick, 0, Vec2::new(-dir * 47.0, 6.0));
            }
            "buildup" => {
                m.gf_play_now();
                let cm = m.teams[0].lineup[6].unwrap();
                m.players[cm].pos = Vec2::new(-dir * 14.0, -2.0);
                m.players[cm].facing = if dir > 0.0 { 0.0 } else { std::f32::consts::PI };
                m.ball.place(m.players[cm].foot_point());
                m.ball.last_touch = Some(cm);
                m.ball.last_touch_team = 0;
                self.cast = vec![cm];
            }
            "throwin_free" => {
                m.gf_play_now();
                m.set_piece_direct(SetPieceKind::ThrowIn, 0, Vec2::new(dir * 8.0, 34.0));
            }
            "substitution" => {
                // Wechsel vormerken, beim nächsten Standard (hier Einwurf) werden sie ausgeführt
                let off1 = m.teams[0].lineup[9].unwrap();
                let off2 = m.teams[0].lineup[5].unwrap();
                let on1 = m.teams[0].bench[3];
                let on2 = m.teams[0].bench[2];
                let _ = m.command(super::Command::Substitute { team: 0, off: off1, on: on1 });
                let _ = m.command(super::Command::Substitute { team: 0, off: off2, on: on2 });
                m.gf_play_now();
                m.set_piece_direct(SetPieceKind::ThrowIn, 1, Vec2::new(-dir * 20.0, -34.0));
                self.cast = vec![off1, off2, on1, on2];
            }
            "streaker" => {
                m.gf_play_now();
                m.set_piece_direct(SetPieceKind::FreeKick, 0, Vec2::new(-dir * 12.0, 8.0));
            }
            "backpass" => {
                // Innenverteidiger 24 m vor dem eigenen Tor spielt zurück zum Torwart
                m.gf_play_now();
                let a = m.teams[0].lineup[2].unwrap();
                let k = m.keeper(0).unwrap();
                place_rest_far(m, &[a, k]);
                let own = -dir * HALF_L;
                m.players[a].pos = Vec2::new(own + dir * 24.0, 3.0);
                m.players[a].facing = if dir > 0.0 { std::f32::consts::PI } else { 0.0 };
                m.players[k].pos = Vec2::new(own + dir * 3.0, 0.0);
                for i in m.all_on_pitch() {
                    if i != a && i != k && m.players[i].pos.distance(m.players[a].pos) < 18.0 {
                        let away = (m.players[i].pos - m.players[a].pos).normalize_or(Vec2::Y);
                        m.players[i].pos = m.players[a].pos + away * 20.0;
                        m.players[i].pos.y = m.players[i].pos.y.clamp(-HALF_W + 1.0, HALF_W - 1.0);
                    }
                }
                m.ball.place(m.players[a].foot_point());
                m.ball.last_touch = Some(a);
                m.ball.last_touch_team = 0;
                m.controllers[0].active = Some(a);
                m.gfm.passive = Some(1);
                self.cast = vec![a, k];
            }
            "attack_goal" | "attack_save" => {
                m.gf_play_now();
                let a = m.teams[0].lineup[9].unwrap();
                let b = m.teams[0].lineup[10].unwrap();
                let gx = dir * HALF_L;
                let keep: Vec<usize> = vec![a, b];
                place_rest_far(m, &keep);
                m.players[a].pos = Vec2::new(gx - dir * 27.0, -4.0);
                m.players[a].facing = if dir > 0.0 { 0.0 } else { std::f32::consts::PI };
                m.players[b].pos = Vec2::new(gx - dir * 19.0, 10.0);
                // Abwehr: zwei Innenverteidiger vor dem Strafraum, Rest weiter weg
                let defs: Vec<usize> = (1..5).filter_map(|k| m.teams[1].lineup[k]).collect();
                // Abwehr aufgerückt/zu weit außen: Angriff in Überzahl durch die Mitte
                let spots = if self.scene == "attack_save" {
                    [Vec2::new(gx - dir * 16.0, -15.0), Vec2::new(gx - dir * 27.0, 22.0), Vec2::new(gx - dir * 12.0, 21.0), Vec2::new(gx - dir * 10.0, -18.0)]
                } else {
                    [Vec2::new(gx - dir * 37.0, -9.0), Vec2::new(gx - dir * 39.0, 7.0), Vec2::new(gx - dir * 14.0, -27.0), Vec2::new(gx - dir * 12.0, 28.0)]
                };
                for (k, &d) in defs.iter().enumerate() {
                    m.players[d].pos = spots[k];
                    m.players[d].facing = if dir > 0.0 { std::f32::consts::PI } else { 0.0 };
                }
                // Mittelfeld des Gegners hinter dem Ball (kommt zu spät)
                for k in 5..11 {
                    if let Some(j) = m.teams[1].lineup[k] {
                        m.players[j].pos = Vec2::new(gx - dir * (38.0 + k as f32 * 2.0), (k as f32 - 7.5) * 7.0);
                    }
                }
                for k in 1..9 {
                    if let Some(j) = m.teams[0].lineup[k] {
                        m.players[j].pos = Vec2::new(gx - dir * (40.0 + k as f32 * 3.0), (k as f32 - 4.5) * 7.0);
                    }
                }
                if let Some(k) = m.keeper(1) {
                    m.players[k].pos = Vec2::new(gx - dir * 1.5, 0.0);
                }
                m.ball.place(m.players[a].foot_point());
                m.ball.last_touch = Some(a);
                m.ball.last_touch_team = 0;
                m.controllers[0].active = Some(a);
                self.cast = vec![a, b];
            }

            "feint_shot" => {
                m.gf_play_now();
                let a = m.teams[0].lineup[9].unwrap();
                let d = m.teams[1].lineup[2].unwrap();
                let gx = dir * HALF_L;
                place_rest_far(m, &[a, d]);
                m.players[a].pos = Vec2::new(gx - dir * 30.0, 1.0);
                m.players[a].facing = if dir > 0.0 { 0.0 } else { std::f32::consts::PI };
                m.players[d].pos = Vec2::new(gx - dir * 22.0, 0.5);
                m.players[d].facing = m.players[a].facing + std::f32::consts::PI;
                let bxy = m.players[a].pos;
                for i in m.all_on_pitch() {
                    if i != a && i != d && m.players[i].pos.distance(bxy) < 16.0 {
                        let away = (m.players[i].pos - bxy).normalize_or(Vec2::Y);
                        m.players[i].pos = bxy + away * 18.0;
                        m.players[i].pos.y = m.players[i].pos.y.clamp(-HALF_W + 1.0, HALF_W - 1.0);
                    }
                }
                if let Some(k) = m.keeper(1) {
                    m.players[k].pos = Vec2::new(gx - dir * 1.5, 0.0);
                }
                m.ball.place(m.players[a].foot_point());
                m.ball.last_touch = Some(a);
                m.ball.last_touch_team = 0;
                m.controllers[0].active = Some(a);
                m.lock_selection = true;
                self.cast = vec![a, d];
            }
            "tricks" | "juggle" => {
                let a = m.teams[0].lineup[9].unwrap();
                let b = m.teams[0].lineup[7].unwrap();
                trick_setup(m, a, &[b]);
                // Mitspieler hinten für den Hackenpass
                m.players[b].pos = m.players[a].pos + Vec2::new(-dir * 10.0, 1.5);
                // Training: Gegner schauen nur zu
                m.gfm.passive = Some(1);
                self.cast = vec![a, b];
            }
            "juggle_volley" => {
                let a = m.teams[0].lineup[9].unwrap();
                trick_setup(m, a, &[]);
                m.players[a].pos = Vec2::new(dir * (HALF_L - 19.0), 2.0);
                m.ball.place(m.players[a].foot_point());
                m.gfm.passive = Some(1);
                // zwei (zuschauende) Verteidiger vor dem Tor, sonst kommt der Torwart wie bei GF im
                // Eins-gegen-eins weit heraus
                for (k, y) in [(2usize, 5.0f32), (3, -5.0)] {
                    let d = m.teams[1].lineup[k].unwrap();
                    m.players[d].pos = Vec2::new(dir * (HALF_L - 8.0), y);
                }
                self.cast = vec![a];
            }
            "cross_volley" => {
                // Flügelspieler rechts an der Strafraumgrenze, Stürmer am Elfmeterpunkt
                let w = m.teams[0].lineup[10].unwrap();
                let s = m.teams[0].lineup[9].unwrap();
                trick_setup(m, w, &[s]);
                m.players[w].pos = Vec2::new(dir * (HALF_L - 14.0), -dir * 24.0);
                m.players[w].facing = if dir > 0.0 { std::f32::consts::FRAC_PI_2 } else { -std::f32::consts::FRAC_PI_2 };
                m.players[s].pos = Vec2::new(dir * (HALF_L - 13.0), -dir * 2.0);
                m.players[s].facing = if dir > 0.0 { 0.0 } else { std::f32::consts::PI };
                m.ball.place(m.players[w].foot_point());
                m.ball.last_touch = Some(w);
                m.lock_selection = false;
                m.gfm.passive = Some(1);
                self.cast = vec![w, s];
            }
            "trick_duel" | "nutmeg" => {
                let a = m.teams[0].lineup[9].unwrap();
                let d = m.teams[1].lineup[2].unwrap();
                trick_setup(m, a, &[d]);
                m.players[d].pos = m.players[a].pos + Vec2::new(dir * 7.0, -0.3);
                m.players[d].facing = m.players[a].facing + std::f32::consts::PI;
                self.cast = vec![a, d];
            }
            "keeper_out" => {
                m.gf_play_now();
                let o = m.teams[1].lineup[9].unwrap();
                let og = m.own_goal(0);
                let me = m.teams[0].lineup[5].unwrap();
                place_rest_far(m, &[o, me]);
                // Gegner läuft allein aufs Tor, mein Spieler hinterher
                m.players[o].pos = og + Vec2::new(dir * 30.0, 6.0);
                m.players[o].facing = if dir > 0.0 { std::f32::consts::PI } else { 0.0 };
                m.players[me].pos = og + Vec2::new(dir * 36.0, 2.0);
                for i in m.all_on_pitch() {
                    if i != o && i != me && m.players[i].team == 0 && m.gf_role(i) != crate::sim::gfm::GfRole::Gk {
                        m.players[i].pos.x = og.x + dir * 45.0;
                    }
                }
                if let Some(k) = m.keeper(0) {
                    m.players[k].pos = og + Vec2::new(dir * 1.0, 0.0);
                }
                m.ball.place(m.players[o].foot_point());
                m.ball.last_touch = Some(o);
                m.ball.last_touch_team = 1;
                m.controllers[0].active = Some(me);
                self.cast = vec![o, me];
            }
            "duel_clean" | "duel_yellow" | "duel_red" => {
                m.gf_play_now();
                let o = m.teams[1].lineup[9].unwrap();
                let d = m.teams[0].lineup[2].unwrap();
                let og = m.own_goal(0);
                place_rest_far(m, &[o, d]);
                // Gegner (Platz 1) läuft mit Ball auf unser Tor
                let (opos, dpos) = match self.scene.as_str() {
                    // frontal: Verteidiger stellt sich
                    "duel_clean" => (Vec2::new(-dir * 8.0, 2.0), Vec2::new(-dir * 20.0, 1.0)),
                    // von hinten im Mittelfeld (andere Verteidiger sichern ab)
                    "duel_yellow" => (Vec2::new(dir * 4.0, -6.0), Vec2::new(dir * 7.0, -5.5)),
                    // durchgebrochen, letzter Mann von hinten
                    _ => (Vec2::new(-dir * 24.0, 3.0), Vec2::new(-dir * 22.8, 3.2)),
                };
                m.players[o].pos = opos;
                m.players[o].facing = if dir > 0.0 { std::f32::consts::PI } else { 0.0 };
                m.players[d].pos = dpos;
                m.players[d].facing = m.players[o].facing + if self.scene == "duel_clean" { std::f32::consts::PI } else { 0.0 };
                if self.scene == "duel_red" {
                    // alle anderen Verteidiger weit weg (aufgerückt)
                    for k in 1..11 {
                        if let Some(j) = m.teams[0].lineup[k] {
                            if j != d {
                                m.players[j].pos = Vec2::new(dir * (6.0 + k as f32 * 2.0), (k as f32 - 5.0) * 6.0);
                            }
                        }
                    }
                } else {
                    // Abwehr steht ordentlich zwischen Ball und Tor
                    for (n, k) in [1usize, 3, 4].iter().enumerate() {
                        if let Some(j) = m.teams[0].lineup[*k] {
                            m.players[j].pos = og + Vec2::new(dir * (22.0 + n as f32), (n as f32 - 1.0) * 10.0);
                        }
                    }
                }
                if let Some(k) = m.keeper(0) {
                    m.players[k].pos = og + Vec2::new(dir * 1.5, 0.0);
                }
                m.ball.place(m.players[o].foot_point());
                if self.scene != "duel_clean" {
                    // Ball vorgelegt: rollt vor dem Angreifer her aufs Tor, Verteidiger kommt von hinten
                    let run = (og - opos).normalize_or_zero();
                    m.players[d].pos = opos - run * 2.4 + Vec2::new(0.0, 0.25);
                    m.ball.place(opos + run * 1.9);
                    m.ball.vel = glam::Vec3::new(run.x, run.y, 0.0) * 4.5;
                }
                m.ball.last_touch = Some(o);
                m.ball.last_touch_team = 1;
                // Unbeteiligte nicht mitten in der Szene (z. B. vom Anstoß am Mittelkreis)
                let bxy = m.ball.xy();
                for i in m.all_on_pitch() {
                    if i != o && i != d && m.players[i].pos.distance(bxy) < 12.0 {
                        let away = (m.players[i].pos - bxy).normalize_or(Vec2::Y);
                        m.players[i].pos = bxy + away * 14.0;
                        m.players[i].pos.y = m.players[i].pos.y.clamp(-HALF_W + 1.0, HALF_W - 1.0);
                    }
                }
                m.controllers[0].active = Some(d);
                m.controllers[1].active = Some(o);
                m.lock_selection = true;
                self.cast = vec![o, d];
            }
            _ => {}
        }
    }

    /// Ein Schritt: Tasten für die gesteuerten Plätze (Platz, Pad)
    pub fn tick(&mut self, m: &mut Match, dt: f32) -> Vec<(u8, Pad)> {
        if !self.started {
            self.start(m);
        }
        self.t += dt;
        self.stage_t += dt;
        let dir = m.teams[0].dir;
        let mut out = vec![];
        match self.scene.as_str() {
            "backpass" => {
                let (a, k) = (self.cast[0], self.cast[1]);
                match self.stage {
                    0 => {
                        out.push((0, self.pad(0, Vec2::ZERO, 0)));
                        if self.t > 0.5 {
                            self.next("bereit");
                        }
                    }
                    1 => {
                        let to_k = (m.players[k].pos - m.players[a].pos).normalize_or_zero();
                        if self.stage_t < 0.02 {
                            self.press(0, B_PASS);
                        }
                        out.push((0, self.pad(0, to_k, if self.stage_t < 0.2 { 1 << B_PASS } else { 0 })));
                        if self.stage_t > 0.3 {
                            self.next("Rückpass zum Torwart");
                        }
                    }
                    2 => {
                        out.push((0, self.pad(0, Vec2::ZERO, 0)));
                        if m.controllers[0].active == Some(k) && !self.log.iter().any(|l| l.contains("übernimmt")) {
                            self.log.push(format!("{:.2}s Steuerung übernimmt Torwart", self.t));
                        }
                        if m.keeper_holding() == Some(k) {
                            self.log.push(format!("{:.2}s FEHLER Torwart nimmt Rückpass auf", self.t));
                            self.next("aufgenommen");
                        }
                    }
                    _ => out.push((0, self.pad(0, Vec2::ZERO, 0))),
                }
            }
            "streaker" => {
                if self.stage == 0 && self.t > 1.5 {
                    m.start_streaker();
                    self.next("Flitzer springt aufs Feld");
                }
            }
            "attack_goal" | "attack_save" => {
                let (a, b) = (self.cast[0], self.cast[1]);
                let gx = dir * HALF_L;
                let active = m.controllers[0].active.unwrap_or(a);
                let me = m.players[active].pos;
                match self.stage {
                    0 => {
                        // Dribbling Richtung Strafraum
                        let to = Vec2::new(gx - dir * 19.0, -3.0) - me;
                        out.push((0, self.pad(0, to.normalize_or_zero(), 0)));
                        // Pass früh genug: die GF-Passbewegung braucht bis zum Trefferbild ~0,4 s
                        if self.stage_t > 0.6 || to.length() < 1.5 {
                            self.next("Pass zum Mitspieler");
                        }
                    }
                    1 => {
                        let to_b = (m.players[b].pos - m.players[a].pos).normalize_or_zero();
                        if self.stage_t < 0.02 {
                            self.press(0, B_PASS);
                        }
                        out.push((0, self.pad(0, to_b, if self.stage_t < 0.12 { 1 << B_PASS } else { 0 })));
                        if self.stage_t > 0.15 {
                            self.next("Mitspieler nimmt an");
                        }
                    }
                    2 => {
                        // Mitspieler läuft Richtung Tor, bis er den Ball hat
                        // GF: Stick unter 0,75 = stehen – also voll in Richtung Tor
                        let to = (Vec2::new(gx, 0.0) - me).normalize_or_zero();
                        out.push((0, self.pad(0, to, 0)));
                        if m.ball.owner == Some(b) && self.stage_t > 0.25 {
                            self.next("Schuss");
                        }
                        if self.stage_t > 3.0 {
                            self.next("Schuss (ohne saubere Annahme)");
                        }
                    }
                    3 => {
                        // Ziel: langes Eck (Tor) bzw. Mitte auf den Torwart (gehalten)
                        // wie am Pad: Stick seitlich = Ecke, Stick neutral = Mitte
                        let to_goal = (Vec2::new(gx, 0.0) - me).normalize_or_zero();
                        let lateral = Vec2::new(-to_goal.y, to_goal.x);
                        let far = if me.y * lateral.y > 0.0 { -1.0 } else { 1.0 };
                        let aim = if self.scene == "attack_goal" { lateral * far * 0.3 } else { Vec2::ZERO };
                        let _ = GOAL_HALF_W;
                        let hold = if self.scene == "attack_goal" { 0.4 } else { 0.22 };
                        if self.stage_t < 0.02 {
                            self.press(0, B_SHOOT);
                        }
                        let held = if self.stage_t < hold { 1 << B_SHOOT } else { 0 };
                        out.push((0, self.pad(0, aim, held)));
                        if self.stage_t > hold + 0.1 {
                            self.next("geschossen");
                        }
                    }
                    _ => out.push((0, self.pad(0, Vec2::ZERO, 0))),
                }
            }

            "feint_shot" => {
                let (a, d) = (self.cast[0], self.cast[1]);
                let gx = dir * HALF_L;
                let me = m.players[a].pos;
                let to_goal = (Vec2::new(gx, 0.0) - me).normalize_or_zero();
                match self.stage {
                    0 => {
                        // aufs Tor zu dribbeln (Trick-Taste gehalten = Ball eng)
                        out.push((0, self.pad(0, to_goal, 1 << B_SKILL)));
                        if m.players[d].pos.distance(m.ball.xy()) < 4.2 || self.stage_t > 4.0 {
                            self.press(0, B_SHOOT);
                            self.next("Schussfinte");
                        }
                    }
                    1 => {
                        out.push((0, self.pad(0, to_goal, if self.stage_t < 0.12 { (1 << B_SKILL) | (1 << B_SHOOT) } else { 1 << B_SKILL })));
                        if self.stage_t > 0.45 {
                            self.next("am Verteidiger vorbei");
                        }
                    }
                    2 => {
                        // seitlich vorbei, dann wieder aufs Tor
                        let side = Vec2::new(-to_goal.y, to_goal.x) * if m.players[d].pos.y > me.y { -1.0 } else { 1.0 };
                        let mv = if self.stage_t < 0.7 { (side * 0.8 + to_goal * 0.6).normalize() } else { to_goal };
                        out.push((0, self.pad(0, mv, 1 << B_SPRINT)));
                        if (Vec2::new(gx, 0.0) - me).length() < 17.0 || self.stage_t > 3.5 {
                            self.press(0, B_SHOOT);
                            self.next("Schuss");
                        }
                    }
                    3 => {
                        let lateral = Vec2::new(-to_goal.y, to_goal.x);
                        out.push((0, self.pad(0, lateral * 0.3, if self.stage_t < 0.35 { 1 << B_SHOOT } else { 0 })));
                    }
                    _ => out.push((0, self.pad(0, Vec2::ZERO, 0))),
                }
            }
            "tricks" => {
                // nach dem Hackenpass steuert man den Mitspieler
                let a = m.controllers[0].active.unwrap_or(self.cast[0]);
                let f = Vec2::from_angle(m.players[a].facing);
                let l = Vec2::new(-f.y, f.x);
                let sk = 1u8 << B_SKILL;
                if self.stage == 0 {
                    // kurz anlaufen, Trick-Taste gehalten
                    out.push((0, self.pad(0, if self.stage_t < 0.6 { f } else { Vec2::ZERO }, sk)));
                    if self.stage_t > 1.3 {
                        self.next("Tricks");
                    }
                } else if let Some(&(note, fw, lf, btn)) = TRICK_SCRIPT.get(self.stage as usize - 1) {
                    // erst zum Ball (falls er weggerollt ist), Stick kurz los, dann antippen
                    let me = m.players[a].pos;
                    let to_ball = m.ball.xy() - me;
                    if self.sub == 0 {
                        let far = to_ball.length() > 0.8 || m.ball.pos.z > 0.3;
                        // zum Ball ohne Trick-Taste (kurzes Stick-Antippen mit Taste wäre schon ein Trick)
                        out.push((0, self.pad(0, if far { to_ball.normalize_or_zero() } else { Vec2::ZERO }, if far { 0 } else { sk })));
                        if (!far && self.stage_t > 0.25) || self.stage_t > 4.0 {
                            self.sub = 1;
                            self.stage_t = 0.0;
                            self.flick = (f * fw + l * lf).normalize_or_zero();
                            self.log.push(format!("{:5.2} s: {note}", self.t));
                            if let Some(b) = btn {
                                self.press(0, b);
                            }
                        }
                    } else {
                        let st = if self.stage_t < 0.25 { self.flick } else { Vec2::ZERO };
                        let held = sk | match btn { Some(b) if self.stage_t < 0.08 => 1 << b, _ => 0 };
                        out.push((0, self.pad(0, st, held)));
                        if self.stage_t > 1.3 {
                            self.stage += 1;
                            self.stage_t = 0.0;
                            self.sub = 0;
                        }
                    }
                } else {
                    out.push((0, self.pad(0, Vec2::ZERO, 0)));
                }
            }
            "trick_duel" => {
                let (a, d) = (self.cast[0], self.cast[1]);
                let f = Vec2::from_angle(m.players[a].facing);
                let sk = 1u8 << B_SKILL;
                let dist = m.players[d].pos.distance(m.players[a].pos);
                match self.stage {
                    0 => {
                        out.push((0, self.pad(0, f, sk)));
                        if dist < 4.4 || self.stage_t > 4.0 {
                            self.next("Übersteiger");
                        }
                    }
                    1 => {
                        // Stick kurz los, dann nach vorn antippen
                        let st = if self.stage_t > 0.08 && self.stage_t < 0.33 { f } else { Vec2::ZERO };
                        out.push((0, self.pad(0, st, sk)));
                        if self.stage_t > 0.6 {
                            self.next("auf der anderen Seite vorbei");
                        }
                    }
                    2 => {
                        // weg von der Seite, auf die der Verteidiger reingefallen ist
                        let l = Vec2::new(-f.y, f.x);
                        let side = if (m.players[d].pos - m.players[a].pos).dot(l) > 0.0 { -1.0 } else { 1.0 };
                        let g = Vec2::new(dir, 0.0);
                        let mv = if self.stage_t < 0.6 { (l * side * 0.8 + g * 0.6).normalize() } else { g };
                        out.push((0, self.pad(0, mv, 1 << B_SPRINT)));
                    }
                    _ => out.push((0, self.pad(0, Vec2::ZERO, 0))),
                }
            }
            "nutmeg" => {
                let (a, d) = (self.cast[0], self.cast[1]);
                let f = Vec2::from_angle(m.players[a].facing);
                let sk = 1u8 << B_SKILL;
                let dist = m.players[d].pos.distance(m.players[a].pos);
                match self.stage {
                    0 => {
                        out.push((0, self.pad(0, f, sk)));
                        if dist < 2.7 || self.stage_t > 4.0 {
                            self.press(0, B_THROUGH);
                            self.next("Beinschuss");
                        }
                    }
                    1 => {
                        out.push((0, self.pad(0, Vec2::ZERO, sk | if self.stage_t < 0.08 { 1 << B_THROUGH } else { 0 })));
                        if self.stage_t > 0.4 {
                            self.next("außen herum");
                        }
                    }
                    2 => {
                        let to_ball = m.ball.xy() - m.players[a].pos;
                        let l = Vec2::new(-to_ball.y, to_ball.x).normalize_or_zero();
                        let side = if (m.players[d].pos - m.players[a].pos).dot(l) > 0.0 { -1.0 } else { 1.0 };
                        let mv = if self.stage_t < 0.45 { (l * side + to_ball.normalize_or_zero() * 0.5).normalize_or_zero() } else { to_ball.normalize_or_zero() };
                        out.push((0, self.pad(0, mv, 1 << B_SPRINT)));
                    }
                    _ => out.push((0, self.pad(0, Vec2::ZERO, 0))),
                }
            }
            "juggle_volley" => {
                let a = self.cast[0];
                let sk = 1u8 << B_SKILL;
                let goal = Vec2::new(dir * HALF_L, 0.0);
                let to_goal = (goal - m.players[a].pos).normalize_or_zero();
                match self.stage {
                    0 => {
                        let held = if self.stage_t < 0.1 || self.stage_t >= 0.2 { sk } else { 0 };
                        out.push((0, self.pad(0, Vec2::ZERO, held)));
                        // nach ein paar Kontakten: Ball fällt in Hüfthöhe → abdrücken
                        if self.stage_t > 2.3 && m.ball.vel.z < 0.5 && m.ball.pos.z > 1.0 {
                            self.press(0, B_SHOOT);
                            self.next("Volley");
                        }
                    }
                    1 => {
                        let held = sk | if self.stage_t < 0.3 { 1 << B_SHOOT } else { 0 };
                        out.push((0, self.pad(0, to_goal, held)));
                        if self.stage_t > 2.5 {
                            self.next("fertig");
                        }
                    }
                    _ => out.push((0, self.pad(0, Vec2::ZERO, 0))),
                }
            }
            "cross_volley" => {
                let (w, s) = (self.cast[0], self.cast[1]);
                let goal = Vec2::new(dir * HALF_L, 0.0);
                match self.stage {
                    0 => {
                        // Flanke zum Stürmer (kurz drücken = halbhoch)
                        let to = (m.players[s].pos - m.players[w].pos).normalize_or_zero();
                        if self.stage_t > 0.3 {
                            self.press(0, B_LOB);
                            self.next("Flanke");
                        }
                        out.push((0, self.pad(0, to, 0)));
                    }
                    1 => {
                        let to = (m.players[s].pos - m.players[w].pos).normalize_or_zero();
                        let held = if self.stage_t < 0.35 { 1 << B_LOB } else { 0 };
                        out.push((0, self.pad(0, to, held)));
                        let flying = m.ball.last_touch == Some(w) && m.ball.pos.z > 0.3;
                        let near = m.ball.xy().distance(m.players[s].pos) < 7.0;
                        if self.stage_t > 0.3 && flying && near {
                            self.press(0, B_SHOOT);
                            self.next("Volley");
                        }
                        if self.stage_t > 4.0 {
                            self.next("keine Flanke");
                        }
                    }
                    2 => {
                        let to_goal = (goal - m.players[s].pos).normalize_or_zero();
                        let held = if self.stage_t < 0.3 { 1 << B_SHOOT } else { 0 };
                        out.push((0, self.pad(0, to_goal, held)));
                    }
                    _ => out.push((0, self.pad(0, Vec2::ZERO, 0))),
                }
            }
            "juggle" => {
                let a = self.cast[0];
                let f = Vec2::from_angle(m.players[a].facing);
                let sk = 1u8 << B_SKILL;
                match self.stage {
                    0 => {
                        // zweimal antippen, dann halten
                        let held = if self.stage_t < 0.1 || self.stage_t >= 0.2 { sk } else { 0 };
                        out.push((0, self.pad(0, Vec2::ZERO, held)));
                        if self.stage_t > 3.5 {
                            self.next("Hochhalten im Gehen");
                        }
                    }
                    1 => {
                        out.push((0, self.pad(0, f, sk)));
                        if self.stage_t > 3.5 {
                            self.next("loslassen");
                        }
                    }
                    _ => out.push((0, self.pad(0, Vec2::ZERO, 0))),
                }
            }
            "keeper_out" => {
                let (o, _me) = (self.cast[0], self.cast[1]);
                let og = m.own_goal(0);
                let gk = m.keeper(0).unwrap();
                match self.stage {
                    0 => {
                        // hinterherlaufen, bei Gefahr Wechsel-Taste → Torwart
                        out.push((0, self.pad(0, (m.players[o].pos - m.players[self.cast[1]].pos).normalize_or_zero(), 1 << B_SPRINT)));
                        if m.players[o].pos.distance(og) < 22.0 {
                            self.press(0, B_SWITCH);
                            self.next("Wechsel auf den Torwart");
                        }
                    }
                    1 => {
                        out.push((0, self.pad(0, Vec2::ZERO, if self.stage_t < 0.05 { 1 << B_SWITCH } else { 0 })));
                        if self.stage_t > 0.1 {
                            self.next(if m.controllers[0].active == Some(gk) { "Torwart läuft raus" } else { "Wechsel nicht geklappt" });
                        }
                    }
                    2 => {
                        // auf den Ball zu (Winkel verkürzen), nah dran: stehen bleiben
                        let to = m.ball.xy() - m.players[gk].pos;
                        let mv = if to.length() > 6.0 { to.normalize_or_zero() } else { Vec2::ZERO };
                        out.push((0, self.pad(0, mv, if to.length() > 9.0 { 1 << B_SPRINT } else { 0 })));
                    }
                    _ => out.push((0, self.pad(0, Vec2::ZERO, 0))),
                }
            }
            "duel_clean" | "duel_yellow" | "duel_red" => {
                let (o, d) = (self.cast[0], self.cast[1]);
                let og = m.own_goal(0);
                // Gegner (Platz 1): dribbelt Richtung Tor (bei Rot: etwas schräg)
                let op = m.players[o].pos;
                let to_goal = (og - op).normalize_or_zero();
                let o_mv = if self.scene == "duel_clean" { to_goal * 0.6 } else { to_goal };
                // gelb: Gegner legt sich den Ball im Sprint vor (Dribbeln + Sprint = GF knockOn)
                let o_held = 0;
                // vorgelegt: dem Ball hinterher
                let o_mv = if self.scene == "duel_clean" { o_mv } else { (m.ball.xy() + m.ball.vel.truncate() * 0.3 - op).normalize_or_zero() };
                out.push((1, self.pad(1, o_mv, o_held)));
                // Verteidiger (Platz 0)
                let dp = m.players[d].pos;
                let bx = m.ball.xy();
                let to_ball = bx - dp;
                match self.stage {
                    0 => {
                        let held = if self.scene == "duel_clean" { 0 } else { 1 << B_SPRINT };
                        // frontal: auf die Linie zwischen Ball und Tor stellen; sonst hinterher
                        let tgt = if self.scene == "duel_clean" { bx + to_goal * 1.0 } else { bx };
                        out.push((0, self.pad(0, (tgt - dp).normalize_or_zero(), held)));
                        // gelb: von hinten in die Beine, wenn der Ball vorgelegt ist (GF pfeift nur,
                        // wenn die Grätsche den Ball nicht zuerst spielt)
                        let to_opp = m.players[o].pos + m.players[o].vel * 0.1 - dp;
                        let ready = match self.scene.as_str() {
                            "duel_clean" => to_ball.length() < 1.5,
                            // Grätsche nur, wenn der Gegner Ballspieler ist (sonst deutet GF die Taste als Schuss)
                            _ => self.t > 0.5 && m.players[o].pos.distance(dp) < 1.3 && to_ball.length() > 1.2 && m.gfm.designated == Some(o),
                        };
                        if ready || self.t > 8.0 {
                            let b = if self.scene == "duel_clean" { B_LOB } else { B_SHOOT };
                            let aim = if self.scene == "duel_clean" { to_ball } else { to_opp };
                            self.press(0, b);
                            out.pop();
                            out.push((0, self.pad(0, aim.normalize_or_zero(), 1 << b)));
                            self.next(if self.scene == "duel_clean" { "Tackling" } else { "Grätsche von hinten" });
                        }
                    }
                    // Taste halten, bis die Figur die Bewegung beginnen kann
                    1 if self.stage_t < 0.3 => {
                        let b = if self.scene == "duel_clean" { B_LOB } else { B_SHOOT };
                        let aim = if self.scene == "duel_clean" { to_ball } else { m.players[o].pos - dp };
                        out.push((0, self.pad(0, aim.normalize_or_zero(), 1 << b)));
                    }
                    _ => out.push((0, self.pad(0, Vec2::ZERO, 0))),
                }
            }
            _ => {}
        }
        out
    }
}

// --------------------------------------------------------------------------- Plausibilität

use crate::gf::animation::BodyPart;
use crate::gf::defines::FunctionType;

/// Plausibilität der GF-Figuren: was man sieht, muss zur Bewegung passen.
#[derive(Default, Debug)]
pub struct MotionStats {
    pub samples: u64,
    /// Spieler auf dem Platz ohne GF-Figur
    pub unanimated: u64,
    /// Körper bewegt sich deutlich anders als die Animation (Füße rutschen)
    pub speed_slip: u64,
    /// Oberkörper kippt im normalen Laufen/Stehen weg (> 50° aus der Senkrechten)
    pub dir_slip: u64,
    /// Sprung der Position in einem Schritt (Teleport, > 0,4 m)
    pub teleports: u64,
}

impl MotionStats {
    pub fn rate(&self, n: u64) -> f32 {
        n as f32 / self.samples.max(1) as f32
    }
}

fn gv(v: crate::gf::math::Vector3) -> glam::Vec3 {
    glam::Vec3::new(v.c[0], v.c[1], v.c[2])
}

pub fn check_step(m: &Match, before: &[glam::Vec2], st: &mut MotionStats) {
    for i in m.all_on_pitch() {
        let p = &m.players[i];
        st.samples += 1;
        if let Some(b) = before.get(i) {
            if b.distance(p.pos) > 0.4 {
                st.teleports += 1;
                if std::env::var("MOTION_LOG").is_ok() {
                    println!("Sprung: Spieler {i} {:.1} m, Phase {:?}, Zustand {:?}", b.distance(p.pos), m.phase.code(), p.state);
                }
            }
        }
        let Some(h) = m.body.body(i) else {
            st.unanimated += 1;
            continue;
        };
        // Körper bewegt sich anders als die Bewegung selbst (Laufweg der Animation): Füße rutschen.
        // GF erlaubt Abweichungen (Sprint aufs eigene Tempo gestreckt, Beine passen sich an) –
        // gezählt wird nur deutlich Sichtbares.
        let am = gv(h.spatial.anim_movement).truncate();
        let pm = gv(h.spatial.physics_movement).truncate();
        let tol = 1.5 + am.length().max(pm.length()) * 0.15;
        if (am - pm).length() > tol {
            st.speed_slip += 1;
            if std::env::var("MOTION_LOG").is_ok() {
                println!("rutscht: Spieler {i} Körper {:.1} Bewegung {:.1} m/s, {}", pm.length(), am.length(), h.current_anim_name());
            }
        }
        let ft = h.current_function_type();
        if matches!(ft, FunctionType::Movement | FunctionType::BallControl) && matches!(p.state, PState::Normal) && !h.current_anim_name().contains("special") {
            let body = gv(h.skel.derived_position(BodyPart::Body));
            let neck = gv(h.skel.derived_position(BodyPart::Neck));
            let up = (neck - body).normalize_or_zero();
            if up.z < 50f32.to_radians().cos() {
                st.dir_slip += 1;
                if std::env::var("MOTION_LOG").is_ok() {
                    println!("kippt: Spieler {i} {:.0}°, {}", up.z.acos().to_degrees(), h.current_anim_name());
                }
            }
        }
    }
}
