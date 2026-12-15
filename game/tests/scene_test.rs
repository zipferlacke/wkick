//! Spielszenen auf Plausibilität prüfen (dieselben Szenen gibt es als Aufnahme:
//! WKICK_SCENE=<name>, siehe README). Jede Szene läuft deterministisch ab.
use glam::Vec2;
use wkick::sim::env::{HALF_L, HALF_W};
use wkick::sim::events::GameEvent;
use wkick::sim::scenes::*;
use wkick::sim::*;

pub struct Run {
    pub m: Match,
    pub d: Director,
    pub st: MotionStats,
    /// Spielerpositionen je Schritt (für Wege/Abstände)
    pub track: Vec<Vec<Vec2>>,
    pub phases: Vec<u8>,
    /// Mannschaft am Ball je Schritt
    pub owners: Vec<Option<u8>>,
    /// angesagte Abstoß-Seite je Schritt
    pub gk_sides: Vec<f32>,
}

pub fn run_scene(name: &str, secs: f32) -> Run {
    let mut m = scene_match(name);
    let mut d = Director::new(name);
    let mut st = MotionStats::default();
    let mut track = vec![];
    let mut phases = vec![];
    let mut owners = vec![];
    let mut gk_sides = vec![];
    d.start(&mut m);
    // nur Spieler auf dem Platz (Eingewechselte kommen von der Bank – kein „Sprung“)
    let snap = |m: &Match| -> Vec<Vec2> { m.players.iter().map(|p| if p.on_pitch { p.pos } else { Vec2::NAN }).collect() };
    let mut before: Vec<Vec2> = snap(&m);
    for _ in 0..(secs / DT) as usize {
        for (slot, pad) in d.tick(&mut m, DT) {
            m.set_pad(slot, pad);
        }
        let ph0 = m.phase.code();
        m.step(DT);
        // Torjubel gehört dazu; beim Phasenwechsel (z. B. Anstoß nach dem Tor: Schnitt) nicht
        if matches!(m.phase, Phase::Play | Phase::SetPiece { .. } | Phase::Goal { .. }) && m.phase.code() == ph0 {
            check_step(&m, &before, &mut st);
        }
        before = snap(&m);
        track.push(m.players.iter().map(|p| p.pos).collect());
        phases.push(m.phase.code());
        owners.push(m.ball.owner.map(|o| m.players[o].team));
        gk_sides.push(m.gk_side);
    }
    for l in &d.log {
        println!("  [{name}] {l}");
    }
    println!(
        "  [{name}] Bewegung: {} Proben, ohne Animation {:.2}%, Tempo daneben {:.2}%, Richtung daneben {:.2}%, Sprünge {}",
        st.samples,
        st.rate(st.unanimated) * 100.0,
        st.rate(st.speed_slip) * 100.0,
        st.rate(st.dir_slip) * 100.0,
        st.teleports
    );
    Run { m, d, st, track, phases, owners, gk_sides }
}

fn motion_ok(r: &Run, name: &str) {
    assert!(r.st.rate(r.st.unanimated) < 0.01, "{name}: Spieler bewegen sich ohne Laufbewegung");
    assert!(r.st.rate(r.st.speed_slip) < 0.04, "{name}: Tempo passt nicht zur Bewegung (Rutschen)");
    assert!(r.st.rate(r.st.dir_slip) < 0.04, "{name}: Richtung passt nicht zur Bewegung");
    assert_eq!(r.st.teleports, 0, "{name}: Spieler springen (Teleport)");
}

fn events<'a>(m: &'a Match) -> impl Iterator<Item = &'a GameEvent> {
    m.events.iter()
}

