//! 3D-Darstellung mit Bevy: Stadion, Spieler (prozedurale Modelle + Animation),
//! Ball, Kamera, Wetter (Regen, Schnee, Nebel, Nacht, Pfützen, Spritzer).
//! Koordinaten: Simulation (x, y, z-oben) → Bevy (x, z, -y).
mod arena;
mod assets;
#[cfg(not(target_arch = "wasm32"))]
mod devrec;
mod atmos;
mod fx;
mod humans;
pub mod kit;
mod players;
mod stadium;

use crate::bridge::{self, BridgeCmd};
use crate::data::{TimeOfDay, WeatherKind};
use crate::sim::env::{HALF_L, HALF_W};
use crate::sim::{Match, Phase, DT};
use bevy::prelude::*;
use bevy::window::WindowResolution;

pub use assets::*;

/// Simulation → Bevy
pub fn w(x: f32, y: f32, z: f32) -> Vec3 {
    Vec3::new(x, z, -y)
}

/// Kamera-Regie: zeigt besondere Momente (Fackel auf dem Platz, Flitzer) – von atmos.rs gesetzt
#[derive(Resource, Default)]
pub struct CamFocus {
    pub target: Option<Vec3>,
    /// Abstand der Kamera (kleiner = näher)
    pub dist: f32,
}

#[derive(Resource, Default)]
pub struct Game {
    pub m: Option<Match>,
    pub acc: f32,
    pub remote: bool,
    pub frame: u64,
    /// wird bei neuem Spiel hochgezählt → Szene neu aufbauen
    pub generation: u32,
    /// Wiederholung: eigene Anzeige-Simulation, gefüttert mit aufgezeichneten Zuständen
    pub replay: Option<Match>,
    /// Test-Protokoll (nur wenn eingeschaltet)
    pub diag: Option<crate::sim::diag::Diag>,
}

impl Game {
    /// Was gerade angezeigt wird: Wiederholung oder laufendes Spiel
    pub fn view(&self) -> Option<&Match> {
        self.replay.as_ref().or(self.m.as_ref())
    }
    /// Anzeige glätten (Netzwerk oder Wiederholung mit 30 Bildern/s)
    pub fn smooth(&self) -> bool {
        self.remote || self.replay.is_some()
    }
}

#[derive(Resource, Default)]
pub struct FxQueue {
    pub splashes: Vec<(Vec3, f32)>,
    pub goal: bool,
    pub puddles_dirty: bool,
}

pub fn run(canvas: Option<String>) {
    let mut app = App::new();
    let window = Window {
        title: "WKick".into(),
        canvas,
        fit_canvas_to_parent: true,
        prevent_default_event_handling: false,
        resolution: WindowResolution::new(1280.0, 720.0),
        ..default()
    };
    #[allow(unused_mut)]
    let mut plugins = DefaultPlugins
        .set(WindowPlugin {
            primary_window: Some(window),
            ..default()
        })
        .set(AssetPlugin {
            // Web/Tauri: relativ zur Seite (web/assets), nativ: ../web/assets
            #[cfg(not(target_arch = "wasm32"))]
            file_path: std::env::var("WKICK_ASSETS").unwrap_or_else(|_| {
                concat!(env!("CARGO_MANIFEST_DIR"), "/../web/assets").to_string()
            }),
            meta_check: bevy::asset::AssetMetaCheck::Never,
            ..default()
        });
    // Software-Rendering (z. B. für Tests ohne Grafikkarte): keine Compute-Shader
    #[cfg(not(target_arch = "wasm32"))]
    if std::env::var("WKICK_SOFTWARE").is_ok() {
        plugins = plugins
            .set(bevy::pbr::PbrPlugin {
                use_gpu_instance_buffer_builder: false,
                ..default()
            })
            // Software-GL: Shader im Hauptthread übersetzen (sonst blockiert der GL-Kontext)
            .set(bevy::render::RenderPlugin {
                synchronous_pipeline_compilation: true,
                ..default()
            });
    }
    app.add_plugins(plugins);
    #[cfg(not(target_arch = "wasm32"))]
    if std::env::var("WKICK_SOFTWARE").is_ok() {
        app.add_plugins(NoComputePlugin);
    }
    app.insert_resource(ClearColor(Color::srgb(0.45, 0.6, 0.8)))
        .init_resource::<Game>()
        .init_resource::<FxQueue>()
        .init_resource::<CamFocus>()
        .add_plugins((
            assets::AssetsPlugin,
            stadium::StadiumPlugin,
            arena::ArenaPlugin,
            players::PlayersPlugin,
            humans::HumansPlugin,
            atmos::AtmosPlugin,
            fx::FxPlugin,
        ))
        .add_systems(
            Update,
            (
                bridge_system,
                camera_system.after(bridge_system),
                ctl_screen_system.after(camera_system),
                render_scale_system,
                aim_line.after(bridge_system),
                landing_marker.after(bridge_system),
                goal_wall_system.after(bridge_system),
                readiness.after(bridge_system),
            ),
        );
    #[cfg(not(target_arch = "wasm32"))]
    if devrec::enabled() {
        devrec::plugin(&mut app);
    } else {
        app.add_systems(Update, (native_input.before(bridge_system), dev_screenshot));
    }
    app.run();
}

