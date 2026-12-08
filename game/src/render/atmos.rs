//! Stimmung im Stadion: Choreografie (Tifo) zum Anpfiff, Pyrotechnik im Fanblock,
//! gelegentlich ein Flitzer mit Ordnern. Nicht in jedem Spiel – zufällig je Spiel geplant.
use super::*;
use crate::data::Kit;
use crate::sim::events::GameEvent;
use crate::sim::Phase;
use crate::sim::env::{HALF_L, HALF_W, PITCH_W};

pub struct AtmosPlugin;

impl Plugin for AtmosPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Atmos>()
            .add_systems(Update, (plan, tifo_anim, pyro, streaker));
    }
}

#[derive(Default)]
struct Plan {
    tifo: [bool; 2],
    pyro_kickoff: bool,
    pyro_goal: f32,
    /// Fackel auf den Platz: höchstens einmal im Spiel, selten (Minute)
    pyro_pitch_minute: Option<u32>,
    /// zusätzliches Zünden im Block zwischendurch (Minute)
    pyro_mid_minute: Option<u32>,
    streaker_minute: Option<u32>,
}

#[derive(Resource, Default)]
pub struct Atmos {
    gen: u32,
    plan: Plan,
    rng: u64,
    t: f32,
    score: [u8; 2],
    pyro_done_kickoff: bool,
    pyro_pitch_done: bool,
    pyro_mid_done: bool,
    streaker_done: bool,
}

impl Atmos {
    fn rnd(&mut self) -> f32 {
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 7;
        self.rng ^= self.rng << 17;
        (self.rng >> 11) as f32 / (1u64 << 53) as f32
    }
}

#[derive(Component)]
struct Tifo {
    center: Vec3,
    rot: Quat,
    depth: f32,
    t: f32,
    life: f32,
}
#[derive(Component)]
struct Flare {
    t: f32,
    life: f32,
    puff: f32,
}
#[derive(Component)]
struct Thrown {
    t: f32,
    from: Vec3,
    to: Vec3,
    puff: f32,
}

fn spawn_thrown(commands: &mut Commands, meshes: &mut Assets<Mesh>, mats: &mut Assets<StandardMaterial>, from: Vec3, to: Vec3) {
    let ball = meshes.add(Sphere::new(0.18));
    let mat = mats.add(StandardMaterial { base_color: Color::srgb(1.0, 0.3, 0.1), emissive: LinearRgba::rgb(80.0, 12.0, 2.0), ..default() });
    commands
        .spawn((Transform::from_translation(from), Visibility::default(), Thrown { t: 0.0, from, to, puff: 0.0 }))
        .with_children(|f| {
            f.spawn((Mesh3d(ball), MeshMaterial3d(mat), Transform::default()));
            f.spawn((
                PointLight { color: Color::srgb(1.0, 0.25, 0.08), intensity: 3_000_000.0, range: 16.0, shadows_enabled: false, ..default() },
                Transform::from_xyz(0.0, 0.5, 0.0),
            ));
        });
}

#[derive(Component)]
struct Smoke {
    t: f32,
    vel: Vec3,
}
#[derive(Component)]
struct Streaker {
    /// 0 = Flitzer, 1/2 = Ordner
    role: u8,
    t: f32,
    target: Vec3,
    caught: bool,
}

/// Kurve hinter dem Tor (Unterrang) auf Seite `side`: Mitte und Drehung (aus dem Stadion-Bau)
fn end_stand(side: f32) -> (Vec3, Quat) {
    let (c, r, _, _) = super::arena::end_stand(side);
    (c, r)
}
const DEPTH: f32 = super::arena::LOW_ROWS as f32 * super::arena::ROW_D;

/// Fankurven stehen fest: Heim links (−X), Gästeblock rechts (+X)
fn fan_side(_m: &crate::sim::Match, team: u8) -> f32 {
    if team == 0 { -1.0 } else { 1.0 }
}

