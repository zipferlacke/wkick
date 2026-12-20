//! Echte Ligen (web/data/teams/real, gebaut mit scripts/data/build_leagues.py): jedes Team jeder
//! Saison lässt sich laden, und Stärke wirkt sich im Spiel aus (Spitzenteam gegen Absteiger).
//! Ohne die Pakete (nicht im Repo) wird der Test übersprungen.
use wkick::data::*;
use wkick::sim::{Match, Phase, DT};

fn packs() -> Vec<serde_json::Value> {
    let dir = "../web/data/teams/real";
    let Ok(rd) = std::fs::read_dir(dir) else { return vec![] };
    let mut v = vec![];
    for e in rd.flatten() {
        if e.path().extension().map(|x| x == "json").unwrap_or(false) {
            v.push(serde_json::from_str(&std::fs::read_to_string(e.path()).unwrap()).unwrap());
        }
    }
    v
}

fn setup(team: &serde_json::Value, season: &serde_json::Value) -> TeamSetup {
    let players: Vec<PlayerDef> = serde_json::from_value(season["players"].clone()).expect("Spieler lesbar");
    let kit: Kit = serde_json::from_value(season["kits"]["home"].clone()).unwrap();
    let gk_kit: Kit = serde_json::from_value(season["kits"]["gk"].clone()).unwrap();
    // beste Elf: bester Torwart + 10 beste Feldspieler
    let mut idx: Vec<usize> = (0..players.len()).collect();
    idx.sort_by_key(|&i| -(players[i].ovr.unwrap_or(60) as i32));
    let gk = *idx.iter().find(|&&i| players[i].pos == "TW").expect("Torwart");
    let mut starting = vec![gk];
    starting.extend(idx.iter().copied().filter(|&i| players[i].pos != "TW").take(10));
    let bench: Vec<usize> = idx.iter().copied().filter(|i| !starting.contains(i)).take(9).collect();
    TeamSetup {
        id: team["id"].as_str().unwrap().into(),
        name: team["name"].as_str().unwrap().into(),
        short: team["short"].as_str().unwrap().into(),
        season: season["season"].as_str().unwrap().into(),
        kit,
        gk_kit,
        players,
        starting,
        bench,
        formation: season["formation"].as_str().unwrap().into(),
        tactics: serde_json::from_value(season["tactics"].clone()).unwrap(),
    }
}

fn strength(s: &TeamSetup) -> f32 {
    s.starting.iter().map(|&i| s.players[i].ovr.unwrap_or(60) as f32).sum::<f32>() / 11.0
}

#[test]
fn all_seasons_load() {
    let ps = packs();
    if ps.is_empty() {
        println!("keine echten Pakete – übersprungen");
        return;
    }
    let mut n = 0;
    for p in &ps {
        for t in p["teams"].as_array().unwrap() {
            for s in t["seasons"].as_array().unwrap() {
                let st = setup(t, s);
                assert!(st.players.len() >= 16, "{} {}: Kader {}", st.name, st.season, st.players.len());
                let nums: std::collections::HashSet<u8> = st.players.iter().map(|p| p.number).collect();
                assert_eq!(nums.len(), st.players.len(), "{} {}: Rückennummern doppelt", st.name, st.season);
                for pl in &st.players {
                    let a = pl.resolved_attr();
                    assert!(a.pace > 0 && a.shooting > 0, "{}", pl.name);
                }
                n += 1;
            }
        }
    }
    println!("{n} Mannschafts-Saisons geladen");
    assert!(n >= 580);
}

#[test]
fn stronger_team_wins_more() {
    let ps = packs();
    if ps.is_empty() {
        return;
    }
    let (mut goals_strong, mut goals_weak, mut games) = (0, 0, 0);
    for p in &ps {
        // stärkstes und schwächstes Team der Saison 2019/20
        let mut cands = vec![];
        for t in p["teams"].as_array().unwrap() {
            for s in t["seasons"].as_array().unwrap() {
                if s["season"] == "2019/20" {
                    let st = setup(t, s);
                    cands.push((strength(&st), st));
                }
            }
        }
        cands.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap());
        let (hs, home) = cands.first().unwrap().clone();
        let (ws, away) = cands.last().unwrap().clone();
        for seed in 0..2u64 {
            let cfg = MatchConfig {
                home: home.clone(),
                away: away.clone(),
                rules: Rules { half_minutes: 3.0, ..Rules::default() },
                weather: WeatherConfig::default(),
                seed: 11 + seed,
                difficulty: 0.5,
                controllers: vec![],
                training: None,
            };
            let mut m = Match::new(cfg);
            let mut k = 0;
            while m.phase != Phase::FullTime && k < 60 * 60 * 12 {
                m.step(DT);
                k += 1;
            }
            println!("  {} {} ({hs:.1}) – {} ({ws:.1})  {}:{}", p["name"].as_str().unwrap(), home.name, away.name, m.teams[0].score, m.teams[1].score);
            goals_strong += m.teams[0].score as i32;
            goals_weak += m.teams[1].score as i32;
            games += 1;
        }
    }
    println!("Tore stark {goals_strong} : schwach {goals_weak} in {games} Spielen");
    assert!(goals_strong > goals_weak, "Stärke wirkt sich aus");
}