/// Verarbeitet Befehle aus JS, simuliert, schreibt Anzeige-Daten zurück.
pub(crate) fn bridge_system(mut game: ResMut<Game>, mut fxq: ResMut<FxQueue>, time: Res<Time>) {
    let (cmds, pads, snap_in) = bridge::with(|b| {
        (
            std::mem::take(&mut b.cmds),
            b.pads.clone(),
            b.snapshot_in.take(),
        )
    });
    for c in cmds {
        match c {
            BridgeCmd::StartMatch { cfg, remote } => {
                let (h, a) = (cfg.home.name.clone(), cfg.away.name.clone());
                let (nh, na) = (cfg.home.players.len(), cfg.away.players.len());
                bridge::log(format!(
                    "Simulation anlegen: {h} ({nh} Spieler im Kader) gegen {a} ({na} Spieler)"
                ));
                let mut m = Match::new(*cfg);
                let e = &m.env;
                let wk = match e.cfg.kind {
                    WeatherKind::Clear => "sonnig",
                    WeatherKind::Cloudy => "bewölkt",
                    WeatherKind::Rain => "Regen",
                    WeatherKind::Snow => "Schnee",
                    WeatherKind::Fog => "Nebel",
                };
                bridge::log(format!(
                    "Wetter berechnen: {wk}, {:.0} °C, Wind {:.0} m/s, Luftdichte {:.3} kg/m³",
                    e.cfg.temperature, e.cfg.wind_speed, e.air_density
                ));
                bridge::log(format!(
                    "Platzzustand: Nässe {:.0} %, Schnee {:.0} %, {} Pfützen",
                    e.wetness * 100.0,
                    e.snow * 100.0,
                    e.puddles.len()
                ));
                bridge::log(format!(
                    "Aufstellungen übernehmen: {} – {}",
                    m.teams[0].setup.formation, m.teams[1].setup.formation
                ));
                m.remote = remote;
                game.m = Some(m);
                game.diag = None;
                game.remote = remote;
                game.acc = 0.0;
                game.generation += 1;
                fxq.puddles_dirty = true;
            }
            BridgeCmd::EndMatch => {
                game.m = None;
                game.replay = None;
                game.generation += 1;
            }
            BridgeCmd::Command(cmd) => {
                if let Some(m) = game.m.as_mut() {
                    if let Err(e) = m.command(cmd) {
                        let ev = serde_json::json!({"t":"error","text":e}).to_string();
                        bridge::with(|b| b.events.push(ev));
                    }
                }
            }
            BridgeCmd::ReplayStart => {
                if let Some(m) = game.m.as_ref() {
                    let mut r = Match::new(m.cfg.clone());
                    r.remote = true;
                    game.replay = Some(r);
                }
            }
            BridgeCmd::ReplayFrame(f) => {
                if let Some(r) = game.replay.as_mut() {
                    r.apply_snapshot(&f);
                }
            }
            BridgeCmd::ReplayStop => {
                game.replay = None;
            }
            BridgeCmd::Pause(p) => {
                if let Some(m) = game.m.as_mut() {
                    m.paused = p;
                }
            }
        }
    }
    let g = &mut *game;
    g.frame += 1;
    let frame = g.frame;
    let remote = g.remote;
    let dt = time.delta_secs().min(0.1);
    // Entwicklung: WKICK_DIAG=datei.jsonl schaltet das Test-Protokoll an und schreibt es in die Datei
    #[cfg(not(target_arch = "wasm32"))]
    let diag_file = std::env::var("WKICK_DIAG").ok();
    #[cfg(not(target_arch = "wasm32"))]
    if diag_file.is_some() {
        bridge::with(|b| b.diag_on = true);
    }
    let diag_on = bridge::with(|b| b.diag_on);
    if diag_on != g.diag.is_some() {
        g.diag = diag_on.then(Default::default);
    }
    let Some(m) = g.m.as_mut() else { return };
    // Stick: „oben“ = Blickrichtung der Kamera bzw. Spielrichtung der eigenen Mannschaft
    let (cam_fwd, stick_mode) = bridge::with(|b| (b.cam_fwd, b.stick_mode));
    for (slot, mut pad) in pads {
        let ctl = m.controllers.iter().find(|c| c.slot == slot);
        let team = ctl.map(|c| c.team).unwrap_or(0);
        // Standard / Torwart mit Ball: links/rechts dreht das Ziel (unverändert lassen)
        let aiming = matches!(m.phase, crate::sim::Phase::SetPiece { .. }) || (ctl.and_then(|c| c.active).is_some() && m.keeper_holding() == ctl.and_then(|c| c.active));
        if aiming {
            m.set_pad(slot, pad);
            continue;
        }
        let fwd = if stick_mode == 1 {
            Vec2::new(m.teams[team as usize].dir, 0.0)
        } else {
            // auf die nächste Spielfeld-Achse runden: Kameraschwenks verdrehen die Steuerung nicht
            let v = Vec2::new(cam_fwd[0], cam_fwd[1]);
            if v.x.abs() > v.y.abs() * 1.4 { Vec2::new(v.x.signum(), 0.0) } else if v.y < 0.0 && v.y.abs() > v.x.abs() * 1.4 { Vec2::NEG_Y } else { Vec2::Y }
        };
        let right = Vec2::new(fwd.y, -fwd.x);
        let rot = |v: Vec2| right * v.x + fwd * v.y;
        pad.mv = rot(pad.mv);
        pad.aim = rot(pad.aim);
        m.set_pad(slot, pad);
    }
    if remote {
        if let Some(s) = snap_in {
            m.apply_snapshot(&s);
        }
    } else {
        g.acc += dt;
        let mut n = 0;
        while g.acc >= DT && n < 6 {
            m.step(DT);
            if let Some(d) = g.diag.as_mut() {
                d.after_step(m);
            }
            g.acc -= DT;
            n += 1;
        }
        if let Some(d) = g.diag.as_mut() {
            d.frame(m, dt, n);
        }
        if n == 6 {
            g.acc = 0.0;
        }
    }
    // Ereignisse
    let mut evs = Vec::new();
    let drained: Vec<_> = m.events.drain(..).collect();
    for e in drained {
        if let crate::sim::events::GameEvent::Splash { x, y, v } = &e {
            fxq.splashes.push((w(*x, *y, 0.02), *v));
        }
        if let crate::sim::events::GameEvent::Goal { .. } = &e {
            fxq.goal = true;
        }
        if let Ok(s) = serde_json::to_string(&e) {
            if let Some(d) = g.diag.as_mut() {
                d.event(m, &s);
            }
            evs.push(s);
        }
    }
    if m.env.puddles_changed {
        m.env.puddles_changed = false;
        fxq.puddles_dirty = true;
    }
    let hud = serde_json::to_string(&m.hud()).unwrap_or_default();
    let roster = if frame % 20 == 0 || !evs.is_empty() {
        Some(serde_json::to_string(&m.roster()).unwrap_or_default())
    } else {
        None
    };
    let snap = if !remote { m.snapshot() } else { Vec::new() };
    let diag_lines = g.diag.as_mut().map(|d| std::mem::take(&mut d.lines)).unwrap_or_default();
    #[cfg(not(target_arch = "wasm32"))]
    if let (Some(f), false) = (diag_file, diag_lines.is_empty()) {
        use std::io::Write;
        if let Ok(mut fh) = std::fs::OpenOptions::new().create(true).append(true).open(f) {
            let _ = writeln!(fh, "{}", diag_lines.join("\n"));
        }
    }
    bridge::with(|b| {
        if b.diag_on {
            b.diag_out.extend(diag_lines);
            if b.diag_out.len() > 20000 {
                let cut = b.diag_out.len() - 20000;
                b.diag_out.drain(..cut);
            }
        }
        b.events.extend(evs);
        // nicht unendlich wachsen lassen, falls JS nicht abholt
        if b.events.len() > 500 {
            let cut = b.events.len() - 500;
            b.events.drain(..cut);
        }
        b.hud = hud;
        if let Some(r) = roster {
            b.roster = r;
        }
        if !remote {
            b.snapshot_out = snap;
        }
    });
}