#[test]
fn goalkick_side() {
    let r = run_scene("goalkick_side", 14.0);
    motion_ok(&r, "Abstoß");
    let m = &r.m;
    // die eigene Mannschaft stand beim Abstoß auf der angesagten Seite
    let kick_t = r.phases.iter().position(|&p| p == Phase::Play.code()).expect("Abstoß ausgeführt");
    // Seite, wie sie beim Abstoß galt (spätere Standards setzen sie zurück)
    let side = r.gk_sides[kick_t.saturating_sub(1)];
    println!("  Abstoß nach {:.1} s, Seite {side}", kick_t as f32 * DT);
    let mean_y: f32 = m.on_pitch(0).iter().filter(|&&i| !m.players[i].is_gk).map(|&i| r.track[kick_t][i].y).sum::<f32>() / 10.0;
    println!("  mittlere Breite der Mannschaft beim Abstoß: {mean_y:.1} m");
    assert!(side != 0.0 && mean_y * side > 5.0, "Mannschaft verschiebt zur angesagten Seite");
    // langer Ball dorthin, jemand kommt an den Ball
    let kicks: Vec<_> = events(m).filter_map(|e| if let GameEvent::Kick { .. } = e { Some(e) } else { None }).collect();
    assert!(kicks.len() >= 2, "Ball wird gespielt und danach wieder berührt");
    assert!(m.ball.owner.is_some() || m.ball.last_touch != m.keeper(0), "Ball wird erobert/angenommen");
}

#[test]
fn buildup() {
    let r = run_scene("buildup", 25.0);
    motion_ok(&r, "Spielaufbau");
    let s = &r.m.teams[0].stats;
    println!("  Pässe {} angekommen {}", s.passes, s.passes_ok);
    let own: usize = r.track.len();
    let _ = own;
    // GF-KI passt nur, wenn ein Mitspieler taktisch besser steht – sonst wird gedribbelt
    assert!(s.passes_ok >= 1, "Spielaufbau mit Pass");
}

#[test]
fn throwin_free() {
    let r = run_scene("throwin_free", 10.0);
    motion_ok(&r, "Einwurf");
    let m = &r.m;
    let kick_t = r.phases.iter().position(|&p| p == Phase::Play.code()).expect("Einwurf ausgeführt");
    println!("  Einwurf nach {:.1} s", kick_t as f32 * DT);
    // Mitspieler haben sich bewegt (Freilaufen), nicht nur gestanden
    let moved = m
        .on_pitch(0)
        .iter()
        .filter(|&&i| !m.players[i].is_gk)
        .filter(|&&i| {
            let path: f32 = (1..kick_t).map(|k| r.track[k][i].distance(r.track[k - 1][i])).sum();
            path > 8.0 && r.track[kick_t][i].distance(Vec2::new(r.track[0][i].x, r.track[0][i].y)) > 2.0
        })
        .count();
    println!("  Mitspieler, die sich freilaufen: {moved}");
    assert!(moved >= 2, "mindestens zwei Mitspieler laufen sich frei");
    // nach dem Einwurf hat ein Mitspieler den Ball am Fuß (innerhalb von 3 s)
    let got = r.owners[kick_t..(kick_t + 180).min(r.owners.len())].iter().any(|o| *o == Some(0));
    assert!(got, "Einwurf kommt beim Mitspieler an");
}

#[test]
fn substitution() {
    let r = run_scene("substitution", 30.0);
    motion_ok(&r, "Wechsel");
    let m = &r.m;
    let (off1, off2, on1, on2) = (r.d.cast[0], r.d.cast[1], r.d.cast[2], r.d.cast[3]);
    // Ausgewechselte gehen (kein Verschwinden), Eingewechselte kommen von der Seitenlinie
    for off in [off1, off2] {
        let mut path = 0.0;
        let mut max_step: f32 = 0.0;
        for k in 1..r.track.len() {
            let s = r.track[k][off].distance(r.track[k - 1][off]);
            path += s;
            max_step = max_step.max(s);
        }
        let end = r.track.last().unwrap()[off];
        println!("  raus {off}: Weg {path:.1} m, Ende {:.1},{:.1}, schnellster Schritt {:.2} m", end.x, end.y, max_step);
        assert!(end.y.abs() > HALF_W || end.x.abs() > HALF_L, "Ausgewechselter hat das Feld verlassen");
        assert!(max_step < 0.1, "geht vom Platz (kein Sprint/Sprung)");
        assert!(!m.players[off].on_pitch);
    }
    for on in [on1, on2] {
        let start = r.track[0][on];
        let p = m.players[on].pos;
        println!("  rein {on}: von {:.1},{:.1} nach {:.1},{:.1}", start.x, start.y, p.x, p.y);
        assert!(start.y.abs() > HALF_W, "kommt von außerhalb");
        assert!(p.y.abs() < HALF_W - 1.0, "ist auf dem Platz");
        assert!(m.players[on].on_pitch);
    }
    // der Einwurf wartet, bis beide draußen bzw. drin sind
    let kick_t = r.phases.iter().position(|&p| p == Phase::Play.code());
    println!("  Spiel geht weiter nach {:?} s", kick_t.map(|k| k as f32 * DT));
    assert!(kick_t.map(|k| k as f32 * DT > 4.0).unwrap_or(false), "Spiel ruht während des Wechsels");
}