fn plan(
    mut commands: Commands,
    game: Res<Game>,
    mut at: ResMut<Atmos>,
    time: Res<Time>,
    old: Query<Entity, Or<(With<Tifo>, With<Flare>, With<Smoke>, With<Streaker>, With<Thrown>)>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
    mut focus: ResMut<CamFocus>,
) {
    if at.gen == game.generation {
        at.t += time.delta_secs();
        return;
    }
    let Some(m) = game.m.as_ref() else { return };
    at.gen = game.generation;
    focus.target = None;
    for e in &old {
        commands.entity(e).despawn();
    }
    at.rng = (m.cfg.seed as u64).wrapping_mul(0x9E3779B97F4A7C15) | 1;
    at.t = 0.0;
    at.score = [0, 0];
    at.pyro_done_kickoff = false;
    at.pyro_pitch_done = false;
    at.pyro_mid_done = false;
    at.streaker_done = false;
    let night = !matches!(m.cfg.weather.time, crate::data::TimeOfDay::Day);
    // seltene Ereignisse: Ende der 1. Halbzeit oder in der 2. Halbzeit, höchstens einmal
    let late_minute = |at: &mut Atmos| if at.rnd() < 0.35 { 35 + (at.rnd() * 9.0) as u32 } else { 58 + (at.rnd() * 27.0) as u32 };
    let pitch = if at.rnd() < 0.12 { Some(late_minute(&mut at)) } else { None };
    let streak = if at.rnd() < 0.05 { Some(late_minute(&mut at)) } else { None };
    let mid = if at.rnd() < 0.5 { Some(15 + (at.rnd() * 65.0) as u32) } else { None };
    at.plan = Plan {
        tifo: [at.rnd() < 0.6, at.rnd() < 0.25],
        pyro_kickoff: at.rnd() < if night { 0.55 } else { 0.4 },
        pyro_goal: 0.5,
        pyro_pitch_minute: pitch,
        pyro_mid_minute: mid,
        streaker_minute: streak,
    };
    // Entwickler: WKICK_ATMOS=all erzwingt alles sofort
    #[cfg(not(target_arch = "wasm32"))]
    if std::env::var("WKICK_ATMOS").as_deref() == Ok("all") {
        at.plan = Plan { tifo: [true, true], pyro_kickoff: true, pyro_goal: 1.0, pyro_pitch_minute: Some(0), pyro_mid_minute: Some(0), streaker_minute: Some(2) };
    }
    // Choreografie in Vereinsfarben hinter dem Tor
    for team in 0..2u8 {
        if !at.plan.tifo[team as usize] {
            continue;
        }
        let kit = if team == 0 { &m.cfg.home.kit } else { &m.cfg.away.kit };
        let pattern = (at.rnd() * 4.0) as u32;
        let img = images.add(tifo_image(kit, pattern));
        let side = fan_side(m, team);
        let (c, rot) = end_stand(side);
        let mat = mats.add(StandardMaterial {
            base_color_texture: Some(img),
            perceptual_roughness: 0.8,
            double_sided: true,
            cull_mode: None,
            ..default()
        });
        // Gästeblock ist nur ein Drittel der Kurve breit
        let (_, _, width, depth) = super::arena::end_stand(side);
        let width = if team == 0 { width } else { width * 0.42 };
        let mesh = meshes.add(Plane3d::default().mesh().size(width, depth - 1.0).build());
        commands.spawn((
            Mesh3d(mesh),
            MeshMaterial3d(mat),
            // über den Köpfen gehalten
            Transform::from_translation(c + rot * Vec3::Y * 1.2).with_rotation(rot).with_scale(Vec3::new(1.0, 1.0, 0.01)),
            Tifo { t: 0.0, life: 75.0, center: c + rot * Vec3::Y * 1.2, rot, depth: depth - 1.0 },
        ));
    }
}

