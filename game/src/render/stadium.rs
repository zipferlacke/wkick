//! Stadion: Rasen mit Mähstreifen, Linien, Tore mit Netz, Tribünen mit
//! Publikum, Werbebanden, Flutlicht. Passt sich Wetter und Tageszeit an.
use super::*;
use crate::sim::env::*;
use bevy::image::{ImageAddressMode, ImageLoaderSettings, ImageSampler, ImageSamplerDescriptor};
use bevy::pbr::{CascadeShadowConfigBuilder, DistanceFog, FogFalloff};

pub struct StadiumPlugin;

impl Plugin for StadiumPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, setup)
            .add_systems(Update, (apply_weather, puddles));
    }
}

#[derive(Component)]
struct Sun;
#[derive(Component)]
struct Floodlight;
#[derive(Component)]
struct PuddleVis;

#[derive(Resource)]
struct PitchMats {
    light: Handle<StandardMaterial>,
    dark: Handle<StandardMaterial>,
    line: Handle<StandardMaterial>,
    applied_gen: u32,
}

fn quad(meshes: &mut Assets<Mesh>, w_: f32, h_: f32) -> Handle<Mesh> {
    meshes.add(Plane3d::default().mesh().size(w_, h_))
}

fn setup(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
    server: Res<AssetServer>,
) {
    // Kamera
    commands.spawn((
        Camera3d::default(),
        Transform::from_xyz(0.0, 30.0, 60.0).looking_at(Vec3::ZERO, Vec3::Y),
        MainCamera {
            look: Vec3::ZERO,
            pos: Vec3::new(0.0, 30.0, 60.0),
            pos_v: Vec3::ZERO,
            look_v: Vec3::ZERO,
        },
        DistanceFog {
            color: Color::srgba(0.7, 0.75, 0.8, 1.0),
            falloff: FogFalloff::Linear {
                start: 400.0,
                end: 900.0,
            },
            ..default()
        },
    ));
    // Sonne
    commands.spawn((
        DirectionalLight {
            illuminance: 9000.0,
            shadows_enabled: true,
            ..default()
        },
        Transform::from_xyz(-30.0, 60.0, 40.0).looking_at(Vec3::ZERO, Vec3::Y),
        CascadeShadowConfigBuilder {
            maximum_distance: 140.0,
            first_cascade_far_bound: 40.0,
            ..default()
        }
        .build(),
        Sun,
    ));
    commands.insert_resource(AmbientLight {
        color: Color::WHITE,
        brightness: 600.0,
        ..default()
    });

    // Rasen wie in Gameplay Football (proceduralpitch.cpp): Grasfoto mit Grundgrün gemischt,
    // großflächige Helligkeitswolken (Perlin) und Abdunklung zum Rand als Vertex-Farbe,
    // Mähmuster über eine Normal-Map – die Streifen entstehen erst durch das Licht.
    let grass_tex: Handle<Image> = server.load_with_settings("pitch/grass.png", |s: &mut ImageLoaderSettings| {
        s.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
            address_mode_u: ImageAddressMode::Repeat,
            address_mode_v: ImageAddressMode::Repeat,
            ..ImageSamplerDescriptor::linear()
        });
    });
    let mow_tex: Handle<Image> = server.load_with_settings("pitch/mow_normal.png", |s: &mut ImageLoaderSettings| {
        s.is_srgb = false;
        s.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor::linear());
    });
    let light = mats.add(StandardMaterial {
        base_color: Color::WHITE,
        base_color_texture: Some(grass_tex),
        normal_map_texture: Some(mow_tex),
        normal_map_channel: bevy::pbr::UvChannel::Uv1,
        perceptual_roughness: 0.92,
        reflectance: 0.35,
        ..default()
    });
    let dark = light.clone();
    commands.spawn((
        Mesh3d(meshes.add(pitch_mesh())),
        MeshMaterial3d(light.clone()),
        Transform::from_xyz(0.0, -0.005, 0.0),
    ));

    // Linien
    let line = mats.add(StandardMaterial {
        base_color: Color::srgb(0.95, 0.95, 0.95),
        perceptual_roughness: 0.8,
        ..default()
    });
    let lw = 0.12;
    let mut lines: Vec<(Vec2, Vec2)> = vec![];
    let (hl, hw) = (HALF_L, HALF_W);
    lines.push((Vec2::new(-hl, -hw), Vec2::new(hl, -hw)));
    lines.push((Vec2::new(-hl, hw), Vec2::new(hl, hw)));
    lines.push((Vec2::new(-hl, -hw), Vec2::new(-hl, hw)));
    lines.push((Vec2::new(hl, -hw), Vec2::new(hl, hw)));
    lines.push((Vec2::new(0.0, -hw), Vec2::new(0.0, hw)));
    for s in [-1.0f32, 1.0] {
        let gx = s * hl;
        let bx = gx - s * BOX_L;
        lines.push((Vec2::new(gx, -BOX_HALF_W), Vec2::new(bx, -BOX_HALF_W)));
        lines.push((Vec2::new(gx, BOX_HALF_W), Vec2::new(bx, BOX_HALF_W)));
        lines.push((Vec2::new(bx, -BOX_HALF_W), Vec2::new(bx, BOX_HALF_W)));
        let sx = gx - s * SIX_L;
        lines.push((Vec2::new(gx, -SIX_HALF_W), Vec2::new(sx, -SIX_HALF_W)));
        lines.push((Vec2::new(gx, SIX_HALF_W), Vec2::new(sx, SIX_HALF_W)));
        lines.push((Vec2::new(sx, -SIX_HALF_W), Vec2::new(sx, SIX_HALF_W)));
        // Strafraumbogen (nur außerhalb des Strafraums)
        let spot = Vec2::new(gx - s * PEN_SPOT, 0.0);
        let n = 24;
        let mut prev: Option<Vec2> = None;
        for k in 0..=n {
            let a = -0.93 + 1.86 * k as f32 / n as f32;
            let p = spot + Vec2::new(-s * a.cos(), a.sin()) * CIRCLE_R;
            if let Some(pp) = prev {
                if (p.x - gx).abs() > BOX_L && (pp.x - gx).abs() > BOX_L {
                    lines.push((pp, p));
                }
            }
            prev = Some(p);
        }
        // Elfmeterpunkt
        lines.push((spot - Vec2::new(0.11, 0.0), spot + Vec2::new(0.11, 0.0)));
        // Eckbögen
        for sy in [-1.0f32, 1.0] {
            let c = Vec2::new(gx, sy * hw);
            let mut prev: Option<Vec2> = None;
            for k in 0..=6 {
                let a = k as f32 / 6.0 * std::f32::consts::FRAC_PI_2;
                let p = c + Vec2::new(-s * a.cos(), -sy * a.sin()) * 1.0;
                if let Some(pp) = prev {
                    lines.push((pp, p));
                }
                prev = Some(p);
            }
        }
    }
    // Mittelkreis
    let n = 48;
    for k in 0..n {
        let a0 = k as f32 / n as f32 * std::f32::consts::TAU;
        let a1 = (k + 1) as f32 / n as f32 * std::f32::consts::TAU;
        lines.push((
            Vec2::new(a0.cos(), a0.sin()) * CIRCLE_R,
            Vec2::new(a1.cos(), a1.sin()) * CIRCLE_R,
        ));
    }
    lines.push((Vec2::new(-0.15, 0.0), Vec2::new(0.15, 0.0)));
    for (a, b) in lines {
        let d = b - a;
        let len = d.length() + lw;
        let mid = (a + b) * 0.5;
        let m = quad(&mut meshes, len, lw);
        let ang = d.y.atan2(d.x);
        commands.spawn((
            Mesh3d(m),
            MeshMaterial3d(line.clone()),
            Transform::from_translation(w(mid.x, mid.y, 0.012))
                .with_rotation(Quat::from_rotation_y(ang)),
        ));
    }
    commands.insert_resource(PitchMats {
        light,
        dark,
        line,
        applied_gen: u32::MAX,
    });

    // Tore
    let post_mat = mats.add(StandardMaterial {
        base_color: Color::WHITE,
        perceptual_roughness: 0.3,
        ..default()
    });
    let net_mat = mats.add(StandardMaterial {
        base_color: Color::srgba(1.0, 1.0, 1.0, 0.28),
        alpha_mode: AlphaMode::Blend,
        double_sided: true,
        cull_mode: None,
        unlit: true,
        base_color_texture: Some(images.add({
            let n = 32u32;
            let mut d = Vec::with_capacity((n * n * 4) as usize);
            for y in 0..n {
                for x in 0..n {
                    let on = x % 8 == 0 || y % 8 == 0;
                    d.extend_from_slice(&[255, 255, 255, if on { 255 } else { 0 }]);
                }
            }
            rgba_image(n, n, d, true)
        })),
        ..default()
    });
    let post = meshes.add(Cylinder::new(POST_R, GOAL_H + POST_R));
    let bar = meshes.add(Cylinder::new(POST_R, GOAL_HALF_W * 2.0 + POST_R * 4.0));
    for s in [-1.0f32, 1.0] {
        let gx = s * HALF_L;
        for py in [-GOAL_HALF_W - POST_R, GOAL_HALF_W + POST_R] {
            commands.spawn((
                Mesh3d(post.clone()),
                MeshMaterial3d(post_mat.clone()),
                Transform::from_translation(w(gx, py, (GOAL_H + POST_R) / 2.0)),
            ));
        }
        commands.spawn((
            Mesh3d(bar.clone()),
            MeshMaterial3d(post_mat.clone()),
            Transform::from_translation(w(gx, 0.0, GOAL_H + POST_R))
                .with_rotation(Quat::from_rotation_x(std::f32::consts::FRAC_PI_2)),
        ));
        // Netz: Rückwand, Seiten, Dach
        let back = gx + s * GOAL_DEPTH;
        let mut net = |center: Vec3, size: Vec2, rot: Quat, uvs: Vec2| {
            let mut m = Plane3d::default().mesh().size(size.x, size.y).build();
            if let Some(bevy::render::mesh::VertexAttributeValues::Float32x2(u)) =
                m.attribute_mut(Mesh::ATTRIBUTE_UV_0)
            {
                for uv in u.iter_mut() {
                    uv[0] *= uvs.x;
                    uv[1] *= uvs.y;
                }
            }
            commands.spawn((
                Mesh3d(meshes.add(m)),
                MeshMaterial3d(net_mat.clone()),
                Transform::from_translation(center).with_rotation(rot),
            ));
        };
        net(
            w(back, 0.0, GOAL_H / 2.0),
            Vec2::new(GOAL_HALF_W * 2.0, GOAL_H),
            Quat::from_rotation_y(std::f32::consts::FRAC_PI_2)
                * Quat::from_rotation_x(std::f32::consts::FRAC_PI_2),
            Vec2::new(10.0, 3.5),
        );
        for sy in [-1.0f32, 1.0] {
            net(
                w(gx + s * GOAL_DEPTH / 2.0, sy * GOAL_HALF_W, GOAL_H / 2.0),
                Vec2::new(GOAL_DEPTH, GOAL_H),
                Quat::from_rotation_x(std::f32::consts::FRAC_PI_2),
                Vec2::new(3.0, 3.5),
            );
        }
        net(
            w(gx + s * GOAL_DEPTH / 2.0, 0.0, GOAL_H),
            Vec2::new(GOAL_DEPTH, GOAL_HALF_W * 2.0),
            Quat::IDENTITY,
            Vec2::new(3.0, 10.0),
        );
        // Eckfahnen
        for sy in [-1.0f32, 1.0] {
            let flag_pole = meshes.add(Cylinder::new(0.02, 1.5));
            let flag_mat = mats.add(StandardMaterial {
                base_color: Color::srgb(1.0, 0.85, 0.1),
                ..default()
            });
            commands.spawn((
                Mesh3d(flag_pole),
                MeshMaterial3d(post_mat.clone()),
                Transform::from_translation(w(gx, sy * HALF_W, 0.75)),
            ));
            commands.spawn((
                Mesh3d(meshes.add(Cuboid::new(0.3, 0.22, 0.01))),
                MeshMaterial3d(flag_mat),
                Transform::from_translation(w(gx - s * 0.16, sy * HALF_W, 1.38)),
            ));
        }
    }

    // Werbebanden (generisch, ohne Marken)
    let board_cols = [
        (0.1, 0.35, 0.85),
        (0.9, 0.9, 0.95),
        (0.95, 0.5, 0.1),
        (0.1, 0.6, 0.35),
    ];
    let board_mats: Vec<_> = board_cols
        .iter()
        .map(|&(r, g, b)| {
            mats.add(StandardMaterial {
                base_color: Color::srgb(r, g, b),
                emissive: LinearRgba::rgb(r * 0.4, g * 0.4, b * 0.4),
                ..default()
            })
        })
        .collect();
    let board = meshes.add(Cuboid::new(10.0, 0.9, 0.15));
    let mut k = 0;
    for (y, len) in [
        (-(HALF_W + 4.5), PITCH_L + 6.0),
        (HALF_W + 4.5, PITCH_L + 6.0),
    ] {
        let n = (len / 10.0) as i32;
        for j in 0..n {
            let x = -len / 2.0 + 5.0 + j as f32 * 10.0;
            commands.spawn((
                Mesh3d(board.clone()),
                MeshMaterial3d(board_mats[k % 4].clone()),
                Transform::from_translation(w(x, y, 0.45)),
            ));
            k += 1;
        }
    }
    for x in [-(HALF_L + 5.0), HALF_L + 5.0] {
        for j in 0..7 {
            let y = -30.0 + j as f32 * 10.0;
            commands.spawn((
                Mesh3d(board.clone()),
                MeshMaterial3d(board_mats[k % 4].clone()),
                Transform::from_translation(w(x, y, 0.45))
                    .with_rotation(Quat::from_rotation_y(std::f32::consts::FRAC_PI_2)),
            ));
            k += 1;
        }
    }

    // Tribünen, Dach, Umgebung und Publikum: arena.rs
    let concrete = mats.add(StandardMaterial {
        base_color: Color::srgb(0.45, 0.45, 0.48),
        perceptual_roughness: 0.95,
        ..default()
    });
    // Flutlichtmasten in den Ecken
    let mast = meshes.add(Cylinder::new(0.5, 45.0));
    let lamp = meshes.add(Cuboid::new(6.0, 3.0, 0.6));
    let lamp_mat = mats.add(StandardMaterial {
        base_color: Color::WHITE,
        emissive: LinearRgba::rgb(30.0, 30.0, 28.0),
        ..default()
    });
    for (sx, sz) in [(-1.0f32, -1.0f32), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
        let base = Vec3::new(sx * (HALF_L + 22.0), 0.0, sz * (HALF_W + 26.0));
        commands.spawn((
            Mesh3d(mast.clone()),
            MeshMaterial3d(concrete.clone()),
            Transform::from_translation(base + Vec3::Y * 22.5),
        ));
        let top = base + Vec3::Y * 46.0;
        commands.spawn((
            Mesh3d(lamp.clone()),
            MeshMaterial3d(lamp_mat.clone()),
            Transform::from_translation(top).looking_at(Vec3::ZERO, Vec3::Y),
            Floodlight,
        ));
        commands.spawn((
            SpotLight {
                intensity: 60_000_000.0,
                range: 220.0,
                outer_angle: 0.75,
                inner_angle: 0.4,
                shadows_enabled: false,
                ..default()
            },
            Transform::from_translation(top)
                .looking_at(Vec3::new(sx * -10.0, 0.0, sz * -5.0), Vec3::Y),
            Visibility::Hidden,
            Floodlight,
        ));
    }
}