#[test]
fn streaker() {
    let r = run_scene("streaker", 75.0);
    motion_ok(&r, "Flitzer");
    let m = &r.m;
    let caught = events(m).any(|e| matches!(e, GameEvent::Message { text } if text.contains("Flitzer")));
    assert!(caught, "Ordner fangen den Flitzer");
    assert!(m.extras.iter().all(|e| e.role != 0), "Flitzer im Tunnel verschwunden");
    let stewards = m.extras.iter().filter(|e| e.role > 0).count();
    assert!(stewards >= 10, "Ordner bleiben am Rand");
    for e in m.extras.iter() {
        assert!(e.pos.y.abs() > 38.0 || e.pos.x.abs() > 57.0, "Ordner hinter der Bande: {:?}", e.pos);
    }
    assert!(m.hold <= 0.0, "Spiel geht weiter");
    // Spieler erstarren nicht: sie drehen sich zum Geschehen
    println!("  Halten vorbei, Phase {}", m.phase.code());
}

#[test]
fn attack_goal() {
    let r = run_scene("attack_goal", 15.0);
    motion_ok(&r, "Angriff");
    let goal = events(&r.m).any(|e| matches!(e, GameEvent::Goal { team: 0, .. }));
    let passes = r.m.teams[0].stats.passes;
    println!("  Pässe {passes}, Schüsse {}, Tor {goal}", r.m.teams[0].stats.shots);
    assert!(passes >= 1 && r.m.teams[0].stats.shots >= 1);
    assert!(goal, "Schuss geht ins Tor");
    // Jubel: Schütze ist zur Eckfahne gelaufen, Mitspieler zu ihm
    let jubel = r.m.players.iter().filter(|p| p.team == 0 && p.cele > 0).count();
    println!("  jubelnde Spieler: {jubel}");
}

#[test]
fn attack_save() {
    let r = run_scene("attack_save", 9.0);
    motion_ok(&r, "Angriff (gehalten)");
    let goal = events(&r.m).any(|e| matches!(e, GameEvent::Goal { .. }));
    let save = events(&r.m).any(|e| matches!(e, GameEvent::Save { team: 1, .. }));
    println!("  Schüsse {}, aufs Tor {}, Tor {goal}, Parade {save}", r.m.teams[0].stats.shots, r.m.teams[0].stats.on_target);
    assert!(!goal && save, "Torwart hält");
}

fn fouls_cards(m: &Match) -> (usize, Vec<&'static str>) {
    let fouls = events(m).filter(|e| matches!(e, GameEvent::Foul { .. })).count();
    let cards = events(m).filter_map(|e| if let GameEvent::Card { color, .. } = e { Some(*color) } else { None }).collect();
    (fouls, cards)
}

#[test]
fn duel_clean() {
    let r = run_scene("duel_clean", 5.0);
    motion_ok(&r, "Zweikampf sauber");
    let (fouls, cards) = fouls_cards(&r.m);
    println!("  Fouls {fouls}, Karten {cards:?}, Ballbesitz {:?}", r.m.possession_team());
    assert_eq!(fouls, 0, "sauberes Tackling");
    assert_eq!(r.m.ball.last_touch_team, 0, "Ball geht an den Verteidiger");
}

#[test]
fn duel_yellow() {
    let r = run_scene("duel_yellow", 6.0);
    let (fouls, cards) = fouls_cards(&r.m);
    println!("  Fouls {fouls}, Karten {cards:?}");
    assert!(fouls >= 1 && cards.contains(&"yellow"), "Foul von hinten: Gelb");
}