/// Training „Torwand“: Wand im Tor (Kreuzform – die vier Ecken bleiben frei)
fn goal_wall_system(
    game: Res<Game>,
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    mut st: Local<(Option<f32>, Vec<Entity>)>,
) {
    use crate::sim::env::{GOAL_H, GOAL_HALF_W, HALF_L, WALL_HOLE_H, WALL_HOLE_W, WALL_X};
    let want = game.view().and_then(|m| m.env.goal_wall);
    if want == st.0 {
        return;
    }
    for e in st.1.drain(..) {
        commands.entity(e).despawn();
    }
    st.0 = want;
    let Some(side) = want else { return };
    let mat = mats.add(StandardMaterial { base_color: Color::srgb(0.85, 0.86, 0.9), perceptual_roughness: 0.8, ..default() });
    let edge = mats.add(StandardMaterial { base_color: Color::srgb(0.75, 0.1, 0.12), perceptual_roughness: 0.7, ..default() });
    let x = side * (HALF_L + WALL_X) + side * 0.08;
    let t = 0.12;
    // senkrechter Streifen (volle Höhe, zwischen den Ecken) und waagrechter (volle Breite, zwischen oben/unten)
    let parts = [
        (2.0 * (GOAL_HALF_W - WALL_HOLE_W), GOAL_H, GOAL_H / 2.0),
        (2.0 * GOAL_HALF_W, GOAL_H - 2.0 * WALL_HOLE_H, GOAL_H / 2.0),
    ];
    for (width, height, zc) in parts {
        let e = commands
            .spawn((Mesh3d(meshes.add(Cuboid::new(t, height, width))), MeshMaterial3d(mat.clone()), Transform::from_translation(w(x, 0.0, zc))))
            .id();
        st.1.push(e);
    }
    // rote Kanten um die Lücken (gut zu sehen)
    for sy in [-1.0f32, 1.0] {
        for (zc, _) in [(WALL_HOLE_H, 0), (GOAL_H - WALL_HOLE_H, 1)] {
            let y = sy * (GOAL_HALF_W - WALL_HOLE_W / 2.0);
            let e = commands
                .spawn((Mesh3d(meshes.add(Cuboid::new(t * 1.2, 0.06, WALL_HOLE_W))), MeshMaterial3d(edge.clone()), Transform::from_translation(w(x - side * 0.01, y, zc))))
                .id();
            st.1.push(e);
        }
        let e = commands
            .spawn((Mesh3d(meshes.add(Cuboid::new(t * 1.2, WALL_HOLE_H, 0.06))), MeshMaterial3d(edge.clone()), Transform::from_translation(w(x - side * 0.01, sy * (GOAL_HALF_W - WALL_HOLE_W), WALL_HOLE_H / 2.0))))
            .id();
        st.1.push(e);
        let e = commands
            .spawn((Mesh3d(meshes.add(Cuboid::new(t * 1.2, WALL_HOLE_H, 0.06))), MeshMaterial3d(edge.clone()), Transform::from_translation(w(x - side * 0.01, sy * (GOAL_HALF_W - WALL_HOLE_W), GOAL_H - WALL_HOLE_H / 2.0))))
            .id();
        st.1.push(e);
    }
}

/// Szene gilt als bereit, wenn nach dem Aufbau einige Bilder flüssig gerendert wurden
/// (beim ersten Bild werden die Shader übersetzt – das ruckelt).
fn readiness(game: Res<Game>, time: Res<Time>, mut st: Local<(u32, u32, f32, Vec<f32>, bool)>) {
    let (gen, frames, elapsed, dts, done) = &mut *st;
    if *gen != game.generation {
        *gen = game.generation;
        *frames = 0;
        *elapsed = 0.0;
        dts.clear();
        *done = false;
        if game.m.is_some() {
            bridge::log("Shader übersetzen und erste Bilder rendern …");
        }
    }
    if *done || game.m.is_none() {
        return;
    }
    *frames += 1;
    *elapsed += time.delta_secs();
    dts.push(time.delta_secs());
    if dts.len() > 10 {
        dts.remove(0);
    }
    let avg = dts.iter().sum::<f32>() / dts.len().max(1) as f32;
    let smooth = *frames >= 25 && dts.len() == 10 && avg < 0.05;
    if smooth || *elapsed > 10.0 {
        *done = true;
        let fps = 1.0 / avg.max(0.001);
        if smooth {
            bridge::log(format!(
                "Grafik bereit: {} Bilder gerendert, {:.0} fps",
                *frames, fps
            ));
        } else {
            bridge::log(format!(
                "Grafik läuft langsam ({:.0} fps) – ggf. Qualität in den Einstellungen senken",
                fps
            ));
        }
        bridge::with(|b| b.scene_ready = true);
    }
}

