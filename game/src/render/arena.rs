//! Stadion-Bauwerk: geschlossene Unterrang-Schüssel (Ecken ausgefüllt), Oberränge auf allen
//! vier Seiten mit Dach, Fassade, Umgebung (Stadt, Bäume, Hügel) hinter den offenen Ecken –
//! und Publikum aus einzelnen Fans (Trikots der Mannschaften, Gästeblock), die je nach
//! Spielsituation aufspringen und jubeln. Stimmung (`CrowdMood`) geht auch an den Ton (JS).
use super::assets::{hash, rgba_image};
use super::*;
use crate::sim::env::*;
use bevy::render::mesh::{Indices, PrimitiveTopology};
use bevy::render::render_asset::RenderAssetUsages;

pub struct ArenaPlugin;

impl Plugin for ArenaPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<CrowdMood>()
            .add_systems(Startup, build_arena)
            .add_systems(Update, (crowd_mood, fans_animate, fan_colors));
    }
}

// ------------------------------------------------------------------ Maße (Welt: X längs, Z quer, Y oben)

/// Innenkante Unterrang: Abstand zur Mittellinie (X) bzw. Längsachse (Z)
pub const LOW_X: f32 = HALF_L + 7.0;
pub const LOW_Z: f32 = HALF_W + 6.5;
pub const LOW_ROWS: usize = 22;
pub const ROW_D: f32 = 0.85;
pub const LOW_RISE: f32 = 0.5;
pub const LOW_BASE: f32 = 1.3;
const UP_ROWS: usize = 15;
const UP_RISE: f32 = 0.62;
/// Oberrang beginnt hinter dem Umlauf
const UP_GAP: f32 = 2.5;
const UP_BASE_EXTRA: f32 = 3.2;
const SEAT_W: f32 = 0.52;

fn low_top() -> f32 {
    LOW_BASE + LOW_ROWS as f32 * LOW_RISE
}
fn up_off0() -> f32 {
    LOW_ROWS as f32 * ROW_D + UP_GAP
}
fn up_base() -> f32 {
    low_top() + UP_BASE_EXTRA
}

/// Kurve hinter dem Tor (Unterrang) auf Seite `side`: Mitte der Sitzfläche, Drehung (Ebene schräg
/// wie die Stufen, Normale zum Spielfeld), Breite und Tiefe – für Choreo und Pyrotechnik.
pub fn end_stand(side: f32) -> (Vec3, Quat, f32, f32) {
    let depth = LOW_ROWS as f32 * ROW_D;
    let tilt = (LOW_RISE / ROW_D).atan();
    let len_d = (depth * depth + (LOW_ROWS as f32 * LOW_RISE).powi(2)).sqrt();
    let c = Vec3::new(side * (LOW_X + depth * 0.5), LOW_BASE + LOW_ROWS as f32 * LOW_RISE * 0.5, 0.0);
    let yaw = if side < 0.0 { std::f32::consts::FRAC_PI_2 } else { -std::f32::consts::FRAC_PI_2 };
    (c, Quat::from_rotation_y(yaw) * Quat::from_rotation_x(tilt), LOW_Z * 2.0 - 4.0, len_d)
}

// ------------------------------------------------------------------ Umlaufpfad (abgerundetes Rechteck)

