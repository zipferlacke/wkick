//! Prozedural erzeugte Meshes, Texturen und Materialien (keine Bilddateien nötig).
use bevy::asset::RenderAssetUsages;
use bevy::image::{ImageAddressMode, ImageSampler, ImageSamplerDescriptor};
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};

pub struct AssetsPlugin;

impl Plugin for AssetsPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(PreStartup, build_assets);
    }
}

#[derive(Resource)]
pub struct Shared {
    pub capsule_torso: Handle<Mesh>,
    pub capsule_limb: Handle<Mesh>,
    pub capsule_arm: Handle<Mesh>,
    pub shorts: Handle<Mesh>,
    pub head: Handle<Mesh>,
    pub hair: Handle<Mesh>,
    pub boot: Handle<Mesh>,
    pub ball: Handle<Mesh>,
    pub ring: Handle<Mesh>,
    pub arrow: Handle<Mesh>,
    pub shadow: Handle<Mesh>,
    pub drop: Handle<Mesh>,
    pub flake: Handle<Mesh>,
    pub puddle: Handle<Mesh>,
    pub skin: Vec<Handle<StandardMaterial>>,
    pub hair_mats: Vec<Handle<StandardMaterial>>,
    pub boot_mat: Handle<StandardMaterial>,
    pub ball_mat: Handle<StandardMaterial>,
    pub ball_mat_snow: Handle<StandardMaterial>,
    pub shadow_mat: Handle<StandardMaterial>,
    pub ring_mats: Vec<Handle<StandardMaterial>>,
    pub drop_mat: Handle<StandardMaterial>,
    pub flake_mat: Handle<StandardMaterial>,
    pub splash_mat: Handle<StandardMaterial>,
    pub puddle_mat: Handle<StandardMaterial>,
}

pub fn rgba_image(w: u32, h: u32, data: Vec<u8>, repeat: bool) -> Image {
    let mut img = Image::new(
        Extent3d {
            width: w,
            height: h,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD | RenderAssetUsages::MAIN_WORLD,
    );
    if repeat {
        img.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
            address_mode_u: ImageAddressMode::Repeat,
            address_mode_v: ImageAddressMode::Repeat,
            ..default()
        });
    }
    img
}

/// einfacher Hash-Rauschwert 0..1
pub fn hash(x: u32, y: u32) -> f32 {
    let mut h = x.wrapping_mul(374761393) ^ y.wrapping_mul(668265263);
    h = (h ^ (h >> 13)).wrapping_mul(1274126177);
    (h ^ (h >> 16)) as f32 / u32::MAX as f32
}

/// Ballmuster: weiß mit dunklen "Panels" (oder orange bei Schnee)
fn ball_texture(base: [u8; 3], panel: [u8; 3]) -> Image {
    let (w, h) = (128u32, 64u32);
    let mut d = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            let u = x as f32 / w as f32 * std::f32::consts::TAU;
            let v = y as f32 / h as f32 * std::f32::consts::PI;
            // Punkte eines Ikosaeders grob als Flecken
            let s =
                (u * 2.5).sin() * (v * 3.0).sin() + (u * 2.5 + 1.0).cos() * (v * 3.0 + 0.7).cos();
            let c = if s > 0.95 { panel } else { base };
            d.extend_from_slice(&[c[0], c[1], c[2], 255]);
        }
    }
    rgba_image(w, h, d, true)
}

fn build_assets(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
) {
    let skin_tones = [
        (0.96, 0.8, 0.69),
        (0.87, 0.67, 0.52),
        (0.72, 0.52, 0.38),
        (0.55, 0.38, 0.26),
        (0.36, 0.24, 0.16),
    ];
    let hair_tones = [
        (0.08, 0.06, 0.05),
        (0.3, 0.2, 0.1),
        (0.55, 0.4, 0.2),
        (0.8, 0.68, 0.4),
        (0.15, 0.12, 0.1),
    ];
    let ball_img = images.add(ball_texture([245, 245, 245], [25, 25, 30]));
    let ball_img_snow = images.add(ball_texture([255, 120, 20], [30, 20, 15]));
    let mk = |c: Color, rough: f32| StandardMaterial {
        base_color: c,
        perceptual_roughness: rough,
        ..default()
    };
    let shared = Shared {
        capsule_torso: meshes.add(Capsule3d::new(0.19, 0.32)),
        capsule_limb: meshes.add(Capsule3d::new(0.075, 0.36)),
        capsule_arm: meshes.add(Capsule3d::new(0.055, 0.42)),
        shorts: meshes.add(Cylinder::new(0.2, 0.22)),
        head: meshes.add(Sphere::new(0.115).mesh().uv(16, 12)),
        hair: meshes.add(Sphere::new(0.12).mesh().uv(12, 8)),
        boot: meshes.add(Cuboid::new(0.24, 0.08, 0.1)),
        ball: meshes.add(Sphere::new(0.11).mesh().uv(24, 16)),
        ring: meshes.add(Torus::new(0.48, 0.58)),
        arrow: meshes.add(Cone {
            radius: 0.18,
            height: 0.32,
        }),
        shadow: meshes.add(Circle::new(0.38)),
        drop: meshes.add(Cuboid::new(0.012, 0.45, 0.012)),
        flake: meshes.add(Sphere::new(0.035).mesh().ico(0).unwrap()),
        puddle: meshes.add(Circle::new(1.0)),
        skin: skin_tones
            .iter()
            .map(|&(r, g, b)| mats.add(mk(Color::srgb(r, g, b), 0.7)))
            .collect(),
        hair_mats: hair_tones
            .iter()
            .map(|&(r, g, b)| mats.add(mk(Color::srgb(r, g, b), 0.9)))
            .collect(),
        boot_mat: mats.add(mk(Color::srgb(0.06, 0.06, 0.07), 0.4)),
        ball_mat: mats.add(StandardMaterial {
            base_color_texture: Some(ball_img),
            perceptual_roughness: 0.45,
            ..default()
        }),
        ball_mat_snow: mats.add(StandardMaterial {
            base_color_texture: Some(ball_img_snow),
            perceptual_roughness: 0.45,
            ..default()
        }),
        shadow_mat: mats.add(StandardMaterial {
            base_color: Color::srgba(0.0, 0.0, 0.0, 0.35),
            alpha_mode: AlphaMode::Blend,
            unlit: true,
            ..default()
        }),
        ring_mats: [
            (0.2, 0.55, 1.0),
            (1.0, 0.25, 0.25),
            (0.3, 0.95, 0.4),
            (1.0, 0.85, 0.2),
        ]
        .iter()
        .map(|&(r, g, b)| {
            mats.add(StandardMaterial {
                base_color: Color::srgb(r, g, b),
                emissive: LinearRgba::rgb(r * 2.0, g * 2.0, b * 2.0),
                unlit: true,
                ..default()
            })
        })
        .collect(),
        drop_mat: mats.add(StandardMaterial {
            base_color: Color::srgba(0.75, 0.8, 0.9, 0.35),
            alpha_mode: AlphaMode::Blend,
            unlit: true,
            ..default()
        }),
        flake_mat: mats.add(StandardMaterial {
            base_color: Color::srgb(0.97, 0.97, 1.0),
            unlit: true,
            ..default()
        }),
        splash_mat: mats.add(StandardMaterial {
            base_color: Color::srgba(0.8, 0.85, 0.95, 0.6),
            alpha_mode: AlphaMode::Blend,
            unlit: true,
            ..default()
        }),
        puddle_mat: mats.add(StandardMaterial {
            base_color: Color::srgba(0.18, 0.22, 0.24, 0.8),
            perceptual_roughness: 0.04,
            reflectance: 0.9,
            alpha_mode: AlphaMode::Blend,
            ..default()
        }),
    };
    commands.insert_resource(shared);
}

