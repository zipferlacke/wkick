//! Realistische Spielerfiguren: Skinned Mesh aus web/assets/players/player.glb
//! (MakeHuman-Körper, Mixamo-Skelett, Motion-Capture-Animationen).
//! Fehlt die Datei, bleiben die einfachen Figuren aus players.rs.
use super::*;
use bevy::animation::{AnimationPlayer, RepeatAnimation};
use bevy::gltf::{Gltf, GltfMaterialName};
use bevy::render::mesh::morph::MorphWeights;
use bevy::scene::SceneInstanceReady;
use crate::sim::player::{Injury, PState};

pub const MODEL: &str = "players/player.glb";

pub struct HumansPlugin;

impl Plugin for HumansPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<HumanModel>()
            .add_systems(Startup, load_model)
            .init_resource::<HandHold>()
            .add_systems(Update, (prepare_model, animate_humans, preview_system))
            .add_systems(
                PostUpdate,
                arm_pose
                    .after(bevy::app::Animation)
                    .before(bevy::transform::TransformSystem::TransformPropagate),
            )
            .add_observer(on_scene_ready);
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Clip {
    Idle,
    Walk,
    Jog,
    Run,
    KickR,
    KickL,
    Jump,
}
const CLIPS: [(Clip, &str); 7] = [
    (Clip::Idle, "idle"),
    (Clip::Walk, "walk"),
    (Clip::Jog, "jog"),
    (Clip::Run, "run"),
    (Clip::KickR, "kick_r"),
    (Clip::KickL, "kick_l"),
    (Clip::Jump, "jump"),
];
/// natürliche Geschwindigkeit der Lauf-Aufnahmen (m/s) und Dauer eines Schrittzyklus
const LOCO: [(Clip, f32); 4] = [(Clip::Idle, 0.0), (Clip::Walk, 1.5), (Clip::Jog, 2.7), (Clip::Run, 3.5)];

#[derive(Resource, Default)]
pub struct HumanModel {
    pub gltf: Handle<Gltf>,
    pub scene: Option<Handle<Scene>>,
    pub graph: Option<Handle<AnimationGraph>>,
    pub nodes: Vec<(Clip, AnimationNodeIndex, f32)>, // Clip, Knoten, Dauer
    /// Bewegungsdatenbank (Gameplay Football): Name → Knoten
    /// GF-Bewegungen (Clip je Name). Sie hängen NICHT im Graphen: jede Figur hat einen eigenen
    /// kleinen Graphen mit zwei Plätzen, in die der jeweils nötige Clip gelegt wird – sonst
    /// würde Bevy für jeden Knochen jeder Figur alle ~1000 Bewegungen durchgehen.
    pub gf: std::collections::HashMap<String, Handle<AnimationClip>>,
    /// die zwei GF-Plätze im (Vorlagen-)Graphen
    pub slots: [AnimationNodeIndex; 2],
    pub failed: bool,
    pub kick_contact: f32,
    logged: bool,
}

impl HumanModel {
    pub fn ready(&self) -> bool {
        self.scene.is_some() && self.graph.is_some()
    }
    fn node(&self, c: Clip) -> Option<(AnimationNodeIndex, f32)> {
        self.nodes.iter().find(|n| n.0 == c).map(|n| (n.1, n.2))
    }
}

fn load_model(server: Res<AssetServer>, mut model: ResMut<HumanModel>) {
    model.gltf = server.load(MODEL);
    crate::bridge::log("Spielerfiguren laden (Körper, Gesichter, Bewegungen)");
}

fn prepare_model(
    server: Res<AssetServer>,
    mut model: ResMut<HumanModel>,
    gltfs: Res<Assets<Gltf>>,
    clips: Res<Assets<AnimationClip>>,
    mut graphs: ResMut<Assets<AnimationGraph>>,
) {
    if model.ready() || model.failed {
        return;
    }
    if let Some(bevy::asset::LoadState::Failed(_)) = server.get_load_state(&model.gltf) {
        model.failed = true;
        crate::bridge::log("Spielerfiguren nicht gefunden – einfache Figuren");
        return;
    }
    let Some(g) = gltfs.get(&model.gltf) else { return };
    let mut graph = AnimationGraph::new();
    let mut nodes = Vec::new();
    for (c, name) in CLIPS {
        if let Some(h) = g.named_animations.get(name) {
            let dur = clips.get(h).map(|c| c.duration()).unwrap_or(1.0);
            let n = graph.add_clip(h.clone(), 1.0, graph.root);
            nodes.push((c, n, dur));
        }
    }
    let mut gf = std::collections::HashMap::new();
    for (name, h) in g.named_animations.iter() {
        if name.starts_with("gf/") {
            gf.insert(name.to_string(), h.clone());
        }
    }
    let placeholder = g.named_animations.get("idle").cloned().unwrap_or_default();
    let s0 = graph.add_clip(placeholder.clone(), 1.0, graph.root);
    let s1 = graph.add_clip(placeholder, 1.0, graph.root);
    model.slots = [s0, s1];
    model.gf = gf;
    model.kick_contact = 0.75;
    model.nodes = nodes;
    model.graph = Some(graphs.add(graph));
    model.scene = g.default_scene.clone().or_else(|| g.scenes.first().cloned());
    if !model.logged {
        model.logged = true;
        crate::bridge::log(format!("Spielerfiguren bereit: {} Bewegungen", model.nodes.len() + model.gf.len()));
    }
}