/// Choreo-Bild: große Streifen/Felder in Trikot- und Hosenfarbe
fn tifo_image(kit: &Kit, pattern: u32) -> Image {
    use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
    let a = parse_color(&kit.shirt, Color::srgb(0.8, 0.1, 0.1)).to_srgba();
    let b = parse_color(kit.pattern_color.as_deref().unwrap_or(&kit.shorts), Color::WHITE).to_srgba();
    let (w, h) = (128usize, 64usize);
    let mut px = Vec::with_capacity(w * h * 4);
    for y in 0..h {
        for x in 0..w {
            let fx = x as f32 / w as f32;
            let fy = y as f32 / h as f32;
            let use_b = match pattern {
                0 => ((fx * 8.0) as u32) % 2 == 1,
                1 => ((fy * 5.0) as u32) % 2 == 1,
                2 => ((fx * 6.0) as u32 + (fy * 3.0) as u32) % 2 == 1,
                _ => {
                    let dx = (fx - 0.5) * 2.0;
                    let dy = (fy - 0.5) * 1.0;
                    (dx * dx + dy * dy * 4.0).sqrt() < 0.45
                }
            };
            // einzelne Fans halten ihre Fahne nicht ganz gerade → leichtes Rauschen
            let n = ((x * 7919 + y * 104729) % 97) as f32 / 97.0 * 0.12 + 0.88;
            let c = if use_b { b } else { a };
            px.extend_from_slice(&[(c.red * 255.0 * n) as u8, (c.green * 255.0 * n) as u8, (c.blue * 255.0 * n) as u8, 255]);
        }
    }
    Image::new(
        Extent3d { width: w as u32, height: h as u32, depth_or_array_layers: 1 },
        TextureDimension::D2,
        px,
        TextureFormat::Rgba8UnormSrgb,
        bevy::asset::RenderAssetUsages::RENDER_WORLD,
    )
}

fn tifo_anim(mut commands: Commands, time: Res<Time>, mut q: Query<(Entity, &mut Tifo, &mut Transform)>, mut game: ResMut<Game>, mut said: Local<u32>) {
    let dt = time.delta_secs();
    let mut any = false;
    for (e, mut t, mut tf) in &mut q {
        t.t += dt;
        any = true;
        // von der ersten Reihe nach oben ausrollen, am Ende nach unten wieder einrollen
        // (unterer Rand bleibt liegen – wie echte Blockfahnen)
        let up = (t.t / 4.0).clamp(0.0, 1.0);
        let down = ((t.life - t.t) / 6.0).clamp(0.0, 1.0);
        let k = smooth01(up.min(down)).max(0.01);
        tf.scale.z = k;
        // Plane-Ursprung = Mitte; unteren Rand (lokal +Z = vorn/unten) festhalten
        let front = t.rot * Vec3::Z * (t.depth * 0.5);
        tf.translation = t.center + front * (1.0 - k);
        if t.t > t.life {
            commands.entity(e).despawn();
        }
    }
    if any && *said != game.generation {
        *said = game.generation;
        if let Some(m) = game.m.as_mut() {
            m.events.push(GameEvent::Message { text: "Choreografie in der Kurve!".into() });
        }
    }
}

fn spawn_flares(commands: &mut Commands, at: &mut Atmos, meshes: &mut Assets<Mesh>, mats: &mut Assets<StandardMaterial>, side: f32, n: usize) {
    let (c, rot) = end_stand(side);
    let ball = meshes.add(Sphere::new(0.22));
    let mat = mats.add(StandardMaterial {
        base_color: Color::srgb(1.0, 0.3, 0.1),
        emissive: LinearRgba::rgb(60.0, 10.0, 2.0),
        ..default()
    });
    for _ in 0..n {
        let lx = (at.rnd() - 0.5) * (PITCH_W * 0.6);
        let lz = (at.rnd() - 0.5) * (DEPTH * 0.6);
        let p = c + rot * Vec3::new(lx, 0.8, lz);
        commands
            .spawn((
                Transform::from_translation(p),
                Visibility::default(),
                Flare { t: 0.0, life: 18.0 + at.rnd() * 10.0, puff: 0.0 },
            ))
            .with_children(|f| {
                f.spawn((Mesh3d(ball.clone()), MeshMaterial3d(mat.clone()), Transform::default()));
                f.spawn((
                    PointLight {
                        color: Color::srgb(1.0, 0.25, 0.08),
                        intensity: 2_500_000.0,
                        range: 18.0,
                        shadows_enabled: false,
                        ..default()
                    },
                    Transform::from_xyz(0.0, 0.6, 0.0),
                ));
            });
    }
}