pub fn parse_color(hex: &str, fallback: Color) -> Color {
    Srgba::hex(hex.trim_start_matches('#'))
        .map(Color::from)
        .unwrap_or(fallback)
}

/// Trikot-Textur für Muster (Streifen, Ringel, zweigeteilt)
pub fn kit_texture(base: Color, pattern: &str, other: Color) -> Image {
    let (w, h) = (64u32, 64u32);
    let a = base.to_srgba();
    let b = other.to_srgba();
    let to8 = |c: Srgba| {
        [
            (c.red * 255.0) as u8,
            (c.green * 255.0) as u8,
            (c.blue * 255.0) as u8,
            255,
        ]
    };
    let (ca, cb) = (to8(a), to8(b));
    let mut d = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            let use_b = match pattern {
                "stripes" => (x / 8) % 2 == 1,
                "hoops" => (y / 8) % 2 == 1,
                "half" => x >= w / 2,
                _ => false,
            };
            d.extend_from_slice(if use_b { &cb } else { &ca });
        }
    }
    rgba_image(w, h, d, true)
}

/// Trikot-Textur im UV-Layout der Gameplay-Football-Figur (kit_template): oben Trikot (vorne links,
/// hinten rechts, Ärmel außen), darunter Hose, unten Stutzen. Muster: Streifen, Ringel, zweigeteilt.
pub fn gf_kit_image(shirt: Color, sleeves: Color, shorts: Color, socks: Color, pattern: &str, other: Color) -> Image {
    let n = 256u32;
    let to8 = |c: Color| {
        let c = c.to_srgba();
        [(c.red * 255.0) as u8, (c.green * 255.0) as u8, (c.blue * 255.0) as u8, 255]
    };
    let (cs, csl, csh, cso, co) = (to8(shirt), to8(sleeves), to8(shorts), to8(socks), to8(other));
    // Kragen/Nähte etwas dunkler
    let dark = |c: [u8; 4]| [(c[0] as f32 * 0.7) as u8, (c[1] as f32 * 0.7) as u8, (c[2] as f32 * 0.7) as u8, 255];
    let mut d = Vec::with_capacity((n * n * 4) as usize);
    for y in 0..n {
        for x in 0..n {
            let (u, v) = ((x as f32 + 0.5) / n as f32, (y as f32 + 0.5) / n as f32);
            let c = if v < 0.41 {
                // Rumpf: Spalten 0,11–0,39 (vorn) und 0,61–0,89 (hinten); darüber hinaus Ärmel
                let h = if u < 0.5 { u } else { u - 0.5 };
                let sleeve = v < 0.17 && !(0.105..=0.395).contains(&h);
                if sleeve {
                    csl
                } else {
                    let lu = (h - 0.11) / 0.28;
                    let alt = match pattern {
                        "stripes" => ((lu * 7.0).floor() as i32) % 2 == 1,
                        "hoops" => ((v / 0.41 * 7.0).floor() as i32) % 2 == 1,
                        "half" => (lu < 0.5) == (u < 0.5),
                        _ => false,
                    };
                    let base = if alt { co } else { cs };
                    // Kragen oben in der Mitte
                    if v < 0.03 && (lu - 0.5).abs() < 0.18 { dark(base) } else { base }
                }
            } else if v < 0.57 {
                csh
            } else {
                cso
            };
            d.extend_from_slice(&c);
        }
    }
    rgba_image(n, n, d, false)
}