#[derive(Component)]
pub struct MainCamera {
    pub look: Vec3,
    pub pos: Vec3,
    /// Geschwindigkeiten der weichen Kamerafahrt (gedämpfte Feder)
    pub pos_v: Vec3,
    pub look_v: Vec3,
}

/// Gedämpfte Feder ohne Überschwingen (wie „SmoothDamp“): weiche Anfahrt und Abbremsung,
/// höchstens `max_speed` m/s – die Kamera springt nie und ruckelt nicht bei jedem Pass.
fn smooth_damp(cur: Vec3, target: Vec3, vel: &mut Vec3, smooth_time: f32, max_speed: f32, dt: f32) -> Vec3 {
    let st = smooth_time.max(0.05);
    let omega = 2.0 / st;
    let x = omega * dt;
    let exp = 1.0 / (1.0 + x + 0.48 * x * x + 0.235 * x * x * x);
    let mut change = cur - target;
    let max_change = max_speed * st;
    change = change.clamp_length_max(max_change);
    let tgt = cur - change;
    let temp = (*vel + change * omega) * dt;
    *vel = (*vel - temp * omega) * exp;
    let mut out = tgt + (change + temp) * exp;
    // nicht über das Ziel hinaus
    if (target - cur).dot(out - target) > 0.0 {
        out = target;
        *vel = (out - target) / dt.max(1e-4);
    }
    out
}

fn dev_look() -> Option<(Vec3, Vec3)> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        let v: Vec<f32> = std::env::var("WKICK_LOOK").ok()?.split(',').filter_map(|x| x.parse().ok()).collect();
        if v.len() == 6 {
            return Some((Vec3::new(v[0], v[1], v[2]), Vec3::new(v[3], v[4], v[5])));
        }
    }
    None
}

fn closeup() -> Option<usize> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        std::env::var("WKICK_CLOSEUP").ok().and_then(|v| v.parse().ok())
    }
    #[cfg(target_arch = "wasm32")]
    {
        None
    }
}

/// Entwickler: WKICK_SHOT=datei.png:sekunden – Bildschirmfoto speichern und beenden
#[cfg(not(target_arch = "wasm32"))]
fn dev_screenshot(mut commands: Commands, time: Res<Time>, mut done: Local<u8>, mut exit: EventWriter<AppExit>) {
    use bevy::render::view::screenshot::{save_to_disk, Screenshot};
    let Ok(spec) = std::env::var("WKICK_SHOT") else { return };
    let mut it = spec.split(':');
    let path = it.next().unwrap_or("shot.png").to_string();
    let times: Vec<f32> = it.filter_map(|t| t.parse().ok()).collect();
    let n = *done as usize;
    if n < times.len() && time.elapsed_secs() > times[n] {
        let p = if times.len() > 1 { path.replace(".png", &format!("_{n}.png")) } else { path.clone() };
        commands.spawn(Screenshot::primary_window()).observe(save_to_disk(p));
        *done += 1;
    } else if n >= times.len() && n > 0 && time.elapsed_secs() > times[n - 1] + 1.5 {
        exit.write(AppExit::Success);
    }
}

/// Zielhilfe beim eigenen Standard: Linie in Schussrichtung, Länge = Kraft, gebogen mit Effet
fn aim_line(game: Res<Game>, mut gizmos: Gizmos, time: Res<Time>) {
    let Some(m) = game.view() else { return };
    let Phase::SetPiece { taker: Some(tk), team, spot, kind, .. } = &m.phase else { return };
    use crate::sim::control::{B_FINESSE, B_LOB, B_SHOOT};
    for c in &m.controllers {
        if c.team != *team || c.active != Some(*tk) {
            continue;
        }
        let p = &m.players[*tk];
        let dir = if c.pad.aim.length() > 0.35 { c.pad.aim.normalize() } else { p.facing_dir() };
        let charging = c.charging_button();
        let power = if charging.is_some() { c.charge_display() } else { 0.0 };
        let lob = matches!(charging, Some(b) if b == B_LOB) || matches!(kind, crate::sim::SetPieceKind::Corner);
        let shot = matches!(charging, Some(b) if b == B_SHOOT);
        // Vorschau-Länge: ohne Aufladen gestrichelt kurz, beim Aufladen wächst sie mit der Kraft
        let len = 6.0 + power * if lob { 45.0 } else if shot { 35.0 } else { 30.0 };
        let side: f32 = if p.left_foot { -1.0 } else { 1.0 };
        let curl = if c.pad.is_held(B_FINESSE) { side * (2.0 + len * 0.08) } else { 0.0 };
        let perp = glam::Vec2::new(-dir.y, dir.x);
        let col = if charging.is_some() { Color::srgb(1.0, 0.85, 0.2) } else { Color::srgba(1.0, 1.0, 1.0, 0.7) };
        let n = 24;
        let mut prev = w(spot.x, spot.y, 0.06);
        for k in 1..=n {
            let u = k as f32 / n as f32;
            let q = *spot + dir * len * u + perp * curl * (u * u);
            let h = if lob { (u * (1.0 - u)) * 4.0 * (2.0 + len * 0.12) } else { 0.0 } + 0.06;
            let pt = w(q.x, q.y, h);
            // Strichelung, wenn noch nicht geladen
            if charging.is_some() || k % 2 == 0 {
                gizmos.line(prev, pt, col);
            }
            prev = pt;
        }
        let end = *spot + dir * len + perp * curl;
        let pulse = 0.6 + (time.elapsed_secs() * 6.0).sin() * 0.1;
        gizmos.circle(Isometry3d::new(w(end.x, end.y, 0.05), Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2)), pulse, col);
    }
}