/// Aussehen einer Figur (aufgelöst aus `Look` + Ableitungen aus dem Namen)
#[derive(Component, Clone)]
pub struct HumanLook {
    pub idx: usize,
    pub skin: Color,
    pub hair: Color,
    pub beard_color: Color,
    pub morph: [f32; 5], // african, asian, muscle, slim, heavy
    pub scale: f32,
    pub hair_style: String,
    pub beard: String,
    pub freckles: f32,
    pub long_sleeves: bool,
    pub boots: Color,
    pub shirt: Handle<StandardMaterial>,
    pub shorts: Handle<StandardMaterial>,
    pub socks: Handle<StandardMaterial>,
    /// ohne Trikot (Flitzer)
    pub shirtless: bool,
}

/// Figur ohne Simulationsspieler (Flitzer, Ordner): Tempo für die Laufanimation
#[derive(Component, Default)]
pub struct FreeRunner {
    pub speed: f32,
}

const MODEL_HEIGHT: f32 = 1.775;
const SKIN_TONES: [(f32, f32, f32); 8] = [
    (0.96, 0.82, 0.72),
    (0.93, 0.76, 0.64),
    (0.86, 0.67, 0.53),
    (0.78, 0.58, 0.43),
    (0.66, 0.47, 0.33),
    (0.52, 0.36, 0.25),
    (0.40, 0.27, 0.19),
    (0.28, 0.19, 0.14),
];

fn hash(s: &str) -> u32 {
    s.bytes().fold(2166136261u32, |a, b| (a ^ b as u32).wrapping_mul(16777619))
}

/// Aussehen auflösen: Werte aus dem Datenpaket, Fehlendes aus dem Namen (immer gleich)
pub fn resolve_look(
    d: &crate::data::PlayerDef,
    idx: usize,
    weather: &crate::data::WeatherConfig,
    kit: (&Handle<StandardMaterial>, &Handle<StandardMaterial>, &Handle<StandardMaterial>),
) -> HumanLook {
    let l = d.look.clone().unwrap_or_default();
    let h = hash(&d.name);
    let r = |k: u32| (h.rotate_left(k * 5).wrapping_mul(2654435761) >> 8) as f32 / 16777216.0;
    let face = l.face.clone().unwrap_or_else(|| {
        let e = r(1);
        if e < 0.2 { "african" } else if e < 0.26 { "asian" } else if e < 0.36 { "latin" } else if e < 0.4 { "arab" } else { "european" }.into()
    });
    let (african, asian) = match face.as_str() {
        "african" => (0.85, 0.0),
        "asian" => (0.0, 0.8),
        "latin" => (0.25, 0.1),
        "arab" => (0.2, 0.05),
        _ => (0.0, 0.0),
    };
    let tone_idx = match face.as_str() {
        "african" => 5 + (r(2) * 3.0) as usize,
        "asian" => 1 + (r(2) * 2.0) as usize,
        "latin" | "arab" => 2 + (r(2) * 3.0) as usize,
        _ => (r(2) * 3.0) as usize,
    }
    .min(7);
    let skin = match l.skin.as_deref() {
        Some(s) if s.starts_with('#') => super::parse_color(s, Color::WHITE),
        Some(s) => {
            let i = s.parse::<usize>().unwrap_or(3).clamp(1, 8) - 1;
            let t = SKIN_TONES[i];
            Color::srgb(t.0, t.1, t.2)
        }
        None => {
            let t = SKIN_TONES[tone_idx];
            Color::srgb(t.0, t.1, t.2)
        }
    };
    let dark = african > 0.5 || asian > 0.5 || tone_idx >= 4;
    let hair_default = if dark || r(4) < 0.45 {
        ["#0d0a08", "#1a120c", "#24170e"][(r(5) * 3.0) as usize % 3]
    } else {
        ["#3b2616", "#5a3a20", "#8a6238", "#b08a52", "#c9a46a", "#7a2f14"][(r(5) * 6.0) as usize % 6]
    };
    let hair = super::parse_color(l.hair_color.as_deref().unwrap_or(hair_default), Color::BLACK);
    let hair_style = l.hair_style.clone().unwrap_or_else(|| {
        let pool: &[&str] = if african > 0.5 { &["buzz", "short", "afro", "bald", "buzz"] } else { &["short", "short", "medium", "buzz", "long", "mohawk", "bald", "short"] };
        pool[(r(6) * pool.len() as f32) as usize % pool.len()].into()
    });
    let beard = l.beard.clone().unwrap_or_else(|| ["none", "none", "stubble", "stubble", "full", "goatee", "mustache", "none"][(r(7) * 8.0) as usize % 8].into());
    let beard_color = l.beard_color.as_deref().map(|c| super::parse_color(c, Color::BLACK)).unwrap_or(hair);
    // Größe / Gewicht → Maßstab und Körperform
    let height = l.height.or(d.height.map(|h| h as f32)).unwrap_or(176.0 + r(8) * 14.0);
    let weight = l.weight.unwrap_or(height - 106.0 + (r(9) - 0.5) * 10.0);
    let bmi = weight / (height / 100.0).powi(2);
    let build = l.build.unwrap_or(0.25 + r(10) * 0.4);
    let slim = ((21.5 - bmi) / 3.0).clamp(0.0, 0.8);
    let heavy = ((bmi - 24.5) / 4.0).clamp(0.0, 0.6);
    let morph = [african, asian, build.clamp(0.0, 1.0), slim, heavy];
    let freckles = l.freckles.unwrap_or(if !dark && r(11) < 0.12 { 0.3 + r(12) * 0.5 } else { 0.0 });
    let cold = matches!(weather.kind, crate::data::WeatherKind::Rain | crate::data::WeatherKind::Snow) || weather.temperature < 9.0;
    let long_sleeves = match l.sleeves.as_deref() {
        Some("long") => true,
        Some("short") => false,
        _ => (cold && r(13) < 0.7) || (!cold && r(13) < 0.08),
    };
    let boots = match l.boots.as_deref() {
        Some(c) => super::parse_color(c, Color::BLACK),
        None => match (r(14) * 8.0) as u32 {
            0..=3 => Color::srgb(0.03, 0.03, 0.03),
            4 => Color::srgb(0.92, 0.92, 0.9),
            5 => Color::srgb(0.85, 0.95, 0.1),
            6 => Color::srgb(0.95, 0.35, 0.1),
            _ => Color::srgb(0.1, 0.35, 0.9),
        },
    };
    HumanLook {
        idx,
        skin,
        hair,
        beard_color,
        morph,
        scale: height / 100.0 / MODEL_HEIGHT,
        hair_style,
        beard,
        freckles,
        long_sleeves,
        boots,
        shirt: kit.0.clone(),
        shorts: kit.1.clone(),
        socks: kit.2.clone(),
        shirtless: false,
    }
}

