//! Datenformat für Teams/Spieler und die Match-Konfiguration, die aus dem Web-UI kommt.
//! Das Import-Format ist in docs/datenformat.md beschrieben.
use serde::{Deserialize, Serialize};

fn d50() -> u8 {
    50
}
fn d3() -> u8 {
    3
}
fn d_half() -> f32 {
    0.5
}

/// Spielerwerte 0–99. Fehlende Werte werden aus `ovr` + Position abgeleitet.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Attr {
    #[serde(default = "d50")]
    pub pace: u8,
    #[serde(default = "d50")]
    pub accel: u8,
    #[serde(default = "d50")]
    pub stamina: u8,
    #[serde(default = "d50")]
    pub strength: u8,
    #[serde(default = "d50")]
    pub agility: u8,
    #[serde(default = "d50")]
    pub passing: u8,
    #[serde(default = "d50")]
    pub vision: u8,
    #[serde(default = "d50")]
    pub shooting: u8,
    #[serde(default = "d50")]
    pub curve: u8,
    #[serde(default = "d50")]
    pub dribbling: u8,
    #[serde(default = "d50")]
    pub control: u8,
    #[serde(default = "d50")]
    pub tackling: u8,
    #[serde(default = "d50")]
    pub marking: u8,
    #[serde(default = "d50")]
    pub heading: u8,
    #[serde(default = "d50")]
    pub aggression: u8,
    #[serde(default = "d50")]
    pub injury_prone: u8,
    #[serde(default = "d3")]
    pub weak_foot: u8,
    #[serde(default = "d50")]
    pub gk_diving: u8,
    #[serde(default = "d50")]
    pub gk_handling: u8,
    #[serde(default = "d50")]
    pub gk_positioning: u8,
    #[serde(default = "d50")]
    pub gk_reflexes: u8,
}

impl Default for Attr {
    fn default() -> Self {
        serde_json::from_str("{}").unwrap()
    }
}

