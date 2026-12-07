//! Stadion: Rasen mit Mähstreifen, Linien, Tore mit Netz, Tribünen mit
//! Publikum, Werbebanden, Flutlicht. Passt sich Wetter und Tageszeit an.
use super::*;
use crate::sim::env::*;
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
struct GrassStripe(#[allow(dead_code)] bool);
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
) {
    // Kamera
    commands.spawn((
        Camera3d::default(),
        Transform::from_xyz(0.0, 30.0, 60.0).looking_at(Vec3::ZERO, Vec3::Y),
        MainCamera {
            look: Vec3::ZERO,
            pos: Vec3::new(0.0, 30.0, 60.0),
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

    // Rasen: Grundfläche + Mähstreifen
    let grass_noise = {
        let n = 128u32;
        let mut d = Vec::with_capacity((n * n * 4) as usize);
        for y in 0..n {
            for x in 0..n {
                let v = 200 + (hash(x, y) * 55.0) as u8;
                d.extend_from_slice(&[v, v, v, 255]);
            }
        }
        images.add(rgba_image(n, n, d, true))
    };
    let mut grass_mesh = Plane3d::default()
        .mesh()
        .size(PITCH_L + 16.0, PITCH_W + 14.0)
        .build();
    if let Some(bevy::render::mesh::VertexAttributeValues::Float32x2(uvs)) =
        grass_mesh.attribute_mut(Mesh::ATTRIBUTE_UV_0)
    {
        for uv in uvs.iter_mut() {
            uv[0] *= 60.0;
            uv[1] *= 40.0;
        }
    }
    let light = mats.add(StandardMaterial {
        base_color: Color::srgb(0.22, 0.5, 0.18),
        base_color_texture: Some(grass_noise.clone()),
        perceptual_roughness: 0.95,
        ..default()
    });
    let dark = mats.add(StandardMaterial {
        base_color: Color::srgb(0.18, 0.42, 0.15),
        base_color_texture: Some(grass_noise.clone()),
        perceptual_roughness: 0.95,
        ..default()
    });
    commands.spawn((
        Mesh3d(meshes.add(grass_mesh)),
        MeshMaterial3d(dark.clone()),
        Transform::from_xyz(0.0, -0.01, 0.0),
        GrassStripe(false),
    ));
    let n_stripes = 18;
    let sw = PITCH_L / n_stripes as f32;
    for k in 0..n_stripes {
        if k % 2 == 0 {
            let x = -HALF_L + sw * (k as f32 + 0.5);
            let mut m = Plane3d::default().mesh().size(sw, PITCH_W).build();
            if let Some(bevy::render::mesh::VertexAttributeValues::Float32x2(uvs)) =
                m.attribute_mut(Mesh::ATTRIBUTE_UV_0)
            {
                for uv in uvs.iter_mut() {
                    uv[0] *= 3.3;
                    uv[1] *= 40.0;
                }
            }
            commands.spawn((
                Mesh3d(meshes.add(m)),
                MeshMaterial3d(light.clone()),
                Transform::from_xyz(x, 0.0, 0.0),
                GrassStripe(true),
            ));
        }
    }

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

    // Tribünen mit Publikum (Punkte-Textur)
    let crowd = {
        let (cw, ch) = (256u32, 64u32);
        let mut d = Vec::with_capacity((cw * ch * 4) as usize);
        let palette = [
            [200, 30, 40],
            [240, 240, 240],
            [30, 60, 160],
            [230, 200, 40],
            [40, 40, 45],
            [180, 120, 90],
        ];
        for y in 0..ch {
            for x in 0..cw {
                let seat = (x / 2 + (y / 4) * 7) as u32;
                let row_gap = y % 4 == 3;
                let c = if row_gap {
                    [60, 60, 65]
                } else {
                    palette[(hash(seat, y / 4) * 6.0) as usize % 6]
                };
                let shade = 0.75 + hash(x, y) * 0.25;
                d.extend_from_slice(&[
                    (c[0] as f32 * shade) as u8,
                    (c[1] as f32 * shade) as u8,
                    (c[2] as f32 * shade) as u8,
                    255,
                ]);
            }
        }
        images.add(rgba_image(cw, ch, d, true))
    };
    let stand_mat = mats.add(StandardMaterial {
        base_color_texture: Some(crowd),
        perceptual_roughness: 0.9,
        ..default()
    });
    let concrete = mats.add(StandardMaterial {
        base_color: Color::srgb(0.45, 0.45, 0.48),
        perceptual_roughness: 0.95,
        ..default()
    });
    let tilt = 0.55f32;
    let depth = 26.0;
    let mut stand = |center: Vec3, length: f32, yaw: f32| {
        let mut m = Plane3d::default().mesh().size(length, depth).build();
        if let Some(bevy::render::mesh::VertexAttributeValues::Float32x2(u)) =
            m.attribute_mut(Mesh::ATTRIBUTE_UV_0)
        {
            for uv in u.iter_mut() {
                uv[0] *= length / 12.0;
                uv[1] *= depth / 6.0;
            }
        }
        let rot = Quat::from_rotation_y(yaw) * Quat::from_rotation_x(tilt);
        commands.spawn((
            Mesh3d(meshes.add(m)),
            MeshMaterial3d(stand_mat.clone()),
            Transform::from_translation(center).with_rotation(rot),
        ));
        // Rückwand
        let back = center
            + Quat::from_rotation_y(yaw)
                * Vec3::new(
                    0.0,
                    depth * 0.5 * tilt.sin() + 3.0,
                    -depth * 0.5 * tilt.cos() - 0.5,
                );
        commands.spawn((
            Mesh3d(meshes.add(Cuboid::new(length, 8.0, 1.0))),
            MeshMaterial3d(concrete.clone()),
            Transform::from_translation(back).with_rotation(Quat::from_rotation_y(yaw)),
        ));
    };
    let off = depth * 0.5 * tilt.cos();
    let rise = depth * 0.5 * tilt.sin() + 1.5;
    stand(
        Vec3::new(0.0, rise, -(HALF_W + 7.0 + off)),
        PITCH_L + 20.0,
        0.0,
    );
    stand(
        Vec3::new(0.0, rise, HALF_W + 7.0 + off),
        PITCH_L + 20.0,
        std::f32::consts::PI,
    );
    stand(
        Vec3::new(-(HALF_L + 8.0 + off), rise, 0.0),
        PITCH_W + 14.0,
        std::f32::consts::FRAC_PI_2,
    );
    stand(
        Vec3::new(HALF_L + 8.0 + off, rise, 0.0),
        PITCH_W + 14.0,
        -std::f32::consts::FRAC_PI_2,
    );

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
    // Rasen: nass = dunkler und glänzender, Schnee = weißlich
    let tint = |c: (f32, f32, f32)| {
        let (mut r, mut g, mut b) = c;
        r *= 1.0 - wet * 0.25;
        g *= 1.0 - wet * 0.2;
        b *= 1.0 - wet * 0.1;
        let s = snow * 0.85;
        Color::srgb(lerp(r, 0.92, s), lerp(g, 0.93, s), lerp(b, 0.96, s))
    };
    if let Some(mm) = mats.get_mut(&pm.light) {
        mm.base_color = tint((0.22, 0.5, 0.18));
        mm.perceptual_roughness = lerp(0.95, 0.42, wet);
    }
    if let Some(mm) = mats.get_mut(&pm.dark) {
        mm.base_color = tint((0.18, 0.42, 0.15));
        mm.perceptual_roughness = lerp(0.95, 0.42, wet);
    }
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
