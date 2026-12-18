//! 1:1-Übersetzung von GF `utils/animation.{hpp,cpp}`, `animationextensions/footballanimationextension`
//! und dem Teil von `types/spatial.cpp`/`scene3d/node`, den die Figur braucht (Knoten mit
//! Elternknoten, lokaler Lage, abgeleiteter Lage).
//!
//! Abweichungen nur dort, wo sie das Ergebnis nicht ändern: abgeleitete Werte (eingehendes Tempo,
//! Winkel …) werden nach dem Laden einmal berechnet statt bei jedem Aufruf zwischengespeichert;
//! `order_float` liegt nicht in der Bewegung, sondern beim Sortieren.

use super::math::*;
use std::collections::BTreeMap;

// ------------------------------------------------------------------ Körperteile

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum BodyPart {
    Middle = 0,
    Neck,
    LeftThigh,
    RightThigh,
    LeftKnee,
    RightKnee,
    LeftAnkle,
    RightAnkle,
    LeftShoulder,
    RightShoulder,
    LeftElbow,
    RightElbow,
    Body,
    Player,
}
pub const BODY_PART_MAX: usize = 14;
pub const ALL_PARTS: [BodyPart; BODY_PART_MAX] = [
    BodyPart::Middle,
    BodyPart::Neck,
    BodyPart::LeftThigh,
    BodyPart::RightThigh,
    BodyPart::LeftKnee,
    BodyPart::RightKnee,
    BodyPart::LeftAnkle,
    BodyPart::RightAnkle,
    BodyPart::LeftShoulder,
    BodyPart::RightShoulder,
    BodyPart::LeftElbow,
    BodyPart::RightElbow,
    BodyPart::Body,
    BodyPart::Player,
];

