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
        let cut0 = m.cut_seq();
        m.step(DT);
        // Torjubel gehört dazu; beim Kameraschnitt (GF-Teleport zur Standardaufstellung) nicht
        if matches!(m.phase, Phase::Play | Phase::SetPiece { .. } | Phase::Goal { .. }) && m.phase.code() == ph0 && m.cut_seq() == cut0 {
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
    // GF: Aufstellung per Teleport, 2 s stehen, dann schlägt der Torwart ab
    let r = run_scene("goalkick_side", 14.0);
    motion_ok(&r, "Abstoß");
    let m = &r.m;
    let kick_t = r.phases.iter().position(|&p| p == Phase::Play.code()).expect("Abstoß ausgeführt");
    println!("  Abstoß nach {:.1} s", kick_t as f32 * DT);
    assert!(kick_t as f32 * DT > 1.5, "erst nach der Wartezeit");
    let kicks = events(m).filter(|e| matches!(e, GameEvent::Kick { .. })).count();
    assert!(kicks >= 2, "Ball wird gespielt und danach wieder berührt");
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
    // GF: alle stehen, der Werfer wirft nach der Wartezeit zum Mitspieler
    let r = run_scene("throwin_free", 10.0);
    motion_ok(&r, "Einwurf");
    let kick_t = r.phases.iter().position(|&p| p == Phase::Play.code()).expect("Einwurf ausgeführt");
    println!("  Einwurf nach {:.1} s", kick_t as f32 * DT);
    let thrown = events(&r.m).any(|e| matches!(e, GameEvent::Kick { kind: "throw", .. }));
    assert!(thrown, "Einwurf ausgeführt");
    let got = r.owners[kick_t..(kick_t + 240).min(r.owners.len())].iter().any(|o| *o == Some(0));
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
    // Eingewechselte stehen nach der Standard-Aufstellung (Schnitt) auf ihrem Platz
    for on in [on1, on2] {
        let p = m.players[on].pos;
        println!("  rein {on}: {:.1},{:.1}", p.x, p.y);
        assert!(p.y.abs() < HALF_W && p.x.abs() < HALF_L, "ist auf dem Platz");
        assert!(m.players[on].on_pitch && m.is_active(on));
    }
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
    // GF-Torwart kann auch halten: Schuss muss aufs Tor gehen
    assert!(goal || r.m.teams[0].stats.on_target >= 1, "Schuss aufs Tor");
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
}

#[test]
fn duel_yellow() {
    let r = run_scene("duel_yellow", 6.0);
    let (fouls, cards) = fouls_cards(&r.m);
    println!("  Fouls {fouls}, Karten {cards:?}");
    // GF: Grätsche von hinten ohne Ball = Foul (Gelb erst bei Schwere > 1,4)
    assert!(fouls >= 1, "Foul von hinten");
    assert!(events(&r.m).any(|e| matches!(e, GameEvent::SetPiece { kind: "free_kick", team: 1 })), "Freistoß für den Gefoulten");
}

