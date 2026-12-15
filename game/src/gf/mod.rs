//! Gameplay-Football-Engine (Bewegungsablauf) 1:1 in Rust – siehe docs/gf_port.md.
pub mod animation;
pub mod animcollection;
pub mod defines;
pub mod humanoid;
pub mod math;

use animcollection::{AnimCollection, AnimSource};
use std::sync::{Arc, OnceLock};

/// alle Bewegungsdateien (GF + eigene), gepackt von build.rs
pub const ANIM_PACK: &str = include_str!(concat!(env!("OUT_DIR"), "/animations.pack"));

pub fn sources() -> Vec<AnimSource> {
    let mut out = vec![];
    let mut path: Option<String> = None;
    let mut text = String::new();
    for line in ANIM_PACK.split_inclusive('\n') {
        if let Some(p) = line.strip_prefix("### ") {
            if let Some(pp) = path.take() {
                out.push(AnimSource { path: pp, text: std::mem::take(&mut text) });
            }
            path = Some(p.trim_end().to_string());
        } else {
            text.push_str(line);
        }
    }
    if let Some(pp) = path {
        out.push(AnimSource { path: pp, text });
    }
    // GetFiles(…, "anim"): nur Dateien mit Endung .anim
    out.retain(|s| s.path.ends_with(".anim"));
    out
}

/// geladene Bewegungssammlung (einmal je Programmlauf, wie GetContext().anims)
pub fn anims() -> Arc<AnimCollection> {
    static C: OnceLock<Arc<AnimCollection>> = OnceLock::new();
    C.get_or_init(|| Arc::new(AnimCollection::load(&sources()))).clone()
}
