//! Brücke zwischen JavaScript (Menüs, Eingabe, Netzwerk) und dem Spiel.
//! Alle Funktionen hier werden per wasm-bindgen nach JS exportiert.
//! Kommunikation läuft über einen globalen Zustand, den das Bevy-System
//! jeden Frame abarbeitet.
use crate::data::MatchConfig;
use crate::sim::control::Pad;
use crate::sim::Command;
use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};
use wasm_bindgen::prelude::*;

#[derive(Debug)]
pub enum BridgeCmd {
    StartMatch { cfg: Box<MatchConfig>, remote: bool },
    EndMatch,
    Command(Command),
    Pause(bool),
    ReplayStart,
    ReplayFrame(Vec<f32>),
    ReplayStop,
}

#[derive(Default)]
pub struct BridgeState {
    /// Spieler-Editor: Vorschau-Figur (JSON) und Kamera
    pub preview: Option<String>,
    pub preview_gen: u32,
    pub preview_yaw: f32,
    pub preview_zoom: bool,
    /// gesteuerte Spieler auf dem Bildschirm: je 5 Werte (Platz, Team, x, y 0..1, sichtbar)
    pub ctl_screen: Vec<f32>,
    /// Render-Auflösung (Anteil der Fenstergröße), None = 100 %
    pub render_scale: Option<f32>,
    pub crowd_level: f32,
    pub cmds: Vec<BridgeCmd>,
    pub pads: HashMap<u8, Pad>,
    pub hud: String,
    pub roster: String,
    pub events: Vec<String>,
    pub snapshot_out: Vec<f32>,
    pub snapshot_in: Option<Vec<f32>>,
    pub camera: String,
    pub quality: u8,
    pub sim_speed: f32,
    pub running: bool,
    /// Ladeschritte der Engine (für den Ladebildschirm)
    pub load_log: Vec<String>,
    pub scene_ready: bool,
    /// Intro-Kamerafahrt aktiv
    pub intro: bool,
    /// Test-Protokoll an, gesammelte Zeilen (JSON) für JS
    pub diag_on: bool,
    pub diag_out: Vec<String>,
    /// Blickrichtung der Kamera auf dem Platz (Spielkoordinaten, normiert)
    pub cam_fwd: [f32; 2],
    /// Stick „nach oben“: 0 = in Blickrichtung der Kamera, 1 = aufs gegnerische Tor
    pub stick_mode: u8,
}

/// Ladeschritt melden (erscheint im Ladebildschirm)
pub fn log(msg: impl Into<String>) {
    let m = msg.into();
    with(|b| {
        if b.load_log.len() < 200 {
            b.load_log.push(m);
        }
    });
}

pub static BRIDGE: LazyLock<Mutex<BridgeState>> = LazyLock::new(|| {
    Mutex::new(BridgeState {
        camera: "broadcast".into(),
        quality: 2,
        sim_speed: 1.0,
        ..Default::default()
    })
});

pub fn with<R>(f: impl FnOnce(&mut BridgeState) -> R) -> R {
    let mut g = BRIDGE.lock().unwrap_or_else(|e| e.into_inner());
    f(&mut g)
}

fn err(e: impl std::fmt::Display) -> JsValue {
    JsValue::from_str(&e.to_string())
}

/// Startet die 3D-Engine im Canvas mit der angegebenen CSS-ID (z. B. "#game").
#[wasm_bindgen]
pub fn start(canvas_selector: &str) {
    #[cfg(target_arch = "wasm32")]
    console_error_panic_hook::set_once();
    crate::render::run(Some(canvas_selector.to_string()));
}

/// Neues Spiel. `remote = true` → nur Anzeige (Gast im Online-Spiel).
#[wasm_bindgen]
pub fn start_match(config_json: &str, remote: bool) -> Result<(), JsValue> {
    let cfg: MatchConfig = serde_json::from_str(config_json).map_err(err)?;
    if cfg.home.players.len() < 11 || cfg.away.players.len() < 11 {
        return Err(err("Jede Mannschaft braucht mindestens 11 Spieler"));
    }
    with(|b| {
        b.cmds.push(BridgeCmd::StartMatch {
            cfg: Box::new(cfg),
            remote,
        });
        b.events.clear();
        b.snapshot_in = None;
        b.running = true;
        b.scene_ready = false;
        b.load_log.clear();
    });
    Ok(())
}

#[wasm_bindgen]
pub fn end_match() {
    with(|b| {
        b.cmds.push(BridgeCmd::EndMatch);
        b.running = false;
    });
}

/// Eingabe eines Spielers: [x, y, gehaltene Tasten (Bitmaske), 7 Druckzähler]
#[wasm_bindgen]
pub fn set_pad(slot: u8, data: &[f32]) {
    let p = Pad::from_slice(data);
    with(|b| {
        b.pads.insert(slot, p);
    });
}

/// Befehl als JSON, z. B. {"t":"substitute","team":0,"off":3,"on":14}
#[wasm_bindgen]
pub fn command(json: &str) -> Result<(), JsValue> {
    let c: Command = serde_json::from_str(json).map_err(err)?;
    with(|b| b.cmds.push(BridgeCmd::Command(c)));
    Ok(())
}