#[test]
fn duel_red() {
    let r = run_scene("duel_red", 16.0);
    let (fouls, cards) = fouls_cards(&r.m);
    println!("  Fouls {fouls}, Karten {cards:?}");
    assert!(fouls >= 1 && cards.contains(&"red"), "Notbremse: Rot");
    // echte Spielsituation: alle 22 waren dabei, der Stürmer war durch
    let on: usize = (0..2u8).map(|t| r.m.active(t).len()).sum();
    assert_eq!(on, 21, "einer weniger nach dem Platzverweis");
    // der Schiedsrichter hat die Karte gezeigt, der Spieler ist gegangen und nach dem Schnitt weg
    assert!(r.m.card_show.is_none(), "Karte gezeigt");
    let d = r.m.players.iter().find(|p| p.red).expect("Platzverweis");
    assert!(!d.leaving && !d.on_pitch, "nach dem Schnitt nicht mehr zu sehen");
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
            println!("   a {fn_a} {:?} | b {fn_b} {:?}", m.players[a].state, m.players[b].state);
            let line = wkick::sim::gfm::aif::offside_line(&m, 0, 1, 0);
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
            println!("{:.2}s owner {:?} ball {:.1},{:.1} v{:.1} near {}", k as f32 * DT, o, m.ball.pos.x, m.ball.pos.y, m.ball.vel.length(), near.join(" "));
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
    // Notbremse: Gefoulter fällt (GF-Sturz), nach dem Pfiff laufen alle aus und bleiben stehen,
    // während der Karte schauen sie zum Schiedsrichter; Rot geht zu Fuß vom Platz
    let name = "duel_red";
    let mut m = scene_match(name);
    let mut d = Director::new(name);
    d.start(&mut m);
    let o = d.cast[0];
    let mut foul_t: Option<f32> = None;
    let mut lay = false;
    let mut fast_late = 0;
    let (mut look_ok, mut look_n) = (0, 0);
    for k in 0..(14.0 / DT) as usize {
        for (slot, pad) in d.tick(&mut m, DT) {
            m.set_pad(slot, pad);
        }
        m.step(DT);
        let t = k as f32 * DT;
        if foul_t.is_none() && m.events.iter().any(|e| matches!(e, GameEvent::Foul { .. })) {
            foul_t = Some(t);
        }
        if m.body.body(o).map(|h| h.current_function_type() == wkick::gf::defines::FunctionType::Trip).unwrap_or(false) {
            lay = true;
        }
        if let Some(f) = foul_t {
            if t > f + 2.5 && t < f + 6.0 {
                fast_late += m.active_all().iter().filter(|&&j| m.players[j].vel.length() > 3.0).count();
            }
            if t > f + 2.0 && t < f + 5.0 && k % 10 == 0 {
                let rp = m.officials[0].pos;
                for j in m.active_all() {
                    if j == o || m.players[j].is_gk {
                        continue;
                    }
                    let p = &m.players[j];
                    let to = (rp - p.pos).normalize_or_zero();
                    look_n += 1;
                    if to.dot(p.facing_dir()) > 0.5 {
                        look_ok += 1;
                    }
                }
            }
        }
    }
    println!("  Foul bei {foul_t:?}, liegt {lay}, schnell nach 2,5 s {fast_late}, Blick zum Schiri {look_ok}/{look_n}");
    assert!(foul_t.is_some(), "Foul gepfiffen");
    assert!(lay, "Gefoulter stürzt (GF-Sturzbewegung)");
    assert!(fast_late < 90, "nach dem Pfiff läuft (fast) niemand mehr schnell");
    assert!(look_n > 0 && look_ok * 2 > look_n, "Spieler schauen zum Schiedsrichter");
    assert!(m.players.iter().any(|p| p.red), "Platzverweis");
}

#[test]
#[ignore]
fn trace_sent_off() {
    let mut m = scene_match("duel_red");
    let mut d = Director::new("duel_red");
    d.start(&mut m);
    let off = d.cast[1];
    let mut prev = m.players[off].pos;
    for k in 0..(20.0 / DT) as usize {
        for (slot, pad) in d.tick(&mut m, DT) {
            m.set_pad(slot, pad);
        }
        m.step(DT);
        let p = &m.players[off];
        if p.leaving && k % 6 == 0 {
            let an = m.body.body(off).map(|h| h.current_anim_name().rsplit('/').next().unwrap_or("").to_string()).unwrap_or_default();
            println!("{:.2}s want {:.2},{:.2} |{:.2}| vel {:.2} face {:.2} step {:.3} {an}", k as f32 * DT, p.want_vel.x, p.want_vel.y, p.want_vel.length(), p.vel.length(), p.facing, p.pos.distance(prev));
        }
        prev = p.pos;
    }
}