/// Sommersprossen-Textur (weiß mit braunen Punkten), je Stärke einmal erzeugt
fn freckle_image(images: &mut Assets<Image>, strength: f32) -> Handle<Image> {
    use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
    let n = 256usize;
    let mut px = vec![255u8; n * n * 4];
    let mut seed = 12345u32;
    let mut rnd = || {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        seed as f32 / u32::MAX as f32
    };
    let count = (strength * 1400.0) as usize;
    for _ in 0..count {
        let (cx, cy) = (rnd() * n as f32, rnd() * n as f32);
        let rad = 0.4 + rnd() * 0.6;
        let dark = 0.72 + rnd() * 0.16;
        for dy in -2i32..=2 {
            for dx in -2i32..=2 {
                let (x, y) = ((cx as i32 + dx).rem_euclid(n as i32) as usize, (cy as i32 + dy).rem_euclid(n as i32) as usize);
                let d = ((dx * dx + dy * dy) as f32).sqrt();
                if d <= rad {
                    let i = (y * n + x) * 4;
                    let f = 1.0 - (1.0 - dark) * (1.0 - d / (rad + 0.5));
                    px[i] = (px[i] as f32 * f) as u8;
                    px[i + 1] = (px[i + 1] as f32 * (f * 0.92)) as u8;
                    px[i + 2] = (px[i + 2] as f32 * (f * 0.85)) as u8;
                }
            }
        }
    }
    images.add(Image::new(
        Extent3d { width: n as u32, height: n as u32, depth_or_array_layers: 1 },
        TextureDimension::D2,
        px,
        TextureFormat::Rgba8UnormSrgb,
        bevy::asset::RenderAssetUsages::RENDER_WORLD,
    ))
}

/// Steuerzustand der Animation je Figur
#[derive(Component, Default)]
pub struct HumanAnim {
    player: Option<Entity>,
    /// Oberarm L/R, Unterarm L/R (für Haltungen ohne eigene Animation: Einwurf, Torwart mit Ball)
    arms: Option<[Entity; 6]>,
    /// Armdrehungen vor einer Haltung – danach zurücksetzen, sonst bleiben die Arme
    /// in der Haltung stehen, wenn die laufende Animation die Knochen nicht neu schreibt
    arm_saved: Option<[Quat; 4]>,
    last: Option<Clip>,
    oneshot: Option<(Clip, f32)>, // Clip, Restzeit
    phase: f32,
    /// laufende Bewegung aus der Datenbank (Knoten, Gewicht)
    act: Option<(AnimationNodeIndex, f32)>,
    act_id: Option<u16>,
    /// vorige Bewegung, wird ausgeblendet (weicher Übergang wie in GF)
    prev: Option<(AnimationNodeIndex, f32)>,
    /// eigener Graph und welche Bewegung (id) gerade in welchem GF-Platz liegt
    graph: Option<Handle<AnimationGraph>>,
    slot_id: [Option<u16>; 2],
}