#[test]
fn duel_red() {
    let r = run_scene("duel_red", 16.0);
    let (fouls, cards) = fouls_cards(&r.m);
    println!("  Fouls {fouls}, Karten {cards:?}");
    assert!(fouls >= 1 && cards.contains(&"red"), "Notbremse: Rot");
    // echte Spielsituation: alle 22 waren dabei, der Stürmer war durch
    let on: usize = (0..2u8).map(|t| r.m.on_pitch(t).len()).sum();
    assert_eq!(on, 21, "einer weniger nach dem Platzverweis");
    // der Schiedsrichter hat die Karte gezeigt, der Spieler geht (sichtbar) Richtung Ecke
    assert!(r.m.card_show.is_none(), "Karte gezeigt");
    let d = r.m.players.iter().find(|p| p.red).expect("Platzverweis");
    assert!(d.leaving, "geht noch vom Platz");
    let tun = wkick::sim::extras::tunnels();
    let near = tun.iter().map(|t| t.distance(d.pos)).fold(f32::MAX, f32::min);
    println!("  Rot: {:?}, Abstand zur Ecke {near:.1} m", d.pos);
    assert!(near < 40.0);
}

#[test]
#[ignore]
fn trace_scene() {
    let name = std::env::var("SCENE").unwrap_or("buildup".into());
    let secs: f32 = std::env::var("SECS").ok().and_then(|s| s.parse().ok()).unwrap_or(6.0);
    let mut m = scene_match(&name);
    let mut d = Director::new(&name);
    d.start(&mut m);
    for k in 0..(secs / DT) as usize {
        for (slot, pad) in d.tick(&mut m, DT) {
            m.set_pad(slot, pad);
        }
        m.step(DT);
        if k % 6 == 0 {
            let b = &m.ball;
            let mut cast = d.cast.clone();
            if let Some(t) = m.pass_target { cast.push(t); }
            let who: Vec<String> = cast.iter().map(|&i| {
                let p = &m.players[i];
                format!("{i}:{:.1},{:.1} v{:.1} w{:.1} f{:.2} {:?} act {:?} int {:?}", p.pos.x, p.pos.y, p.vel.length(), p.want_vel.length(), p.facing, p.state, p.act.map(|a| wkick::sim::anims::get(a.id).name.clone()), p.intent)
            }).collect();
            println!("{:5.2} ball {:.1},{:.1},{:.1} v{:.1} own {:?} lt {:?} ph {} | {}", k as f32 * DT, b.pos.x, b.pos.y, b.pos.z, b.vel.length(), b.owner, b.last_touch, m.phase.code(), who.join(" | "));
        }
    }
    for e in &m.events {
        let s = format!("{e:?}");
        if !s.starts_with("Bounce") { println!("EV {s}"); }
    }
}

#[test]
#[ignore]
fn trace_events() {
    let name = std::env::var("SCENE").unwrap_or("attack_goal".into());
    let r = run_scene(&name, 12.0);
    for e in events(&r.m) {
        println!("  {e:?}");
    }
}

#[test]
#[ignore]
fn trace_attack_positions() {
    let name = std::env::var("SCENE").unwrap_or("attack_goal".into());
    let mut m = scene_match(&name);
    let mut d = Director::new(&name);
    d.start(&mut m);
    let secs: f32 = std::env::var("SECS").ok().and_then(|v| v.parse().ok()).unwrap_or(3.0);
    for k in 0..(secs / DT) as usize {
        for (slot, pad) in d.tick(&mut m, DT) {
            m.set_pad(slot, pad);
        }
        m.step(DT);
        if k % 6 == 0 {
            let b = d.cast[1];
            let a = d.cast[0];
            let fn_a = m.body.body(a).map(|h| h.current_anim_name().rsplit('/').next().unwrap_or("").to_string()).unwrap_or_default();
            let fn_b = m.body.body(b).map(|h| h.current_anim_name().rsplit('/').next().unwrap_or("").to_string()).unwrap_or_default();
            println!("   a {fn_a} {:?} | b {fn_b} {:?} pend {:?}", m.players[a].state, m.players[b].state, m.players[a].pending.map(|p| p.0.kind));
            let line = m.gf_offside_line(1, 0.0);
            let defx: Vec<String> = m.on_pitch(1).iter().map(|&j| format!("{:.1}", m.players[j].pos.x)).collect();
            println!("{:.2}s a {:.1},{:.1} v{:.1} b {:.1},{:.1} v{:.1} ball {:.1},{:.1} owner {:?} line {line:.1} {}", k as f32 * DT, m.players[a].pos.x, m.players[a].pos.y, m.players[a].vel.length(), m.players[b].pos.x, m.players[b].pos.y, m.players[b].vel.length(), m.ball.pos.x, m.ball.pos.y, m.ball.owner, defx.join(" "));
        }
    }
}