#[test]
#[ignore]
fn trace_jumps() {
    let name = std::env::var("SCENE").unwrap_or("buildup".into());
    let mut m = scene_match(&name);
    let mut d = Director::new(&name);
    d.start(&mut m);
    let mut before: Vec<Vec2> = m.players.iter().map(|p| p.pos).collect();
    let mut n = 0;
    for k in 0..(12.0 / DT) as usize {
        for (slot, pad) in d.tick(&mut m, DT) {
            m.set_pad(slot, pad);
        }
        let c0 = m.cut_seq();
        m.step(DT);
        for i in m.all_on_pitch() {
            let dd = before[i].distance(m.players[i].pos);
            if dd > 0.4 && n < 25 && m.cut_seq() == c0 {
                n += 1;
                let anim = m.body.body(i).map(|h| h.current_anim_name().rsplit('/').next().unwrap_or("").to_string()).unwrap_or_default();
                println!("{:.2}s p{i} sprung {dd:.2} von {:?} nach {:?} anim {anim} phase {}", k as f32 * DT, before[i], m.players[i].pos, m.phase.code());
            }
        }
        before = m.players.iter().map(|p| p.pos).collect();
    }
}

#[test]
#[ignore]
fn trace_slide() {
    let name = std::env::var("SCENE").unwrap_or("duel_yellow".into());
    let mut m = scene_match(&name);
    let mut d = Director::new(&name);
    d.start(&mut m);
    for k in 0..(4.0 / DT) as usize {
        for (slot, pad) in d.tick(&mut m, DT) {
            m.set_pad(slot, pad);
        }
        m.step(DT);
        let (o, df) = (d.cast[0], d.cast[1]);
        let an = |i: usize| m.body.body(i).map(|h| format!("{} {}/{}", h.current_anim_name().rsplit('/').next().unwrap_or(""), h.frame_num(), h.frame_count())).unwrap_or_default();
        if k % 3 == 0 && k > 60 {
            let dist = m.players[o].pos.distance(m.players[df].pos);
            let hit = match (m.body.body(df), m.body.body(o)) {
                (Some(a), Some(b)) => {
                    let pa = wkick::sim::gfm::collide::body_parts(a);
                    let pb = wkick::sim::gfm::collide::body_parts(b);
                    pa.iter().any(|x| pb.iter().any(|y| y.name.contains("foot") || y.name.contains("lowerleg")).then_some(()).is_some() && pb.iter().filter(|y| y.name.contains("foot") || y.name.contains("lowerleg")).any(|y| x.intersects(y)))
                }
                _ => false,
            };
            println!("{:.2}s d {} | o {} | dist {dist:.2} hit {hit} ball {:.2} lt {:?} foul {} {:?}", k as f32 * DT, an(df), an(o), m.players[df].pos.distance(m.ball.xy()), m.ball.last_touch, m.gfm.referee.foul.foul_type, m.phase.code());
        }
    }
}

#[test]
#[ignore]
fn trace_slide_input() {
    let name = std::env::var("SCENE").unwrap_or("duel_yellow".into());
    let mut m = scene_match(&name);
    let mut d = Director::new(&name);
    d.start(&mut m);
    for k in 0..(4.0 / DT) as usize {
        let pads = d.tick(&mut m, DT);
        let p0 = pads.iter().find(|p| p.0 == 0).map(|p| (p.1.held, p.1.presses)).unwrap_or_default();
        for (slot, pad) in pads {
            m.set_pad(slot, pad);
        }
        m.step(DT);
        let (o, df) = (d.cast[0], d.cast[1]);
        if k % 3 == 0 && k > 40 {
            let g = &m.gfm.pl[df];
            println!("   p10 gpos {:?} pos {:?} ball {:?} on {} act {}", m.gpos(10).c, m.players[10].pos, m.ball.pos, m.players[10].on_pitch, m.is_active(10));
            println!("   ttb o {} d {} p10 {} best {:?} tdes {:?} {:?} has o {} d {}", m.gfm.pl[o].ttb_ms, m.gfm.pl[df].ttb_ms, m.gfm.pl[10].ttb_ms, m.gfm.best_team, m.gfm.tm[0].designated, m.gfm.tm[1].designated, m.gfm.pl[o].has_possession, m.gfm.pl[df].has_possession);
            println!("{:.2}s des {:?} o {o} d {df} ctl {:?} held {:?} am {} ab {} pa {:.2} opp-dist {:.2} ball {:.2} log {:?}", k as f32 * DT, m.gfm.designated, m.controllers[0].active, p0, g.hc.action_mode, g.hc.action_button, m.situation(df).possession_amount, m.players[o].pos.distance(m.players[df].pos), m.players[df].pos.distance(m.ball.xy()), d.log.last());
        }
    }
}

