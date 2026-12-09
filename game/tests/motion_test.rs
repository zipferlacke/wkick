//! Plausibilität der Bewegungen (wie GF): Was man sieht, muss zu dem passen, wie sich der
//! Spieler bewegt – kein Rutschen in einer Pose, kein Laufen ohne Laufbewegung.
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
        "Bewegung: {} Proben, ohne Animation {:.2}%, Tempo daneben {:.2}%, Richtung daneben {:.2}%, Sprünge {}",
        st.samples,
        st.rate(st.unanimated) * 100.0,
        st.rate(st.speed_slip) * 100.0,
        st.rate(st.dir_slip) * 100.0,
        st.teleports
    );
    assert!(st.rate(st.unanimated) < 0.005, "Spieler bewegen sich ohne Laufbewegung");
    assert!(st.rate(st.speed_slip) < 0.03, "Tempo passt nicht zur Animation (Rutschen)");
    assert!(st.rate(st.dir_slip) < 0.03, "Richtung passt nicht zur Animation (seitlich Rutschen)");
}