impl Attr {
    /// Werte aus Gesamtstärke und Position erzeugen (für schnelle Dateneingabe).
    pub fn from_ovr(ovr: u8, pos: &str) -> Attr {
        let o = ovr as i32;
        let v = |d: i32| -> u8 { (o + d).clamp(20, 99) as u8 };
        let mut a = Attr::default();
        let gk = pos == "TW";
        let def = matches!(pos, "IV" | "LV" | "RV" | "LWB" | "RWB");
        let dm = pos == "ZDM";
        let mid = matches!(pos, "ZM" | "LM" | "RM" | "ZOM");
        let wing = matches!(pos, "LA" | "RA" | "LM" | "RM");
        a.pace = v(if wing {
            6
        } else if gk {
            -25
        } else if pos == "IV" {
            -8
        } else {
            0
        });
        a.accel = a.pace;
        a.stamina = v(if mid || dm {
            4
        } else if gk {
            -15
        } else {
            -2
        });
        a.strength = v(if pos == "IV" || pos == "ST" { 4 } else { -4 });
        a.agility = v(if wing { 4 } else { -4 });
        a.passing = v(if mid || dm {
            4
        } else if gk {
            -25
        } else if def {
            -8
        } else {
            -5
        });
        a.vision = v(if pos == "ZOM" || pos == "ZM" {
            5
        } else if gk {
            -25
        } else {
            -8
        });
        a.shooting = v(if pos == "ST" || pos == "LA" || pos == "RA" {
            5
        } else if pos == "ZOM" {
            0
        } else if def || gk {
            -30
        } else {
            -12
        });
        a.curve = v(if mid || wing { 0 } else { -15 });
        a.dribbling = v(if wing || pos == "ZOM" {
            6
        } else if def {
            -12
        } else if gk {
            -35
        } else {
            -2
        });
        a.control = v(if gk {
            -30
        } else if def {
            -6
        } else {
            2
        });
        a.tackling = v(if def || dm {
            4
        } else if gk {
            -40
        } else if mid {
            -15
        } else {
            -35
        });
        a.marking = a.tackling;
        a.heading = v(if pos == "IV" || pos == "ST" { 3 } else { -15 });
        a.aggression = v(if def || dm { 0 } else { -15 });
        a.injury_prone = 35;
        a.weak_foot = 3;
        let gkv = |d: i32| -> u8 {
            if gk {
                (o + d).clamp(20, 99) as u8
            } else {
                15
            }
        };
        a.gk_diving = gkv(1);
        a.gk_handling = gkv(-1);
        a.gk_positioning = gkv(0);
        a.gk_reflexes = gkv(2);
        a
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PlayerDef {
    pub name: String,
    #[serde(default)]
    pub number: u8,
    /// Positionskürzel: TW, LV, IV, RV, LWB, RWB, ZDM, ZM, LM, RM, ZOM, LA, RA, ST
    pub pos: String,
    #[serde(default)]
    pub alt_pos: Vec<String>,
    #[serde(default)]
    pub foot: Option<String>,
    #[serde(default)]
    pub height: Option<u16>,
    #[serde(default)]
    pub ovr: Option<u8>,
    /// einzelne Werte (Teilmenge erlaubt) – überschreiben die aus `ovr` abgeleiteten
    #[serde(default)]
    pub attr: Option<serde_json::Value>,
    /// Aussehen für die gespielte Saison (aus `looks` im Datenpaket aufgelöst)
    #[serde(default)]
    pub look: Option<Look>,
}

/// Aussehen eines Spielers. Alle Felder optional – Fehlendes wird aus dem Namen abgeleitet.
/// Im Datenpaket als zeitlich sortierte Liste `looks: [{ "from": "2014", … }, { "from": "2016", "hair_color": "…" }]`;
/// spätere Einträge überschreiben nur die angegebenen Felder (z. B. gefärbte Haare).
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Look {
    /// Körpergröße in cm, Gewicht in kg
    pub height: Option<f32>,
    pub weight: Option<f32>,
    /// Hautton: "1" (sehr hell) … "8" (sehr dunkel) oder Farbe "#rrggbb"
    pub skin: Option<String>,
    /// Gesichtstyp: european | african | asian | latin | arab
    pub face: Option<String>,
    /// Muskeln 0..1
    pub build: Option<f32>,
    /// bald | buzz | short | curly | medium | undercut | long | ponytail | bun | dreads | afro | mohawk
    pub hair_style: Option<String>,
    pub hair_color: Option<String>,
    /// none | stubble | full | mustache | goatee
    pub beard: Option<String>,
    pub beard_color: Option<String>,
    /// Sommersprossen 0..1
    pub freckles: Option<f32>,
    /// short | long | auto (nach Wetter)
    pub sleeves: Option<String>,
    /// Schuhfarbe
    pub boots: Option<String>,
}

/// Körperbau eines Spielers – gilt für Aussehen *und* Spiel (Zweikampf, Rempler, Fouls)
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Physique {
    /// Größe in cm, Gewicht in kg
    pub height: f32,
    pub weight: f32,
    /// Muskeln 0..1 (sichtbar am Oberkörper, Armen, Beinen)
    pub muscle: f32,
    /// Masse/Wucht 0..1 (aus Gewicht und Größe): schwer = steht stabiler, wiegt im Zweikampf mehr,
    /// ist aber etwas träger und foult beim Hineingrätschen härter
    pub bulk: f32,
}

impl PlayerDef {
    /// Körperbau: Werte aus `look` (height/weight/build) bzw. `height` gehen vor, sonst aus Kraft,
    /// Position und Name (immer gleich für denselben Spieler)
    pub fn physique(&self) -> Physique {
        let l = self.look.clone().unwrap_or_default();
        let mut h: u32 = 2166136261;
        for b in self.name.bytes() {
            h = (h ^ b as u32).wrapping_mul(16777619);
        }
        let r = |k: u32| (h.rotate_left(k * 7).wrapping_mul(2654435761) >> 8) as f32 / 16777216.0;
        let a = self.resolved_attr();
        let s = a.strength as f32 / 99.0;
        let quick = (a.agility as f32 + a.accel as f32) / 198.0;
        let pos_h = match self.pos.as_str() {
            "TW" => 8.0,
            "IV" => 6.0,
            "ST" | "MS" => 3.0,
            "LA" | "RA" | "LM" | "RM" | "ZOM" => -3.0,
            _ => 0.0,
        };
        let height = l.height.or(self.height.map(|v| v as f32)).unwrap_or(173.0 + pos_h + r(1) * 13.0 + (s - quick) * 6.0);
        // Gewicht: kräftige Spieler schwerer, wendige leichter (BMI etwa 20,5 … 26)
        let bmi = (20.8 + s * 3.6 - quick * 1.2 + (r(2) - 0.5) * 1.6).clamp(19.5, 27.0);
        let weight = l.weight.unwrap_or(bmi * (height / 100.0).powi(2));
        let bmi = weight / (height / 100.0).powi(2);
        let muscle = l.build.unwrap_or((0.1 + s * 0.85 + (r(3) - 0.5) * 0.15).clamp(0.0, 1.0));
        let bulk = (((weight - 66.0) / 26.0) * 0.6 + ((bmi - 21.0) / 5.0) * 0.4).clamp(0.0, 1.0);
        Physique { height, weight, muscle, bulk }
    }

    pub fn resolved_attr(&self) -> Attr {
        let base = Attr::from_ovr(self.ovr.unwrap_or(60), &self.pos);
        let Some(serde_json::Value::Object(over)) = &self.attr else {
            return base;
        };
        let mut v = serde_json::to_value(&base).unwrap_or_default();
        if let serde_json::Value::Object(m) = &mut v {
            for (k, val) in over {
                if let Some(n) = val.as_f64() {
                    m.insert(k.clone(), serde_json::Value::from(n.clamp(1.0, 99.0) as u8));
                }
            }
        }
        serde_json::from_value(v).unwrap_or(base)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Kit {
    pub shirt: String,
    pub shorts: String,
    pub socks: String,
    #[serde(default)]
    pub sleeves: Option<String>,
    /// "plain" | "stripes" | "hoops" | "half"
    #[serde(default)]
    pub pattern: Option<String>,
    #[serde(default)]
    pub pattern_color: Option<String>,
}

/// Aufgelöste Mannschaft für ein Spiel (vom UI aus Paket + Saison zusammengesetzt).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TeamSetup {
    pub id: String,
    pub name: String,
    pub short: String,
    #[serde(default)]
    pub season: String,
    pub kit: Kit,
    pub gk_kit: Kit,
    pub players: Vec<PlayerDef>,
    /// Indizes in `players`, Reihenfolge = Formations-Slots (11 Stück)
    pub starting: Vec<usize>,
    /// Indizes der Ersatzspieler
    pub bench: Vec<usize>,
    pub formation: String,
    #[serde(default)]
    pub tactics: Tactics,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Tactics {
    /// 0 = sehr defensiv, 1 = sehr offensiv
    #[serde(default = "d_half")]
    pub mentality: f32,
    #[serde(default = "d_half")]
    pub pressing: f32,
    /// Höhe der Abwehrlinie
    #[serde(default = "d_half")]
    pub line_height: f32,
    #[serde(default = "d_half")]
    pub width: f32,
    #[serde(default = "d_half")]
    pub tempo: f32,
    /// 0 = Kurzpass, 1 = lange Bälle
    #[serde(default = "d_half")]
    pub passing_length: f32,
    /// eigene Ecke: so viele Spieler gehen in den Strafraum (2–7)
    #[serde(default = "d_corner_att")]
    pub corner_attackers: u8,
    /// gegnerische Ecke: so viele bleiben vorne für den Konter (0–3)
    #[serde(default = "d_corner_fwd")]
    pub corner_forward: u8,
    /// Spieler in der Mauer bei gegnerischem Freistoß (0 = automatisch)
    #[serde(default)]
    pub wall_size: u8,
}
fn d_corner_att() -> u8 {
    5
}
fn d_corner_fwd() -> u8 {
    1
}

impl Default for Tactics {
    fn default() -> Self {
        serde_json::from_str("{}").unwrap()
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Rules {
    /// -1 = unbegrenzt
    #[serde(default = "d_subs")]
    pub max_subs: i32,
    #[serde(default = "d_true")]
    pub offside: bool,
    #[serde(default = "d_true")]
    pub fouls: bool,
    #[serde(default = "d_true")]
    pub cards: bool,
    #[serde(default = "d_true")]
    pub injuries: bool,
    /// Echtzeit-Minuten pro Halbzeit
    #[serde(default = "d_half_len")]
    pub half_minutes: f32,
}
fn d_subs() -> i32 {
    5
}
fn d_true() -> bool {
    true
}
fn d_half_len() -> f32 {
    5.0
}
impl Default for Rules {
    fn default() -> Self {
        serde_json::from_str("{}").unwrap()
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum WeatherKind {
    Clear,
    Cloudy,
    Rain,
    Snow,
    Fog,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum TimeOfDay {
    Day,
    Evening,
    Night,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct WeatherConfig {
    pub kind: WeatherKind,
    /// 0..1 – z. B. Nieselregen vs. Starkregen
    #[serde(default = "d_half")]
    pub intensity: f32,
    /// m/s
    #[serde(default)]
    pub wind_speed: f32,
    /// Grad, 0 = Richtung +x (rechtes Tor)
    #[serde(default)]
    pub wind_dir: f32,
    #[serde(default = "d_temp")]
    pub temperature: f32,
    pub time: TimeOfDay,
}
fn d_temp() -> f32 {
    15.0
}
impl Default for WeatherConfig {
    fn default() -> Self {
        WeatherConfig {
            kind: WeatherKind::Clear,
            intensity: 0.5,
            wind_speed: 0.0,
            wind_dir: 0.0,
            temperature: 15.0,
            time: TimeOfDay::Day,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ControllerAssign {
    pub slot: u8,
    pub team: u8,
    /// Passhilfe: "manual" | "semi" | "auto"
    #[serde(default)]
    pub assist: Option<String>,
    /// Modus „Ball-Taste halten“
    #[serde(default)]
    pub hold_ball: Option<bool>,
    /// Ball-Modus: "standard" | "hold" | "leave" (überschreibt hold_ball)
    #[serde(default)]
    pub ball_mode: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MatchConfig {
    pub home: TeamSetup,
    pub away: TeamSetup,
    #[serde(default)]
    pub rules: Rules,
    #[serde(default)]
    pub weather: WeatherConfig,
    #[serde(default)]
    pub seed: u64,
    /// 0 = Amateur … 1 = Legende (betrifft CPU-Teams)
    #[serde(default = "d_half")]
    pub difficulty: f32,
    #[serde(default)]
    pub controllers: Vec<ControllerAssign>,
    /// Training statt Spiel: "basics" | "wall" | "two_vs_three"
    #[serde(default)]
    pub training: Option<String>,
}