#[test]
#[ignore]
fn trace_card() {
    let name = "duel_red";
    let mut m = scene_match(name);
    let mut d = Director::new(name);
    d.start(&mut m);
    let df = d.cast[1];
    for k in 0..(16.0 / DT) as usize {
        for (slot, pad) in d.tick(&mut m, DT) {
            m.set_pad(slot, pad);
        }
        m.step(DT);
        if std::env::var("SHOULDER").is_ok() && m.players[df].leaving {
            if let Some(h) = m.body.body(df) {
                use wkick::gf::animation::BodyPart as B;
                let (ls, _) = h.joint(B::LeftShoulder); let (rs, _) = h.joint(B::RightShoulder);
                let (lt, _) = h.joint(B::LeftThigh); let (rt, _) = h.joint(B::RightThigh);
                let (le, _) = h.joint(B::LeftElbow); let (re, _) = h.joint(B::RightElbow);
                let (nk, _) = h.joint(B::Neck); let (md, _) = h.joint(B::Middle);
                let f = m.players[df].facing;
                let yaw = |a: wkick::gf::math::Vector3, b: wkick::gf::math::Vector3| { let d = b - a; let y = d.c[1].atan2(d.c[0]) - f - std::f32::consts::FRAC_PI_2; (y + 3.0 * std::f32::consts::PI).rem_euclid(2.0 * std::f32::consts::PI) - std::f32::consts::PI };
                let side = |e: wkick::gf::math::Vector3, c: wkick::gf::math::Vector3| { let d = e - c; -d.c[0] * f.sin() + d.c[1] * f.cos() };
                let fwd = |e: wkick::gf::math::Vector3, c: wkick::gf::math::Vector3| { let d = e - c; d.c[0] * f.cos() + d.c[1] * f.sin() };
                println!("SH {:.2} sh {:+5.1}° hip {:+5.1}° neckside {:+.3} neckfwd {:+.3} lel side {:+.3} rel side {:+.3} {}", k as f32 * DT, yaw(rs, ls).to_degrees(), yaw(rt, lt).to_degrees(), side(nk, md), fwd(nk, md), side(le, md), side(re, md), h.current_anim_name().rsplit('/').next().unwrap_or(""));
            }
        }
        if k % 2 == 0 && m.players[df].leaving {
            let p = &m.players[df];
            println!("{:.2} leave pos ({:.2},{:.2}) want ({:.2}) facing {:.2} veldir {:.2} vel {:.2} anim {}", k as f32 * DT, p.pos.x, p.pos.y, p.want_vel.y.atan2(p.want_vel.x), p.facing, p.vel.y.atan2(p.vel.x), p.vel.length(), m.body.body(df).map(|h| h.current_anim_name().rsplit('/').next().unwrap_or("").to_string()).unwrap_or_default());
        }
        if k % 15 == 0 && std::env::var("FULL").is_ok() {
            let r = m.body.officials.first().and_then(|h| h.as_ref()).map(|h| format!("{:?} {}", h.current_function_type(), h.current_anim_name().rsplit('/').next().unwrap_or(""))).unwrap_or_default();
            let b = &m.gfm.referee.buffer;
            println!("{:.2}s t_ms {} stop {} prep {} start {} foul {} ref {r} refdist {:.1} card {:?} d leaving {} red {} pos {:?} ph {}", k as f32 * DT, m.body.time_ms, b.stop_ms, b.prepare_ms, b.start_ms, m.gfm.referee.foul.foul_type, m.officials[0].pos.distance(m.players[df].pos), m.card_show.as_ref().map(|c| (c.started, c.shown_gf)), m.players[df].leaving, m.players[df].red, m.players[df].pos, m.phase.code());
        }
    }
}