/// Licht, Himmel, Nebel und Rasenfarbe passend zum Wetter des aktuellen Spiels
fn apply_weather(
    game: Res<Game>,
    mut pm: ResMut<PitchMats>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    mut clear: ResMut<ClearColor>,
    mut ambient: ResMut<AmbientLight>,
    mut sun: Query<(&mut DirectionalLight, &mut Transform), With<Sun>>,
    mut fog: Query<&mut DistanceFog>,
    mut flood: Query<&mut Visibility, (With<Floodlight>, With<SpotLight>)>,
    mut last_wet: Local<f32>,
) {
    let Some(m) = game.m.as_ref() else { return };
    let cfg = &m.env.cfg;
    let wet = m.env.wetness;
    let snow = m.env.snow;
    let changed = pm.applied_gen != game.generation || (wet - *last_wet).abs() > 0.05;
    if !changed {
        return;
    }
    *last_wet = wet;
    let first = pm.applied_gen != game.generation;
    pm.applied_gen = game.generation;
    clear.0 = sky_color(cfg.kind, cfg.time);
    let night = cfg.time == TimeOfDay::Night;
    let evening = cfg.time == TimeOfDay::Evening;
    let overcast = matches!(
        cfg.kind,
        WeatherKind::Rain | WeatherKind::Snow | WeatherKind::Fog | WeatherKind::Cloudy
    );
    if let Ok((mut l, mut tf)) = sun.single_mut() {
        l.illuminance = if night {
            300.0
        } else if evening {
            4500.0
        } else if overcast {
            3500.0
        } else {
            10000.0
        };
        l.color = if evening {
            Color::srgb(1.0, 0.75, 0.55)
        } else {
            Color::WHITE
        };
        l.shadows_enabled = !overcast || night;
        let elev = if evening { 12.0 } else { 60.0 };
        *tf = Transform::from_xyz(-40.0, elev, 35.0).looking_at(Vec3::ZERO, Vec3::Y);
    }
    ambient.brightness = if night {
        120.0
    } else if overcast {
        900.0
    } else {
        500.0
    };
    ambient.color = if night {
        Color::srgb(0.6, 0.65, 0.9)
    } else {
        Color::WHITE
    };
    let flood_on = night || evening && overcast;
    for mut v in &mut flood {
        *v = if flood_on {
            Visibility::Visible
        } else {
            Visibility::Hidden
        };
    }
    if first {
        crate::bridge::log(format!(
            "Licht einstellen: {}{}",
            if night {
                "Nacht"
            } else if evening {
                "Abendsonne"
            } else {
                "Tageslicht"
            },
            if flood_on { ", Flutlicht an" } else { "" }
        ));
    }
    if let Ok(mut f) = fog.single_mut() {
        let (start, end) = match cfg.kind {
            WeatherKind::Fog => (
                lerp(40.0, 5.0, cfg.intensity),
                lerp(220.0, 90.0, cfg.intensity),
            ),
            WeatherKind::Rain => (
                lerp(150.0, 60.0, cfg.intensity),
                lerp(600.0, 260.0, cfg.intensity),
            ),
            WeatherKind::Snow => (
                lerp(120.0, 40.0, cfg.intensity),
                lerp(500.0, 200.0, cfg.intensity),
            ),
            _ => (400.0, 1200.0),
        };
        f.falloff = FogFalloff::Linear { start, end };
        f.color = clear.0;
    }
    // Rasen: nass = dunkler und glänzender, Schnee = weißlich (Faktor auf die Grastextur)
    let s = snow * 0.85;
    let tint = Color::linear_rgb(
        lerp(1.0 - wet * 0.3, 4.2, s),
        lerp(1.0 - wet * 0.22, 2.6, s),
        lerp(1.0 - wet * 0.1, 5.5, s),
    );
    if let Some(mm) = mats.get_mut(&pm.light) {
        mm.base_color = tint;
        mm.perceptual_roughness = lerp(0.92, 0.4, wet);
    }
    let _ = &pm.dark;
    if let Some(mm) = mats.get_mut(&pm.line) {
        mm.base_color = Color::srgb(
            lerp(0.95, 0.75, snow),
            lerp(0.95, 0.75, snow),
            lerp(0.95, 0.78, snow),
        );
    }
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// Pfützen als spiegelnde Flächen
fn puddles(
    mut commands: Commands,
    game: Res<Game>,
    mut fxq: ResMut<FxQueue>,
    shared: Res<Shared>,
    existing: Query<Entity, With<PuddleVis>>,
) {
    if !fxq.puddles_dirty {
        return;
    }
    fxq.puddles_dirty = false;
    for e in &existing {
        commands.entity(e).despawn();
    }
    let Some(m) = game.m.as_ref() else { return };
    if !m.env.puddles.is_empty() {
        crate::bridge::log(format!(
            "Pfützen auf dem Rasen verteilen: {}",
            m.env.puddles.len()
        ));
    }
    for p in &m.env.puddles {
        commands.spawn((
            Mesh3d(shared.puddle.clone()),
            MeshMaterial3d(shared.puddle_mat.clone()),
            Transform::from_translation(w(p.x, p.y, 0.015))
                .with_rotation(Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2))
                .with_scale(Vec3::new(p.r, p.r * 0.75, 1.0)),
            PuddleVis,
        ));
    }
}

