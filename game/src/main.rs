//! Native Entwicklerversion: startet direkt ein Testspiel.
//! Steuerung Spieler 1: WASD, Shift = Sprint, J Pass, K Schuss, L Lupfer/Flanke,
//! I Steilpass, Q Spielerwechsel, E Effet. Spieler 2: Pfeiltasten + Ziffernblock.
//! C wechselt die Kamera.
use wkick::data::*;

fn demo_team(id: &str, shirt: &str, ovr: u8) -> TeamSetup {
    let pos = [
        "TW", "LV", "IV", "IV", "RV", "LM", "ZM", "ZM", "RM", "ST", "ST", "TW", "IV", "ZM", "LA",
        "ST", "RV", "ZDM",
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

fn main() {
    // Wetter zum Testen per Umgebungsvariable: WKICK_WEATHER=clear|cloudy|rain|snow|fog, WKICK_TIME=day|evening|night
    let kind = match std::env::var("WKICK_WEATHER").as_deref() {
        Ok("clear") => WeatherKind::Clear,
        Ok("cloudy") => WeatherKind::Cloudy,
        Ok("snow") => WeatherKind::Snow,
        Ok("fog") => WeatherKind::Fog,
        _ => WeatherKind::Rain,
    };
    let time = match std::env::var("WKICK_TIME").as_deref() {
        Ok("evening") => TimeOfDay::Evening,
        Ok("night") => TimeOfDay::Night,
        _ => TimeOfDay::Day,
    };
    let cfg = MatchConfig {
        home: demo_team("Heim", "#c8102e", 80),
        away: demo_team("Gast", "#1d4ed8", 78),
        rules: Rules::default(),
        weather: WeatherConfig {
            kind,
            time,
            intensity: 0.8,
            wind_speed: 5.0,
            ..Default::default()
        },
        seed: 42,
        difficulty: 0.5,
        // WKICK_CPU=1: Computer gegen Computer (zum Zuschauen/Testen)
        controllers: if std::env::var("WKICK_CPU").is_ok() {
            vec![]
        } else {
            vec![ControllerAssign {
                slot: 0,
                team: 0,
                // wie im Spiel voreingestellt: halbe Passhilfe, Ball-Modus „liegen lassen“
                assist: Some("semi".into()),
                hold_ball: None,
                ball_mode: Some("leave".into()),
            }]
        },
        // Entwicklung: WKICK_TRAINING=basics|wall|two_vs_three startet eine Übung
        training: std::env::var("WKICK_TRAINING").ok(),
    };
    // Szene aus sim/scenes.rs: deren Aufstellung/Steuerung
    let scene = std::env::var("WKICK_SCENE").unwrap_or_default();
    let cfg = if wkick::sim::scenes::SCENES.iter().any(|(n, _)| *n == scene) {
        // genau wie im Test (gleiches Wetter, gleicher Seed) – die Aufnahme zeigt denselben Ablauf
        wkick::sim::scenes::config_n(wkick::sim::scenes::seed_for(&scene), wkick::sim::scenes::humans_for(&scene))
    } else {
        cfg
    };
    // WKICK_PREVIEW=datei.json: nur die Editor-Vorschau einer Figur zeigen (kein Spiel)
    if let Ok(f) = std::env::var("WKICK_PREVIEW") {
        let json = std::fs::read_to_string(f).expect("Vorschau-Datei");
        wkick::bridge::preview(&json);
        wkick::bridge::preview_view(0.0, std::env::var("WKICK_ZOOM").is_ok());
    } else {
        wkick::bridge::start_match(&serde_json::to_string(&cfg).unwrap(), false)
            .expect("Konfiguration");
    }
    wkick::render::run(None);
}