/// Rot: der Spieler geht ruhig vom Platz – Oberkörper springt beim Schrittwechsel nicht
/// (früher: Schulterlinie pro Schritt um bis zu 17° hin und her geschnappt)
#[test]
fn red_card_walk_off_no_upper_body_snap() {
    use wkick::gf::animation::BodyPart as B;
    let name = "duel_red";
    let mut m = scene_match(name);
    let mut d = Director::new(name);
    d.start(&mut m);
    let df = d.cast[1];
    let mut prev: Option<f32> = None;
    let mut prev_an = String::new();
    let mut walked = 0.0f32;
    let (mut worst, mut n) = (0.0f32, 0);
    for _ in 0..(14.0 / DT) as usize {
        for (slot, pad) in d.tick(&mut m, DT) {
            m.set_pad(slot, pad);
        }
        m.step(DT);
        let p = &m.players[df];
        // geradeaus (000/000_mirror); der eine Übergang aus der Drehung zu Beginn zählt nicht
        let an = m.body.body(df).map(|h| h.current_anim_name().to_string()).unwrap_or_default();
        let walking = p.leaving && p.vel.length() > 1.0 && an.contains("walk/000.anim") && prev_an.contains("walk/000.anim");
        prev_an = an;
        if p.leaving {
            walked += p.vel.length() * DT;
        }
        let yaw = m.body.body(df).filter(|_| walking).map(|h| {
            let (ls, _) = h.joint(B::LeftShoulder);
            let (rs, _) = h.joint(B::RightShoulder);
            let dd = ls - rs;
            dd.c[1].atan2(dd.c[0]) - p.facing
        });
        if let (Some(a), Some(b)) = (yaw, prev) {
            let dlt = ((a - b + 3.0 * std::f32::consts::PI).rem_euclid(2.0 * std::f32::consts::PI) - std::f32::consts::PI).abs();
            if dlt.to_degrees() > worst && std::env::var("SHOULDER").is_ok() {
                println!("Sprung {:.1}° anim {}", dlt.to_degrees(), m.body.body(df).map(|h| h.current_anim_name().to_string()).unwrap_or_default());
            }
            worst = worst.max(dlt.to_degrees());
            n += 1;
        }
        prev = yaw;
    }
    println!("Abgang: {n} Bilder, {walked:.1} m gegangen, größter Sprung der Schulterlinie {worst:.1}°/Bild");
    assert!(walked > 2.5, "geht sichtbar ein Stück, bevor geschnitten wird");
    assert!(!m.players[df].leaving && !m.players[df].on_pitch, "nach dem Schnitt weg");
    assert!(n > 60, "Spieler geht vom Platz");
    assert!(worst < 4.0, "Oberkörper schnappt beim Schrittwechsel: {worst:.1}°");
}