/// Figur als Kind des Spieler-Wurzelknotens anhängen
pub fn spawn_human(parent: &mut ChildSpawnerCommands, model: &HumanModel, look: HumanLook) {
    let Some(scene) = model.scene.clone() else { return };
    parent.spawn((
        SceneRoot(scene),
        // Modell schaut nach +Z, die Spielerwurzel nach +X
        Transform::from_rotation(Quat::from_rotation_y(std::f32::consts::FRAC_PI_2)).with_scale(Vec3::splat(look.scale)),
        look,
        HumanAnim::default(),
    ));
}

/// Figur ohne Simulationsspieler (Flitzer, Ordner)
pub fn spawn_human_free(parent: &mut ChildSpawnerCommands, model: &HumanModel, look: HumanLook) {
    let Some(scene) = model.scene.clone() else { return };
    parent.spawn((
        SceneRoot(scene),
        Transform::from_rotation(Quat::from_rotation_y(std::f32::consts::FRAC_PI_2)).with_scale(Vec3::splat(look.scale)),
        look,
        HumanAnim::default(),
        FreeRunner::default(),
    ));
}

/// Szene fertig: Materialien, Körperform und Animation einrichten
fn on_scene_ready(
    trigger: Trigger<SceneInstanceReady>,
    mut commands: Commands,
    model: Res<HumanModel>,
    mut looks: Query<(&HumanLook, &mut HumanAnim)>,
    children: Query<&Children>,
    names: Query<&GltfMaterialName>,
    mut morphs: Query<&mut MorphWeights>,
    mut anim_players: Query<&mut AnimationPlayer>,
    mut graphs: ResMut<Assets<AnimationGraph>>,
    bone_names: Query<&Name>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
    mut freckles: Local<Vec<(u32, Handle<Image>)>>,
) {
    let root = trigger.target();
    let Ok((look, mut anim)) = looks.get_mut(root) else { return };
    let skin = mats.add(StandardMaterial {
        base_color: look.skin,
        base_color_texture: if look.freckles > 0.05 {
            let k = (look.freckles * 4.0).round() as u32;
            Some(match freckles.iter().find(|f| f.0 == k) {
                Some(f) => f.1.clone(),
                None => {
                    let h = freckle_image(&mut images, k as f32 / 4.0);
                    freckles.push((k, h.clone()));
                    h
                }
            })
        } else {
            None
        },
        perceptual_roughness: 0.55,
        reflectance: 0.35,
        ..default()
    });
    let hair = mats.add(StandardMaterial {
        base_color: look.hair,
        perceptual_roughness: 0.85,
        double_sided: true,
        cull_mode: None,
        ..default()
    });
    let beard_c = if look.beard == "stubble" { look.skin.mix(&look.beard_color, 0.55) } else { look.beard_color };
    let beard = mats.add(StandardMaterial { base_color: beard_c, perceptual_roughness: 0.9, double_sided: true, cull_mode: None, ..default() });
    let boots = mats.add(StandardMaterial { base_color: look.boots, perceptual_roughness: 0.45, reflectance: 0.3, ..default() });
    let hair_on = |n: &str| -> bool {
        let st = look.hair_style.as_str();
        n == format!("hair_{st}") || (st == "mohawk" && n == "hair_buzz")
    };
    let beard_on = |n: &str| -> bool {
        match look.beard.as_str() {
            "full" | "stubble" => n == "beard",
            "mustache" => n == "mustache",
            "goatee" => n == "goatee" || n == "mustache",
            _ => false,
        }
    };
    let mut arms: [Option<Entity>; 6] = [None; 6];
    for e in children.iter_descendants(root) {
        if let Ok(n) = bone_names.get(e) {
            let n = n.as_str();
            let k = if n.ends_with("LeftArm") { Some(0) } else if n.ends_with("RightArm") { Some(1) } else if n.ends_with("LeftForeArm") { Some(2) } else if n.ends_with("RightForeArm") { Some(3) } else if n.ends_with("LeftHand") { Some(4) } else if n.ends_with("RightHand") { Some(5) } else { None };
            if let Some(k) = k {
                arms[k] = Some(e);
            }
        }
        if let Ok(n) = names.get(e) {
            let n = n.0.as_str();
            let (mat, visible) = match n {
                "skin" => (Some(skin.clone()), true),
                "eyes" => (None, true),
                "shirt_short" => (Some(look.shirt.clone()), !look.long_sleeves && !look.shirtless),
                "shirt_long" => (Some(look.shirt.clone()), look.long_sleeves && !look.shirtless),
                "shorts" => (Some(look.shorts.clone()), true),
                "socks" => (Some(look.socks.clone()), true),
                "boots" => (Some(boots.clone()), true),
                _ if n.starts_with("hair_") => (Some(hair.clone()), hair_on(n)),
                "beard" | "mustache" | "goatee" => (Some(beard.clone()), beard_on(n)),
                _ => (None, true),
            };
            let mut ec = commands.entity(e);
            if let Some(m) = mat {
                ec.insert(MeshMaterial3d(m));
            }
            ec.insert(if visible { Visibility::Inherited } else { Visibility::Hidden });
        }
        if let Ok(mut mw) = morphs.get_mut(e) {
            let w = mw.weights_mut();
            for (i, v) in look.morph.iter().enumerate() {
                if i < w.len() {
                    w[i] = *v;
                }
            }
        }
        if let Ok(mut ap) = anim_players.get_mut(e) {
            if let Some(g) = model.graph.as_ref().and_then(|g| graphs.get(g)).cloned() {
                // eigener Graph je Figur (GF-Plätze werden je nach Bewegung neu belegt)
                let h = graphs.add(g);
                anim.graph = Some(h.clone());
                commands.entity(e).insert(AnimationGraphHandle(h));
            }
            // Fortbewegung läuft dauerhaft, Gewichte regelt animate_humans
            for (c, _) in LOCO {
                if let Some((n, _)) = model.node(c) {
                    ap.play(n).repeat().set_weight(if c == Clip::Idle { 1.0 } else { 0.0 });
                }
            }
            anim.player = Some(e);
        }
    }
    if let [Some(a), Some(b), Some(c), Some(d), Some(e), Some(f)] = arms {
        anim.arms = Some([a, b, c, d, e, f]);
    }
}