fn pyro(
    mut commands: Commands,
    mut game: ResMut<Game>,
    mut at: ResMut<Atmos>,
    time: Res<Time>,
    mut flares: Query<(Entity, &mut Flare, &Transform)>,
    mut smoke: Query<(Entity, &mut Smoke, &mut Transform, &MeshMaterial3d<StandardMaterial>), Without<Flare>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    mut puff_assets: Local<Option<(Handle<Mesh>, Vec<Handle<StandardMaterial>>)>>,
    mut thrown_q: Query<(Entity, &mut Transform, &mut Thrown), (Without<Flare>, Without<Smoke>)>,
    mut focus: ResMut<CamFocus>,
) {
    let dt = time.delta_secs();
    let (puff_mesh, puff_mats) = puff_assets.get_or_insert_with(|| {
        let mesh = meshes.add(Sphere::new(1.0).mesh().ico(1).unwrap());
        let mats_v = (0..6)
            .map(|k| {
                mats.add(StandardMaterial {
                    base_color: Color::srgba(0.7, 0.68, 0.68, 0.26 - k as f32 * 0.04),
                    alpha_mode: AlphaMode::Blend,
                    perceptual_roughness: 1.0,
                    unlit: false,
                    ..default()
                })
            })
            .collect();
        (mesh, mats_v)
    });
    let mut fire: Option<(f32, usize)> = None;
    let mut throw_side: Option<f32> = None;
    if let Some(m) = game.m.as_ref() {
        if at.plan.pyro_kickoff && !at.pyro_done_kickoff && at.t > 1.0 {
            at.pyro_done_kickoff = true;
            fire = Some((fan_side(m, 0), 6));
        }
        for team in 0..2 {
            let s = m.teams[team].score;
            if s > at.score[team] {
                at.score[team] = s;
                if at.rnd() < at.plan.pyro_goal {
                    fire = Some((fan_side(m, team as u8), 4 + (at.rnd() * 5.0) as usize));
                }
            }
        }
        let minute = m.minute();
        if let Some(mm) = at.plan.pyro_mid_minute {
            if !at.pyro_mid_done && minute >= mm {
                at.pyro_mid_done = true;
                let side = fan_side(m, (at.rnd() * 2.0) as u8);
                fire = Some((side, 3 + (at.rnd() * 4.0) as usize));
            }
        }
        // Fackel auf den Platz – nur bei ruhendem Ball, nie beim Anstoß, höchstens einmal
        if let Some(mm) = at.plan.pyro_pitch_minute {
            let dead = matches!(m.phase, Phase::SetPiece { kind, .. } if kind != crate::sim::SetPieceKind::KickOff && kind != crate::sim::SetPieceKind::Penalty);
            if !at.pyro_pitch_done && !game.remote && minute >= mm && dead && m.hold <= 0.0 {
                at.pyro_pitch_done = true;
                let side = fan_side(m, (at.rnd() * 2.0) as u8);
                fire = Some((side, 5));
                throw_side = Some(side);
            }
        }
    }
    if let Some((side, n)) = fire {
        spawn_flares(&mut commands, &mut at, &mut meshes, &mut mats, side, n);
        if let Some(m) = game.m.as_mut() {
            m.events.push(GameEvent::Message { text: "Pyrotechnik im Fanblock!".into() });
            if let Some(ts) = throw_side {
                let land = w(ts * (HALF_L - 6.0 - at.rnd() * 8.0), (at.rnd() - 0.5) * 30.0, 0.0);
                let (c, _) = end_stand(ts);
                spawn_thrown(&mut commands, &mut meshes, &mut mats, c + Vec3::Y * 4.0, land);
                m.interrupt("pyro", 15.0);
            }
        }
    }
    // Fackeln auf dem Platz: Flugbahn, danach brennen bis die Unterbrechung endet
    let holding = game.m.as_ref().map(|m| m.hold > 0.0).unwrap_or(false);
    for (e, mut tf, mut fl) in &mut thrown_q {
        fl.t += dt;
        let k = (fl.t / 1.4).min(1.0);
        let p = fl.from.lerp(fl.to, k) + Vec3::Y * (4.0 * k * (1.0 - k) * 10.0);
        tf.translation = p;
        if k >= 1.0 {
            fl.puff += dt;
            if fl.puff > 0.18 {
                fl.puff = 0.0;
                commands.spawn((
                    Mesh3d(puff_mesh.clone()),
                    MeshMaterial3d(puff_mats[0].clone()),
                    Transform::from_translation(p + Vec3::Y * 0.3).with_scale(Vec3::splat(0.4)),
                    Smoke { t: 0.0, vel: Vec3::new((fl.t * 3.3).sin() * 0.4, 1.1, (fl.t * 2.1).cos() * 0.4) },
                ));
            }
        }
        // Kamera zeigt Flug und Landung
        focus.target = Some(if k < 1.0 { p.lerp(fl.to, 0.35) } else { fl.to });
        focus.dist = if k < 1.0 { 26.0 } else { 14.0 };
        if fl.t > 2.0 && !holding {
            commands.entity(e).despawn();
            focus.target = None;
        }
    }
    for (e, mut f, tf) in &mut flares {
        f.t += dt;
        f.puff += dt;
        if f.puff > 0.22 && f.t < f.life - 2.0 {
            f.puff = 0.0;
            let r = ((f.t * 13.7).sin() * 0.5 + 0.5) * 0.6;
            commands.spawn((
                Mesh3d(puff_mesh.clone()),
                MeshMaterial3d(puff_mats[0].clone()),
                Transform::from_translation(tf.translation + Vec3::Y * 0.8).with_scale(Vec3::splat(0.5)),
                Smoke { t: 0.0, vel: Vec3::new(r - 0.3, 1.4, (f.t * 7.1).cos() * 0.3) },
            ));
        }
        if f.t > f.life {
            commands.entity(e).despawn();
        }
    }
    for (e, mut s, mut tf, mat) in &mut smoke {
        s.t += dt;
        tf.translation += s.vel * dt;
        s.vel.y *= 1.0 - dt * 0.15;
        tf.scale = Vec3::splat(0.35 + s.t * 0.32);
        let k = ((s.t / 2.5) as usize).min(5);
        if mat.0 != puff_mats[k] {
            commands.entity(e).insert(MeshMaterial3d(puff_mats[k].clone()));
        }
        if s.t > 14.0 {
            commands.entity(e).despawn();
        }
    }
}

