//! Entwickler: Spiel aufnehmen, gesteuert vom Bot (wie ein Mensch über Tastatur bzw. Controller).
//! WKICK_REC=ordner:bilder   WKICK_BOT=keyboard|pad   WKICK_SCENE=play|throwin|goalkick|keeper|defend
//! oder eine Szene aus sim/scenes.rs (goalkick_side, buildup, throwin_free, substitution, streaker,
//! attack_goal, attack_save, duel_clean, duel_yellow, duel_red) – dann drückt die Regie die Tasten.
//! Jedes Bild = 1/30 s Spielzeit (feste Zeit, unabhängig davon, wie langsam gerendert wird).
use super::Game;
use crate::sim::testbot::Bot;
use bevy::prelude::*;
use std::io::Write;

#[derive(Resource)]
pub struct Rec {
    dir: String,
    frames: u32,
    n: u32,
    bot: Bot,
    scene: String,
    started: bool,
    /// Szenen aus sim/scenes.rs (Regie drückt die Tasten)
    director: Option<crate::sim::scenes::Director>,
    log: std::fs::File,
}

pub fn enabled() -> bool {
    std::env::var("WKICK_REC").is_ok()
}

pub fn plugin(app: &mut App) {
    let spec = std::env::var("WKICK_REC").unwrap();
    let mut it = spec.split(':');
    let dir = it.next().unwrap_or("/tmp/rec").to_string();
    let frames = it.next().and_then(|f| f.parse().ok()).unwrap_or(300);
    std::fs::create_dir_all(&dir).ok();
    let keyboard = std::env::var("WKICK_BOT").as_deref() != Ok("pad");
    let log = std::fs::File::create(format!("{dir}/log.txt")).unwrap();
    app.insert_resource(Rec {
        dir,
        frames,
        n: 0,
        bot: Bot::new(keyboard, 0),
        scene: std::env::var("WKICK_SCENE").unwrap_or_else(|_| "play".into()),
        started: false,
        director: None,
        log,
    })
    .insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(std::time::Duration::from_secs_f32(1.0 / 30.0)))
    .add_systems(Update, (rec_input.before(super::bridge_system), fix_cam.after(super::camera_system), rec_shot.after(fix_cam)));
}

fn rec_input(mut rec: ResMut<Rec>, mut game: ResMut<Game>, mut focus: ResMut<super::CamFocus>, mut wait: Local<u32>) {
    // Editor-Vorschau (WKICK_PREVIEW): kein Spiel – nach dem Laden der Figur aufnehmen
    if game.m.is_none() && crate::bridge::with(|b| b.preview.is_some()) {
        *wait += 1;
        if *wait > 45 {
            rec.started = true;
        }
        return;
    }
    let Some(m) = game.m.as_mut() else { return };
    // WKICK_CLOSE=4: Nahaufnahme des Ballführenden (Abstand in m) – zum Prüfen der Figuren
    if let Some(d) = std::env::var("WKICK_CLOSE").ok().and_then(|v| v.parse::<f32>().ok()) {
        let p = m.ball.owner.map(|o| m.players[o].pos).unwrap_or(m.ball.xy());
        focus.target = Some(super::w(p.x, p.y, 0.0));
        focus.dist = d;
    }
    // WKICK_FOCUS=x,y,abstand: feste Stelle zeigen (Tribüne, Tunnel) – zum Prüfen von Publikum/Stadion
    if let Ok(f) = std::env::var("WKICK_FOCUS") {
        let v: Vec<f32> = f.split(',').filter_map(|x| x.trim().parse().ok()).collect();
        if v.len() == 3 {
            focus.target = Some(super::w(v[0], v[1], 0.0));
            focus.dist = v[2];
        }
    }
    if !rec.started {
        // WKICK_CAM=tele|behind|…: Kameramodus für die Aufnahme
        if let Ok(c) = std::env::var("WKICK_CAM") {
            crate::bridge::set_camera(&c);
        }
        let scene = rec.scene.clone();
        if crate::sim::scenes::SCENES.iter().any(|(n, _)| *n == scene) {
            let mut d = crate::sim::scenes::Director::new(&scene);
            d.start(m);
            rec.director = Some(d);
        } else {
            crate::sim::scenes::setup(m, &scene);
        }
        rec.started = true;
    }
    if rec.director.is_some() || m.director.is_some() {
        // Regie läuft in der Simulation (jeder Schritt) – Aufnahme = genau der Test
        if let Some(d) = rec.director.take() {
            m.director = Some(Box::new(d));
        }
        if let Some(d) = m.director.as_mut() {
            let new: Vec<String> = d.log.drain(..).collect();
            for l in new {
                writeln!(rec.log, ">>> {l}").ok();
            }
        }
        let line = format!("{:4} t{:6.2} ball {:.1},{:.1},{:.1} besitz {:?} phase {} hold {:.1}", rec.n, m.tick as f32 / 60.0, m.ball.pos.x, m.ball.pos.y, m.ball.pos.z, m.ball.owner, m.phase.code(), m.hold);
        writeln!(rec.log, "{line}").ok();
        return;
    }
    let pad = rec.bot.pad(m);
    let mut arr = vec![pad.mv.x, pad.mv.y, pad.held as f32];
    arr.extend(pad.presses.iter().map(|&p| p as f32));
    arr.extend([pad.aim.x, pad.aim.y]);
    crate::bridge::set_pad(0, &arr);
    // Protokoll: Zeit, Aktiver, Ball, Besitz, Phase, Eingabe
    let a = m.controllers.first().and_then(|c| c.active);
    let line = format!(
        "{:4} t{:6.2} aktiv {:?} pos {} ball {:.1},{:.1},{:.1} v{:.1} besitz {:?} phase {} mv {:.2},{:.2} held {:08b} land {:?}",
        rec.n,
        m.tick as f32 / 60.0,
        a,
        a.map(|a| format!("{:.1},{:.1} f{:.2} {:?}", m.players[a].pos.x, m.players[a].pos.y, m.players[a].facing, m.players[a].state)).unwrap_or_default(),
        m.ball.pos.x,
        m.ball.pos.y,
        m.ball.pos.z,
        m.ball.vel.length(),
        m.ball.owner,
        m.phase.code(),
        pad.mv.x,
        pad.mv.y,
        pad.held,
        m.landing_point()
    );
    let new: Vec<String> = rec.bot.log.drain(..).collect();
    for l in new {
        writeln!(rec.log, ">>> {l}").ok();
    }
    writeln!(rec.log, "{line}").ok();
}