/// Wo der Ball zwischen den Händen liegt (Einwurf, Torwart) – die Ball-Darstellung setzt ihn dorthin,
/// damit er wirklich in den Händen ist und nicht darüber schwebt.
#[derive(Resource, Default)]
pub struct HandHold {
    pub pos: Option<Vec3>,
}

/// Armhaltung nach der Animation überschreiben: Einwurf (Ball über dem Kopf), Torwart hält den Ball.
/// Richtung im Raum vorgeben – unabhängig von den Knochenachsen des Modells (Knochen zeigen entlang +Y).
pub fn arm_pose(
    game: Res<Game>,
    mut humans: Query<(&HumanLook, &mut HumanAnim)>,
    mut tfs: Query<&mut Transform>,
    globals: Query<&GlobalTransform>,
    parents: Query<&ChildOf>,
    mut hold: ResMut<HandHold>,
) {
    hold.pos = None;
    let Some(m) = game.view() else { return };
    let thrower = match &m.phase {
        Phase::SetPiece { kind: crate::sim::SetPieceKind::ThrowIn, taker: Some(tk), .. } if m.sp_aimed => Some(*tk),
        _ => None,
    };
    let holder = if m.ball.held { m.ball.last_touch } else { None };
    for (look, mut ha) in &mut humans {
        let Some(arms) = ha.arms else { continue };
        let i = look.idx;
        let throwing = m.throw_anim.filter(|t| t.0 == i).map(|t| 1.0 - t.1 / 0.45);
        let pose = if Some(i) == thrower { 1 } else if throwing.is_some() { 3 } else if Some(i) == holder { 2 } else { 0 };
        let Some(p) = m.players.get(i).filter(|_| pose != 0) else {
            // Haltung vorbei: Arme zurück in die gespeicherte Lage
            if let Some(saved) = ha.arm_saved.take() {
                for k in 0..4 {
                    if let Ok(mut t) = tfs.get_mut(arms[k]) {
                        t.rotation = saved[k];
                    }
                }
            }
            continue;
        };
        if ha.arm_saved.is_none() {
            let mut saved = [Quat::IDENTITY; 4];
            for k in 0..4 {
                if let Ok(t) = tfs.get(arms[k]) {
                    saved[k] = t.rotation;
                }
            }
            ha.arm_saved = Some(saved);
        }
        let f = Vec3::new(p.facing.cos(), 0.0, -p.facing.sin());
        let u = Vec3::Y;
        let right = f.cross(u).normalize();
        // Wunschrichtungen: [Oberarm L, Oberarm R, Unterarm L, Unterarm R]
        // Einwurf-Haltung: Ellbogen hoch und leicht nach vorn, Unterarme nach hinten und zueinander – Ball zwischen den Händen hinter dem Kopf
        let up_pose = [u * 0.75 + f * 0.3 - right * 0.32, u * 0.75 + f * 0.3 + right * 0.32, u * 0.35 - f * 0.8 + right * 0.55, u * 0.35 - f * 0.8 - right * 0.55];
        let dirs = if pose == 1 {
            up_pose
        } else if pose == 3 {
            // Wurfbewegung: von hinter dem Kopf über den Kopf nach vorn, Arme strecken sich
            let t = throwing.unwrap_or(1.0).clamp(0.0, 1.0);
            let t = t * t * (3.0 - 2.0 * t);
            let end = [u * 0.25 + f * 0.95 - right * 0.2, u * 0.25 + f * 0.95 + right * 0.2, f * 1.0 + u * 0.05 + right * 0.1, f * 1.0 + u * 0.05 - right * 0.1];
            let mut d = up_pose;
            for k in 0..4 {
                d[k] = up_pose[k].normalize().lerp(end[k].normalize(), t);
            }
            d
        } else {
            [f * 0.55 - u * 0.75 - right * 0.15, f * 0.55 - u * 0.75 + right * 0.15, f * 0.9 + u * 0.35 + right * 0.45, f * 0.9 + u * 0.35 - right * 0.45]
        };
        // je Seite: Oberarm (Eltern-Drehung aus dem letzten Bild), dann Unterarm mit der neuen Oberarm-Drehung.
        // Knochenrichtung = Lage des Kindgelenks (unabhängig von den Achsen des Modells).
        for side in 0..2 {
            let (upper, fore, hand) = (arms[side], arms[2 + side], arms[4 + side]);
            let Ok(parent) = parents.get(upper) else { continue };
            let Ok(pg) = globals.get(parent.parent()) else { continue };
            let rp = pg.compute_transform().rotation;
            let (Ok(fore_t), Ok(hand_t)) = (tfs.get(fore).map(|t| *t), tfs.get(hand).map(|t| *t)) else { continue };
            let Ok(mut up_t) = tfs.get_mut(upper) else { continue };
            let cur = (rp * up_t.rotation * fore_t.translation).normalize_or_zero();
            let q = Quat::from_rotation_arc(cur, dirs[side].normalize());
            up_t.rotation = (rp.inverse() * q * rp * up_t.rotation).normalize();
            let rp2 = rp * up_t.rotation;
            let Ok(mut fo_t) = tfs.get_mut(fore) else { continue };
            let cur2 = (rp2 * fo_t.rotation * hand_t.translation).normalize_or_zero();
            let q2 = Quat::from_rotation_arc(cur2, dirs[2 + side].normalize());
            fo_t.rotation = (rp2.inverse() * q2 * rp2 * fo_t.rotation).normalize();
        }
        if pose == 1 || pose == 2 {
            if let (Ok(hl), Ok(hr)) = (globals.get(arms[4]), globals.get(arms[5])) {
                let (a, b) = (hl.translation(), hr.translation());
                // Ball zwischen den Handflächen: etwas über bzw. vor den Handgelenken
                let off = if pose == 1 { u * 0.06 - f * 0.06 } else { f * 0.1 + u * 0.02 };
                hold.pos = Some((a + b) * 0.5 + off);
            }
        }
    }
}