/// Render-Auflösung anpassen (Leistung): Skalierungsfaktor des Fensters verringern
fn render_scale_system(mut windows: Query<&mut Window>, mut last: Local<f32>) {
    let f = bridge::with(|b| b.render_scale).unwrap_or(1.0);
    if (f - *last).abs() < 1e-3 {
        return;
    }
    let Ok(mut w) = windows.single_mut() else { return };
    let base = w.resolution.base_scale_factor();
    w.resolution.set_scale_factor_override(if f >= 0.999 { None } else { Some(base * f) });
    *last = f;
}

/// Bildschirmposition der gesteuerten Spieler (für die Tastenhilfe am Spieler in JS)
fn ctl_screen_system(
    game: Res<Game>,
    cams: Query<(&Camera, &GlobalTransform), With<MainCamera>>,
) {
    let Ok((cam, gt)) = cams.single() else { return };
    let mut out = Vec::new();
    if let (Some(m), None) = (game.view(), game.replay.as_ref()) {
        let size = cam.logical_viewport_size().unwrap_or(Vec2::ONE);
        for c in &m.controllers {
            let Some(p) = c.active.and_then(|i| m.players.get(i)) else { continue };
            let slot = c.slot;
            if !p.on_pitch {
                continue;
            }
            let wp = w(p.pos.x, p.pos.y, p.z + p.height + 0.35);
            let (x, y, vis) = match cam.world_to_viewport(gt, wp) {
                Ok(v) => (v.x / size.x, v.y / size.y, 1.0),
                Err(_) => (0.0, 0.0, 0.0),
            };
            out.extend_from_slice(&[slot as f32, p.team as f32, x, y, vis]);
        }
    }
    bridge::with(|b| b.ctl_screen = out);
}

/// Fernsehregie: folgt dem Ball mit Vorausschau, zoomt je nach Situation,
/// zeigt Torschützen, Standards von der passenden Seite und besondere Momente.
fn director(m: &Match, focus: &CamFocus, t: f32) -> (Vec3, Vec3, f32) {
    // besondere Momente (Fackel, Flitzer)
    if let Some(f) = focus.target {
        let d = focus.dist.max(8.0);
        // immer vom Platz aus auf das Geschehen schauen, nie aus der Tribüne/Bande
        let side = if f.z > 8.0 { -1.0 } else { 1.0 };
        let look = Vec3::new(f.x, 0.5, f.z.clamp(-(HALF_W + 2.0), HALF_W + 2.0));
        return (look + Vec3::new(-d * 0.35, d * 0.5, side * d), look, 2.2);
    }
    // Wechsel an der Seitenlinie: zeigen, wer geht und wer kommt
    if matches!(m.phase, Phase::SetPiece { .. }) {
        // erst die, die gehen, dann die, die hereinkommen
        let leaving: Vec<Vec3> = m.players.iter().filter(|p| p.leaving).map(|p| w(p.pos.x, p.pos.y, 0.0)).collect();
        let subs: Vec<Vec3> = if leaving.is_empty() {
            m.players.iter().filter(|p| p.entering).map(|p| w(p.pos.x, p.pos.y, 0.0)).collect()
        } else {
            leaving
        };
        if !subs.is_empty() {
            let c = subs.iter().fold(Vec3::ZERO, |a, b| a + *b) / subs.len() as f32;
            let side = if c.z >= 0.0 { 1.0 } else { -1.0 };
            let spread = subs.iter().map(|p| p.distance(c)).fold(0.0f32, f32::max);
            let d = (spread * 1.1 + 10.0).min(40.0);
            return (c + Vec3::new(0.0, d * 0.45, -side * d), c + Vec3::Y * 0.8, 1.5);
        }
    }
    let b = m.ball.pos;
    let ball = w(b.x, b.y, 0.0);
    let vel = w(m.ball.vel.x, m.ball.vel.y, 0.0);
    let speed = m.ball.vel.truncate().length();
    match &m.phase {
        Phase::Goal { team, t: gt } => {
            // Torschütze jubelt: nah heran, leicht kreisend
            let scorer = m.ball.last_touch.map(|i| &m.players[i]).filter(|p| p.team == *team);
            let c = scorer.map(|p| w(p.pos.x, p.pos.y, 0.0)).unwrap_or(ball);
            let a: f32 = 0.6 + gt * 0.12;
            (c + Vec3::new(a.sin() * 9.0, 4.2, a.cos() * 9.0), c + Vec3::Y * 1.1, 2.0)
        }
        Phase::SetPiece { kind, team, spot, .. } => {
            let s = w(spot.x, spot.y, 0.0);
            let goal = m.goal_pos(*team);
            let g = w(goal.x, goal.y, 0.0);
            use crate::sim::SetPieceKind as K;
            match kind {
                K::Penalty => {
                    // hinter dem Schützen, Blick aufs Tor
                    let dirv = (g - s).normalize_or_zero();
                    (s - dirv * 9.0 + Vec3::Y * 3.2, g + Vec3::Y * 1.0, 2.0)
                }
                K::Corner => {
                    // Ecke und Strafraum zusammen im Bild
                    let mid = s.lerp(g, 0.55);
                    (mid + Vec3::new(0.0, 19.0, 30.0), mid, 2.0)
                }
                K::GoalKick => {
                    let mid = s.lerp(Vec3::ZERO, 0.3);
                    (mid + Vec3::new(0.0, 20.0, 34.0), mid, 2.0)
                }
                K::ThrowIn => {
                    let l = s.lerp(Vec3::ZERO, 0.15);
                    (Vec3::new(l.x, 13.0, l.z * 0.4 + 26.0), l, 2.0)
                }
                _ => {
                    let l = Vec3::new(ball.x * 0.9, 0.0, ball.z * 0.6);
                    (Vec3::new(ball.x * 0.86, 16.0, 34.0 + ball.z * 0.15), l, 2.0)
                }
            }
        }
        _ => {
            // Spiel läuft: Vorausschau in Laufrichtung des Balls, langer Ball → weiter weg
            // ruhige Vorausschau (nicht jeden Pass voll mitgehen), Zoom nur bei langen Bällen
            let ahead = (vel * 0.3).clamp_length_max(6.0);
            let zoom = ((speed - 12.0) / 16.0).clamp(0.0, 1.0);
            let near_goal = ((b.x.abs() - 30.0) / 22.0).clamp(0.0, 1.0);
            let l = Vec3::new((ball.x + ahead.x) * 0.9, 0.0, (ball.z + ahead.z) * 0.6);
            let height = 15.0 + zoom * 7.0 - near_goal * 2.0;
            let back = 32.0 + zoom * 12.0 - near_goal * 4.0;
            let _ = t;
            (Vec3::new(l.x * 0.95, height, back + l.z * 0.2), l, 1.8)
        }
    }
}

