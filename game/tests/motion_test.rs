//! Plausibilität der Bewegungen (GF-Engine): jeder Spieler hat eine GF-Figur, der Standfuß rutscht
//! nicht über den Rasen, niemand kippt beim Laufen/Stehen weg, keine Sprünge.
use wkick::sim::scenes::{check_step, MotionStats};
use wkick::sim::*;

#[test]
fn players_move_like_their_animation() {
    let mut m = wkick::sim::scenes::new_match(3, false);
    let mut st = MotionStats::default();
    let mut before: Vec<glam::Vec2> = m.players.iter().map(|p| p.pos).collect();
    for _ in 0..60 * 90 {
        m.step(DT);
        if matches!(m.phase, Phase::Play | Phase::SetPiece { .. }) && m.hold <= 0.0 {
            check_step(&m, &before, &mut st);
        }
        before = m.players.iter().map(|p| p.pos).collect();
    }
    println!(
        "Bewegung: {} Proben, ohne Figur {:.2}%, rutscht {:.2}%, kippt {:.2}%, Sprünge {}",
        st.samples,
        st.rate(st.unanimated) * 100.0,
        st.rate(st.speed_slip) * 100.0,
        st.rate(st.dir_slip) * 100.0,
        st.teleports
    );
    assert_eq!(st.unanimated, 0, "Spieler ohne GF-Figur");
    assert!(st.rate(st.speed_slip) < 0.03, "Körper rutscht unter der Bewegung");
    assert!(st.rate(st.dir_slip) < 0.002, "Oberkörper kippt weg");
    assert_eq!(st.teleports, 0, "Sprünge");
}