/// Laufen ohne Simulationsspieler: nur Fortbewegung nach Tempo
fn free_locomotion(model: &HumanModel, ap: &mut AnimationPlayer, s: f32) {
    let w = [
        1.0 - smoothstep(0.25, 1.4, s),
        smoothstep(0.25, 1.4, s) * (1.0 - smoothstep(1.6, 2.6, s)),
        smoothstep(1.6, 2.6, s) * (1.0 - smoothstep(2.8, 3.6, s)),
        smoothstep(2.8, 3.6, s),
    ];
    let sum: f32 = w.iter().sum::<f32>().max(1e-3);
    let mut cyc = 0.0;
    for (i, (c, _)) in LOCO.iter().enumerate().skip(1) {
        if let Some((_, d)) = model.node(*c) {
            cyc += w[i] / sum * d;
        }
    }
    let tempo = if s > 3.5 { (s / 3.5).min(1.8) } else { 1.0 };
    for (i, (c, _)) in LOCO.iter().enumerate() {
        let Some((n, d)) = model.node(*c) else { continue };
        if let Some(a) = ap.animation_mut(n) {
            a.set_weight(w[i] / sum);
            a.set_speed(if i > 0 && cyc > 0.0 { d / cyc * tempo } else { 1.0 });
        }
    }
}