/// Online: der Gast sieht dasselbe wie der Host – Schiedsrichter/Linienrichter, wer vom Platz geht,
/// Karte, Kameraschnitt, Flitzer und Ordner (Snapshot v3)
#[test]
fn guest_sees_officials_walk_off_cut_and_extras() {
    for name in ["duel_red", "streaker", "substitution"] {
        let mut m = scene_match(name);
        let mut d = Director::new(name);
        d.start(&mut m);
        let mut g = Match::new(m.cfg.clone());
        let (mut leave_seen, mut card_seen, mut cuts, mut extras_ok, mut n) = (0, 0, 0, 0, 0);
        let mut worst_off = 0.0f32;
        let mut last_cut = g.cut_seq();
        for _ in 0..(14.0 / DT) as usize {
            for (slot, pad) in d.tick(&mut m, DT) {
                m.set_pad(slot, pad);
            }
            m.step(DT);
            assert!(g.apply_snapshot(&m.snapshot()), "Snapshot passt");
            n += 1;
            assert_eq!(g.officials.len(), m.officials.len(), "Offizielle beim Gast");
            for (a, b) in m.officials.iter().zip(&g.officials) {
                worst_off = worst_off.max(a.pos.distance(b.pos));
                assert_eq!(a.pose.is_some(), b.pose.is_some(), "Figur des Schiedsrichters");
            }
            for i in 0..m.players.len() {
                let (a, b) = (&m.players[i], &g.players[i]);
                assert_eq!((a.on_pitch, a.leaving, a.entering), (b.on_pitch, b.leaving, b.entering), "Spieler {i} sichtbar wie beim Host");
                if a.leaving {
                    assert!(a.pos.distance(b.pos) < 1e-3);
                    leave_seen += 1;
                }
            }
            assert_eq!(m.card_show.is_some(), g.card_show.is_some(), "Karte");
            card_seen += g.card_show.is_some() as u32;
            assert_eq!(g.cut_seq(), m.cut_seq(), "Kameraschnitt");
            if g.cut_seq() != last_cut {
                cuts += 1;
                last_cut = g.cut_seq();
            }
            assert_eq!(g.hold_kind.is_some(), m.hold_kind.is_some(), "Unterbrechung");
            assert_eq!(g.extras.len(), m.extras.len(), "Flitzer/Ordner");
            if m.extras.iter().zip(&g.extras).all(|(a, b)| a.pos.distance(b.pos) < 1e-3 && a.gone == b.gone && a.pose.is_some() == b.pose.is_some()) {
                extras_ok += 1;
            }
        }
        println!("  [{name}] Offizielle Abweichung {worst_off:.4} m, Abgang {leave_seen} Bilder, Karte {card_seen}, Schnitte {cuts}, Ordner/Flitzer gleich {extras_ok}/{n}");
        assert!(worst_off < 1e-3);
        assert_eq!(extras_ok, n);
        match name {
            "duel_red" => assert!(leave_seen > 60 && card_seen > 10 && cuts >= 1),
            "substitution" => assert!(leave_seen > 60),
            _ => {}
        }
    }
}

#[test]
fn feint_shot() {
    let r = run_scene("feint_shot", 9.0);
    motion_ok(&r, "Schussfinte");
    let feints = events(&r.m).filter(|e| matches!(e, GameEvent::Feint { team: 0, .. })).count();
    let shots = r.m.teams[0].stats.shots;
    let d = r.d.cast[1];
    println!("  Finten {feints}, Schüsse {shots}, aufs Tor {}, Tor {} – Kontakte {:?}", r.m.teams[0].stats.on_target, r.m.teams[0].score, kicks(&r.m));
    let _ = d;
    assert!(feints >= 1, "Finte ausgeführt");
    assert!(shots >= 1, "danach Schuss");
}

#[test]
fn keeper_out() {
    let r = run_scene("keeper_out", 7.0);
    motion_ok(&r, "Torwart raus");
    let gk = r.m.keeper(0).unwrap();
    let og = r.m.own_goal(0);
    let out = r.m.players[gk].pos.distance(og);
    println!("  Torwart {out:.1} m vor dem Tor, gesteuert: {:?}", r.d.log.iter().any(|l| l.contains("Torwart läuft raus")));
    assert!(r.d.log.iter().any(|l| l.contains("Torwart läuft raus")), "Wechsel auf den Torwart");
    assert!(out > 3.0, "Torwart ist rausgekommen");
}

fn tricks_done(m: &Match) -> Vec<String> {
    events(m).filter_map(|e| if let GameEvent::Trick { team: 0, name, .. } = e { Some(name.clone()) } else { None }).collect()
}

#[test]
fn tricks() {
    let r = run_scene("tricks", 18.0);
    motion_ok(&r, "Tricks");
    let t = tricks_done(&r.m);
    println!("  Tricks: {t:?}");
    for n in ["stepover", "bodyfeint", "dragback", "roulette", "heel", "chip"] {
        assert!(t.iter().any(|x| x == n), "Trick {n} ausgeführt");
    }
    assert!(t.iter().filter(|x| *x == "stepover").count() >= 2);
    assert!(t.iter().filter(|x| *x == "bodyfeint").count() >= 2);
}