/// Kamera beim Standard: hinter dem Schützen in Schuss-/Wurfrichtung – tief (nah, z. B. Einwurf,
/// Freistoß in Tornähe) oder hoch (Überblick, z. B. Abstoß, Ecke, weiter Freistoß).
/// Die Trick-Taste wechselt zwischen beiden Ansichten.
fn setpiece_cam(m: &Match) -> Option<(Vec3, Vec3, f32)> {
    use crate::sim::SetPieceKind as K;
    // während eines Wechsels zeigt die Regie die Seitenlinie
    if m.players.iter().any(|p| p.leaving || p.entering) {
        return None;
    }
    // Torwart mit Ball in der Hand, von einem Menschen gesteuert: hoch hinter ihm
    if m.ball.held && matches!(m.phase, Phase::Play) {
        if let Some(k) = m.ball.last_touch {
            if m.controllers.iter().any(|c| c.active == Some(k)) {
                let p = &m.players[k];
                let s = w(p.pos.x, p.pos.y, 0.0);
                let f = p.facing_dir();
                let d3 = w(f.x, f.y, 0.0);
                return Some(behind_cam(s, d3, 11.0, 7.5, 16.0));
            }
        }
    }
    let Phase::SetPiece { kind, team, taker: Some(tk), spot, .. } = &m.phase else { return None };
    if *kind == K::KickOff || !m.sp_aimed {
        return None;
    }
    let p = &m.players[*tk];
    // Richtung: Zielrichtung des Menschen, sonst Blickrichtung
    let dir = p.facing_dir();
    let goal_d = spot.distance(m.goal_pos(*team));
    let low_default = match kind {
        K::ThrowIn | K::Penalty => true,
        K::FreeKick | K::IndirectFreeKick => goal_d < 35.0,
        _ => false,
    };
    let low = low_default != m.sp_view_alt;
    let s = w(spot.x, spot.y, 0.0);
    let d3 = w(dir.x, dir.y, 0.0);
    // Schütze ganz im Bild (unteres Drittel), Blick in Schussrichtung
    if low {
        // Einwurf: näher dran (hinter der Linie ist wenig Platz bis zur Tribüne)
        let (mut c, mut l, f) = if *kind == K::ThrowIn { behind_cam(s, d3, 7.0, 3.0, 11.0) } else { behind_cam(s, d3, 10.5, 3.6, 12.0) };
        // Einwurf: etwas seitlich versetzt, damit der Werfer nicht das halbe Bild verdeckt
        if *kind == K::ThrowIn {
            let side = Vec3::new(-d3.z, 0.0, d3.x) * 0.7;
            c += side;
            l += side * 0.3;
        }
        Some((c, l + Vec3::Y * 0.4, f))
    } else {
        Some(behind_cam(s, d3, 17.0, 11.0, 15.0))
    }
}

/// Kamera hinter dem Spieler (Abstand `back`, Höhe `h`), Blick `ahead` nach vorn.
/// Sie bleibt immer im Innenraum vor den Tribünen: Reicht der Platz nach hinten
/// nicht (Einwurf, Torwart am Tor), rückt sie näher heran und geht dafür höher.
fn behind_cam(s: Vec3, d3: Vec3, back: f32, h: f32, ahead: f32) -> (Vec3, Vec3, f32) {
    let (mx, mz) = (arena::LOW_X - 2.0, arena::LOW_Z - 2.0);
    let mut room = back;
    if d3.x.abs() > 1e-3 {
        let lim = if -d3.x > 0.0 { (mx - s.x) / -d3.x } else { (-mx - s.x) / -d3.x };
        room = room.min(lim.max(0.0));
    }
    if d3.z.abs() > 1e-3 {
        let lim = if -d3.z > 0.0 { (mz - s.z) / -d3.z } else { (-mz - s.z) / -d3.z };
        room = room.min(lim.max(0.0));
    }
    let lost = back - room;
    let pos = s - d3 * room + Vec3::Y * (h + lost * 0.6);
    (pos, s + d3 * (ahead + lost * 0.3), 3.0)
}