fn smoothstep(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn animate_humans(
    game: Res<Game>,
    time: Res<Time>,
    model: Res<HumanModel>,
    mut humans: Query<(&HumanLook, &mut HumanAnim, Option<&FreeRunner>)>,
    mut anim_players: Query<&mut AnimationPlayer>,
    mut graphs: ResMut<Assets<AnimationGraph>>,
) {
    let view = game.view();
    let dt = time.delta_secs().min(0.1);
    for (look, mut ha, free) in &mut humans {
        let Some(pe) = ha.player else { continue };
        let Ok(mut ap) = anim_players.get_mut(pe) else { continue };
        if let Some(fr) = free {
            free_locomotion(&model, &mut ap, fr.speed);
            continue;
        }
        let Some(m) = view else { continue };
        let Some(p) = m.players.get(look.idx) else { continue };
        let speed = p.vel.length();

        // Bewegung aus der Datenbank: Zeit kommt aus der Simulation (Ballkontakt im Trefferbild).
        // Ohne besondere Bewegung läuft der Spieler in einer GF-Laufbewegung (loco).
        let kick_oneshot = p.act.is_none()
            && ((matches!(p.state, PState::Kicking { .. }) && m.throw_anim.map(|t| t.0) != Some(look.idx))
                || matches!(p.state, PState::Jump { .. } | PState::Celebrate { .. }));
        let from_db = |id: u16, t: f32| {
            let info = crate::sim::anims::get(id);
            model.gf.get(&info.name).map(|h| (h.clone(), id, t.min(info.dur - 0.001).max(0.0)))
        };
        let want = p
            .act
            .and_then(|a| from_db(a.id, a.t))
            .or_else(|| if kick_oneshot { None } else { p.loco.and_then(|l| from_db(l.id, l.t)) });
        // Clip in einen der zwei Plätze legen: dort, wo er schon liegt, sonst in den freien
        let act_node = match want {
            None => None,
            Some((clip, id, t)) => {
                let slot = if let Some(k) = ha.slot_id.iter().position(|s| *s == Some(id)) {
                    k
                } else {
                    let main = ha.act.and_then(|a| model.slots.iter().position(|s| *s == a.0));
                    let k = match main { Some(m) => 1 - m, None => 0 };
                    if let Some(g) = ha.graph.as_ref().and_then(|g| graphs.get_mut(g)) {
                        if let Some(node) = g.get_mut(model.slots[k]) {
                            node.node_type = AnimationNodeType::Clip(clip);
                        }
                    }
                    // der Platz wird neu belegt: falls er gerade ausgeblendet wird, ist das vorbei
                    if ha.prev.map(|p| p.0) == Some(model.slots[k]) {
                        ha.prev = None;
                    }
                    ha.slot_id[k] = Some(id);
                    // neu starten, damit der Spieler den neuen Clip nimmt
                    ap.stop(model.slots[k]);
                    k
                };
                Some((model.slots[slot], id, t))
            }
        };
        const FADE: f32 = 0.1;
        if let Some((n, id, t)) = act_node {
            if ha.act_id != Some(id) {
                if let Some((old, ow)) = ha.act {
                    if old != n {
                        // alte Bewegung bleibt stehen und wird ausgeblendet
                        if let Some((pn, _)) = ha.prev {
                            if pn != n && pn != old {
                                ap.stop(pn);
                            }
                        }
                        ha.prev = Some((old, ow));
                    }
                }
                if ha.prev.map(|p| p.0) == Some(n) {
                    ha.prev = None;
                }
                let same = ha.act.map(|a| a.0) == Some(n);
                if !same {
                    ap.start(n).set_speed(0.0);
                }
                let w0 = if same { ha.act.map(|a| a.1).unwrap_or(0.0) } else { 0.0 };
                ha.act = Some((n, w0));
                ha.act_id = Some(id);
            }
            let w = (ha.act.map(|a| a.1).unwrap_or(0.0) + dt / FADE).min(1.0);
            ha.act = Some((n, w));
            if let Some(a) = ap.animation_mut(n) {
                a.seek_to(t).set_speed(0.0).set_weight(w);
            }
        } else if let Some((n, w)) = ha.act {
            let w = w - dt / 0.15;
            if w <= 0.0 {
                ap.stop(n);
                ha.act = None;
                ha.act_id = None;
            } else {
                ha.act = Some((n, w));
                if let Some(a) = ap.animation_mut(n) {
                    a.set_weight(w);
                }
            }
        }
        // vorige Bewegung ausblenden
        if let Some((pn, pw)) = ha.prev {
            let main_w = ha.act.map(|a| a.1).unwrap_or(0.0);
            let pw = pw.min(1.0 - main_w) - dt / FADE * 0.25;
            if pw <= 0.0 {
                if ha.act.map(|a| a.0) != Some(pn) {
                    ap.stop(pn);
                }
                ha.prev = None;
            } else {
                ha.prev = Some((pn, pw));
                if let Some(a) = ap.animation_mut(pn) {
                    a.set_weight(pw);
                }
            }
        }
        let act_w = (ha.act.map(|a| a.1).unwrap_or(0.0) + ha.prev.map(|a| a.1).unwrap_or(0.0)).min(1.0);

        // Einmal-Bewegungen auslösen
        let want_one = match p.state {
            _ if p.act.is_some() => None,
            // Einwurf: keine Schussbewegung der Beine (Arme macht arm_pose)
            PState::Kicking { .. } if m.throw_anim.map(|t| t.0) == Some(look.idx) => None,
            PState::Kicking { .. } => Some(if p.left_foot { Clip::KickL } else { Clip::KickR }),
            PState::Jump { .. } | PState::Celebrate { .. } => Some(Clip::Jump),
            _ => None,
        };
        if let Some(c) = want_one {
            if ha.oneshot.map(|o| o.0) != Some(c) {
                if let Some((n, dur)) = model.node(c) {
                    // Schuss: Animation so starten, dass der Treffpunkt jetzt kommt
                    let start = if matches!(c, Clip::KickR | Clip::KickL) { (model.kick_contact - 0.18).max(0.0) } else { 0.0 };
                    ap.start(n).set_speed(1.0).seek_to(start);
                    ha.oneshot = Some((c, dur - start));
                }
            }
        }
        let mut one_w = 0.0;
        if let Some((c, rest)) = ha.oneshot {
            let rest = rest - dt;
            if rest <= 0.0 && want_one != Some(c) {
                if let Some((n, _)) = model.node(c) {
                    ap.stop(n);
                }
                ha.oneshot = None;
            } else {
                ha.oneshot = Some((c, rest.max(0.0)));
                one_w = smoothstep(0.0, 0.25, rest).max(if want_one == Some(c) { 1.0 } else { 0.0 }) * (1.0 - act_w);
                if c == Clip::Jump && matches!(p.state, PState::Celebrate { .. }) && rest <= 0.05 {
                    if let Some((n, _)) = model.node(c) {
                        ap.start(n);
                        ha.oneshot = Some((c, 1.1));
                    }
                }
                if let Some((n, _)) = model.node(c) {
                    if let Some(a) = ap.animation_mut(n) {
                        a.set_weight(one_w);
                    }
                }
            }
        }

        // Fortbewegung: Gewichte nach Tempo, alle Zyklen im gleichen Takt
        let hurt = matches!(p.injury, Injury::Knock { .. } | Injury::Hurt);
        let s = if matches!(p.state, PState::Slide { .. } | PState::Fallen { .. } | PState::Dive { .. }) { 0.0 } else { speed };
        let w_walk = smoothstep(0.25, 1.4, s) * (1.0 - smoothstep(1.6, 2.6, s));
        let w_jog = smoothstep(1.6, 2.6, s) * (1.0 - smoothstep(2.8, 3.6, s));
        let w_run = smoothstep(2.8, 3.6, s);
        let w_idle = 1.0 - smoothstep(0.25, 1.4, s);
        let weights = [w_idle, w_walk, w_jog, w_run];
        let sum: f32 = weights.iter().sum::<f32>().max(1e-3);
        // gemeinsame Zyklusdauer (gewichtet) → Abspielgeschwindigkeit je Clip
        let mut cyc = 0.0;
        for (i, (c, _)) in LOCO.iter().enumerate().skip(1) {
            if let Some((_, d)) = model.node(*c) {
                cyc += weights[i] / sum * d;
            }
        }
        let loco_w = sum.max(1e-3);
        let tempo = if s > 3.5 { (s / 3.5).min(1.8) } else { 1.0 } * if hurt { 0.8 } else { 1.0 };
        for (i, (c, _)) in LOCO.iter().enumerate() {
            let Some((n, d)) = model.node(*c) else { continue };
            if let Some(a) = ap.animation_mut(n) {
                a.set_weight(weights[i] / loco_w * (1.0 - one_w) * (1.0 - act_w));
                if i > 0 && cyc > 0.0 {
                    a.set_speed(d / cyc * tempo);
                } else {
                    a.set_speed(1.0);
                }
                if a.is_finished() {
                    a.set_repeat(RepeatAnimation::Forever);
                }
            }
        }
        ha.phase += dt;
        ha.last = want_one;
    }
}

// ------------------------------------------------------------------ Vorschau (Spieler-Editor)

/// Vorschau-Figur im Menü (Spieler-Editor)
#[derive(Component)]
pub struct PreviewFigure;

#[derive(serde::Deserialize)]
struct PreviewSpec {
    player: crate::data::PlayerDef,
    kit: crate::data::Kit,
    #[serde(default)]
    weather: Option<crate::data::WeatherConfig>,
}

fn preview_system(
    mut commands: Commands,
    model: Res<HumanModel>,
    game: Res<Game>,
    existing: Query<Entity, With<PreviewFigure>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    mut seen: Local<u32>,
) {
    let (gen, spec) = crate::bridge::with(|b| (b.preview_gen, b.preview.clone()));
    if gen == *seen || !model.ready() {
        return;
    }
    *seen = gen;
    for e in &existing {
        commands.entity(e).despawn();
    }
    let Some(json) = spec else { return };
    if game.m.is_some() {
        return;
    }
    let Ok(spec) = serde_json::from_str::<PreviewSpec>(&json) else {
        crate::bridge::log("Vorschau: ungültige Daten");
        return;
    };
    let mut col = |c: &str, f: Color| mats.add(StandardMaterial { base_color: super::parse_color(c, f), perceptual_roughness: 0.7, double_sided: true, cull_mode: None, ..default() });
    let shirt = col(&spec.kit.shirt, Color::srgb(0.8, 0.1, 0.1));
    let shorts = col(&spec.kit.shorts, Color::WHITE);
    let socks = col(&spec.kit.socks, Color::srgb(0.8, 0.1, 0.1));
    let weather = spec.weather.unwrap_or_default();
    let look = resolve_look(&spec.player, usize::MAX, &weather, (&shirt, &shorts, &socks));
    commands
        .spawn((PreviewFigure, Transform::from_translation(Vec3::new(0.0, 0.0, 0.0)), Visibility::default()))
        .with_children(|root| {
            // Figur schaut zur Kamera (+Z → Kamera steht auf +Z)
            root.spawn((
                SceneRoot(model.scene.clone().unwrap()),
                Transform::from_scale(Vec3::splat(look.scale)),
                look,
                HumanAnim::default(),
            ));
        });
}

/// Kamera für die Vorschau (None = keine Vorschau aktiv)
pub fn preview_camera(t: f32) -> Option<(Vec3, Vec3)> {
    let (on, yaw, zoom) = crate::bridge::with(|b| (b.preview.is_some(), b.preview_yaw, b.preview_zoom));
    if !on {
        return None;
    }
    let a = yaw + (t * 0.15).sin() * 0.25;
    let (dist, look_y, cam_y) = if zoom { (0.9, 1.62, 1.66) } else { (3.1, 0.95, 1.25) };
    Some((Vec3::new(a.sin() * dist, cam_y, a.cos() * dist), Vec3::new(0.0, look_y, 0.0)))
}