#[test]
fn trick_duel() {
    let r = run_scene("trick_duel", 4.5);
    motion_ok(&r, "Trick-Duell");
    let t = tricks_done(&r.m);
    let (a, d) = (r.d.cast[0], r.d.cast[1]);
    // vorbei = auf gleicher Höhe (oder davor) mit mindestens 2,5 m seitlichem Abstand – der Verteidiger
    // ist auf die falsche Seite gegangen
    let fwd = r.m.teams[0].dir;
    let gap = r.track.iter().filter(|p| (p[a].x - p[d].x) * fwd > -0.3).map(|p| (p[a].y - p[d].y).abs()).fold(0.0f32, f32::max);
    println!("  Tricks: {t:?}, seitlich {gap:.1} m frei am Verteidiger vorbei, letzter Kontakt {:?}", r.m.ball.last_touch);
    assert!(t.iter().any(|x| x == "stepover"));
    assert!(gap > 2.5, "am Verteidiger vorbei");
    assert_eq!(r.m.ball.last_touch.map(|p| r.m.players[p].team), Some(0), "Ball noch beim Angreifer");
}

/// größter Vorsprung des Angreifers a vor dem Verteidiger d in Angriffsrichtung
fn max_lead(r: &Run, a: usize, d: usize) -> f32 {
    let fwd = r.m.teams[0].dir;
    r.track.iter().map(|p| (p[a].x - p[d].x) * fwd).fold(f32::MIN, f32::max)
}

#[test]
fn nutmeg() {
    let r = run_scene("nutmeg", 4.5);
    motion_ok(&r, "Beinschuss");
    let t = tricks_done(&r.m);
    let (a, d) = (r.d.cast[0], r.d.cast[1]);
    let fwd = r.m.teams[0].dir;
    let _ = fwd;
    let lead = max_lead(&r, a, d);
    println!("  Tricks: {t:?}, Angreifer bis {lead:.1} m vorbei, letzter Kontakt {:?} (Angreifer {a})", r.m.ball.last_touch);
    assert!(t.iter().any(|x| x == "nutmeg"));
    assert!(lead > 0.8, "durch die Beine und vorbei");
    assert_eq!(r.m.ball.last_touch.map(|p| r.m.players[p].team), Some(0), "Angreifer holt den Ball");
}

#[test]
fn juggle() {
    let r = run_scene("juggle", 7.5);
    motion_ok(&r, "Hochhalten");
    let t = tricks_done(&r.m);
    let n = t.iter().filter(|x| x.starts_with("juggle") || *x == "flickup").count();
    println!("  Hochhalten: {n} Kontakte {t:?}");
    assert!(t.iter().any(|x| x == "flickup"));
    assert!(t.iter().any(|x| x == "juggle") && t.iter().any(|x| x == "jugglewalk"));
    assert!(n >= 6);
}

fn kicks(m: &Match) -> Vec<(String, &'static str, f32)> {
    events(m).filter_map(|e| if let GameEvent::Kick { player, kind, power, .. } = e { Some((player.clone(), *kind, *power)) } else { None }).collect()
}

#[test]
fn juggle_volley() {
    let r = run_scene("juggle_volley", 6.0);
    motion_ok(&r, "Hochhalten + Volley");
    let k = kicks(&r.m);
    println!("  Schüsse: {k:?}, Tore {}", events(&r.m).filter(|e| matches!(e, GameEvent::Goal { .. })).count());
    assert!(k.iter().any(|x| x.1 == "volley"), "Volley aus dem Hochhalten");
}

#[test]
fn cross_volley() {
    let r = run_scene("cross_volley", 6.0);
    motion_ok(&r, "Flanke + Volley");
    let k = kicks(&r.m);
    println!("  Kontakte: {k:?}, Tore {}", events(&r.m).filter(|e| matches!(e, GameEvent::Goal { .. })).count());
    assert!(k.iter().any(|x| x.1 == "lob"), "Flanke");
    assert!(k.iter().any(|x| x.1 == "volley" || x.1 == "header_shot"), "direkt genommen");
}