/// Markierung, wo ein hoher Ball aufkommt (Abstoß, Flanke, langer Ball)
fn landing_marker(game: Res<Game>, mut gizmos: Gizmos, time: Res<Time>) {
    let Some(m) = game.view() else { return };
    if !matches!(m.phase, Phase::Play) {
        return;
    }
    let Some(l) = m.landing_point() else { return };
    let rot = Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2);
    let c = w(l.x, l.y, 0.05);
    let pulse = (time.elapsed_secs() * 5.0).sin() * 0.08;
    let col = Color::srgba(1.0, 0.92, 0.3, 0.9);
    gizmos.circle(Isometry3d::new(c, rot), 0.9 + pulse, col);
    gizmos.circle(Isometry3d::new(c, rot), 0.45, col);
    gizmos.line(c - Vec3::X * 0.35, c + Vec3::X * 0.35, col);
    gizmos.line(c - Vec3::Z * 0.35, c + Vec3::Z * 0.35, col);
}

pub(crate) fn camera_system(
    game: Res<Game>,
    time: Res<Time>,
    focus: Res<CamFocus>,
    mut cams: Query<(&mut Transform, &mut MainCamera)>,
    mut was_sp: Local<bool>,
    mut was_cut: Local<u32>,
) {
    let Ok((mut tf, mut cam)) = cams.single_mut() else {
        return;
    };
    let dt = time.delta_secs().min(0.1);
    let (mode, intro) = bridge::with(|b| (b.camera.clone(), b.intro));
    let replay = game.replay.is_some();
    let mut speed = 3.0;
    let (pos, look) = match game.view() {
        None if humans::preview_camera(time.elapsed_secs()).is_some() => humans::preview_camera(time.elapsed_secs()).unwrap(),
        None => {
            // Menü: langsame Kamerafahrt ums Stadion
            let t = time.elapsed_secs() * 0.05;
            (Vec3::new(t.cos() * 95.0, 38.0, t.sin() * 75.0), Vec3::ZERO)
        }
        // Entwickler: WKICK_LOOK=px,py,pz,zx,zy,zz – feste Kamera
        Some(_) if dev_look().is_some() => dev_look().unwrap(),
        // Entwickler: WKICK_CLOSEUP=<Spieler> – Kamera nah an einem Spieler (für Modell-Tests)
        Some(m) if closeup().is_some() => {
            let i = closeup().unwrap().min(m.players.len().saturating_sub(1));
            let p = &m.players[i];
            let l = w(p.pos.x, p.pos.y, 1.0);
            let ang = time.elapsed_secs() * 0.25;
            (l + Vec3::new(ang.cos() * 4.0, 0.6, ang.sin() * 4.0), l)
        }
        Some(m) if replay => {
            // Wiederholung: nahe Kamera, leicht seitlich, folgt dem Ball
            let b = m.ball.pos;
            let l = w(b.x, b.y, 0.5);
            (l + Vec3::new(-6.0, 9.0, 20.0), l)
        }
        Some(_) if intro => {
            // Intro: Flug von hoch über dem Stadion hinunter zum Mittelkreis
            let t = time.elapsed_secs() * 0.22;
            (
                Vec3::new(t.cos() * 70.0, 28.0 + (t * 0.7).sin() * 8.0, t.sin() * 55.0),
                Vec3::new(0.0, 2.0, 0.0),
            )
        }
        // Standard (Einwurf, Freistoß, Ecke, Abstoß, Elfmeter): in jeder Kamera aus Sicht des Schützen
        Some(m) if focus.target.is_none() && setpiece_cam(m).is_some() => {
            let (p, l, sp) = setpiece_cam(m).unwrap();
            speed = sp;
            (p, l)
        }
        // Regie (TV-Kamera) bzw. besondere Momente in jeder Kamera
        Some(m) if mode.as_str() == "broadcast" || mode.is_empty() || focus.target.is_some() => {
            let (p, l, sp) = director(m, &focus, time.elapsed_secs());
            speed = sp;
            (p, l)
        }
        Some(m) => {
            let b = m.ball.pos;
            let ball = w(b.x, b.y, 0.0);
            // aktiver Spieler von Slot 0 für die "hinter dem Spieler"-Kamera
            let active = m
                .controllers
                .first()
                .and_then(|c| c.active)
                .map(|i| &m.players[i]);
            match mode.as_str() {
                "tele" => {
                    let l = Vec3::new(ball.x * 0.92, 0.0, ball.z * 0.75);
                    (l + Vec3::new(0.0, 17.0, 34.0), l)
                }
                "wide" => {
                    let l = Vec3::new(ball.x * 0.7, 0.0, ball.z * 0.4);
                    (l + Vec3::new(0.0, 42.0, 72.0), l)
                }
                // nah am Ball (zum Prüfen der Bewegungen)
                "close" => {
                    let l = Vec3::new(ball.x, 0.8, ball.z);
                    (l + Vec3::new(0.0, 4.0, 9.0), l)
                }
                "drone" => {
                    let l = Vec3::new(ball.x, 0.0, ball.z);
                    (l + Vec3::new(0.0, 55.0, 12.0), l)
                }
                "behind" => {
                    let team_dir = active.map(|p| m.teams[p.team as usize].dir).unwrap_or(1.0);
                    let l = Vec3::new(ball.x, 0.0, ball.z) + Vec3::new(team_dir * 12.0, 0.0, 0.0);
                    (Vec3::new(ball.x - team_dir * 22.0, 11.0, ball.z * 0.8), l)
                }
                _ => {
                    // Fernseh-Perspektive von der Haupttribüne
                    let l = Vec3::new(ball.x * 0.9, 0.0, ball.z * 0.6);
                    (Vec3::new(ball.x * 0.86, 17.0, 36.0 + ball.z * 0.15), l)
                }
            }
        }
    };
    // Schnitt statt Kamerafahrt, wenn die Standard-Kamera an- oder ausgeht (wie im Fernsehen)
    let sp_now = game.view().map(|m| setpiece_cam(m).is_some()).unwrap_or(false);
    // GF stellt bei Standards per Teleport auf: dann ebenfalls schneiden (die Oberfläche blendet kurz ab)
    let cut_now = game.view().map(|m| m.cut_seq()).unwrap_or(0);
    let cut = sp_now != *was_sp || cut_now != *was_cut;
    *was_sp = sp_now;
    *was_cut = cut_now;
    if cut {
        cam.pos = pos;
        cam.look = look;
        cam.pos_v = Vec3::ZERO;
        cam.look_v = Vec3::ZERO;
    } else {
        // ruhig wie eine TV-Kamera: weiche Feder, begrenztes Schwenk-/Fahrtempo
        let st = (1.6 / speed).clamp(0.35, 1.2);
        let (mut pv, mut lv) = (cam.pos_v, cam.look_v);
        cam.pos = smooth_damp(cam.pos, pos, &mut pv, st * 1.15, 22.0, dt);
        cam.look = smooth_damp(cam.look, look, &mut lv, st, 26.0, dt);
        cam.pos_v = pv;
        cam.look_v = lv;
    }
    // nie in die Tribüne fahren: tiefe Kameras bleiben vor den Werbebanden
    if cam.pos.y < 12.0 {
        cam.pos.x = cam.pos.x.clamp(-(HALF_L + 4.0), HALF_L + 4.0);
        cam.pos.z = cam.pos.z.clamp(-(HALF_W + 3.5), HALF_W + 3.5);
    }
    *tf = Transform::from_translation(cam.pos).looking_at(cam.look, Vec3::Y);
    // Blickrichtung auf dem Platz (für die Stick-Richtung); von oben: „oben“ im Bild
    {
        let f = tf.forward();
        let mut v = Vec2::new(f.x, -f.z);
        if v.length() < 0.2 {
            let u = tf.up();
            v = Vec2::new(u.x, -u.z);
        }
        let v = v.normalize_or(Vec2::Y);
        bridge::with(|b| b.cam_fwd = [v.x, v.y]);
    }
}

