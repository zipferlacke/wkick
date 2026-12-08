//! Entwickler: Spiel aufnehmen, gesteuert vom Bot (wie ein Mensch über Tastatur bzw. Controller).
//! WKICK_REC=ordner:bilder   WKICK_BOT=keyboard|pad   WKICK_SCENE=play|throwin|goalkick|keeper|defend
//! Jedes Bild = 1/30 s Spielzeit (feste Zeit, unabhängig davon, wie langsam gerendert wird).
use super::Game;
use crate::sim::testbot::Bot;
use crate::sim::{Phase, SetPieceKind};
use bevy::prelude::*;
use glam::Vec2;
use std::io::Write;

#[derive(Resource)]
pub struct Rec {
    dir: String,
    frames: u32,
    n: u32,
    bot: Bot,
    scene: String,
    started: bool,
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
        log,
    })
    .insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(std::time::Duration::from_secs_f32(1.0 / 30.0)))
    .add_systems(Update, (rec_input.before(super::bridge_system), rec_shot.after(super::camera_system)));
}

fn setup_scene(m: &mut crate::sim::Match, scene: &str) {
    let dir = m.teams[0].dir;
    match scene {
        "throwin" => {
            m.phase = Phase::Play;
            m.set_piece(SetPieceKind::ThrowIn, 0, Vec2::new(-8.0 * dir, 34.0));
        }
        "goalkick" => {
            m.phase = Phase::Play;
            m.set_piece(SetPieceKind::GoalKick, 0, Vec2::new(-dir * 47.0, 6.0));
        }
        "freekick" => {
            m.phase = Phase::Play;
            m.set_piece(SetPieceKind::FreeKick, 0, Vec2::new(dir * 30.0, -4.0));
        }
        "freekick_far" => {
            m.phase = Phase::Play;
            m.set_piece(SetPieceKind::FreeKick, 0, Vec2::new(-dir * 5.0, 12.0));
        }
        "corner" => {
            m.phase = Phase::Play;
            m.set_piece(SetPieceKind::Corner, 0, Vec2::new(dir * 52.5, 34.0));
        }
        "keeper" => {
            m.phase = Phase::Play;
            let k = m.keeper(0).unwrap();
            m.players[k].pos = Vec2::new(-dir * 48.0, 2.0);
            m.ball.place(m.players[k].pos);
            m.ball.held = true;
            m.ball.last_touch = Some(k);
            m.ball.last_touch_team = 0;
            m.gk_hold_t = 0.0;
        }
        "defend" => {
            // Gegner mit Ball in unserer Hälfte
            m.phase = Phase::Play;
            let o = m.teams[1].lineup[9].unwrap();
            m.players[o].pos = Vec2::new(-dir * 15.0, 5.0);
            m.ball.place(m.players[o].foot_point());
            m.ball.last_touch = Some(o);
            m.ball.last_touch_team = 1;
        }
        _ => {}
    }
}

fn rec_input(mut rec: ResMut<Rec>, mut game: ResMut<Game>) {
    let Some(m) = game.m.as_mut() else { return };
    if !rec.started {
        // WKICK_CAM=tele|behind|…: Kameramodus für die Aufnahme
        if let Ok(c) = std::env::var("WKICK_CAM") {
            crate::bridge::set_camera(&c);
        }
        let scene = rec.scene.clone();
        setup_scene(m, &scene);
        rec.started = true;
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