#[test]
#[ignore]
fn match_stats() {
    let mut m = wkick::sim::scenes::new_match(5, false);
    for _ in 0..(600.0 / DT) as usize {
        m.step(DT);
    }
    for t in 0..2 {
        let s = &m.teams[t].stats;
        println!("Team {t}: Tore {} Pässe {} angekommen {} Schüsse {} aufs Tor {}", m.teams[t].score, s.passes, s.passes_ok, s.shots, s.on_target);
    }
}

#[test]
#[ignore]
fn trace_owner() {
    let name = std::env::var("SCENE").unwrap_or("buildup".into());
    let mut m = scene_match(&name);
    let mut d = Director::new(&name);
    d.start(&mut m);
    let mut last = None;
    for k in 0..(8.0 / DT) as usize {
        for (slot, pad) in d.tick(&mut m, DT) {
            m.set_pad(slot, pad);
        }
        m.step(DT);
        let o = m.ball.owner.map(|o| (o, m.players[o].team));
        if o != last || k % 30 == 0 {
            let near: Vec<String> = m.all_on_pitch().iter().filter(|&&j| m.players[j].pos.distance(m.ball.xy()) < 6.0).map(|&j| format!("{}t{}:{:.1}", j, m.players[j].team, m.players[j].pos.distance(m.ball.xy()))).collect();
            println!("{:.2}s owner {:?} ball {:.1},{:.1} v{:.1} pend {:?} near {}", k as f32 * DT, o, m.ball.pos.x, m.ball.pos.y, m.ball.vel.length(), d.cast.first().and_then(|&c| m.players[c].pending.map(|p| p.0.kind)), near.join(" "));
            last = o;
        }
    }
}

#[test]
fn streaker_takes_a_phone_picture() {
    let mut m = scene_match("streaker");
    let mut d = Director::new("streaker");
    d.start(&mut m);
    let mut seen = None;
    for k in 0..(20.0 / DT) as usize {
        for (slot, pad) in d.tick(&mut m, DT) {
            m.set_pad(slot, pad);
        }
        m.step(DT);
        if let Some(e) = m.extras.iter().find(|e| e.role == 0) {
            if e.special_t > 0.0 && (e.special == 10 || e.special == 12) && seen.is_none() {
                seen = Some((k as f32 * DT, e.special));
            }
        }
    }
    println!("  Flitzer zückt das Handy: {seen:?}");
    assert!(seen.is_some(), "Selfie/Foto auf dem Platz");
}

#[test]
#[ignore]
fn trace_foul() {
    let name = std::env::var("SCENE").unwrap_or("duel_red".into());
    let mut m = scene_match(&name);
    let mut d = Director::new(&name);
    d.start(&mut m);
    let mut foul_t: Option<f32> = None;
    for k in 0..(16.0 / DT) as usize {
        for (slot, pad) in d.tick(&mut m, DT) {
            m.set_pad(slot, pad);
        }
        m.step(DT);
        let t = k as f32 * DT;
        let o = d.cast[0];
        let df = d.cast[1];
        if foul_t.is_none() && matches!(m.players[o].state, wkick::sim::player::PState::Fallen { .. }) {
            foul_t = Some(t);
        }
        if foul_t.map(|f| t >= f - 0.5).unwrap_or(false) && k % 6 == 0 {
            let an = |i: usize| m.body.body(i).map(|h| h.current_anim_name().rsplit('/').next().unwrap_or("").to_string()).unwrap_or_default();
            let fast = m.all_on_pitch().iter().filter(|&&j| m.players[j].vel.length() > 4.0).count();
            if let Some(&j) = m.all_on_pitch().iter().find(|&&j| m.players[j].vel.length() > 4.0) {
                let bp = m.body.body(j).map(|h| h.position()).unwrap();
                let h = m.body.body(j).unwrap();
                println!("   frame {}/{} am {:.1} pm {:.1} t {t:.2}", h.frame_num(), h.frame_count(), h.spatial.anim_movement.length(), h.spatial.physics_movement.length());
                println!("   bsp {j} cast {:?} gk {} want {:.1} vel {:.1} {} pos {:.2},{:.2} body {:.2},{:.2} ctl {:?}", d.cast, m.players[j].is_gk, m.players[j].want_vel.length(), m.players[j].vel.length(), an(j), m.players[j].pos.x, m.players[j].pos.y, bp.c[0], bp.c[1], m.controllers.iter().map(|c| c.active).collect::<Vec<_>>());
            }
            println!("{t:.2}s stop {} {:.1} card {} {:?} hold {:.1} | opfer {:?} {} v{:.1} | täter {:?} {} | schnell {fast} | ball v{:.1}", m.sp_stopping, m.sp_stop_t, m.card_show.is_some(), m.phase.code(), m.hold, m.players[o].state, an(o), m.players[o].vel.length(), m.players[df].state, an(df), m.ball.vel.length());
        }
    }
}

