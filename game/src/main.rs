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
        controllers: vec![ControllerAssign {
            slot: 0,
            team: 0,
            assist: None,
            hold_ball: None,
        }],
    };
    wkick::bridge::start_match(&serde_json::to_string(&cfg).unwrap(), false)
        .expect("Konfiguration");
    wkick::render::run(None);
}