/// Rasenfläche als feines Gitter: UV0 = Grastextur-Kacheln (≈ 21 m wie im Original),
/// UV1 = ganzes Feld (Mähmuster), Vertex-Farbe = Helligkeitswolken + Abdunklung zum Rand
fn pitch_mesh() -> Mesh {
    use bevy::render::mesh::{Indices, PrimitiveTopology};
    let (gl, gw) = (PITCH_L + 16.0, PITCH_W + 14.0);
    let (nx, ny) = (122usize, 84usize);
    let tile = 120.0 / (18.0 * 0.32);
    let mut pos = Vec::with_capacity(nx * ny);
    let mut nrm = Vec::with_capacity(nx * ny);
    let mut uv0 = Vec::with_capacity(nx * ny);
    let mut uv1 = Vec::with_capacity(nx * ny);
    let mut col = Vec::with_capacity(nx * ny);
    for j in 0..ny {
        for i in 0..nx {
            let u = i as f32 / (nx - 1) as f32;
            let v = j as f32 / (ny - 1) as f32;
            let x = (u - 0.5) * gl;
            let y = (v - 0.5) * gw;
            let p = w(x, y, 0.0);
            pos.push([p.x, p.y, p.z]);
            nrm.push([0.0, 1.0, 0.0]);
            uv0.push([x / tile, y / tile]);
            uv1.push([u, v]);
            // Perlin-artige Wolken (zwei Oktaven) wie perlinTex: ±7 % Helligkeit
            let n = value_noise(x * 0.045, y * 0.045) * 0.4 + value_noise(x * 0.11 + 31.0, y * 0.11 + 7.0) * 0.6;
            let n = ((n - 0.5) * 1.7 + 0.5).clamp(0.2, 0.8) - 0.5;
            let bright = 1.0 + n * 0.25;
            // Abdunklung zum Rand (fake ambient occlusion)
            let d = (Vec2::new(x / HALF_L, y / HALF_W).length() * 0.7).clamp(0.0, 1.0);
            let dark = 1.0 - d.powf(1.5) * 0.18;
            let c = bright * dark;
            col.push([c, c, c, 1.0]);
        }
    }
    let mut idx: Vec<u32> = Vec::with_capacity((nx - 1) * (ny - 1) * 6);
    for j in 0..ny - 1 {
        for i in 0..nx - 1 {
            let a = (j * nx + i) as u32;
            let b = a + 1;
            let c = a + nx as u32;
            let d = c + 1;
            idx.extend_from_slice(&[a, b, c, b, d, c]);
        }
    }
    let mut m = Mesh::new(PrimitiveTopology::TriangleList, bevy::asset::RenderAssetUsages::default());
    m.insert_attribute(Mesh::ATTRIBUTE_POSITION, pos);
    m.insert_attribute(Mesh::ATTRIBUTE_NORMAL, nrm);
    m.insert_attribute(Mesh::ATTRIBUTE_UV_0, uv0);
    m.insert_attribute(Mesh::ATTRIBUTE_UV_1, uv1);
    m.insert_attribute(Mesh::ATTRIBUTE_COLOR, col);
    m.insert_indices(Indices::U32(idx));
    // Tangenten für die Normal-Map entlang UV1 (u = Längsachse, v = Breite)
    let n = m.count_vertices();
    let t = w(1.0, 0.0, 0.0);
    m.insert_attribute(Mesh::ATTRIBUTE_TANGENT, vec![[t.x, t.y, t.z, 1.0]; n]);
    m
}

/// glattes Wertrauschen 0..1 (deterministisch)
fn value_noise(x: f32, y: f32) -> f32 {
    let (xi, yi) = (x.floor(), y.floor());
    let (fx, fy) = (x - xi, y - yi);
    let s = |t: f32| t * t * (3.0 - 2.0 * t);
    let h = |a: f32, b: f32| hash((a as i32 + 10000) as u32, (b as i32 + 10000) as u32);
    let a = h(xi, yi);
    let b = h(xi + 1.0, yi);
    let c = h(xi, yi + 1.0);
    let d = h(xi + 1.0, yi + 1.0);
    let (u, v) = (s(fx), s(fy));
    a + (b - a) * u + (c - a) * v + (a - b - c + d) * u * v
}