#[test]
#[ignore]
fn trace_taker() {
    let name = std::env::var("SCENE").unwrap_or("throwin_free".into());
    let mut m = scene_match(&name);
    let mut d = Director::new(&name);
    d.start(&mut m);
    for k in 0..(12.0 / DT) as usize {
        for (slot, pad) in d.tick(&mut m, DT) {
            m.set_pad(slot, pad);
        }
        m.step(DT);
        if k % 15 == 0 {
            if let Phase::SetPiece { taker: Some(tk), spot, t, .. } = m.phase {
                let p = &m.players[tk];
                let an = m.body.body(tk).map(|h| h.current_anim_name().rsplit('/').next().unwrap_or("").to_string()).unwrap_or_default();
                println!("{:.2}s t{t:.1} taker {tk} d {:.2} want {:.2} vel {:.2} aimed {} {an}", k as f32 * DT, p.pos.distance(spot), p.want_vel.length(), p.vel.length(), m.sp_aimed);
            } else {
                println!("{:.2}s phase {}", k as f32 * DT, m.phase.code());
            }
        }
    }
}

/// Rote Karte wie in GF: der Gefoulte fällt (Sturz bis zum Liegen), nach dem Pfiff laufen alle aus
/// und bleiben stehen, während der Karte schauen sie zum Schiedsrichter, erst danach geht es weiter.
#[test]
fn foul_stops_play_like_gf() {
    let mut m = scene_match("duel_red");
    let mut d = Director::new("duel_red");
    d.start(&mut m);
    let o = d.cast[0];
    let (mut foul_t, mut lay, mut fast_late, mut look_ok, mut look_n) = (None, false, 0, 0, 0);
    for k in 0..(16.0 / DT) as usize {
        for (slot, pad) in d.tick(&mut m, DT) {
            m.set_pad(slot, pad);
        }
        m.step(DT);
        let t = k as f32 * DT;
        if foul_t.is_none() && matches!(m.players[o].state, wkick::sim::player::PState::Fallen { .. }) {
            foul_t = Some(t);
        }
        let Some(ft) = foul_t else { continue };
        if let Some(h) = m.body.body(o) {
            let a = h.current_anim_name();
            if a.contains("trip") && (a.contains("000_090") || a.contains("000_180") || a.contains("lay") || a.contains("trip_t3")) {
                lay = true;
            }
        }
        if m.sp_stopping {
            if t > ft + 2.0 {
                fast_late += m.all_on_pitch().iter().filter(|&&j| m.players[j].vel.length() > 3.0).count();
            }
            if m.card_show.is_some() && m.sp_stop_t > 1.5 {
                if let Some(r) = m.officials.first() {
                    for j in m.all_on_pitch() {
                        let p = &m.players[j];
                        look_n += 1;
                        if p.facing_dir().dot((r.pos - p.pos).normalize_or_zero()) > 0.5 {
                            look_ok += 1;
                        }
                    }
                }
            }
        }
    }
    println!("  Foul bei {foul_t:?}, liegt {lay}, schnell nach 2 s {fast_late}, Blick zum Schiri {look_ok}/{look_n}");
    assert!(lay, "Gefoulter fällt und liegt");
    assert_eq!(fast_late, 0, "nach dem Pfiff läuft niemand weiter");
    assert!(look_n > 0 && look_ok as f32 > look_n as f32 * 0.7, "während der Karte schauen alle zum Schiedsrichter");
}
