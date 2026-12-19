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
            .add_systems(PostUpdate, card_in_hand.after(bevy::transform::TransformSystem::TransformPropagate))
            .add_systems(PostUpdate, hair_physics.after(bevy::transform::TransformSystem::TransformPropagate))
            .add_systems(
                PostUpdate,
                (gf_pose, arm_pose)
                    .chain()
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
    pub morph: [f32; 5], // african, asian, muscle, slim, heavy
    pub scale: f32,
    pub hair_style: String,
    pub boots: Color,
    /// Trikot, Hose und Stutzen in einer Textur (UV-Layout der Figur, mit Nummer/Name – kit.rs)
    pub kit: Handle<Image>,
    /// none | stubble | full | mustache | goatee
    pub beard: String,
    pub beard_color: Color,
    pub long_sleeves: bool,
    /// ohne Trikot (Flitzer)
    pub shirtless: bool,
}

/// Frisuren der Figur; GF-Namen aus älteren Datenpaketen werden zugeordnet
pub fn mh_hair_style(s: &str) -> &str {
    if s.starts_with("mh") {
        return s; // MakeHuman-Frisur direkt (zum Ausprobieren: WKICK_HAIR=mhshort02)
    }
    match s {
        "bald" => "bald",
        "buzz" | "short02" => "buzz",
        "short" | "short01" => "short",
        "medium" | "medium01" | "medium02" => "medium",
        "long" | "long01" | "long02" => "long",
        "afro" => "afro",
        "mohawk" => "mohawk",
        "curly" => "curly",
        "undercut" => "undercut",
        "ponytail" => "ponytail",
        "bun" => "bun",
        "dreads" => "dreads",
        "bob" => "bob",
        _ => "short",
    }
}

/// Welches Haar-Modell (Mesh-Name ohne „hair_“) zu einer Frisur gehört – fast alle sind
/// MakeHuman-Frisuren (CC0), einige daraus umgeformt (geschoren, Irokese, großer Afro)
pub fn hair_mesh(style: &str) -> &str {
    match style {
                "short" => "mhshort02",
        "medium" => "mhshort03",
        "undercut" => "mhshort04",
        "curly" => "mhafro01",
        "afro" => "mhafrobig",
        "mohawk" => "mhmohawk",
        "long" => "mhlong01",
        "ponytail" => "mhponytail01",
        "bun" => "mhbraid01",
        "bob" => "mhbob02",
        s => s, // dreads (eigene Strähnen) oder direkt ein Modellname (WKICK_HAIR=mhshort01)
    }
}

/// Frisuren der GF-Figur; ältere Namen aus Datenpaketen werden zugeordnet
#[allow(dead_code)]
pub fn gf_hair_style(s: &str) -> &'static str {
    match s {
        "short01" | "short" => "short01",
        "short02" | "buzz" | "mohawk" => "short02",
        "medium01" | "medium" => "medium01",
        "medium02" | "afro" => "medium02",
        "long01" | "long" => "long01",
        "long02" => "long02",
        "bald" => "bald",
        _ => "short01",
    }
}

/// Handy in der Hand (eigene Sonderbewegungen)
#[derive(Component)]
pub struct PhoneProp;

/// Figur ohne Simulationsspieler (Flitzer, Ordner): Tempo für die Laufanimation
#[derive(Component, Default)]
pub struct FreeRunner {
    pub speed: f32,
    /// Flitzer/Ordner: Rolle in `Match::extras` (Lage aus der GF-Engine)
    pub role: Option<u8>,
}