/// Punkt + Normale (zum Spielfeld) auf dem Pfad einer Reihe mit Versatz `o` nach außen.
/// `corners`: Ecken als Viertelkreis (geschlossen) oder ausgelassen (Oberrang).
fn ring(o: f32, corners: bool, step: f32) -> Vec<(Vec3, Vec3)> {
    let mut pts = vec![];
    let (ax, az) = (LOW_X, LOW_Z);
    // vier Seiten: (Startpunkt, Richtung, Länge, Normale nach innen)
    let sides = [
        (Vec3::new(-ax, 0.0, az + o), Vec3::X, 2.0 * ax, -Vec3::Z),
        (Vec3::new(ax + o, 0.0, az), -Vec3::Z, 2.0 * az, -Vec3::X),
        (Vec3::new(ax, 0.0, -az - o), -Vec3::X, 2.0 * ax, Vec3::Z),
        (Vec3::new(-ax - o, 0.0, -az), Vec3::Z, 2.0 * az, Vec3::X),
    ];
    let corner_c = [Vec3::new(ax, 0.0, az), Vec3::new(ax, 0.0, -az), Vec3::new(-ax, 0.0, -az), Vec3::new(-ax, 0.0, az)];
    for (k, (s, d, len, n)) in sides.iter().enumerate() {
        let (a, b) = if corners { (0.0, *len) } else { (6.0, *len - 6.0) };
        let n_seats = ((b - a) / step).floor() as usize;
        for j in 0..n_seats {
            pts.push((*s + *d * (a + (j as f32 + 0.5) * step), *n));
        }
        if corners {
            // Viertelkreis um die Ecke
            let c = corner_c[k];
            let a0 = n.z.atan2(n.x) + std::f32::consts::PI; // Richtung nach außen
            let r = o.max(0.4);
            let arc = r * std::f32::consts::FRAC_PI_2;
            let n_arc = (arc / step).floor().max(1.0) as usize;
            for j in 0..n_arc {
                let t = (j as f32 + 0.5) / n_arc as f32;
                let ang = a0 - t * std::f32::consts::FRAC_PI_2;
                let out = Vec3::new(ang.cos(), 0.0, ang.sin());
                pts.push((c + out * o, -out));
            }
        }
    }
    pts
}

// ------------------------------------------------------------------ Gitter-Helfer

struct MeshB {
    pos: Vec<[f32; 3]>,
    nrm: Vec<[f32; 3]>,
    uv: Vec<[f32; 2]>,
    idx: Vec<u32>,
}
impl MeshB {
    fn new() -> Self {
        MeshB { pos: vec![], nrm: vec![], uv: vec![], idx: vec![] }
    }
    fn quad(&mut self, p: [Vec3; 4], n: Vec3, uv: [[f32; 2]; 4]) {
        let b = self.pos.len() as u32;
        for k in 0..4 {
            self.pos.push(p[k].to_array());
            self.nrm.push(n.to_array());
            self.uv.push(uv[k]);
        }
        self.idx.extend_from_slice(&[b, b + 1, b + 2, b, b + 2, b + 3]);
    }
    fn build(self) -> Mesh {
        let mut m = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD);
        m.insert_attribute(Mesh::ATTRIBUTE_POSITION, self.pos);
        m.insert_attribute(Mesh::ATTRIBUTE_NORMAL, self.nrm);
        m.insert_attribute(Mesh::ATTRIBUTE_UV_0, self.uv);
        m.insert_indices(Indices::U32(self.idx));
        m
    }
}

