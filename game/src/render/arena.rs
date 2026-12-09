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
            .add_systems(Update, (crowd_mood, fans_animate, build_crowd));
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

#[derive(Component)]
struct FanGroup {
    phase: f32,
    /// Arme oben (nur sichtbar, wenn die Gruppe jubelt)
    arms: bool,
}

/// Stimmung im Stadion 0..1 (für Fans und Ton)
#[derive(Resource, Default)]
pub struct CrowdMood {
    pub level: f32,
    target: f32,
    calm_t: f32,
    goal_t: f32,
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

    // --- Durchgänge in die Katakomben in den vier Ecken des Unterrangs (Ordner führen Flitzer
    //     hier ab, Spieler mit Platzverweis gehen hier vom Feld)
    let black = mats.add(StandardMaterial { base_color: Color::srgb(0.01, 0.01, 0.012), perceptual_roughness: 1.0, double_sided: true, cull_mode: None, ..default() });
    let frame = mats.add(StandardMaterial { base_color: Color::srgb(0.62, 0.62, 0.64), perceptual_roughness: 0.8, ..default() });
    let sign = mats.add(StandardMaterial { base_color: Color::srgb(0.05, 0.6, 0.2), emissive: LinearRgba::rgb(0.1, 1.6, 0.4), ..default() });
    for t in crate::sim::extras::tunnels() {
        let out = Vec3::new(t.x.signum(), 0.0, -t.y.signum()).normalize();
        // Öffnung vor die Tribünenecke gesetzt (die Ecke springt nach außen zurück)
        let c = w(t.x, t.y, 0.0) - out * crate::sim::extras::TUNNEL_FRONT;
        let yaw = Quat::from_rotation_arc(Vec3::Z, out);
        let (tw, th) = (3.2, 2.25);
        // dunkle Öffnung (Tiefe: Kasten nach hinten in die Tribüne)
        commands.spawn((Mesh3d(meshes.add(Cuboid::new(tw, th, 6.0))), MeshMaterial3d(black.clone()), Transform::from_translation(c + out * 3.0 + Vec3::Y * th * 0.5).with_rotation(yaw)));
        // Rahmen: Pfosten und Sturz
        for sx in [-1.0f32, 1.0] {
            let side = yaw * Vec3::X * sx * (tw * 0.5 + 0.15);
            commands.spawn((Mesh3d(meshes.add(Cuboid::new(0.3, th + 0.3, 0.4))), MeshMaterial3d(frame.clone()), Transform::from_translation(c + side + Vec3::Y * (th + 0.3) * 0.5 - out * 0.05).with_rotation(yaw)));
        }
        commands.spawn((Mesh3d(meshes.add(Cuboid::new(tw + 0.6, 0.3, 0.4))), MeshMaterial3d(frame.clone()), Transform::from_translation(c + Vec3::Y * (th + 0.15) - out * 0.05).with_rotation(yaw)));
        // grünes Notausgang-Schild
        commands.spawn((Mesh3d(meshes.add(Cuboid::new(0.9, 0.3, 0.06))), MeshMaterial3d(sign.clone()), Transform::from_translation(c + Vec3::Y * (th + 0.5) - out * 0.28).with_rotation(yaw)));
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
fn fans_animate(time: Res<Time>, mood: Res<CrowdMood>, mut q: Query<(&FanGroup, &mut Transform, &mut Visibility)>) {
    let t = time.elapsed_secs();
    for (g, mut tf, mut vis) in &mut q {
        let thresh = 0.45 + g.phase * 0.3;
        let excited = mood.level > thresh;
        let freq = 1.6 + mood.level * 1.4;
        let s = ((t * freq + g.phase * 3.0) * std::f32::consts::TAU).sin();
        tf.translation.y = if excited { s.max(0.0) * 0.12 * mood.level } else { 0.0 };
        if g.arms {
            let want = if excited && s > -0.3 { Visibility::Inherited } else { Visibility::Hidden };
            if *vis != want {
                *vis = want;
            }
        }
    }
}

// ------------------------------------------------------------------ Fans (3D, Low-Poly)

/// Box ohne Boden/Rückseite (vom Spielfeld aus unsichtbar) mit Farbe je Fläche – Vertex-Farben,
/// damit alle Fans einer Gruppe ein einziges Mesh sind.
struct CrowdB {
    pos: Vec<[f32; 3]>,
    nrm: Vec<[f32; 3]>,
    col: Vec<[f32; 4]>,
    idx: Vec<u32>,
}
impl CrowdB {
    fn new() -> Self {
        CrowdB { pos: vec![], nrm: vec![], col: vec![], idx: vec![] }
    }
    fn face(&mut self, p: [Vec3; 4], n: Vec3, c: [f32; 4]) {
        let b = self.pos.len() as u32;
        for v in p {
            self.pos.push(v.to_array());
            self.nrm.push(n.to_array());
            self.col.push(c);
        }
        // Umlaufsinn passend zur Normale (sonst wird die Fläche weggeschnitten)
        if (p[1] - p[0]).cross(p[2] - p[0]).dot(n) >= 0.0 {
            self.idx.extend_from_slice(&[b, b + 1, b + 2, b, b + 2, b + 3]);
        } else {
            self.idx.extend_from_slice(&[b, b + 2, b + 1, b, b + 3, b + 2]);
        }
    }
    /// Box: Mitte unten `o`, Achsen f (zum Feld), s (seitlich), u (oben); Halbmaße hf, hs, Höhe h.
    /// `top`: Farbe der Oberseite (Haare, Mütze), `col`: Rest. `back`: Rückseite mitzeichnen.
    fn boxy(&mut self, o: Vec3, f: Vec3, s: Vec3, u: Vec3, hf: f32, hs: f32, h: f32, col: [f32; 4], top: [f32; 4], back: bool) {
        let c = |a: f32, b: f32, z: f32| o + f * a * hf + s * b * hs + u * z * h;
        // vorne
        self.face([c(1., -1., 0.), c(1., 1., 0.), c(1., 1., 1.), c(1., -1., 1.)], f, col);
        // Seiten (etwas dunkler)
        let sh = [col[0] * 0.8, col[1] * 0.8, col[2] * 0.8, 1.0];
        self.face([c(-1., 1., 0.), c(-1., 1., 1.), c(1., 1., 1.), c(1., 1., 0.)], s, sh);
        self.face([c(-1., -1., 0.), c(1., -1., 0.), c(1., -1., 1.), c(-1., -1., 1.)], -s, sh);
        // oben
        self.face([c(1., -1., 1.), c(1., 1., 1.), c(-1., 1., 1.), c(-1., -1., 1.)], u, top);
        if back {
            self.face([c(-1., -1., 0.), c(-1., -1., 1.), c(-1., 1., 1.), c(-1., 1., 0.)], -f, sh);
        }
    }
    fn build(self) -> Mesh {
        let mut m = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD);
        m.insert_attribute(Mesh::ATTRIBUTE_POSITION, self.pos);
        m.insert_attribute(Mesh::ATTRIBUTE_NORMAL, self.nrm);
        m.insert_attribute(Mesh::ATTRIBUTE_COLOR, self.col);
        m.insert_indices(Indices::U32(self.idx));
        m
    }
}

fn hex_col(c: &str, f: [f32; 3]) -> [f32; 4] {
    let c = c.trim_start_matches('#');
    if c.len() != 6 {
        return [f[0], f[1], f[2], 1.0];
    }
    let v = |i: usize| u8::from_str_radix(&c[i..i + 2], 16).unwrap_or(0) as f32 / 255.0;
    // sRGB → linear (Vertex-Farben sind linear)
    let l = |x: f32| x.powf(2.2);
    [l(v(0)), l(v(2)), l(v(4)), 1.0]
}

fn lin(r: f32, g: f32, b: f32) -> [f32; 4] {
    [r.powf(2.2), g.powf(2.2), b.powf(2.2), 1.0]
}

/// Publikum neu bauen, wenn ein Spiel beginnt (Trikotfarben der Fans): je Platz ein kleiner
/// 3D-Fan (Beine, Oberkörper im Trikot oder Jacke, Kopf mit Haaren/Mütze), Arme oben als eigene
/// Meshes, die beim Jubeln eingeblendet werden. Kurven stehen, Längsseiten sitzen überwiegend.
fn build_crowd(
    mut commands: Commands,
    game: Res<Game>,
    mut gen: Local<Option<u32>>,
    old: Query<Entity, With<FanGroup>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
) {
    let Some(m) = game.view() else { return };
    if *gen == Some(game.generation) {
        return;
    }
    *gen = Some(game.generation);
    for e in &old {
        commands.entity(e).despawn();
    }
    let hk = &m.cfg.home.kit;
    let ak = &m.cfg.away.kit;
    let home = [hex_col(&hk.shirt, [0.8, 0.1, 0.15]), hex_col(&hk.shorts, [0.95, 0.95, 0.95])];
    let away = [hex_col(&ak.shirt, [0.1, 0.25, 0.65]), hex_col(&ak.shorts, [0.95, 0.95, 0.95])];
    let skins = [lin(0.96, 0.8, 0.68), lin(0.9, 0.72, 0.58), lin(0.78, 0.58, 0.42), lin(0.55, 0.38, 0.26), lin(0.38, 0.25, 0.17)];
    let hairs = [lin(0.12, 0.09, 0.07), lin(0.3, 0.2, 0.12), lin(0.55, 0.42, 0.25), lin(0.75, 0.62, 0.38), lin(0.5, 0.5, 0.5), lin(0.2, 0.15, 0.1)];
    let jackets = [lin(0.15, 0.15, 0.18), lin(0.3, 0.32, 0.36), lin(0.18, 0.22, 0.35), lin(0.42, 0.3, 0.2), lin(0.55, 0.55, 0.52), lin(0.12, 0.25, 0.18)];
    let pants = [lin(0.12, 0.13, 0.18), lin(0.2, 0.22, 0.3), lin(0.25, 0.22, 0.2), lin(0.08, 0.08, 0.09)];
    let mut body: Vec<CrowdB> = (0..3).map(|_| CrowdB::new()).collect();
    let mut arms: Vec<CrowdB> = (0..3).map(|_| CrowdB::new()).collect();
    let mut tier = |rows: usize, o0: f32, base: f32, rise: f32, corners: bool, tid: u32| {
        for r in 0..rows {
            let o = o0 + r as f32 * ROW_D + ROW_D * 0.55;
            let h = base + r as f32 * rise;
            for (k, (p, n)) in ring(o, corners, SEAT_W).into_iter().enumerate() {
                let hh = |salt: u32| hash(k as u32 * 7 + tid * 1_000_003 + salt * 131, r as u32 * 13 + salt);
                if hh(1) < 0.1 {
                    continue; // leere Plätze
                }
                // über den Tunneln in den Ecken: keine Plätze
                if tid == 0 && r < 6 && (p.x.abs() - LOW_X).abs() < 4.5 && (p.z.abs() - LOW_Z).abs() < 4.5 {
                    continue;
                }
                let behind_goal = p.x.abs() > LOW_X - 0.5 && p.z.abs() < LOW_Z;
                // Gästeblock: Kurve +X, mittleres Drittel des Unterrangs
                let away_blk = tid == 0 && p.x > LOW_X - 0.5 && p.z.abs() < LOW_Z * 0.45;
                let neutral = hh(2) < 0.07;
                let team = if away_blk { &away } else { &home };
                let roll = hh(3);
                let shirt = if neutral {
                    jackets[(hh(4) * 6.0) as usize % 6]
                } else if roll < 0.62 {
                    team[0]
                } else if roll < 0.72 {
                    team[1]
                } else {
                    jackets[(hh(4) * 6.0) as usize % 6]
                };
                let skin = skins[(hh(5).powf(1.6) * 5.0) as usize % 5];
                let hair = hairs[(hh(6) * 6.0) as usize % 6];
                let cap = hh(7) < 0.12;
                let top = if cap { if hh(8) < 0.5 { team[0] } else { team[1] } } else { hair };
                let pant = pants[(hh(9) * 4.0) as usize % 4];
                let standing = behind_goal || hh(10) < 0.12;
                let sc = 0.9 + hh(11) * 0.18;
                let f = n;
                let s = Vec3::new(-n.z, 0.0, n.x);
                let u = Vec3::Y;
                let jit = (hh(12) - 0.5) * 0.08;
                let base_p = p + Vec3::Y * h + s * jit;
                let g = (hh(13) * 3.0) as usize % 3;
                let b = &mut body[g];
                let (leg_h, torso0) = if standing { (0.82 * sc, 0.82 * sc) } else { (0.45, 0.42) };
                if standing {
                    b.boxy(base_p, f, s, u, 0.1, 0.15, leg_h, pant, pant, false);
                } else {
                    // Oberschenkel nach vorne
                    b.boxy(base_p + f * 0.18 + u * 0.32, f, s, u, 0.2, 0.15, 0.13, pant, pant, false);
                    b.boxy(base_p + f * 0.36, f, s, u, 0.06, 0.14, 0.32, pant, pant, false);
                }
                let tor_h = 0.56 * sc;
                let to = base_p + u * torso0;
                b.boxy(to, f, s, u, 0.12, 0.2 * sc, tor_h, shirt, shirt, false);
                // Schal bei manchen Heimfans
                if !neutral && hh(14) < 0.15 {
                    b.boxy(to + u * (tor_h - 0.1) + f * 0.02, f, s, u, 0.12, 0.16, 0.1, team[1], team[1], false);
                }
                let head_o = to + u * (tor_h + 0.02);
                let hs = 0.1 * sc;
                b.boxy(head_o, f, s, u, 0.1, hs, 0.24 * sc, skin, top, false);
                // Haare/Mütze hinten und oben etwas größer
                b.boxy(head_o + u * 0.15 * sc - f * 0.02, f, s, u, 0.09, hs + 0.01, 0.11 * sc, top, top, false);
                // Arme oben (jubeln)
                let a = &mut arms[g];
                let sh = to + u * (tor_h - 0.06);
                for side in [-1.0f32, 1.0] {
                    let ao = sh + s * side * (0.2 * sc + 0.04);
                    a.boxy(ao, f, s, u, 0.045, 0.045, 0.55 * sc, shirt, skin, false);
                }
            }
        }
    };
    tier(LOW_ROWS, 0.0, LOW_BASE, LOW_RISE, true, 0);
    tier(UP_ROWS, up_off0(), up_base(), UP_RISE, false, 1);
    let mat = mats.add(StandardMaterial { base_color: Color::WHITE, perceptual_roughness: 0.92, ..default() });
    for (g, (bm, am)) in body.into_iter().zip(arms).enumerate() {
        commands.spawn((
            Mesh3d(meshes.add(bm.build())),
            MeshMaterial3d(mat.clone()),
            Transform::default(),
            bevy::pbr::NotShadowCaster,
            FanGroup { phase: g as f32 * 0.37, arms: false },
        ));
        commands.spawn((
            Mesh3d(meshes.add(am.build())),
            MeshMaterial3d(mat.clone()),
            Transform::default(),
            Visibility::Hidden,
            bevy::pbr::NotShadowCaster,
            FanGroup { phase: g as f32 * 0.37, arms: true },
        ));
    }
}