/// Figur (MakeHuman-Körper auf dem GF-Skelett, build_player_mh.py): Größe bei Maßstab 1
const MODEL_HEIGHT: f32 = 1.751;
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
    kit: &Handle<Image>,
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
    let cold = matches!(weather.kind, crate::data::WeatherKind::Rain | crate::data::WeatherKind::Snow) || weather.temperature < 9.0;
    let long_sleeves = match l.sleeves.as_deref() {
        Some("long") => true,
        Some("short") => false,
        _ => (cold && r(13) < 0.7) || (!cold && r(13) < 0.08),
    };
    // Größe / Gewicht → Maßstab und Körperform
    let ph = d.physique();
    let height = ph.height;
    let bmi = ph.weight / (height / 100.0).powi(2);
    // dünn ↔ kräftig/massig deutlich sichtbar (Brust, Schultern, Arme, Oberschenkel)
    // Modell ist „sportlich“ (Muskeln 0,35): darunter wird die Muskel-Form abgezogen
    let muscle = (ph.muscle - 0.35) / 0.65;
    let slim = ((22.5 - bmi) / 2.5).clamp(0.0, 0.9) * (1.0 - ph.muscle * 0.5);
    let heavy = ((bmi - 24.0) / 4.0).clamp(0.0, 0.7);
    let morph = [african, asian, muscle, slim, heavy];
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
        morph,
        scale: height / 100.0 / MODEL_HEIGHT,
        // WKICK_HAIR=long: alle mit dieser Frisur (nur zum Prüfen/Aufnehmen)
        hair_style: mh_hair_style(&std::env::var("WKICK_HAIR").unwrap_or(hair_style)).into(),
        boots,
        kit: kit.clone(),
        beard,
        beard_color,
        long_sleeves,
        shirtless: false,
    }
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
    /// Haltung im Stehen (Hände in die Hüften, Arme verschränkt, trinken) und ihr Gewicht
    idle_pose: u8,
    idle_w: f32,
    /// Gelenke in GF-Reihenfolge (Hips … RightFoot) für die Lage aus der GF-Engine
    joints: Option<[Entity; 13]>,
    /// Lauf-Animationen für die GF-Lage abgeschaltet
    gf_driven: bool,
    /// Haar-Knochen (hinten, links, rechts, oben) und ihr Federzustand (Drehvektor, Geschwindigkeit)
    hair: Option<[Entity; 4]>,
    head: Option<Entity>,
    hair_th: [Vec3; 4],
    hair_om: [Vec3; 4],
    head_prev: Option<(Vec3, Vec3)>,
}

/// Wie stark eine Frisur nachschwingt (kurz kaum, lang/Zopf stark) – wie build_hair.py HAIR_STYLES
pub fn hair_swing(style: &str) -> f32 {
    match style {
        "long" => 0.85,
        "dreads" | "ponytail" => 0.9,
        "medium" | "undercut" => 0.25,
        "bob" => 0.4,
        "mohawk" => 0.3,
        "curly" => 0.2,
        "afro" | "bun" => 0.15,
        "short" => 0.12,
        _ => 0.0,
    }
}

/// Haare schwingen wie Federn: Schwerkraft (im Kopf-Koordinatensystem), Fahrtwind beim Laufen und
/// Trägheit beim Abbremsen/Springen lenken die Haar-Knochen aus (Sprint: nach hinten, Grätsche:
/// zur Seite fallen, Kopfball: wippen). Stärke je Frisur (hair_swing).
fn hair_physics(
    time: Res<Time>,
    mut humans: Query<(&HumanLook, &mut HumanAnim)>,
    globals: Query<&GlobalTransform>,
    mut tfs: Query<&mut Transform>,
) {
    let dt = time.delta_secs().clamp(1.0 / 240.0, 0.05);
    for (look, mut ha) in &mut humans {
        let (Some(hair), Some(head)) = (ha.hair, ha.head) else { continue };
        let swing = hair_swing(&look.hair_style);
        if swing <= 0.0 {
            continue;
        }
        let Ok(g) = globals.get(head) else { continue };
        let (_, rot, pos) = g.to_scale_rotation_translation();
        let (vel, acc) = match ha.head_prev {
            Some((p0, v0)) => {
                let v = (pos - p0) / dt;
                let v = v.clamp_length_max(12.0);
                (v, ((v - v0) / dt).clamp_length_max(40.0))
            }
            None => (Vec3::ZERO, Vec3::ZERO),
        };
        ha.head_prev = Some((pos, vel));
        // „Kraft“ auf die Haarspitzen (Welt): Schwerkraft, gegen die Beschleunigung, Fahrtwind
        let f = Vec3::new(0.0, -9.81, 0.0) - acc * 0.35 - vel * 0.9;
        let fl = rot.inverse() * f;
        let rest = Vec3::new(0.0, -1.0, 0.0);
        let fd = fl.normalize_or(rest);
        let axis = rest.cross(fd);
        let ang = rest.angle_between(fd).min(1.6) * swing;
        let target = if axis.length() > 1e-5 { axis.normalize() * ang } else { Vec3::ZERO };
        for k in 0..4 {
            // oben steife Haare schwingen weniger
            let tk = target * if k == 3 { 0.5 } else { 1.0 };
            let a = (tk - ha.hair_th[k]) * 70.0 - ha.hair_om[k] * 9.0;
            ha.hair_om[k] += a * dt;
            let om = ha.hair_om[k];
            ha.hair_th[k] += om * dt;
            if let Ok(mut t) = tfs.get_mut(hair[k]) {
                t.rotation = Quat::from_scaled_axis(ha.hair_th[k]);
            }
        }
    }
}