/// Stufen eines Rangs: Trittfläche + Setzstufe je Reihe entlang des Pfads
fn steps(b: &mut MeshB, o0: f32, base: f32, rows: usize, rise: f32, corners: bool) {
    for r in 0..rows {
        let o = o0 + r as f32 * ROW_D;
        let h = base + r as f32 * rise;
        let path = ring(o + ROW_D * 0.5, corners, 1.5);
        for k in 0..path.len() {
            let (p, n) = path[k];
            let (q, _) = path[(k + 1) % path.len()];
            if p.distance(q) > 3.0 {
                continue; // Lücke (offene Ecke)
            }
            let back = -n * (ROW_D * 0.5);
            let fwd = n * (ROW_D * 0.5);
            // Trittfläche
            b.quad(
                [p + fwd + Vec3::Y * h, q + fwd + Vec3::Y * h, q + back + Vec3::Y * h, p + back + Vec3::Y * h],
                Vec3::Y,
                [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
            );
            // Setzstufe zur nächsten Reihe
            b.quad(
                [p + back + Vec3::Y * h, q + back + Vec3::Y * h, q + back + Vec3::Y * (h + rise), p + back + Vec3::Y * (h + rise)],
                n,
                [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
            );
        }
        // Brüstung vor der ersten Reihe
        if r == 0 {
            for k in 0..path.len() {
                let (p, n) = path[k];
                let (q, _) = path[(k + 1) % path.len()];
                if p.distance(q) > 3.0 {
                    continue;
                }
                let f = n * (ROW_D * 0.5);
                b.quad(
                    [p + f + Vec3::Y * (h - base), q + f + Vec3::Y * (h - base), q + f + Vec3::Y * (h + 1.0), p + f + Vec3::Y * (h + 1.0)],
                    n,
                    [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
                );
            }
        }
    }
}

// ------------------------------------------------------------------ Fans

/// Atlas: 32 Fan-Typen × 2 Haltungen (sitzend/stehend, jubelnd mit Armen oben)
pub const FAN_TYPES: u32 = 32;
const FW: u32 = 16;
const FH: u32 = 32;
/// Typen 0..20 Heimfans, 20..28 Gäste, 28..32 neutral
const AWAY0: u32 = 20;
const NEUTRAL0: u32 = 28;

#[derive(Resource)]
struct FanAtlas {
    image: Handle<Image>,
    gen: u32,
}

#[derive(Component)]
struct FanGroup {
    phase: f32,
    base_y: f32,
    mat: Handle<StandardMaterial>,
}

/// Stimmung im Stadion 0..1 (für Fans und Ton)
#[derive(Resource, Default)]
pub struct CrowdMood {
    pub level: f32,
    target: f32,
    calm_t: f32,
    goal_t: f32,
}

fn fan_atlas(home: [[u8; 3]; 2], away: [[u8; 3]; 2]) -> Vec<u8> {
    let (w, h) = (FW * FAN_TYPES, FH * 2);
    let mut d = vec![0u8; (w * h * 4) as usize];
    let skins = [[241, 194, 167], [224, 172, 135], [198, 134, 98], [141, 85, 54], [92, 56, 40], [233, 190, 160]];
    let hairs = [[40, 28, 20], [90, 60, 30], [20, 20, 20], [180, 140, 80], [120, 120, 120], [60, 40, 25]];
    for t in 0..FAN_TYPES {
        let r = |k: u32| hash(t * 7 + k, 991);
        let (shirt, alt) = if t < AWAY0 {
            // Heim: Trikotfarbe, ab und zu Zweitfarbe/weiß
            match (r(1) * 10.0) as u32 {
                0..=5 => (home[0], home[1]),
                6..=7 => (home[1], home[0]),
                8 => ([235, 235, 235], home[0]),
                _ => ([30, 30, 34], home[0]),
            }
        } else if t < NEUTRAL0 {
            match (r(1) * 10.0) as u32 {
                0..=6 => (away[0], away[1]),
                _ => (away[1], away[0]),
            }
        } else {
            let n = [[70, 80, 95], [140, 140, 140], [200, 190, 170], [40, 60, 40]];
            (n[(r(1) * 4.0) as usize % 4], [200, 200, 200])
        };
        let skin = skins[(r(2) * 6.0) as usize % 6];
        let hair = hairs[(r(3) * 6.0) as usize % 6];
        let scarf = r(4) < 0.35;
        let cap = r(5) < 0.15;
        for pose in 0..2u32 {
            let ox = t * FW;
            let oy = pose * FH;
            let mut px = |x: i32, y: i32, c: [u8; 3]| {
                if x < 0 || y < 0 || x >= FW as i32 || y >= FH as i32 {
                    return;
                }
                let i = (((oy + y as u32) * w + ox + x as u32) * 4) as usize;
                let shade = 0.88 + hash(x as u32 + ox, y as u32 + oy) * 0.12;
                d[i] = (c[0] as f32 * shade) as u8;
                d[i + 1] = (c[1] as f32 * shade) as u8;
                d[i + 2] = (c[2] as f32 * shade) as u8;
                d[i + 3] = 255;
            };
            let jump = if pose == 1 { -2 } else { 0 };
            // Oberkörper (Trikot)
            for y in 13..32 {
                let half = if y < 16 { 4 + (y - 13) } else { 7 };
                for x in (8 - half)..(8 + half) {
                    let edge = x == 8 - half || x == 8 + half - 1;
                    px(x, y + jump, if edge { [shirt[0] / 2 + 10, shirt[1] / 2 + 10, shirt[2] / 2 + 10] } else { shirt });
                }
            }
            // Schal
            if scarf {
                for x in 4..12 {
                    px(x, 13 + jump, alt);
                    px(x, 14 + jump, alt);
                }
            }
            // Kopf
            for y in 4..13 {
                for x in 4..12 {
                    let dx = x as f32 - 7.5;
                    let dy = y as f32 - 8.5;
                    if dx * dx / 13.0 + dy * dy / 19.0 <= 1.0 {
                        let hair_px = y < 7 || (y < 9 && (x == 4 || x == 11));
                        px(x, y + jump, if hair_px { if cap { alt } else { hair } } else { skin });
                    }
                }
            }
            // Arme
            if pose == 0 {
                for y in 16..27 {
                    px(1, y, shirt);
                    px(14, y, shirt);
                }
                px(1, 27, skin);
                px(14, 27, skin);
            } else {
                for y in 0..14 {
                    let x_l = 2 + (y / 5);
                    px(x_l, y + jump + 2, if y < 3 { skin } else { shirt });
                    px(15 - x_l, y + jump + 2, if y < 3 { skin } else { shirt });
                    px(x_l + 1, y + jump + 2, if y < 3 { skin } else { shirt });
                    px(14 - x_l, y + jump + 2, if y < 3 { skin } else { shirt });
                }
            }
        }
    }
    d
}

fn build_arena(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
) {
    // --- Stufen (Beton) und Sitze
    // beidseitig: Flächen des Bauwerks sieht man von innen und außen (durch die offenen Ecken)
    let concrete = mats.add(StandardMaterial { base_color: Color::srgb(0.52, 0.52, 0.55), perceptual_roughness: 0.95, double_sided: true, cull_mode: None, ..default() });
    let dark = mats.add(StandardMaterial { base_color: Color::srgb(0.16, 0.17, 0.2), perceptual_roughness: 0.8, double_sided: true, cull_mode: None, ..default() });
    let mut low = MeshB::new();
    steps(&mut low, 0.0, LOW_BASE, LOW_ROWS, LOW_RISE, true);
    commands.spawn((Mesh3d(meshes.add(low.build())), MeshMaterial3d(concrete.clone()), Transform::default()));
    let mut up = MeshB::new();
    steps(&mut up, up_off0(), up_base(), UP_ROWS, UP_RISE, false);
    commands.spawn((Mesh3d(meshes.add(up.build())), MeshMaterial3d(concrete.clone()), Transform::default()));

    // --- Umlauf-Band zwischen den Rängen (LED-Bande) und Rückwände / Fassade
    let led = mats.add(StandardMaterial {
        base_color: Color::srgb(0.08, 0.1, 0.16),
        emissive: LinearRgba::rgb(0.25, 0.4, 0.9),
        double_sided: true,
        cull_mode: None,
        ..default()
    });
    let mut band = MeshB::new();
    let mut wall = MeshB::new();
    let low_back = LOW_ROWS as f32 * ROW_D;
    let path = ring(low_back + 0.2, true, 2.0);
    for k in 0..path.len() {
        let (p, n) = path[k];
        let (q, _) = path[(k + 1) % path.len()];
        if p.distance(q) > 3.0 {
            continue;
        }
        let h0 = low_top();
        band.quad([p + Vec3::Y * (up_base() - 1.4), q + Vec3::Y * (up_base() - 1.4), q + Vec3::Y * up_base(), p + Vec3::Y * up_base()], n, [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]]);
        // Rückwand des Unterrangs (in den Ecken die Außenwand)
        let pp = p - n * (UP_GAP + 0.3);
        let qq = q - n * (UP_GAP + 0.3);
        wall.quad([pp + Vec3::Y * 0.0, qq, qq + Vec3::Y * (h0 + 5.0), pp + Vec3::Y * (h0 + 5.0)], n, [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]]);
    }
    // Oberrang: Rückwand bis unters Dach, Seitenwände an den offenen Ecken
    let up_back = up_off0() + UP_ROWS as f32 * ROW_D;
    let top = up_base() + UP_ROWS as f32 * UP_RISE;
    let path = ring(up_back + 0.2, false, 2.0);
    for k in 0..path.len() {
        let (p, n) = path[k];
        let (q, _) = path[(k + 1) % path.len()];
        if p.distance(q) > 3.0 {
            continue;
        }
        wall.quad([p, q, q + Vec3::Y * (top + 5.0), p + Vec3::Y * (top + 5.0)], n, [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]]);
    }
    commands.spawn((Mesh3d(meshes.add(band.build())), MeshMaterial3d(led), Transform::default()));
    commands.spawn((Mesh3d(meshes.add(wall.build())), MeshMaterial3d(dark.clone()), Transform::default()));
    // Seitenwände (Stirnseiten des Oberrangs)
    let cap_mat = concrete.clone();
    for (sx, sz) in [(-1.0f32, -1.0f32), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
        for long in [true, false] {
            // Ende der Längs- bzw. Stirnseite
            let (x, z, yaw) = if long {
                (sx * (LOW_X - 6.0), sz * (LOW_Z + up_off0() + (up_back - up_off0()) * 0.5), std::f32::consts::FRAC_PI_2)
            } else {
                (sx * (LOW_X + up_off0() + (up_back - up_off0()) * 0.5), sz * (LOW_Z - 6.0), 0.0)
            };
            let h = top + 5.0 - up_base() + 2.0;
            commands.spawn((
                Mesh3d(meshes.add(Cuboid::new(0.6, h, up_back - up_off0() + 0.8))),
                MeshMaterial3d(cap_mat.clone()),
                Transform::from_xyz(x, up_base() - 2.0 + h * 0.5, z).with_rotation(Quat::from_rotation_y(yaw)),
            ));
        }
    }

    // --- Dächer über den Oberrängen (leicht durchscheinend) mit Trägern
    let roof_mat = mats.add(StandardMaterial {
        base_color: Color::srgba(0.75, 0.78, 0.82, 0.88),
        alpha_mode: AlphaMode::Blend,
        perceptual_roughness: 0.6,
        double_sided: true,
        cull_mode: None,
        ..default()
    });
    let steel = mats.add(StandardMaterial { base_color: Color::srgb(0.85, 0.86, 0.88), metallic: 0.6, perceptual_roughness: 0.4, ..default() });
    let roof_depth = up_back - up_off0() + 6.0;
    for (long, s) in [(true, -1.0f32), (true, 1.0), (false, -1.0), (false, 1.0)] {
        let len = if long { 2.0 * LOW_X - 12.0 } else { 2.0 * LOW_Z - 12.0 };
        let mid_off = up_back - roof_depth * 0.5 + 0.5;
        let (x, z, yaw) = if long { (0.0, s * (LOW_Z + mid_off), 0.0) } else { (s * (LOW_X + mid_off), 0.0, std::f32::consts::FRAC_PI_2) };
        let tilt = 0.08 * if long { -s } else { s };
        let rot = Quat::from_rotation_y(yaw) * Quat::from_rotation_x(if long { tilt } else { 0.0 }) * Quat::from_rotation_z(if long { 0.0 } else { -tilt });
        commands.spawn((
            Mesh3d(meshes.add(Cuboid::new(if long { len } else { roof_depth }, 0.25, if long { roof_depth } else { len }))),
            MeshMaterial3d(roof_mat.clone()),
            Transform::from_xyz(x, top + 5.5, z).with_rotation(if long { Quat::from_rotation_x(tilt) } else { Quat::from_rotation_z(-tilt) }),
        ));
        let _ = rot;
        // Träger (Fachwerk-Ersatz): schräge Stützen alle 12 m
        let n = (len / 12.0) as i32;
        for j in 0..=n {
            let t = -len * 0.5 + j as f32 * (len / n.max(1) as f32);
            let (bx, bz) = if long { (t, s * (LOW_Z + up_back + 0.5)) } else { (s * (LOW_X + up_back + 0.5), t) };
            let (fx, fz) = if long { (t, s * (LOW_Z + up_back - roof_depth + 1.0)) } else { (s * (LOW_X + up_back - roof_depth + 1.0), t) };
            let a = Vec3::new(bx, top + 9.0, bz);
            let b = Vec3::new(fx, top + 5.6, fz);
            let mid = (a + b) * 0.5;
            let len_b = a.distance(b);
            commands.spawn((
                Mesh3d(meshes.add(Cylinder::new(0.18, len_b))),
                MeshMaterial3d(steel.clone()),
                Transform::from_translation(mid).with_rotation(Quat::from_rotation_arc(Vec3::Y, (a - b).normalize())),
            ));
            commands.spawn((
                Mesh3d(meshes.add(Cylinder::new(0.25, 4.0))),
                MeshMaterial3d(steel.clone()),
                Transform::from_translation(Vec3::new(bx, top + 7.0, bz)),
            ));
        }
    }

    // --- Umgebung: Vorplatz, Bäume, Stadt, Hügel (sichtbar durch die offenen Ecken und über die Dächer)
    let ground = mats.add(StandardMaterial { base_color: Color::srgb(0.34, 0.36, 0.33), perceptual_roughness: 1.0, ..default() });
    commands.spawn((
        Mesh3d(meshes.add(Plane3d::default().mesh().size(900.0, 900.0))),
        MeshMaterial3d(ground),
        Transform::from_xyz(0.0, -0.05, 0.0),
    ));
    let tree_mat = mats.add(StandardMaterial { base_color: Color::srgb(0.16, 0.32, 0.14), perceptual_roughness: 1.0, ..default() });
    let trunk_mat = mats.add(StandardMaterial { base_color: Color::srgb(0.3, 0.22, 0.14), ..default() });
    let crown = meshes.add(Sphere::new(3.2).mesh().ico(2).unwrap());
    let trunk = meshes.add(Cylinder::new(0.35, 3.0));
    for k in 0..90u32 {
        let a = hash(k, 7) * std::f32::consts::TAU;
        let r = 115.0 + hash(k, 8) * 60.0;
        let p = Vec3::new(a.cos() * r * 1.15, 0.0, a.sin() * r * 0.95);
        let s = 0.8 + hash(k, 9) * 0.7;
        commands.spawn((Mesh3d(trunk.clone()), MeshMaterial3d(trunk_mat.clone()), Transform::from_translation(p + Vec3::Y * 1.5 * s).with_scale(Vec3::splat(s))));
        commands.spawn((Mesh3d(crown.clone()), MeshMaterial3d(tree_mat.clone()), Transform::from_translation(p + Vec3::Y * 5.0 * s).with_scale(Vec3::new(s, s * 1.2, s))));
    }
    // Stadt: Häuserblöcke mit Fenstern (Textur), weiter weg Hochhäuser
    let facade = {
        let (fw, fh) = (64u32, 64u32);
        let mut d = Vec::with_capacity((fw * fh * 4) as usize);
        for y in 0..fh {
            for x in 0..fw {
                let win = x % 8 >= 2 && x % 8 <= 5 && y % 8 >= 2 && y % 8 <= 5;
                let lit = hash(x / 8, y / 8) > 0.55;
                let c = if win { if lit { [210, 200, 150] } else { [60, 70, 85] } } else { [150, 145, 138] };
                d.extend_from_slice(&[c[0], c[1], c[2], 255]);
            }
        }
        images.add(rgba_image(fw, fh, d, true))
    };
    for k in 0..70u32 {
        let a = hash(k, 21) * std::f32::consts::TAU;
        let r = 210.0 + hash(k, 22) * 160.0;
        let hgt = 12.0 + hash(k, 23) * if r > 300.0 { 70.0 } else { 30.0 };
        let (bw, bd) = (14.0 + hash(k, 24) * 18.0, 12.0 + hash(k, 25) * 16.0);
        let tint = 0.75 + hash(k, 26) * 0.3;
        let mut m = Cuboid::new(bw, hgt, bd).mesh().build();
        if let Some(bevy::render::mesh::VertexAttributeValues::Float32x2(u)) = m.attribute_mut(Mesh::ATTRIBUTE_UV_0) {
            for uv in u.iter_mut() {
                uv[0] *= bw / 8.0;
                uv[1] *= hgt / 8.0;
            }
        }
        let mat = mats.add(StandardMaterial {
            base_color: Color::srgb(tint, tint * 0.98, tint * 0.95),
            base_color_texture: Some(facade.clone()),
            perceptual_roughness: 0.9,
            ..default()
        });
        commands.spawn((
            Mesh3d(meshes.add(m)),
            MeshMaterial3d(mat),
            Transform::from_xyz(a.cos() * r * 1.2, hgt * 0.5, a.sin() * r).with_rotation(Quat::from_rotation_y(hash(k, 27) * 3.0)),
        ));
    }
    // Hügel am Horizont
    let hill_mat = mats.add(StandardMaterial { base_color: Color::srgb(0.3, 0.42, 0.3), perceptual_roughness: 1.0, ..default() });
    for k in 0..14u32 {
        let a = k as f32 / 14.0 * std::f32::consts::TAU + hash(k, 31);
        let r = 560.0;
        let s = 60.0 + hash(k, 32) * 80.0;
        commands.spawn((
            Mesh3d(meshes.add(Sphere::new(1.0).mesh().uv(16, 8))),
            MeshMaterial3d(hill_mat.clone()),
            Transform::from_xyz(a.cos() * r, -s * 0.55, a.sin() * r).with_scale(Vec3::new(s * 2.2, s, s * 1.6)),
        ));
    }

    // --- Publikum: ein Quad je Fan, in 3 Gruppen (springen versetzt)
    let atlas = images.add(rgba_image(FW * FAN_TYPES, FH * 2, fan_atlas([[200, 30, 40], [240, 240, 240]], [[30, 60, 160], [240, 240, 240]]), false));
    commands.insert_resource(FanAtlas { image: atlas.clone(), gen: u32::MAX });
    let mut groups: Vec<MeshB> = (0..3).map(|_| MeshB::new()).collect();
    let seats_tier = |rows: usize, o0: f32, base: f32, rise: f32, corners: bool, tier: u32, groups: &mut Vec<MeshB>| {
        for r in 0..rows {
            let o = o0 + r as f32 * ROW_D + ROW_D * 0.55;
            let h = base + r as f32 * rise;
            for (k, (p, n)) in ring(o, corners, SEAT_W).into_iter().enumerate() {
                let hk = hash(k as u32 + tier * 100_000, r as u32);
                if hk < 0.1 {
                    continue; // leere Plätze
                }
                // Gästeblock: Kurve +X, mittleres Drittel des Unterrangs
                let away = tier == 0 && p.x > LOW_X - 0.5 && p.z.abs() < LOW_Z * 0.45;
                let t = if away {
                    AWAY0 + (hash(k as u32, r as u32 + 7) * (NEUTRAL0 - AWAY0) as f32) as u32
                } else if hash(k as u32, r as u32 + 9) < 0.08 {
                    NEUTRAL0 + (hash(k as u32, r as u32 + 3) * 4.0) as u32
                } else {
                    (hash(k as u32, r as u32 + 5) * AWAY0 as f32) as u32
                }
                .min(FAN_TYPES - 1);
                let side = Vec3::new(-n.z, 0.0, n.x);
                let wq = 0.46;
                let hq = 0.9;
                let jitter = (hash(k as u32, r as u32 + 11) - 0.5) * 0.08;
                let base_p = p + Vec3::Y * (h + 0.05 + jitter);
                let u0 = t as f32 / FAN_TYPES as f32;
                let u1 = (t + 1) as f32 / FAN_TYPES as f32;
                let g = (hash(k as u32, r as u32 + 13) * 3.0) as usize % 3;
                groups[g].quad(
                    [base_p - side * wq * 0.5, base_p + side * wq * 0.5, base_p + side * wq * 0.5 + Vec3::Y * hq, base_p - side * wq * 0.5 + Vec3::Y * hq],
                    n,
                    [[u0, 0.5], [u1, 0.5], [u1, 0.0], [u0, 0.0]],
                );
            }
        }
    };
    seats_tier(LOW_ROWS, 0.0, LOW_BASE, LOW_RISE, true, 0, &mut groups);
    seats_tier(UP_ROWS, up_off0(), up_base(), UP_RISE, false, 1, &mut groups);
    for (g, mb) in groups.into_iter().enumerate() {
        let mat = mats.add(StandardMaterial {
            base_color_texture: Some(atlas.clone()),
            alpha_mode: AlphaMode::Mask(0.5),
            perceptual_roughness: 0.9,
            double_sided: true,
            cull_mode: None,
            ..default()
        });
        commands.spawn((
            Mesh3d(meshes.add(mb.build())),
            MeshMaterial3d(mat.clone()),
            Transform::default(),
            FanGroup { phase: g as f32 * 0.37, base_y: 0.0, mat },
        ));
    }
}

