use wkick::data::*;
use wkick::sim::*;

pub fn team_pub(id: &str, ovr: u8) -> TeamSetup {
    let pos = [
        "TW", "LV", "IV", "IV", "RV", "LM", "ZM", "ZM", "RM", "ST", "ST", "TW", "IV", "ZM", "LA",
        "ST", "RV", "ZDM",
    ];
    let players: Vec<PlayerDef> = pos
        .iter()
        .enumerate()
        .map(|(i, p)| PlayerDef {
            name: format!("{id} Spieler {}", i + 1),
            number: (i + 1) as u8,
            pos: p.to_string(),
            alt_pos: vec![],
            foot: None,
            height: None,
            ovr: Some(ovr.saturating_sub((i / 11) as u8 * 4)),
            attr: None,
            look: None,
        })
        .collect();
    let kit = Kit {
        shirt: "#c00".into(),
        shorts: "#fff".into(),
        socks: "#c00".into(),
        sleeves: None,
        pattern: None,
        pattern_color: None,
    };
    TeamSetup {
        id: id.into(),
        name: id.into(),
        short: id[..3].to_uppercase(),
        season: "2024".into(),
        kit: kit.clone(),
        gk_kit: kit,
        players,
        starting: (0..11).collect(),
        bench: (11..18).collect(),
        formation: "4-4-2".into(),
        tactics: Tactics::default(),
    }
}

pub fn run(weather: WeatherKind, intensity: f32, seed: u64) -> Match {
    let cfg = MatchConfig {
        home: team_pub("Heim", 78),
        away: team_pub("Gast", 72),
        rules: Rules {
            half_minutes: 1.5,
            ..Rules::default()
        },
        weather: WeatherConfig {
            kind: weather,
            intensity,
            wind_speed: 4.0,
            ..WeatherConfig::default()
        },
        seed,
        difficulty: 0.7,
        controllers: vec![],
        training: None,
    };
    let mut m = Match::new(cfg);
    let mut steps = 0;
    while m.phase != Phase::FullTime && steps < 60 * 60 * 10 {
        m.step(DT);
        steps += 1;
        assert!(m.ball.pos.is_finite(), "Ball NaN bei tick {}", m.tick);
        for p in &m.players {
            assert!(p.pos.is_finite(), "Spieler NaN");
        }
    }
    assert_eq!(m.phase, Phase::FullTime, "Spiel endet nicht");
    m
}

#[test]
fn full_matches() {
    let t = std::time::Instant::now();
    for (w, i, seed) in [
        (WeatherKind::Clear, 0.5, 1),
        (WeatherKind::Rain, 0.9, 2),
        (WeatherKind::Snow, 0.7, 3),
        (WeatherKind::Clear, 0.5, 4),
        (WeatherKind::Fog, 0.5, 5),
    ] {
        let m = run(w, i, seed);
        let mut kinds = std::collections::HashMap::new();
        for e in &m.events {
            let s = format!("{:?}", e);
            let k = s
                .split(|c| c == ' ' || c == '{')
                .next()
                .unwrap()
                .to_string();
            *kinds.entry(k).or_insert(0) += 1;
        }
        let s = &m.teams;
        println!("{:?} {}:{}  Schüsse {}/{}  aufs Tor {}/{}  Pässe {}/{} ok {}/{}  Fouls {}/{}  Ecken {}/{} Abseits {}/{} Ballbesitz {:.0}%  Pfützen {}",
            w, s[0].score, s[1].score, s[0].stats.shots, s[1].stats.shots, s[0].stats.on_target, s[1].stats.on_target,
            s[0].stats.passes, s[1].stats.passes, s[0].stats.passes_ok, s[1].stats.passes_ok, s[0].stats.fouls, s[1].stats.fouls,
            s[0].stats.corners, s[1].stats.corners, s[0].stats.offsides, s[1].stats.offsides,
            100.0 * s[0].stats.possession_ticks as f32 / (s[0].stats.possession_ticks + s[1].stats.possession_ticks).max(1) as f32, m.env.puddles.len());
        println!("   Ereignisse: {:?}", kinds);
    }
    println!("Zeit: {:?}", t.elapsed());
}
