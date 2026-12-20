use wkick::data::*;
use wkick::sim::control::Pad;
use wkick::sim::*;
#[path = "sim_test.rs"]
mod common;

#[test]
fn random_humans() {
    for seed in 1..4u64 {
        let cfg = MatchConfig {
            home: common::team_pub("Heim", 78),
            away: common::team_pub("Gast", 72),
            rules: Rules {
                half_minutes: 1.0,
                ..Rules::default()
            },
            weather: WeatherConfig {
                kind: WeatherKind::Rain,
                intensity: 1.0,
                ..WeatherConfig::default()
            },
            seed,
            difficulty: 0.5,
            controllers: vec![
                ControllerAssign {
                    slot: 0,
                    team: 0,
                    assist: None,
                    hold_ball: None,
            ball_mode: None,
                },
                ControllerAssign {
                    slot: 1,
                    team: 1,
                    assist: None,
                    hold_ball: None,
            ball_mode: None,
                },
                ControllerAssign {
                    slot: 2,
                    team: 0,
                    assist: None,
                    hold_ball: None,
            ball_mode: None,
                },
            ],
            training: None,
        };
        let mut m = Match::new(cfg);
        let mut rng = wkick::sim::util::Rng::new(seed);
        let mut pads = vec![Pad::default(); 3];
        let mut guest = Match::new(m.cfg.clone());
        guest.remote = true;
        let mut steps = 0;
        while m.phase != Phase::FullTime && steps < 60 * 60 * 6 {
            for (s, pad) in pads.iter_mut().enumerate() {
                if rng.chance(0.03) {
                    pad.mv = glam::Vec2::new(rng.range(-1.0, 1.0), rng.range(-1.0, 1.0));
                }
                for b in 0..8 {
                    if rng.chance(0.01) {
                        pad.held ^= 1 << b;
                        if pad.held & (1 << b) != 0 {
                            pad.presses[b] = pad.presses[b].wrapping_add(1);
                        }
                    }
                }
                m.set_pad(s as u8, pad.clone());
            }
            if steps % 600 == 0 {
                let _ = m.command(Command::Substitute {
                    team: 0,
                    off: m.teams[0].lineup[5].unwrap_or(5),
                    on: m.teams[0].bench[0],
                });
            }
            m.step(DT);
            let snap = m.snapshot();
            assert!(guest.apply_snapshot(&snap));
            let _ = serde_json::to_string(&m.hud()).unwrap();
            let _ = serde_json::to_string(&m.roster()).unwrap();
            steps += 1;
            assert!(m.ball.pos.is_finite());
        }
        let ev: Vec<String> = m
            .events
            .iter()
            .map(|e| serde_json::to_string(e).unwrap())
            .collect();
        println!(
            "seed {} {}:{} steps {} events {} subs {} last: {:?}",
            seed,
            m.teams[0].score,
            m.teams[1].score,
            steps,
            ev.len(),
            m.teams[0].subs_used,
            ev.iter().rev().take(2).collect::<Vec<_>>()
        );
        assert_eq!(m.phase, Phase::FullTime);
    }
}