impl BodyPart {
    pub fn name(self) -> &'static str {
        match self {
            BodyPart::Middle => "middle",
            BodyPart::Neck => "neck",
            BodyPart::LeftThigh => "left_thigh",
            BodyPart::RightThigh => "right_thigh",
            BodyPart::LeftKnee => "left_knee",
            BodyPart::RightKnee => "right_knee",
            BodyPart::LeftAnkle => "left_ankle",
            BodyPart::RightAnkle => "right_ankle",
            BodyPart::LeftShoulder => "left_shoulder",
            BodyPart::RightShoulder => "right_shoulder",
            BodyPart::LeftElbow => "left_elbow",
            BodyPart::RightElbow => "right_elbow",
            BodyPart::Body => "body",
            BodyPart::Player => "player",
        }
    }
    pub fn from_name(s: &str) -> Option<BodyPart> {
        ALL_PARTS.iter().copied().find(|p| p.name() == s)
    }
    /// links ↔ rechts (für Mirror)
    pub fn mirrored(self) -> BodyPart {
        use BodyPart::*;
        match self {
            LeftThigh => RightThigh,
            RightThigh => LeftThigh,
            LeftKnee => RightKnee,
            RightKnee => LeftKnee,
            LeftAnkle => RightAnkle,
            RightAnkle => LeftAnkle,
            LeftShoulder => RightShoulder,
            RightShoulder => LeftShoulder,
            LeftElbow => RightElbow,
            RightElbow => LeftElbow,
            o => o,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Foot {
    Left,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum DefString {
    Empty,
    OutgoingSpecialState,
    IncomingSpecialState,
    SpecialVar1,
    SpecialVar2,
    Type,
    Trap,
    Deflect,
    Interfere,
    Trip,
    ShortPass,
    LongPass,
    Shot,
    Sliding,
    Movement,
    Special,
    BallControl,
    HighPass,
    Catch,
    OutgoingRetainState,
    IncomingRetainState,
}

fn def_string(s: &str) -> DefString {
    use DefString::*;
    match s {
        "outgoing_special_state" => OutgoingSpecialState,
        "incoming_special_state" => IncomingSpecialState,
        "specialvar1" => SpecialVar1,
        "specialvar2" => SpecialVar2,
        "type" => Type,
        "trap" => Trap,
        "deflect" => Deflect,
        "interfere" => Interfere,
        "trip" => Trip,
        "shortpass" => ShortPass,
        "longpass" => LongPass,
        "shot" => Shot,
        "sliding" => Sliding,
        "movement" => Movement,
        "special" => Special,
        "ballcontrol" => BallControl,
        "highpass" => HighPass,
        "catch" => Catch,
        "outgoing_retain_state" => OutgoingRetainState,
        "incoming_retain_state" => IncomingRetainState,
        _ => Empty,
    }
}

// ------------------------------------------------------------------ Schlüsselbilder

#[derive(Clone, Copy, Debug, Default)]
pub struct KeyFrame {
    pub orientation: Quaternion,
    pub position: Vector3,
}

#[derive(Clone, Debug, Default)]
pub struct KeyFrames {
    pub d: Vec<(i32, KeyFrame)>,
}
impl KeyFrames {
    pub fn get_frame(&self, frame: i32) -> Option<&KeyFrame> {
        self.d.iter().find(|(f, _)| *f == frame).map(|(_, k)| k)
    }
    fn get_frame_mut(&mut self, frame: i32) -> Option<&mut KeyFrame> {
        self.d.iter_mut().find(|(f, _)| *f == frame).map(|(_, k)| k)
    }
    pub fn add_frame(&mut self, frame: i32, kf: KeyFrame) {
        self.d.push((frame, kf));
        // std::sort über pair<int, KeyFrame>: erst Bild, dann Position
        self.d.sort_by(|a, b| {
            a.0.cmp(&b.0).then_with(|| {
                if a.1.position.lt(&b.1.position) {
                    std::cmp::Ordering::Less
                } else if b.1.position.lt(&a.1.position) {
                    std::cmp::Ordering::Greater
                } else {
                    std::cmp::Ordering::Equal
                }
            })
        });
    }
}

#[derive(Clone, Debug)]
pub struct NodeAnimation {
    pub node: BodyPart,
    pub anim: KeyFrames,
}

// ------------------------------------------------------------------ Variablen

#[derive(Clone, Debug, Default)]
pub struct VariableCache {
    values: BTreeMap<String, String>,
    idlelevel: f32,
    quadrant_id: i32,
    specialvar1: f32,
    specialvar2: f32,
    lastditch: bool,
    baseanim: bool,
    outgoing_special_state: String,
    incoming_retain_state: String,
    incoming_special_state: String,
}

/// atof/atoi wie in C: liest so viel wie möglich, sonst 0
pub fn atof(s: &str) -> f32 {
    let s = s.trim_start();
    let mut end = 0;
    let b = s.as_bytes();
    let mut seen_e = false;
    let mut seen_dot = false;
    while end < b.len() {
        let c = b[end] as char;
        let ok = c.is_ascii_digit()
            || ((c == '-' || c == '+') && (end == 0 || matches!(b[end - 1] as char, 'e' | 'E')))
            || (c == '.' && !seen_dot && !seen_e)
            || ((c == 'e' || c == 'E') && !seen_e && end > 0);
        if !ok {
            break;
        }
        if c == '.' {
            seen_dot = true;
        }
        if c == 'e' || c == 'E' {
            seen_e = true;
        }
        end += 1;
    }
    let mut t = &s[..end];
    while !t.is_empty() && t.parse::<f64>().is_err() {
        t = &t[..t.len() - 1];
    }
    t.parse::<f64>().map(|v| v as f32).unwrap_or(0.0)
}
pub fn atoi(s: &str) -> i32 {
    let s = s.trim_start();
    let b = s.as_bytes();
    let mut end = 0;
    while end < b.len() && ((b[end] as char).is_ascii_digit() || (end == 0 && (b[end] == b'-' || b[end] == b'+'))) {
        end += 1;
    }
    s[..end].parse::<i32>().unwrap_or(0)
}

impl VariableCache {
    pub fn get(&self, key: &str) -> &str {
        self.values.get(key).map(|s| s.as_str()).unwrap_or("")
    }
    pub fn set(&mut self, key: &str, value: &str) {
        self.values.insert(key.to_string(), value.to_string());
        match key {
            "idlelevel" => self.idlelevel = atof(value),
            "quadrant_id" => self.quadrant_id = atoi(value),
            "specialvar1" => self.specialvar1 = atof(value),
            "specialvar2" => self.specialvar2 = atof(value),
            "lastditch" => self.lastditch = value == "true",
            "baseanim" => self.baseanim = value == "true",
            "outgoing_special_state" => self.outgoing_special_state = value.to_string(),
            "incoming_retain_state" => self.incoming_retain_state = value.to_string(),
            "incoming_special_state" => self.incoming_special_state = value.to_string(),
            _ => {}
        }
    }
    pub fn set_specialvar1(&mut self, v: f32) {
        self.specialvar1 = v;
    }
    pub fn set_specialvar2(&mut self, v: f32) {
        self.specialvar2 = v;
    }
    fn mirror_str(s: &mut String) {
        if s.starts_with("left") {
            *s = format!("right{}", &s[4..]);
        } else if s.starts_with("right") {
            *s = format!("left{}", &s[5..]);
        }
    }
    /// wie GF: die Werte im Wörterbuch werden als Kopie gespiegelt (also gar nicht),
    /// nur die drei Zustandsfelder werden wirklich gespiegelt
    pub fn mirror(&mut self) {
        Self::mirror_str(&mut self.outgoing_special_state);
        Self::mirror_str(&mut self.incoming_retain_state);
        Self::mirror_str(&mut self.incoming_special_state);
    }
    pub fn idlelevel(&self) -> f32 {
        self.idlelevel
    }
    pub fn quadrant_id(&self) -> i32 {
        self.quadrant_id
    }
    pub fn specialvar1(&self) -> f32 {
        self.specialvar1
    }
    pub fn specialvar2(&self) -> f32 {
        self.specialvar2
    }
    pub fn lastditch(&self) -> bool {
        self.lastditch
    }
    pub fn baseanim(&self) -> bool {
        self.baseanim
    }
    pub fn outgoing_special_state(&self) -> &str {
        &self.outgoing_special_state
    }
    pub fn incoming_retain_state(&self) -> &str {
        &self.incoming_retain_state
    }
    pub fn incoming_special_state(&self) -> &str {
        &self.incoming_special_state
    }
}

pub fn vector_from_string(s: &str) -> Vector3 {
    let p: Vec<f32> = s.split(',').map(atof).collect();
    v3(*p.first().unwrap_or(&0.0), *p.get(1).unwrap_or(&0.0), *p.get(2).unwrap_or(&0.0))
}
/// real_to_str: GF schreibt mit std::to_string-ähnlicher Genauigkeit (sprintf %f)
pub fn real_to_str(v: f32) -> String {
    format!("{:.6}", v)
}
pub fn string_from_vector(v: &Vector3) -> String {
    format!("{},{},{}", real_to_str(v.c[0]), real_to_str(v.c[1]), real_to_str(v.c[2]))
}

// ------------------------------------------------------------------ Fußball-Erweiterung

#[derive(Clone, Copy, Debug, Default)]
pub struct FootballKeyFrame {
    pub position: Vector3,
    pub power: f32,
}

#[derive(Clone, Debug, Default)]
pub struct FootballExtension {
    pub frames: BTreeMap<i32, FootballKeyFrame>,
}
impl FootballExtension {
    pub fn rotate2d(&mut self, angle: f32) {
        for k in self.frames.values_mut() {
            k.position.rotate2d(angle);
        }
    }
    pub fn mirror(&mut self) {
        for k in self.frames.values_mut() {
            k.position.c[0] = -k.position.c[0];
        }
    }
    pub fn set_key_frame(&mut self, frame: i32, position: Vector3, power: f32) {
        self.frames.insert(frame, FootballKeyFrame { position, power });
    }
    pub fn delete_key_frame(&mut self, frame: i32) {
        self.frames.remove(&frame);
    }
    pub fn load(&mut self, tok: &[&str]) {
        self.frames.clear();
        let mut key = 2;
        while key + 3 < tok.len() + 1 && key < tok.len() {
            let frame = atoi(tok[key]) as f64;
            let frame = frame.round() as i32;
            let p = v3(
                atof(tok.get(key + 1).unwrap_or(&"0")),
                atof(tok.get(key + 2).unwrap_or(&"0")),
                atof(tok.get(key + 3).unwrap_or(&"0")),
            );
            self.set_key_frame(frame, p, 0.0);
            key += 4;
        }
    }
    pub fn first_touch(&self) -> Option<(Vector3, i32)> {
        self.frames.iter().next().map(|(f, k)| (k.position, *f))
    }
    pub fn touch_count(&self) -> usize {
        self.frames.len()
    }
    pub fn touch(&self, num: usize) -> Option<(Vector3, i32)> {
        self.frames.iter().nth(num).map(|(f, k)| (k.position, *f))
    }
    pub fn touch_pos(&self, frame: i32) -> Option<Vector3> {
        self.frames.get(&frame).map(|k| k.position)
    }
}

// ------------------------------------------------------------------ Skelett (Knoten)

#[derive(Clone, Copy, Debug)]
pub struct SkelNode {
    pub parent: Option<BodyPart>,
    pub position: Vector3,
    pub rotation: Quaternion,
    pub scale: Vector3,
    /// e_LocalMode_Absolute (der Wurzelknoten der Figur)
    pub absolute: bool,
}

/// NodeMap: Knoten der Figur, Reihenfolge nach `BodyPart`. Die Kindreihenfolge (für die
/// Gelenknummern beim Skinning) steht in `JOINT_ORDER`.
#[derive(Clone, Debug)]
pub struct Skeleton {
    pub nodes: [SkelNode; BODY_PART_MAX],
}

/// Reihenfolge von `humanoidNode->GetNodes(jointsVec, true)` (Gelenknummer = Index): Knoten in
/// player.object-Reihenfolge, Tiefensuche (Kinder eines Knotens zuerst gesammelt, dann rekursiv)
pub const JOINT_ORDER: [BodyPart; 13] = [
    BodyPart::Body,
    BodyPart::Middle,
    BodyPart::Neck,
    BodyPart::LeftShoulder,
    BodyPart::LeftElbow,
    BodyPart::RightShoulder,
    BodyPart::RightElbow,
    BodyPart::LeftThigh,
    BodyPart::LeftKnee,
    BodyPart::LeftAnkle,
    BodyPart::RightThigh,
    BodyPart::RightKnee,
    BodyPart::RightAnkle,
];

impl Skeleton {
    /// player.object (Positionen in m; Drehungen werden von jeder Bewegung überschrieben)
    pub fn player_object() -> Skeleton {
        use BodyPart::*;
        let n = |parent: Option<BodyPart>, x: f32, y: f32, z: f32| SkelNode {
            parent,
            position: v3(x, y, z),
            rotation: QUATERNION_IDENTITY,
            scale: Vector3::splat(1.0),
            absolute: false,
        };
        let mut nodes = [n(None, 0.0, 0.0, 0.0); BODY_PART_MAX];
        nodes[Player as usize] = SkelNode { absolute: true, ..n(None, 0.0, 0.0, 0.0) };
        nodes[Body as usize] = n(Some(Player), 0.0, 0.0, 0.96);
        nodes[Middle as usize] = n(Some(Body), 0.0, 0.0, 0.15);
        nodes[Neck as usize] = n(Some(Middle), 0.0, -0.03, 0.5);
        nodes[LeftShoulder as usize] = n(Some(Middle), 0.16, -0.01, 0.48);
        nodes[LeftElbow as usize] = n(Some(LeftShoulder), -0.01, -0.00, -0.33);
        nodes[RightShoulder as usize] = n(Some(Middle), -0.16, -0.01, 0.48);
        nodes[RightElbow as usize] = n(Some(RightShoulder), 0.01, -0.00, -0.33);
        nodes[LeftThigh as usize] = n(Some(Body), 0.087, 0.0, -0.01);
        nodes[LeftKnee as usize] = n(Some(LeftThigh), 0.0, 0.0, -0.42);
        nodes[LeftAnkle as usize] = n(Some(LeftKnee), 0.0, -0.04, -0.44);
        nodes[RightThigh as usize] = n(Some(Body), -0.087, 0.0, -0.01);
        nodes[RightKnee as usize] = n(Some(RightThigh), 0.0, 0.0, -0.42);
        nodes[RightAnkle as usize] = n(Some(RightKnee), 0.0, -0.04, -0.44);
        Skeleton { nodes }
    }
    pub fn rotation(&self, p: BodyPart) -> Quaternion {
        self.nodes[p as usize].rotation
    }
    pub fn position(&self, p: BodyPart) -> Vector3 {
        self.nodes[p as usize].position
    }
    pub fn set_rotation(&mut self, p: BodyPart, q: Quaternion) {
        self.nodes[p as usize].rotation = q;
    }
    pub fn set_position(&mut self, p: BodyPart, v: Vector3) {
        self.nodes[p as usize].position = v;
    }
    pub fn derived_rotation(&self, p: BodyPart) -> Quaternion {
        let n = &self.nodes[p as usize];
        match n.parent {
            Some(par) if !n.absolute => (self.derived_rotation(par) * n.rotation).normalized(),
            _ => n.rotation,
        }
    }
    pub fn derived_scale(&self, p: BodyPart) -> Vector3 {
        let n = &self.nodes[p as usize];
        match n.parent {
            Some(par) if !n.absolute => self.derived_scale(par) * n.scale,
            _ => n.scale,
        }
    }
    pub fn derived_position(&self, p: BodyPart) -> Vector3 {
        let n = &self.nodes[p as usize];
        match n.parent {
            Some(par) if !n.absolute => {
                let pr = self.derived_rotation(par);
                let ps = self.derived_scale(par);
                let pp = self.derived_position(par);
                pr * (ps * n.position) + pp
            }
            _ => n.position,
        }
    }
}

// ------------------------------------------------------------------ Glätten / Versätze

#[derive(Clone, Copy, Debug, Default)]
pub struct BiasedOffset {
    pub orientation: Quaternion,
    pub bias: f32,
}
pub type BiasedOffsets = [BiasedOffset; BODY_PART_MAX];
pub fn empty_offsets() -> BiasedOffsets {
    [BiasedOffset::default(); BODY_PART_MAX]
}

#[derive(Clone, Copy, Debug)]
pub struct MovementHistoryEntry {
    pub position: Vector3,
    pub orientation: Quaternion,
    pub time_diff_ms: i32,
    pub node: BodyPart,
}
pub type MovementHistory = Vec<MovementHistoryEntry>;

// ------------------------------------------------------------------ Animation

/// einmal berechnete abgeleitete Werte (GF: mutable cache_*)
#[derive(Clone, Copy, Debug, Default)]
pub struct AnimCache {
    pub translation: Vector3,
    pub incoming_movement: Vector3,
    pub incoming_velocity: f32,
    pub outgoing_movement: Vector3,
    pub outgoing_velocity: f32,
    pub outgoing_angle: f32,
    pub outgoing_direction: Vector3,
    pub incoming_body_angle: f32,
    pub outgoing_body_angle: f32,
    pub incoming_body_direction: Vector3,
    pub outgoing_body_direction: Vector3,
}

#[derive(Clone, Debug)]
pub struct Animation {
    pub node_anims: Vec<NodeAnimation>,
    pub frame_count: i32,
    pub name: String,
    pub football: Option<FootballExtension>,
    /// customData (XML-Kinder) – GF setzt Werte zusätzlich dort; nur für SetVariable gebraucht
    custom_keys: Vec<String>,
    pub vars: VariableCache,
    pub current_foot: Foot,
    pub anim_type: DefString,
    pub cache: AnimCache,
}

fn fix_angle(angle: f32) -> f32 {
    modulate_into_range(-PI, PI, angle + 0.5 * PI)
}

impl Default for Animation {
    fn default() -> Self {
        Animation {
            node_anims: vec![],
            frame_count: 0,
            name: String::new(),
            football: None,
            custom_keys: vec![],
            vars: VariableCache::default(),
            current_foot: Foot::Right,
            anim_type: DefString::Empty,
            cache: AnimCache::default(),
        }
    }
}

impl Animation {
    pub fn frame_count(&self) -> i32 {
        self.frame_count
    }
    pub fn effective_frame_count(&self) -> i32 {
        self.frame_count - 1
    }
    pub fn variable(&self, name: &str) -> &str {
        self.vars.get(name)
    }
    pub fn set_variable(&mut self, name: &str, value: &str) {
        // customData->children.find(name): nur vorhandene Einträge werden dort ersetzt;
        // variableCache bekommt den Wert immer
        self.vars.set(name, value);
    }

    pub fn get_key_frame(&self, node: BodyPart, frame: i32) -> Option<(Quaternion, Vector3, bool)> {
        for na in &self.node_anims {
            if na.node == node {
                let (o, p) = self.interpolated(&na.anim, frame);
                return Some((o, p, na.anim.get_frame(frame).is_some()));
            }
        }
        None
    }

    pub fn set_key_frame(&mut self, node: BodyPart, frame: i32, orientation: Quaternion, position: Vector3) {
        if frame >= self.frame_count {
            self.frame_count = frame + 1;
        }
        let idx = match self.node_anims.iter().position(|n| n.node == node) {
            Some(i) => i,
            None => {
                self.node_anims.push(NodeAnimation { node, anim: KeyFrames::default() });
                self.node_anims.len() - 1
            }
        };
        let kfs = &mut self.node_anims[idx].anim;
        if let Some(k) = kfs.get_frame_mut(frame) {
            k.orientation = orientation;
            k.position = position;
        } else {
            kfs.add_frame(frame, KeyFrame { orientation, position });
        }
    }

    /// GetInterpolatedValues (wörtlich, auch die Eigenheit beim Zurücksetzen des Zählers)
    pub fn interpolated(&self, anim: &KeyFrames, frame: i32) -> (Quaternion, Vector3) {
        let mut pos = Vector3::ZERO;
        let mut ori = QUATERNION_IDENTITY;
        // (keyframe-index, frame, influence)
        let mut wk: [(usize, i32, f32); 2] = [(0, 0, 0.0); 2];
        let mut n = 0usize;
        let fc = self.frame_count;
        if frame > 0 && frame < fc {
            let mut i = 0;
            while i < anim.d.len() {
                if anim.d[i].0 < frame {
                    n = 0;
                }
                wk[n].0 = i;
                wk[n].1 = anim.d[i].0;
                n += 1;
                if anim.d[i].0 >= frame {
                    break;
                }
                i += 1;
            }
            let mut bias = 0.0f32;
            if n == 1 {
                wk[0].2 = 1.0;
            } else if n == 2 {
                let distance = wk[1].1 - wk[0].1;
                let d1 = (frame - wk[0].1) as f32;
                let d2 = (wk[1].1 - frame) as f32;
                let r1 = (1.0 - d1 as f64 / (distance as f64 * 1.0)) as f32;
                let r2 = (1.0 - d2 as f64 / (distance as f64 * 1.0)) as f32;
                wk[0].2 = r1;
                wk[1].2 = r2;
                let rel = frame - wk[0].1;
                bias = ((rel as f64 * 1.0) / (distance as f64 * 1.0)) as f32;
            }
            let k0 = &anim.d[wk[0].0].1;
            if n > 1 {
                let k1 = &anim.d[wk[1].0].1;
                ori = k0.orientation.slerped(bias, &k1.orientation);
                pos = k0.position * wk[0].2 + k1.position * wk[1].2;
            } else {
                ori = k0.orientation;
                pos = k0.position * wk[0].2;
            }
        } else if frame >= fc {
            let mut i = anim.d.len();
            while i > 0 {
                i -= 1;
                wk[n].0 = i;
                wk[n].1 = anim.d[i].0;
                n += 1;
                if n == 2 {
                    break;
                }
            }
            if n == 0 {
                return (ori, pos);
            }
            if n == 1 {
                let k = &anim.d[wk[0].0].1;
                return (k.orientation, k.position);
            }
            let dist1 = (wk[0].1 - wk[1].1) as f32;
            let dist2 = (frame - wk[0].1) as f32;
            let bias = 1.0 + (1.0 / dist1) * dist2;
            let k0 = &anim.d[wk[0].0].1;
            let k1 = &anim.d[wk[1].0].1;
            ori = k1.orientation.slerped(bias, &k0.orientation);
            pos = k1.position * (1.0 - bias) + k0.position * bias;
        } else if !anim.d.is_empty() {
            let k = &anim.d[0].1;
            ori = k.orientation;
            pos = k.position;
        }
        (ori, pos)
    }

    // ---------------------------------------------- abgeleitete Werte (direkt berechnet)

    fn player_kf(&self) -> &KeyFrames {
        &self.node_anims[0].anim
    }
    fn body_kf(&self) -> &KeyFrames {
        &self.node_anims[1].anim
    }
    fn quantize_velocity(v: f32) -> f32 {
        if v < 1.8 {
            0.0
        } else if v < 4.2 {
            3.5
        } else if v < 6.0 {
            5.0
        } else {
            7.0
        }
    }
    fn calc_translation(&self) -> Vector3 {
        let d = &self.player_kf().d;
        let mut t = d[d.len() - 1].1.position - d[0].1.position;
        t.c[2] = 0.0;
        t
    }
    fn calc_incoming_movement(&self) -> Vector3 {
        let d = &self.player_kf().d;
        if d.len() > 1 {
            let dt = (d[1].0 as f64 - d[0].0 as f64 * 1.0) as f32;
            let mut m = (d[1].1.position - d[0].1.position) / dt * 100.0;
            m.c[2] = 0.0;
            m
        } else {
            Vector3::ZERO
        }
    }
    fn calc_incoming_velocity(&self) -> f32 {
        if self.player_kf().d.len() > 1 {
            Self::quantize_velocity(self.calc_incoming_movement().length())
        } else {
            0.0
        }
    }
    fn calc_outgoing_movement(&self) -> Vector3 {
        let d = &self.player_kf().d;
        if d.len() > 1 {
            let a = &d[d.len() - 1];
            let b = &d[d.len() - 2];
            let dt = (a.0 as f64 - b.0 as f64 * 1.0) as f32;
            let mut m = (a.1.position - b.1.position) / dt * 100.0;
            m.c[2] = 0.0;
            m
        } else {
            Vector3::ZERO
        }
    }
    fn calc_outgoing_velocity(&self) -> f32 {
        if self.player_kf().d.len() > 1 {
            Self::quantize_velocity(self.calc_outgoing_movement().length())
        } else {
            0.0
        }
    }
    fn calc_outgoing_angle(&self) -> f32 {
        if self.calc_outgoing_velocity() >= 1.8 {
            let d = &self.player_kf().d;
            let last = d[d.len() - 1].1.position - d[d.len() - 2].1.position;
            let mut a = fix_angle(last.angle2d());
            if a < -0.95 * PI || a > 0.95 * PI {
                let bd = &self.body_kf().d;
                let (_, _, z) = bd[bd.len() - 1].1.orientation.angles();
                if sign_side(a) != sign_side(z) {
                    a = PI * 0.99 * sign_side(z) as f32;
                } else {
                    a = clamp(a, -0.99 * PI, 0.99 * PI);
                }
            }
            a
        } else if !self.body_kf().d.is_empty() {
            let bd = &self.body_kf().d;
            let (_, _, z) = bd[bd.len() - 1].1.orientation.angles();
            modulate_into_range(-PI, PI, z)
        } else {
            0.0
        }
    }
    fn calc_incoming_body_angle(&self) -> f32 {
        if !self.body_kf().d.is_empty() {
            let (_, _, z) = self.body_kf().d[0].1.orientation.angles();
            modulate_into_range(-PI, PI, z)
        } else {
            0.0
        }
    }
    fn calc_outgoing_body_angle(&self) -> f32 {
        if self.calc_outgoing_velocity() >= 1.8 {
            if !self.body_kf().d.is_empty() {
                let bd = &self.body_kf().d;
                let (_, _, z) = bd[bd.len() - 1].1.orientation.angles();
                modulate_into_range(-PI, PI, z - self.calc_outgoing_angle())
            } else {
                0.0
            }
        } else {
            0.0
        }
    }

    /// DirtyCache + sofort neu berechnen
    pub fn update_cache(&mut self) {
        if self.node_anims.len() < 2 {
            return;
        }
        let oa = self.calc_outgoing_angle();
        let iba = self.calc_incoming_body_angle();
        let oba = self.calc_outgoing_body_angle();
        self.cache = AnimCache {
            translation: self.calc_translation(),
            incoming_movement: self.calc_incoming_movement(),
            incoming_velocity: self.calc_incoming_velocity(),
            outgoing_movement: self.calc_outgoing_movement(),
            outgoing_velocity: self.calc_outgoing_velocity(),
            outgoing_angle: oa,
            outgoing_direction: v3(0.0, -1.0, 0.0).rotated2d(oa),
            incoming_body_angle: iba,
            outgoing_body_angle: oba,
            incoming_body_direction: v3(0.0, -1.0, 0.0).rotated2d(iba),
            outgoing_body_direction: v3(0.0, -1.0, 0.0).rotated2d(oba),
        };
    }

    pub fn translation(&self) -> Vector3 {
        self.cache.translation
    }
    pub fn incoming_movement(&self) -> Vector3 {
        self.cache.incoming_movement
    }
    pub fn incoming_velocity(&self) -> f32 {
        self.cache.incoming_velocity
    }
    pub fn outgoing_movement(&self) -> Vector3 {
        self.cache.outgoing_movement
    }
    pub fn outgoing_velocity(&self) -> f32 {
        self.cache.outgoing_velocity
    }
    pub fn outgoing_angle(&self) -> f32 {
        self.cache.outgoing_angle
    }
    pub fn outgoing_direction(&self) -> Vector3 {
        self.cache.outgoing_direction
    }
    pub fn incoming_body_angle(&self) -> f32 {
        self.cache.incoming_body_angle
    }
    pub fn outgoing_body_angle(&self) -> f32 {
        self.cache.outgoing_body_angle
    }
    pub fn incoming_body_direction(&self) -> Vector3 {
        self.cache.incoming_body_direction
    }
    pub fn outgoing_body_direction(&self) -> Vector3 {
        self.cache.outgoing_body_direction
    }
    /// WKick: eigene Gehbewegung (unter Dribbeltempo)
    /// WKick: Trick-Bewegung (Name, leer = keine)
    pub fn trick(&self) -> &str {
        self.variable("trick")
    }
    pub fn is_mirrored(&self) -> bool {
        self.name.ends_with("_mirror")
    }
    pub fn is_wkick_walk(&self) -> bool {
        self.variable("wkick_walk") == "1"
    }

    pub fn outgoing_foot(&self) -> Foot {
        let s = self.variable("steps");
        let steps = if s.is_empty() { 1 } else { atoi(s) };
        if is_odd(steps) {
            if self.current_foot == Foot::Left {
                Foot::Right
            } else {
                Foot::Left
            }
        } else {
            self.current_foot
        }
    }

    fn convert_to_start_facing_forward_if_idle(&mut self) {
        self.update_cache();
        let iba = self.incoming_body_angle();
        if self.incoming_velocity() >= 1.8 {
            return;
        }
        for (_, k) in self.node_anims[0].anim.d.iter_mut() {
            k.position.rotate2d(-iba);
        }
        for (_, k) in self.node_anims[1].anim.d.iter_mut() {
            let z = Quaternion::from_angle_axis(-iba, &v3(0.0, 0.0, 1.0));
            let rot = z * QUATERNION_IDENTITY;
            k.orientation = rot * k.orientation;
        }
        if let Some(f) = &mut self.football {
            f.rotate2d(-iba);
        }
        for key in ["balldirection", "incomingballdirection", "bumpdirection", "trick_ball", "trick_fake"] {
            let v = if !self.variable(key).is_empty() { vector_from_string(self.variable(key)).rotated2d(-iba) } else { Vector3::ZERO };
            let s = string_from_vector(&v);
            self.set_variable(key, &s);
        }
        self.update_cache();
    }

    /// Animation::Load (Textformat: Knotenzeilen, „extension,…“-Zeilen, XML-Variablen)
    pub fn load(name: &str, text: &str, with_football: bool) -> Animation {
        let mut a = Animation { name: name.to_string(), ..Default::default() };
        if with_football {
            a.football = Some(FootballExtension::default());
        }
        let lines: Vec<&str> = text.lines().map(|l| l.trim_end_matches('\r')).collect();
        let mut i = 0;
        // Knotenzeilen
        let mut node_lines: Vec<Vec<&str>> = vec![];
        while i < lines.len() {
            let tok: Vec<&str> = lines[i].split(',').collect();
            if tok[0] == "extension" || tok[0].starts_with('<') {
                break;
            }
            node_lines.push(tok);
            i += 1;
        }
        for (li, tok) in node_lines.iter().enumerate() {
            let mut key = 1;
            while key < tok.len() {
                let frame = (atoi(tok[key]) as f64).round() as i32;
                let mut ori = QUATERNION_IDENTITY;
                let mut pos = Vector3::ZERO;
                if li != 0 {
                    ori = Quaternion::new(atof(tok[key + 1]), atof(tok[key + 2]), atof(tok[key + 3]), atof(tok[key + 4]));
                    key += 5;
                } else {
                    pos = v3(atof(tok[key + 1]), atof(tok[key + 2]), atof(tok[key + 3]));
                    key += 4;
                }
                if let Some(bp) = BodyPart::from_name(tok[0]) {
                    a.set_key_frame(bp, frame, ori, pos);
                }
            }
        }
        // Erweiterungen
        let mut ext_lines: Vec<Vec<&str>> = vec![];
        while i < lines.len() {
            let tok: Vec<&str> = lines[i].split(',').collect();
            if tok[0] == "extension" {
                ext_lines.push(tok);
            } else {
                break;
            }
            i += 1;
        }
        // XML
        let xml: String = lines[i..].concat();
        let mut children: Vec<(String, String)> = vec![];
        parse_xml_flat(&xml, &mut children);
        children.sort_by(|a, b| a.0.cmp(&b.0)); // multimap-Reihenfolge
        for t in &ext_lines {
            if t.get(1) == Some(&"football") {
                if let Some(f) = &mut a.football {
                    f.load(t);
                }
            }
        }
        for (k, v) in children.iter_mut() {
            if k == "bumpdirection" || k == "balldirection" || k == "incomingballdirection" {
                let mut d = vector_from_string(v);
                if d.length() > 0.0 {
                    d.normalize();
                }
                *v = string_from_vector(&d);
            }
        }
        for (k, v) in &children {
            a.vars.set(k, v);
            a.custom_keys.push(k.clone());
        }
        a.anim_type = def_string(a.vars.get("type"));
        a.convert_to_start_facing_forward_if_idle();
        a
    }

    pub fn mirror(&mut self) {
        self.name.push_str("_mirror");
        self.current_foot = if self.current_foot == Foot::Right { Foot::Left } else { Foot::Right };
        // links/rechts tauschen (Keyframes zwischen den Knoten)
        let n = self.node_anims.len();
        for i in 0..n {
            let ni = self.node_anims[i].node;
            if ni.name().starts_with("left") {
                let needle = ni.mirrored();
                if let Some(j) = (0..n).find(|&j| self.node_anims[j].node == needle) {
                    let tmp = self.node_anims[i].anim.clone();
                    self.node_anims[i].anim = self.node_anims[j].anim.clone();
                    self.node_anims[j].anim = tmp;
                }
            }
        }
        for (i, na) in self.node_anims.iter_mut().enumerate() {
            for (_, k) in na.anim.d.iter_mut() {
                if i == 0 {
                    k.position.c[0] = -k.position.c[0];
                } else {
                    k.orientation.e[1] = -k.orientation.e[1];
                    k.orientation.e[2] = -k.orientation.e[2];
                }
            }
        }
        if let Some(f) = &mut self.football {
            f.mirror();
        }
        self.vars.mirror();
        for key in ["balldirection", "incomingballdirection", "bumpdirection"] {
            let v = if !self.variable(key).is_empty() { vector_from_string(self.variable(key)) * v3(-1.0, 1.0, 1.0) } else { Vector3::ZERO };
            let s = string_from_vector(&v);
            self.set_variable(key, &s);
        }
        self.update_cache();
    }

    /// Animation::Apply – Pose für ein Bild auf das Skelett legen, mit GFs Glättung
    #[allow(clippy::too_many_arguments)]
    pub fn apply(
        &self,
        skel: &mut Skeleton,
        frame: i32,
        time_offset_ms: i32,
        smooth: bool,
        smooth_factor: f32,
        base_pos: Vector3,
        base_rot: f32,
        offsets: &mut BiasedOffsets,
        mut history: Option<&mut MovementHistory>,
        time_diff_ms: i32,
        no_pos: bool,
    ) {
        for na in &self.node_anims {
            let node = na.node;
            let mut bias = 0.5f32;
            if time_offset_ms != -1 {
                bias = clamp(time_offset_ms as f32 / 10.0, 0.0, 1.0);
            }
            let (mut o_pre, p_pre) = self.interpolated(&na.anim, frame);
            let (o_post, p_post) = self.interpolated(&na.anim, frame + 1);
            o_pre.make_same_neighborhood(&o_post);
            let mut orientation = o_pre.lerped(bias, &o_post).normalized();
            let mut position = p_pre * (1.0 - bias) + p_post * bias;
            if node == BodyPart::Player {
                if no_pos {
                    position.c[0] = 0.0;
                    position.c[1] = 0.0;
                } else {
                    position.rotate2d(base_rot);
                }
            }
            if node == BodyPart::Body {
                let rot_z = Quaternion::from_angle_axis(base_rot, &v3(0.0, 0.0, 1.0));
                orientation = rot_z * orientation;
                orientation.normalize();
            }
            {
                let off = &mut offsets[node as usize];
                if off.bias != 0.0 {
                    off.orientation.make_same_neighborhood(&orientation);
                    orientation = orientation.lerped(off.bias, &off.orientation).normalized();
                }
            }
            if smooth {
                let hist = history.as_deref_mut().expect("movementHistory");
                let mut idx = None;
                for (k, e) in hist.iter().enumerate() {
                    if e.node == node {
                        idx = Some(k);
                    }
                }
                let idx = match idx {
                    Some(k) => k,
                    None => {
                        hist.push(MovementHistoryEntry { node, position, orientation, time_diff_ms: 10 });
                        hist.len() - 1
                    }
                };
                let begin_bias = curve(1.0 - normalized_clamp(frame as f32, 0.0, 8.0), 1.0).powf(0.5);
                let current_bias = 0.0 + begin_bias * smooth_factor * 0.5;
                if node != BodyPart::Player {
                    let prev_o = hist[idx].orientation;
                    let mut cur_o = skel.rotation(node);
                    cur_o.make_same_neighborhood(&prev_o);
                    if time_diff_ms > 0 {
                        // simpleMethod == true
                        orientation = orientation.slerped(current_bias, &cur_o).normalized();
                        let dot = orientation.make_same_neighborhood(&cur_o);
                        let angle_per_second = 2.0 * clamp(dot, -1.0, 1.0).acos() / (time_diff_ms as f32 * 0.001);
                        let mut max_aps = 7.5 * PI;
                        match node {
                            BodyPart::LeftElbow | BodyPart::RightElbow | BodyPart::LeftKnee | BodyPart::RightKnee => max_aps *= 1.2,
                            BodyPart::LeftAnkle | BodyPart::RightAnkle => max_aps *= 1.6,
                            _ => {}
                        }
                        max_aps *= 0.3 + 0.7 * (1.0 - begin_bias);
                        if angle_per_second > max_aps {
                            let allow = max_aps / angle_per_second;
                            let desired = cur_o.rotation_to(&orientation).normalized();
                            orientation = (desired.rotation_multiplied_by(allow) * cur_o).normalized();
                        }
                    }
                    hist[idx].orientation = cur_o;
                    hist[idx].time_diff_ms = time_diff_ms;
                } else {
                    let prev_p = hist[idx].position;
                    let cur_p = skel.position(node);
                    if time_diff_ms > 0 && begin_bias > 0.01 {
                        let _cur_mov = (cur_p - prev_p) / (hist[idx].time_diff_ms as f32 * 0.001);
                        position.c[2] = position.c[2] * (1.0 - current_bias) + cur_p.c[2] * current_bias;
                        let mut max_mps = 2.8f32;
                        if !self.vars.outgoing_special_state().is_empty() {
                            max_mps = 6.0;
                        }
                        let allowed = max_mps * (time_diff_ms as f32 * 0.001);
                        let mut new_z = position.c[2] + base_pos.c[2];
                        let desired = (new_z - cur_p.c[2]).abs();
                        let mut b = 1.0f32;
                        if desired > allowed {
                            b = allowed / desired;
                        }
                        new_z = (new_z * b + cur_p.c[2] * (1.0 - b)) * begin_bias + new_z * (1.0 - begin_bias);
                        position = position.get_2d() + v3(0.0, 0.0, new_z);
                    }
                    hist[idx].position = cur_p;
                    hist[idx].time_diff_ms = time_diff_ms;
                }
            }
            if node != BodyPart::Player {
                let cur = skel.rotation(node);
                orientation.make_same_neighborhood(&cur);
                skel.set_rotation(node, orientation);
            } else {
                skel.set_position(node, position + base_pos);
            }
        }
    }
}

/// XMLLoader::BuildTree, nur oberste Ebene (Bewegungsdateien haben keine Verschachtelung);
/// Werte ohne Leerzeichen
fn parse_xml_flat(src: &str, out: &mut Vec<(String, String)>) {
    let mut idx = match src.find('<') {
        Some(i) => i,
        None => return,
    };
    loop {
        let Some(end) = src[idx..].find('>').map(|e| e + idx) else { return };
        let tag = &src[idx + 1..end];
        let close = format!("</{}>", tag);
        let Some(c) = src[end + 1..].find(&close).map(|c| c + end + 1) else { return };
        let data: String = src[end + 1..c].chars().filter(|ch| !ch.is_whitespace()).collect();
        out.push((tag.to_string(), data));
        let Some(after) = src[c..].find('>').map(|e| e + c) else { return };
        match src[after..].find('<') {
            Some(n) => idx = after + n,
            None => return,
        }
    }
}