#[wasm_bindgen]
pub fn set_paused(p: bool) {
    with(|b| b.cmds.push(BridgeCmd::Pause(p)));
}

/// "broadcast" | "tele" | "wide" | "behind" | "drone"
#[wasm_bindgen]
pub fn set_camera(mode: &str) {
    with(|b| b.camera = mode.to_string());
}

/// 0 = niedrig, 1 = mittel, 2 = hoch
#[wasm_bindgen]
pub fn set_quality(level: u8) {
    with(|b| b.quality = level.min(2));
}

#[wasm_bindgen]
pub fn hud() -> String {
    with(|b| b.hud.clone())
}

#[wasm_bindgen]
pub fn roster() -> String {
    with(|b| b.roster.clone())
}

/// Stick-Richtung: "camera" (oben = in die Bildtiefe, wie bisher bei der TV-Kamera) oder
/// "attack" (oben = immer aufs gegnerische Tor, aus Sicht der eigenen Spieler)
#[wasm_bindgen]
pub fn set_stick_mode(mode: &str) {
    with(|b| b.stick_mode = if mode == "attack" { 1 } else { 0 });
}

/// Test-Protokoll ein/aus (siehe sim::diag)
#[wasm_bindgen]
pub fn set_diag(on: bool) {
    with(|b| {
        b.diag_on = on;
        if !on {
            b.diag_out.clear();
        }
    });
}

/// Protokollzeilen seit dem letzten Aufruf (je Zeile ein JSON-Objekt, getrennt durch \n)
#[wasm_bindgen]
pub fn take_diag() -> String {
    with(|b| std::mem::take(&mut b.diag_out).join("\n"))
}

/// Ereignisse seit dem letzten Aufruf als JSON-Array
#[wasm_bindgen]
pub fn take_events() -> String {
    with(|b| {
        let s = format!("[{}]", b.events.join(","));
        b.events.clear();
        s
    })
}

/// Aktueller Zustand für den Gast (nur beim Host sinnvoll)
#[wasm_bindgen]
pub fn snapshot() -> Vec<f32> {
    with(|b| b.snapshot_out.clone())
}

#[wasm_bindgen]
pub fn apply_snapshot(data: &[f32]) {
    with(|b| b.snapshot_in = Some(data.to_vec()));
}

/// Wiederholung starten: Anzeige zeigt ab jetzt die übergebenen Zustände
#[wasm_bindgen]
pub fn replay_start() {
    with(|b| b.cmds.push(BridgeCmd::ReplayStart));
}

/// ein aufgezeichneter Zustand (wie `snapshot()`)
#[wasm_bindgen]
pub fn replay_frame(data: &[f32]) {
    with(|b| {
        // nur den neuesten behalten
        b.cmds.retain(|c| !matches!(c, BridgeCmd::ReplayFrame(_)));
        b.cmds.push(BridgeCmd::ReplayFrame(data.to_vec()));
    });
}

#[wasm_bindgen]
pub fn replay_stop() {
    with(|b| b.cmds.push(BridgeCmd::ReplayStop));
}

/// Spieler-Editor: Vorschau-Figur anzeigen ({"player": {...}, "kit": {...}}) oder mit "" ausblenden
#[wasm_bindgen]
pub fn preview(json: &str) {
    with(|b| {
        b.preview = if json.is_empty() { None } else { Some(json.to_string()) };
        b.preview_gen = b.preview_gen.wrapping_add(1);
    });
}

/// Vorschau drehen (Bogenmaß) und Gesicht heranzoomen
#[wasm_bindgen]
pub fn preview_view(yaw: f32, zoom: bool) {
    with(|b| {
        b.preview_yaw = yaw;
        b.preview_zoom = zoom;
    });
}

/// Stimmung im Stadion 0..1 (für den Ton: Publikum lauter/leiser)
#[wasm_bindgen]
pub fn crowd_level() -> f32 {
    with(|b| b.crowd_level)
}

/// Render-Auflösung 0.4 … 1.0 (weniger Pixel = schneller)
#[wasm_bindgen]
pub fn set_render_scale(f: f32) {
    with(|b| b.render_scale = Some(f.clamp(0.4, 1.0)));
}

/// Bildschirmpositionen der gesteuerten Spieler (je 5 Werte: Platz, Team, x, y, sichtbar)
#[wasm_bindgen]
pub fn ctl_screen() -> Vec<f32> {
    with(|b| b.ctl_screen.clone())
}

/// Neue Ladeschritte seit dem letzten Aufruf (JSON-Array von Texten)
#[wasm_bindgen]
pub fn take_load_log() -> String {
    with(|b| {
        serde_json::to_string(&std::mem::take(&mut b.load_log)).unwrap_or_else(|_| "[]".into())
    })
}

/// true, sobald die Szene aufgebaut ist und flüssig läuft
#[wasm_bindgen]
pub fn scene_ready() -> bool {
    with(|b| b.scene_ready)
}

/// Kamerafahrt fürs Intro ein/aus
#[wasm_bindgen]
pub fn set_intro(on: bool) {
    with(|b| b.intro = on);
}

#[wasm_bindgen]
pub fn version() -> String {
    env!("CARGO_PKG_VERSION").to_string()
}