/// Haltung, wenn einer nur dasteht (Unterbrechung, Standard, nach dem Tor beim Gegner):
/// 4 = Hände in die Hüften, 5 = Arme verschränkt, 6 = trinken (an der Seitenlinie)
fn idle_pose_for(m: &crate::sim::Match, i: usize) -> u8 {
    let Some(p) = m.players.get(i) else { return 0 };
    if !p.on_pitch || p.act.is_some() || !matches!(p.state, PState::Normal) || p.vel.length() > 0.5 || m.ball.owner == Some(i) {
        return 0;
    }
    let calm = match &m.phase {
        Phase::SetPiece { taker, t, .. } => *taker != Some(i) && *t > 1.5,
        Phase::Goal { team, .. } => p.team != *team,
        _ => false,
    } || m.hold > 0.0;
    if !calm {
        return 0;
    }
    if m.hold > 0.0 && p.hold_plan == 2 && p.pos.distance(p.hold_spot) < 0.8 {
        return 6;
    }
    if p.is_gk {
        return if i % 2 == 0 { 4 } else { 0 };
    }
    // je Spieler eine Gewohnheit (manche stehen einfach locker da)
    match (i * 7 + 3) % 5 {
        0 | 1 => 4,
        2 => 5,
        _ => 0,
    }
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
    gltfs: Res<Assets<Gltf>>,
    cur_mats: Query<&MeshMaterial3d<StandardMaterial>>,
    free_roots: Query<(), With<FreeRunner>>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    let root = trigger.target();
    let Ok((look, mut anim)) = looks.get_mut(root) else { return };
    let _ = &mut images;
    let mut arms: [Option<Entity>; 6] = [None; 6];
    let mut joints: [Option<Entity>; 13] = [None; 13];
    let mut hair_e: [Option<Entity>; 4] = [None; 4];
    let mut head_e: Option<Entity> = None;
    for e in children.iter_descendants(root) {
        if let Ok(n) = bone_names.get(e) {
            let n = n.as_str();
            if let Some(k) = GF_JOINT_NAMES.iter().position(|j| n == *j || n.ends_with(&format!(":{j}")) || n.ends_with(&format!("_{j}"))) {
                joints[k] = Some(e);
            }
            if let Some(k) = ["HairBack", "HairLeft", "HairRight", "HairTop"].iter().position(|h| n == *h) {
                hair_e[k] = Some(e);
            }
            if n == "Head" {
                head_e = Some(e);
            }
            let k = if n.ends_with("LeftArm") { Some(0) } else if n.ends_with("RightArm") { Some(1) } else if n.ends_with("LeftForeArm") { Some(2) } else if n.ends_with("RightForeArm") { Some(3) } else if n.ends_with("LeftHand") { Some(4) } else if n.ends_with("RightHand") { Some(5) } else { None };
            if let Some(k) = k {
                arms[k] = Some(e);
            }
        }
        if let Ok(n) = names.get(e) {
            let n = n.0.as_str();
            // Materialien aus dem Modell je Figur abwandeln (Normal-Maps/Hauttextur bleiben)
            let cur = cur_mats.get(e).ok().and_then(|m| mats.get(&m.0).cloned());
            let hair_on = |n: &str| -> bool {
                let st = hair_mesh(look.hair_style.as_str());
                n == format!("hair_{st}") || n == format!("hair_{st}_cards")
            };
            let beard_on = |n: &str| -> bool {
                match look.beard.as_str() {
                    "full" | "stubble" => n == "beard",
                    "mustache" => n == "mustache",
                    "goatee" => n == "goatee" || n == "mustache",
                    _ => false,
                }
            };
            // Hauttextur (MakeHuman, Foto): hell / mittel / dunkel nach Hautton, Rest über die Farbe
            let skin_tex = {
                let l = look.skin.to_linear();
                let lum = 0.3 * l.red + 0.59 * l.green + 0.11 * l.blue;
                let (key, avg) = if lum < 0.11 {
                    ("skin_dark", [0.1022, 0.0409, 0.0222])
                } else if look.morph[1] > 0.5 || lum < 0.3 {
                    ("skin_medium", [0.6308, 0.3864, 0.2623])
                } else {
                    ("skin_light", [0.7758, 0.4287, 0.2705])
                };
                let tex = gltfs
                    .get(&model.gltf)
                    .and_then(|g| g.named_materials.get(key))
                    .and_then(|h| mats.get(h))
                    .and_then(|m| m.base_color_texture.clone());
                let f = |c: f32, a: f32| (c / a).clamp(0.35, 2.2);
                tex.map(|t| (t, Color::linear_rgb(f(l.red, avg[0]), f(l.green, avg[1]), f(l.blue, avg[2]))))
            };
            let mut vis = true;
            let new_mat = cur.map(|mut m| {
                match n {
                    "kit" | "shirt_short" | "shirt_long" | "shorts" | "socks" => {
                        m.base_color_texture = Some(look.kit.clone());
                        m.base_color = Color::WHITE;
                        if n == "shirt_short" {
                            vis = !look.long_sleeves && !look.shirtless;
                        } else if n == "shirt_long" {
                            vis = look.long_sleeves && !look.shirtless;
                        }
                    }
                    "skin" | "skin_arm" | "skin_knee" => {
                        if let Some((t, c)) = &skin_tex {
                            m.base_color_texture = Some(t.clone());
                            m.base_color = *c;
                            // Haut: matter Glanz statt Plastik, Ohren/Nase lassen etwas Licht durch
                            m.perceptual_roughness = 0.5;
                            m.reflectance = 0.35;
                            m.diffuse_transmission = 0.12;
                            m.thickness = 0.02;
                        } else {
                            m.base_color = look.skin;
                        }
                    }
                    "eyebrows" => {
                        let base = if look.hair_style == "bald" { look.beard_color } else { look.hair };
                        m.base_color = base.mix(&Color::BLACK, 0.25);
                    }
                    "eyelashes" => {
                        m.base_color = Color::srgb(0.08, 0.06, 0.05);
                    }
                    "boots" => {
                        // Schuh-Textur ist weiß (Leder, Streifen, Sohle) → in der Schuhfarbe einfärben
                        let c = look.boots.to_linear();
                        m.base_color = Color::linear_rgb(c.red * 0.95 + 0.03, c.green * 0.95 + 0.03, c.blue * 0.95 + 0.03);
                    }
                    "beard" | "mustache" | "goatee" => {
                        // Stoppeln: zwischen Haut und Bartfarbe
                        m.base_color = if look.beard == "stubble" { look.skin.mix(&look.beard_color, 0.55) } else { look.beard_color };
                        vis = beard_on(n);
                    }
                    _ if n.starts_with("hair_") => {
                        m.base_color = look.hair;
                        // Haarglanz: glatter als Haut, aber nicht nass
                        m.perceptual_roughness = if n.starts_with("hair_dreads") { 0.85 } else { 0.58 };
                        m.reflectance = 0.3;
                        vis = hair_on(n);
                    }
                    _ => {}
                }
                m
            });
            let mut ec = commands.entity(e);
            if let Some(m) = new_mat {
                if n != "sole" && n != "eyes" {
                    ec.insert(MeshMaterial3d(mats.add(m)));
                }
            }
            ec.insert(if vis { Visibility::Inherited } else { Visibility::Hidden });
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
        // Flitzer/Ordner: Handy in der rechten Hand (nur bei Selfie/Handy/Foto sichtbar)
        if free_roots.get(root).is_ok() {
            let mesh = meshes.add(Cuboid::new(0.075, 0.15, 0.012));
            let mat = mats.add(StandardMaterial { base_color: Color::srgb(0.04, 0.04, 0.05), perceptual_roughness: 0.3, metallic: 0.2, ..default() });
            commands.entity(f).with_children(|c| {
                c.spawn((Mesh3d(mesh), MeshMaterial3d(mat), Transform::from_xyz(0.0, -0.05, 0.03), Visibility::Hidden, PhoneProp));
            });
        }
    }
    if joints.iter().all(|j| j.is_some()) {
        anim.joints = Some(joints.map(|j| j.unwrap()));
    }
    if hair_e.iter().all(|j| j.is_some()) {
        anim.hair = Some(hair_e.map(|j| j.unwrap()));
        anim.head = head_e;
    }
}

/// Knochen des Modells in der Reihenfolge von `gf::animation::JOINT_ORDER`
/// (body, middle, neck, left_shoulder, left_elbow, right_shoulder, right_elbow, left_thigh,
/// left_knee, left_ankle, right_thigh, right_knee, right_ankle)
const GF_JOINT_NAMES: [&str; 13] = [
    "Hips", "Spine", "Head", "LeftArm", "LeftForeArm", "RightArm", "RightForeArm", "LeftUpLeg", "LeftLeg", "LeftFoot", "RightUpLeg", "RightLeg", "RightFoot",
];

fn atoi_var(s: &str) -> i32 {
    s.trim().parse::<f32>().map(|v| v as i32).unwrap_or(0)
}

/// GF-Koordinaten (z oben, vorn −y) → Modell/Bevy (y oben): Drehung um x um −90°
fn q_gc() -> Quat {
    Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2)
}