fn streaker(
    mut commands: Commands,
    mut game: ResMut<Game>,
    mut at: ResMut<Atmos>,
    time: Res<Time>,
    model: Res<super::humans::HumanModel>,
    mut q: Query<(Entity, &mut Streaker, &mut Transform)>,
    mut runners: Query<&mut super::humans::FreeRunner>,
    children: Query<&Children>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    mut focus: ResMut<CamFocus>,
) {
    let dt = time.delta_secs();
    // auslösen: geplante Minute erreicht, Ball ruht (Standard) – Spiel wird angehalten
    if !at.streaker_done && !game.remote && model.ready() {
        if let (Some(min), Some(m)) = (at.plan.streaker_minute, game.m.as_ref()) {
            if m.minute() >= min && m.hold <= 0.0 && matches!(m.phase, Phase::SetPiece { kind, .. } if kind != crate::sim::SetPieceKind::KickOff) {
                at.streaker_done = true;
                let sx = (at.rnd() - 0.5) * 40.0;
                let from = w(sx, -(HALF_W + 3.0), 0.0);
                let to = w(-sx * 0.6 + (at.rnd() - 0.5) * 20.0, HALF_W * 0.2, 0.0);
                let skin = mats.add(StandardMaterial { base_color: Color::WHITE, ..default() });
                let vest = mats.add(StandardMaterial { base_color: Color::srgb(1.0, 0.85, 0.05), ..default() });
                let black = mats.add(StandardMaterial { base_color: Color::srgb(0.08, 0.08, 0.1), ..default() });
                let blue = mats.add(StandardMaterial { base_color: Color::srgb(0.15, 0.3, 0.75), ..default() });
                for role in 0..3u8 {
                    let start = from + Vec3::new(if role == 0 { 0.0 } else { (role as f32 - 1.5) * 6.0 }, 0.0, if role == 0 { 0.0 } else { -1.0 });
                    let look = super::humans::HumanLook {
                        idx: usize::MAX,
                        skin: Color::srgb(0.93, 0.76, 0.64),
                        hair: Color::srgb(0.35, 0.22, 0.12),
                        beard_color: Color::srgb(0.35, 0.22, 0.12),
                        morph: [0.0, 0.0, 0.1, 0.0, if role == 0 { 0.4 } else { 0.2 }],
                        scale: 1.0,
                        hair_style: if role == 0 { "medium".into() } else { "buzz".into() },
                        beard: if role == 0 { "full".into() } else { "none".into() },
                        freckles: 0.0,
                        long_sleeves: role != 0,
                        boots: Color::srgb(0.1, 0.1, 0.1),
                        shirt: if role == 0 { skin.clone() } else { vest.clone() },
                        shorts: if role == 0 { blue.clone() } else { black.clone() },
                        socks: if role == 0 { skin.clone() } else { black.clone() },
                        shirtless: role == 0,
                    };
                    commands
                        .spawn((Transform::from_translation(start), Visibility::default(), Streaker { role, t: if role == 0 { 0.0 } else { -1.8 }, target: to, caught: false }))
                        .with_children(|r| super::humans::spawn_human_free(r, &model, look));
                }
                if let Some(m) = game.m.as_mut() {
                    m.interrupt("streaker", 15.0);
                }
            }
        }
    }
    // übersprungen / vorbei → Flitzer und Ordner weg
    let holding = game.m.as_ref().map(|m| m.hold > 0.0).unwrap_or(false);
    if !holding && !game.remote {
        for (e, s, _) in &q {
            if s.t > 0.5 {
                commands.entity(e).despawn();
            }
        }
    }
    // Bewegung: Flitzer läuft quer über den Platz, Ordner hinterher; gefangen → gemeinsam zur Seitenlinie
    let runner_pos = q.iter().find(|(_, s, _)| s.role == 0).map(|(_, _, t)| t.translation);
    let mut caught_now = false;
    for (e, mut s, mut tf) in &mut q {
        s.t += dt;
        let speed;
        if s.t < 0.0 {
            speed = 0.0;
        } else if s.role == 0 {
            if s.caught {
                let exit = Vec3::new(tf.translation.x, 0.0, HALF_W + 4.0);
                let d = exit - tf.translation;
                speed = if d.length() > 0.5 { 1.6 } else { 0.0 };
                if d.length() > 0.1 {
                    tf.translation += d.normalize() * speed * dt;
                    tf.rotation = Quat::from_rotation_y(f32::atan2(-d.z, d.x));
                }
            } else {
                // Zickzack zum Ziel, danach Haken schlagen
                let wiggle = Vec3::new(0.0, 0.0, (s.t * 1.7).sin() * 0.6);
                let mut d = s.target + wiggle - tf.translation;
                if d.length() < 2.0 {
                    s.target = Vec3::new(-s.target.x * 0.8, 0.0, -s.target.z.signum() * 12.0);
                    d = s.target - tf.translation;
                }
                speed = 6.2;
                tf.translation += d.normalize() * speed * dt;
                tf.rotation = Quat::from_rotation_y(f32::atan2(-d.z, d.x));
            }
        } else if let Some(rp) = runner_pos {
            let d = rp - tf.translation;
            if d.length() > 1.1 {
                speed = if s.caught { 1.6 } else { 6.6 };
                tf.translation += d.normalize() * speed * dt;
                tf.rotation = Quat::from_rotation_y(f32::atan2(-d.z, d.x));
            } else {
                speed = if s.caught { 1.6 } else { 0.0 };
                if !s.caught {
                    caught_now = true;
                }
            }
        } else {
            speed = 0.0;
        }
        for c in children.iter_descendants(e) {
            if let Ok(mut fr) = runners.get_mut(c) {
                fr.speed = speed;
            }
        }
        if s.t > 26.0 {
            commands.entity(e).despawn();
        }
    }
    // Kamera folgt dem Flitzer
    if let Some(rp) = q.iter().find(|(_, s, _)| s.role == 0).map(|(_, _, t)| t.translation) {
        focus.target = Some(rp);
        focus.dist = 17.0;
    } else if q.is_empty() && focus.target.is_some() && game.m.as_ref().map(|m| m.hold_kind != Some("pyro")).unwrap_or(true) {
        focus.target = None;
    }
    if caught_now {
        for (_, mut s, _) in &mut q {
            s.caught = true;
        }
    }
}

fn smooth01(x: f32) -> f32 {
    x * x * (3.0 - 2.0 * x)
}