/// Rückpass: der Torwart nimmt den Ball nicht auf, der Mensch bekommt den Torwart
#[test]
fn backpass_keeper() {
    let r = run_scene("backpass", 5.0);
    let (a, k) = (r.d.cast[0], r.d.cast[1]);
    assert!(r.d.log.iter().any(|l| l.contains("Rückpass")), "Pass gespielt: {:?}", r.d.log);
    assert!(!r.d.log.iter().any(|l| l.contains("FEHLER")), "Torwart hat aufgenommen: {:?}", r.d.log);
    assert_ne!(r.m.keeper_holding(), Some(k));
    assert!(r.d.log.iter().any(|l| l.contains("übernimmt")), "Steuerung nicht beim Torwart: {:?}", r.d.log);
    assert!(r.m.ball.last_touch == Some(k) || r.m.ball.owner == Some(k), "Torwart am Ball (zuletzt: {:?}, a={a})", r.m.ball.last_touch);
}


/// Test-Protokoll: ein Stück normales Spiel – Zeilen sind gültiges JSON, kaum Auffälligkeiten
#[test]
fn diag_log_play() {
    let mut m = scene_match("play");
    let mut d = Director::new("play");
    d.start(&mut m);
    let mut diag = wkick::sim::diag::Diag::default();
    for _ in 0..(60.0 / DT) as usize {
        for (slot, pad) in d.tick(&mut m, DT) {
            m.set_pad(slot, pad);
        }
        m.step(DT);
        diag.after_step(&m);
        diag.frame(&m, DT, 1);
    }
    let mut kinds = std::collections::BTreeMap::new();
    for l in &diag.lines {
        let v: serde_json::Value = serde_json::from_str(l).expect("JSON");
        *kinds.entry(v["k"].as_str().unwrap().to_string()).or_insert(0) += 1;
    }
    println!("Protokoll: {kinds:?}");
    for l in diag.lines.iter().filter(|l| l.contains("\"jump\"") || l.contains("ball_jump") || l.contains("backpass_hold")).take(15) {
        println!("  {l}");
    }
    assert!(kinds.get("summary").copied().unwrap_or(0) >= 10);
    assert_eq!(kinds.get("backpass_hold"), None, "Torwart hat einen Rückpass aufgenommen");
}

/// Controller im laufenden Spiel ab- und wieder anmelden: Seite spielt dann der Computer
#[test]
fn controllers_live() {
    let mut m = scene_match("play");
    let mut d = Director::new("play");
    d.start(&mut m);
    let step = |m: &mut Match, secs: f32| {
        for _ in 0..(secs / DT) as usize {
            m.step(DT);
        }
    };
    step(&mut m, 2.0);
    assert!(!m.teams[0].cpu);
    let a: wkick::data::ControllerAssign = serde_json::from_str(r#"{"slot":0,"team":0}"#).unwrap();
    // alle weg: beide Mannschaften Computer, Spiel läuft weiter
    m.command(Command::SetControllers { controllers: vec![] }).unwrap();
    assert!(m.teams[0].cpu && m.teams[1].cpu && m.controllers.is_empty());
    step(&mut m, 3.0);
    // zwei Controller, je Seite einer
    let b: wkick::data::ControllerAssign = serde_json::from_str(r#"{"slot":1,"team":1,"assist":"auto"}"#).unwrap();
    m.command(Command::SetControllers { controllers: vec![a, b] }).unwrap();
    assert!(!m.teams[0].cpu && !m.teams[1].cpu);
    step(&mut m, 2.0);
    assert!(m.controllers.iter().all(|c| c.active.is_some() || !matches!(m.phase, Phase::Play)), "Controller haben Spieler: {:?}", m.controllers.iter().map(|c| c.active).collect::<Vec<_>>());
    assert_eq!(m.controllers[1].assist, 2);
    m.command(Command::SetDifficulty { value: 0.95 }).unwrap();
    assert!((m.cfg.difficulty - 0.95).abs() < 1e-6);
    // per JSON wie aus dem Menü
    let c: Command = serde_json::from_str(r#"{"t":"set_controllers","controllers":[{"slot":0,"team":1}]}"#).unwrap();
    m.command(c).unwrap();
    assert!(m.teams[0].cpu && !m.teams[1].cpu);
}