/// Lage aus der GF-Engine direkt auf die Knochen: keine Animationsclips, kein Überblenden –
/// genau die Gelenkdrehungen, die die Engine berechnet hat (sim/body.rs).
fn gf_pose(
    game: Res<Game>,
    mut humans: Query<(&HumanLook, &mut HumanAnim), Without<FreeRunner>>,
    mut free: Query<(&mut HumanAnim, &FreeRunner)>,
    mut anim_players: Query<&mut AnimationPlayer>,
    mut tfs: Query<&mut Transform>,
    mut phones: Query<(&ChildOf, &mut Visibility), With<PhoneProp>>,
) {
    let Some(m) = game.view() else { return };
    let g = q_gc();
    let gi = g.inverse();
    // Flitzer/Ordner
    for (mut ha, fr) in &mut free {
        let Some(joints) = ha.joints else { continue };
        let Some(e) = fr.role.and_then(|r| m.extras.iter().find(|e| e.role == r)) else { continue };
        let Some(pose) = &e.pose else { continue };
        if !ha.gf_driven {
            if let Some(pe) = ha.player {
                if let Ok(mut ap) = anim_players.get_mut(pe) {
                    ap.stop_all();
                }
            }
            ha.gf_driven = true;
        }
        let root_rot = Quat::from_rotation_y(pose.facing + std::f32::consts::FRAC_PI_2);
        for (k, en) in joints.iter().enumerate() {
            let Ok(mut tf) = tfs.get_mut(*en) else { continue };
            let lq = g * pose.joint(k) * gi;
            if k == 0 {
                tf.rotation = (root_rot.inverse() * lq).normalize();
                tf.translation = Vec3::new(0.0, 0.96, 0.0);
            } else {
                tf.rotation = lq.normalize();
            }
        }
        // Handy zeigen, solange eine der eigenen Handy-Bewegungen läuft
        let anims = crate::gf::anims();
        let holding = (pose.anim as usize) < anims.animations.len() && atoi_var(anims.anim(pose.anim as usize).variable("specialvar1")) >= 10;
        if let Some(arms) = ha.arms {
            for (parent, mut v) in &mut phones {
                if parent.parent() == arms[5] {
                    *v = if holding { Visibility::Inherited } else { Visibility::Hidden };
                }
            }
        }
    }
    for (look, mut ha) in &mut humans {
        let Some(joints) = ha.joints else { continue };
        let Some(p) = m.person(look.idx) else { continue };
        let Some(pose) = &p.pose else { continue };
        if !ha.gf_driven {
            if let Some(pe) = ha.player {
                if let Ok(mut ap) = anim_players.get_mut(pe) {
                    ap.stop_all();
                }
            }
            ha.gf_driven = true;
        }
        // Wurzel der Figur: Drehung um die Hochachse um facing, Modell zusätzlich um 90° (schaut nach +Z)
        let root_rot = Quat::from_rotation_y(p.facing + std::f32::consts::FRAC_PI_2);
        for (k, e) in joints.iter().enumerate() {
            let Ok(mut tf) = tfs.get_mut(*e) else { continue };
            let lq = g * pose.joint(k) * gi;
            if k == 0 {
                tf.rotation = (root_rot.inverse() * lq).normalize();
                tf.translation = Vec3::new(0.0, 0.96, 0.0);
            } else {
                tf.rotation = lq.normalize();
            }
        }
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
    time: Res<Time>,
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
        let posed = ha.gf_driven;
        let mut pose = if Some(i) == thrower { 1 } else if throwing.is_some() { 3 } else if Some(i) == holder && !posed { 2 } else { 0 };
        // Haltungen im Stehen weich ein- und ausblenden
        let mut w = 1.0;
        if pose == 0 && !posed {
            let want = idle_pose_for(m, i);
            if want != 0 && (ha.idle_pose == want || ha.idle_w <= 0.0) {
                ha.idle_pose = want;
                ha.idle_w = (ha.idle_w + time.delta_secs() / 0.6).min(1.0);
            } else {
                ha.idle_w = (ha.idle_w - time.delta_secs() / 0.35).max(0.0);
            }
            if ha.idle_w > 0.0 {
                pose = ha.idle_pose;
                let x = ha.idle_w;
                w = x * x * (3.0 - 2.0 * x);
            }
        } else {
            ha.idle_w = 0.0;
        }
        let Some(p) = m.players.get(i).filter(|_| pose != 0) else {
            // Haltung vorbei: Arme zurück in die gespeicherte Lage
            if let Some(saved) = ha.arm_saved.take().filter(|_| !posed) {
                for k in 0..4 {
                    if let Ok(mut t) = tfs.get_mut(arms[k]) {
                        t.rotation = saved[k];
                    }
                }
            }
            continue;
        };
        if ha.arm_saved.is_none() && pose <= 3 {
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
        } else if pose == 4 {
            // Hände in die Hüften: Ellbogen nach außen, Hände auf dem Beckenkamm
            [-u * 0.7 - right * 0.62 - f * 0.12, -u * 0.7 + right * 0.62 - f * 0.12, -u * 0.35 + right * 0.85 + f * 0.25, -u * 0.35 - right * 0.85 + f * 0.25]
        } else if pose == 5 {
            // Arme verschränkt vor der Brust
            [-u * 0.85 + f * 0.32 - right * 0.22, -u * 0.85 + f * 0.36 + right * 0.22, right * 0.95 + u * 0.22 + f * 0.25, -right * 0.95 + u * 0.3 + f * 0.32]
        } else if pose == 6 {
            // trinken: rechte Hand (Flasche) zum Mund, Kopf leicht zurück; links locker
            [-u * 0.95 - right * 0.12, f * 0.75 + u * 0.15 + right * 0.3, -u * 0.9 + f * 0.25, u * 0.95 - f * 0.25 - right * 0.15]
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
            let anim_up = up_t.rotation;
            up_t.rotation = anim_up.slerp((rp.inverse() * q * rp * anim_up).normalize(), w).normalize();
            let rp2 = rp * up_t.rotation;
            let Ok(mut fo_t) = tfs.get_mut(fore) else { continue };
            let cur2 = (rp2 * fo_t.rotation * hand_t.translation).normalize_or_zero();
            let q2 = Quat::from_rotation_arc(cur2, dirs[2 + side].normalize());
            let anim_fo = fo_t.rotation;
            fo_t.rotation = anim_fo.slerp((rp2.inverse() * q2 * rp2 * anim_fo).normalize(), w).normalize();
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
        if ha.gf_driven {
            continue;
        }
        let Ok(mut ap) = anim_players.get_mut(pe) else { continue };
        if let Some(fr) = free {
            free_locomotion(&model, &mut ap, fr.speed);
            continue;
        }
        let Some(m) = view else { continue };
        let Some(p) = m.person(look.idx) else { continue };
        if ha.gf_driven || p.pose.is_some() {
            continue;
        }
        let speed = p.vel.length();

        // Bewegung aus der Datenbank: Zeit kommt aus der Simulation (Ballkontakt im Trefferbild).
        // Ohne besondere Bewegung läuft der Spieler in einer GF-Laufbewegung (loco).
        let kick_oneshot = p.act.is_none() && matches!(p.state, PState::Jump { .. } | PState::Celebrate { .. });
        // schneller Schuss/Pass ohne eigene Bewegung (Direktabnahme, Finte): GF-Passbewegung, so
        // gelegt, dass der Ballkontakt in den Moment des Schusses fällt
        let quick_kick = match p.state {
            PState::Kicking { t } if p.act.is_none() && m.throw_anim.map(|t| t.0) != Some(look.idx) => {
                let name = if p.left_foot { "gf/pass/walk/000_mirror" } else { "gf/pass/walk/000" };
                crate::sim::anims::find(name).map(|id| {
                    let info = crate::sim::anims::get(id);
                    (id, info.touch_t.unwrap_or(0.27) + (0.28 - t).max(0.0))
                })
            }
            _ => None,
        };
        let from_db = |id: u16, t: f32| {
            let info = crate::sim::anims::get(id);
            model.gf.get(&info.name).map(|h| (h.clone(), id, t.min(info.dur - 0.001).max(0.0)))
        };
        let want = p
            .act
            .and_then(|a| from_db(a.id, a.t))
            .or_else(|| quick_kick.and_then(|(id, t)| from_db(id, t)))
            .filter(|_| !kick_oneshot);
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
            PState::Kicking { .. } => None,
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
    mut images: ResMut<Assets<Image>>,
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
    let _ = &mut mats;
    let shirt = super::parse_color(&spec.kit.shirt, Color::srgb(0.8, 0.1, 0.1));
    let sleeves = spec.kit.sleeves.as_deref().map(|c| super::parse_color(c, shirt)).unwrap_or(shirt);
    let other = super::parse_color(spec.kit.pattern_color.as_deref().unwrap_or("#ffffff"), Color::WHITE);
    let kit = images.add(super::kit::mh_kit_image(
        &super::kit::KitSpec {
            shirt,
            sleeves,
            shorts: super::parse_color(&spec.kit.shorts, Color::WHITE),
            socks: super::parse_color(&spec.kit.socks, Color::srgb(0.8, 0.1, 0.1)),
            pattern: spec.kit.pattern.clone().unwrap_or_else(|| "plain".into()),
            other,
        },
        Some(spec.player.number),
        Some(&spec.player.name),
    ));
    let weather = spec.weather.unwrap_or_default();
    let look = resolve_look(&spec.player, usize::MAX, &weather, &kit);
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

/// Gelbe/Rote Karte in der Hand des Schiedsrichters (wie Officials::Put in GF)
#[derive(Component)]
struct CardVis;

fn card_in_hand(
    mut commands: Commands,
    game: Res<Game>,
    humans: Query<(&HumanLook, &HumanAnim)>,
    globals: Query<&GlobalTransform>,
    mut card: Query<(&mut Transform, &mut Visibility, &MeshMaterial3d<StandardMaterial>), With<CardVis>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
) {
    let Ok((mut tf, mut vis, mat)) = card.single_mut() else {
        commands.spawn((
            Mesh3d(meshes.add(Cuboid::new(0.075, 0.105, 0.006))),
            MeshMaterial3d(mats.add(StandardMaterial { base_color: Color::srgb(1.0, 0.85, 0.0), unlit: true, ..default() })),
            Transform::default(),
            Visibility::Hidden,
            CardVis,
        ));
        return;
    };
    *vis = Visibility::Hidden;
    let Some(m) = game.view() else { return };
    let Some(cs) = m.card_show.as_ref() else { return };
    let Some(r) = m.officials.first() else { return };
    // GF-Kartenbewegung (Sonderbewegung 3): Karte zwischen dem ersten Fünftel und kurz vor Ende
    let Some(pose) = r.pose.as_ref() else { return };
    let anims = crate::gf::anims();
    let Some(a) = anims.animations.get(pose.anim as usize) else { return };
    if atoi_var(a.variable("specialvar1")) != 3 {
        return;
    }
    let fc = a.frame_count();
    if pose.frame < fc / 5 || pose.frame > fc - 15 {
        return;
    }
    for (look, ha) in &humans {
        if look.idx != crate::sim::officials::OFFICIAL_BASE {
            continue;
        }
        let Some(arms) = ha.arms else { continue };
        let Ok(h) = globals.get(arms[5]) else { continue };
        let (_, rot, pos) = h.to_scale_rotation_translation();
        tf.translation = pos + rot * Vec3::new(0.0, -0.05, 0.0);
        tf.rotation = rot;
        *vis = Visibility::Visible;
        if let Some(mm) = mats.get_mut(&mat.0) {
            mm.base_color = if cs.color == "yellow" { Color::srgb(1.0, 0.85, 0.0) } else { Color::srgb(0.9, 0.05, 0.05) };
        }
    }
}