/// Trikotfarben der Fans an die Mannschaften des Spiels anpassen
fn fan_colors(game: Res<Game>, mut atlas: ResMut<FanAtlas>, mut images: ResMut<Assets<Image>>) {
    let Some(m) = game.view() else { return };
    if atlas.gen == game.generation {
        return;
    }
    atlas.gen = game.generation;
    let col = |c: &str, f: [u8; 3]| -> [u8; 3] {
        let c = c.trim_start_matches('#');
        if c.len() != 6 {
            return f;
        }
        let v = |i: usize| u8::from_str_radix(&c[i..i + 2], 16).unwrap_or(0);
        [v(0), v(2), v(4)]
    };
    let hk = &m.cfg.home.kit;
    let ak = &m.cfg.away.kit;
    let home = [col(&hk.shirt, [200, 30, 40]), col(&hk.shorts, [240, 240, 240])];
    let away = [col(&ak.shirt, [30, 60, 160]), col(&ak.shorts, [240, 240, 240])];
    if let Some(img) = images.get_mut(&atlas.image) {
        img.data = Some(fan_atlas(home, away));
    }
}

/// Stimmung aus der Spielsituation: Torgefahr, Tor, Standards vor dem Tor, ruhige Phasen
fn crowd_mood(game: Res<Game>, time: Res<Time>, mut mood: ResMut<CrowdMood>) {
    let dt = time.delta_secs().min(0.1);
    let Some(m) = game.view() else { return };
    let b = m.ball.xy();
    let home_attacks_goal = m.goal_pos(0); // Tor, auf das die Heimmannschaft spielt
    let d_home_attack = b.distance(home_attacks_goal);
    let d_away_attack = b.distance(m.goal_pos(1));
    let danger_home = ((35.0 - d_home_attack) / 25.0).clamp(0.0, 1.0);
    let danger_away = ((35.0 - d_away_attack) / 25.0).clamp(0.0, 1.0);
    let mut target = 0.22 + danger_home * 0.55 + danger_away * 0.3;
    // Schüsse/hohe schnelle Bälle aufs Tor: kurz laut
    if m.ball.vel.length() > 18.0 && (danger_home > 0.3 || danger_away > 0.3) {
        target = target.max(0.9);
    }
    match &m.phase {
        crate::sim::Phase::Goal { .. } => {
            mood.goal_t = 6.0;
        }
        crate::sim::Phase::SetPiece { kind, .. } => {
            use crate::sim::SetPieceKind as K;
            if matches!(kind, K::Corner | K::Penalty) || (matches!(kind, K::FreeKick) && (danger_home > 0.2 || danger_away > 0.2)) {
                target = target.max(0.65);
            } else {
                target *= 0.7;
            }
        }
        crate::sim::Phase::HalfTime { .. } | crate::sim::Phase::FullTime => target = 0.3,
        _ => {}
    }
    // lange ruhige Phase im Mittelfeld → leiser
    if danger_home < 0.05 && danger_away < 0.05 {
        mood.calm_t += dt;
    } else {
        mood.calm_t = 0.0;
    }
    target -= (mood.calm_t / 20.0).min(1.0) * 0.12;
    if mood.goal_t > 0.0 {
        mood.goal_t -= dt;
        target = 1.0;
    }
    mood.target = target.clamp(0.08, 1.0);
    // schnell lauter, langsam leiser
    let tau = if mood.target > mood.level { 0.35 } else { 2.5 };
    mood.level += (mood.target - mood.level) * (1.0 - (-dt / tau).exp());
    crate::bridge::with(|b| b.crowd_level = mood.level);
}

/// Fans: Arme hoch und Hüpfen je nach Stimmung, Gruppen versetzt
fn fans_animate(time: Res<Time>, mood: Res<CrowdMood>, mut q: Query<(&FanGroup, &mut Transform)>, mut mats: ResMut<Assets<StandardMaterial>>) {
    let t = time.elapsed_secs();
    for (g, mut tf) in &mut q {
        let thresh = 0.45 + g.phase * 0.3;
        let excited = mood.level > thresh;
        let freq = 1.6 + mood.level * 1.4;
        let s = ((t * freq + g.phase * 3.0) * std::f32::consts::TAU).sin();
        let up = excited && s > 0.0;
        tf.translation.y = g.base_y + if excited { s.max(0.0) * 0.12 * mood.level } else { 0.0 };
        if let Some(mat) = mats.get_mut(&g.mat) {
            let want = if up { 0.5 } else { 0.0 };
            if (mat.uv_transform.translation.y - want).abs() > 0.01 {
                mat.uv_transform = bevy::math::Affine2::from_translation(Vec2::new(0.0, want));
            }
        }
    }
}
