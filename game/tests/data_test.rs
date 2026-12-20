use wkick::data::*;
#[test]
fn sample_pack_loads_into_match() {
    let raw = std::fs::read_to_string("../web/data/teams/beispiel-vereine.json").unwrap();
    let v: serde_json::Value = serde_json::from_str(&raw).unwrap();
    let t = &v["teams"][0]["seasons"][0];
    let players: Vec<PlayerDef> = serde_json::from_value(t["players"].clone()).unwrap();
    let kit: Kit = serde_json::from_value(t["kits"]["home"].clone()).unwrap();
    let setup = TeamSetup {
        id: "a".into(),
        name: "A".into(),
        short: "A".into(),
        season: "2014".into(),
        kit: kit.clone(),
        gk_kit: kit,
        players,
        starting: (0..11).collect(),
        bench: (11..23).collect(),
        formation: "4-3-3".into(),
        tactics: Tactics::default(),
    };
    let mut away = setup.clone();
    away.id = "b".into();
    let cfg = MatchConfig {
        home: setup,
        away,
        rules: Rules::default(),
        weather: WeatherConfig::default(),
        seed: 3,
        difficulty: 0.5,
        controllers: vec![],
        training: None,
    };
    let json = serde_json::to_string(&cfg).unwrap();
    let back: MatchConfig = serde_json::from_str(&json).unwrap();
    let mut m = wkick::sim::Match::new(back);
    for _ in 0..600 {
        m.step(wkick::sim::DT);
    }
    let partial = PlayerDef {
        name: "x".into(),
        number: 1,
        pos: "ST".into(),
        alt_pos: vec![],
        foot: None,
        height: None,
        ovr: Some(85),
        attr: Some(serde_json::json!({"pace": 97})),
        look: None,
    };
    let a = partial.resolved_attr();
    assert_eq!(a.pace, 97);
    assert!(a.shooting > 80, "Schuss aus ovr abgeleitet: {}", a.shooting);
}