/// WKICK_FIXCAM=sx,sy,h,zx,zy: feste Kamera (Simulationskoordinaten: Standort mit Höhe, Zielpunkt)
fn fix_cam(mut cams: Query<&mut Transform, With<Camera3d>>, game: Res<Game>, mut smooth: Local<Option<Vec2>>) {
    // WKICK_FOLLOW=abstand,höhe: Nahaufnahme von der Seite, folgt dem gesteuerten Spieler (für Tricks)
    if let Ok(f) = std::env::var("WKICK_FOLLOW") {
        let v: Vec<f32> = f.split(',').filter_map(|x| x.trim().parse().ok()).collect();
        let Some(m) = game.m.as_ref() else { return };
        let Some(p) = m.controllers.first().and_then(|c| c.active) else { return };
        let t = m.players[p].pos * 0.6 + m.ball.xy() * 0.4;
        let s = smooth.get_or_insert(t);
        *s = *s + (t - *s) * 0.12;
        let (d, h) = (v.first().copied().unwrap_or(5.0), v.get(1).copied().unwrap_or(1.8));
        for mut tr in &mut cams {
            // dritter Wert 1 = von hinten (in Angriffsrichtung)
            let off = if v.get(2).copied().unwrap_or(0.0) > 0.5 { Vec2::new(-m.teams[0].dir * d, -0.3 * d) } else { Vec2::new(-0.35 * d, -d) };
            *tr = Transform::from_translation(super::w(s.x + off.x, s.y + off.y, h)).looking_at(super::w(s.x, s.y, 0.7), Vec3::Y);
        }
        return;
    }
    let Ok(f) = std::env::var("WKICK_FIXCAM") else { return };
    let v: Vec<f32> = f.split(',').filter_map(|x| x.trim().parse().ok()).collect();
    if v.len() < 5 {
        return;
    }
    for mut t in &mut cams {
        *t = Transform::from_translation(super::w(v[0], v[1], v[2])).looking_at(super::w(v[3], v[4], v.get(5).copied().unwrap_or(2.0)), Vec3::Y);
    }
}

fn rec_shot(mut commands: Commands, mut rec: ResMut<Rec>, mut exit: EventWriter<AppExit>) {
    use bevy::render::view::screenshot::{save_to_disk, Screenshot};
    if !rec.started {
        return;
    }
    if rec.n >= rec.frames {
        if rec.n > rec.frames + 20 {
            exit.write(AppExit::Success);
        }
        rec.n += 1;
        return;
    }
    let p = format!("{}/f{:05}.png", rec.dir, rec.n);
    commands.spawn(Screenshot::primary_window()).observe(save_to_disk(p));
    rec.n += 1;
}