/// Wetter-Einstellungen für die Szene
pub fn sky_color(kind: WeatherKind, time: TimeOfDay) -> Color {
    match (time, kind) {
        (TimeOfDay::Night, _) => Color::srgb(0.02, 0.03, 0.07),
        (TimeOfDay::Evening, WeatherKind::Clear) => Color::srgb(0.85, 0.55, 0.38),
        (TimeOfDay::Evening, _) => Color::srgb(0.35, 0.33, 0.38),
        (_, WeatherKind::Clear) => Color::srgb(0.45, 0.65, 0.92),
        (_, WeatherKind::Fog) => Color::srgb(0.72, 0.74, 0.76),
        (_, WeatherKind::Snow) => Color::srgb(0.75, 0.77, 0.82),
        _ => Color::srgb(0.5, 0.53, 0.58),
    }
}

/// Teststeuerung für die native Entwicklerversion (Tastatur → Slot 0/1)
#[cfg(not(target_arch = "wasm32"))]
fn native_input(keys: Res<ButtonInput<KeyCode>>, mut counters: Local<[[u8; 7]; 2]>) {
    use crate::sim::control::Pad;
    let maps: [([KeyCode; 4], [KeyCode; 7]); 2] = [
        (
            [KeyCode::KeyA, KeyCode::KeyD, KeyCode::KeyS, KeyCode::KeyW],
            [
                KeyCode::KeyJ,
                KeyCode::KeyK,
                KeyCode::KeyL,
                KeyCode::KeyI,
                KeyCode::ShiftLeft,
                KeyCode::KeyQ,
                KeyCode::KeyE,
            ],
        ),
        (
            [
                KeyCode::ArrowLeft,
                KeyCode::ArrowRight,
                KeyCode::ArrowDown,
                KeyCode::ArrowUp,
            ],
            [
                KeyCode::Numpad1,
                KeyCode::Numpad2,
                KeyCode::Numpad3,
                KeyCode::Numpad5,
                KeyCode::Numpad0,
                KeyCode::NumpadAdd,
                KeyCode::Numpad6,
            ],
        ),
    ];
    for (slot, (mv, btn)) in maps.iter().enumerate() {
        let mut p = Pad::default();
        let x = keys.pressed(mv[1]) as i32 - keys.pressed(mv[0]) as i32;
        let y = keys.pressed(mv[3]) as i32 - keys.pressed(mv[2]) as i32;
        p.mv = Vec2::new(x as f32, y as f32).normalize_or_zero();
        for (b, k) in btn.iter().enumerate() {
            if keys.pressed(*k) {
                p.held |= 1 << b;
            }
            if keys.just_pressed(*k) {
                counters[slot][b] = counters[slot][b].wrapping_add(1);
            }
            p.presses[b] = counters[slot][b];
        }
        bridge::with(|br| {
            br.pads.insert(slot as u8, p);
        });
    }
    if keys.just_pressed(KeyCode::KeyC) {
        bridge::with(|b| {
            let modes = ["broadcast", "tele", "wide", "behind", "drone"];
            let i = modes.iter().position(|m| *m == b.camera).unwrap_or(0);
            b.camera = modes[(i + 1) % modes.len()].into();
        });
    }
}

/// Für Software-Renderer ohne Compute-Shader (Test-Umgebungen)
#[cfg(not(target_arch = "wasm32"))]
struct NoComputePlugin;
#[cfg(not(target_arch = "wasm32"))]
impl Plugin for NoComputePlugin {
    fn build(&self, _app: &mut App) {}
    fn finish(&self, app: &mut App) {
        use bevy::render::batching::gpu_preprocessing::{
            GpuPreprocessingMode, GpuPreprocessingSupport,
        };
        if let Some(r) = app.get_sub_app_mut(bevy::render::RenderApp) {
            r.insert_resource(GpuPreprocessingSupport {
                max_supported_mode: GpuPreprocessingMode::None,
            });
        }
    }
}
