//! Trikot-Textur für die MakeHuman-Figur: Farben, Muster, Rückennummer und Name.
//!
//! `data/players/kitmap.png` (von scripts/assets/build_textures.py erzeugt) sagt für jeden Bildpunkt
//! der Körper-UVs, welche Trikot-Zone er ist und wo er am Körper liegt:
//!   R = Zone × 30 (1 Rumpf, 2 Kragen, 3 Ärmel lang, 8 Ärmel kurz, 5 Hose, 6 Stutzen, 7 Schuh)
//!   G = Winkel um den Körper (128 = vorn Mitte, 0/255 = hinten Mitte), B = Höhe in der Zone (0 unten)
//! Daraus wird je Spieler ein Bild gerechnet (Muster über Winkel/Höhe, Nummer und Name auf dem
//! Rücken über eine einfache Strich-Schrift).
use bevy::prelude::*;
use std::sync::OnceLock;

const KITMAP: &[u8] = include_bytes!("../../data/players/kitmap.png");

#[derive(Clone, Debug)]
pub struct KitSpec {
    pub shirt: Color,
    pub sleeves: Color,
    pub shorts: Color,
    pub socks: Color,
    pub pattern: String,
    pub other: Color,
}

struct Map {
    w: u32,
    h: u32,
    px: Vec<[u8; 3]>,
}

fn map() -> &'static Map {
    static M: OnceLock<Map> = OnceLock::new();
    M.get_or_init(|| {
        let img = Image::from_buffer(
            KITMAP,
            bevy::image::ImageType::Extension("png"),
            bevy::image::CompressedImageFormats::NONE,
            false,
            bevy::image::ImageSampler::Default,
            bevy::asset::RenderAssetUsages::default(),
        )
        .expect("kitmap.png");
        let (w, h) = (img.width(), img.height());
        let d = img.data.as_deref().unwrap_or(&[]);
        let ch = (d.len() / (w * h) as usize).max(1);
        let px = (0..(w * h) as usize).map(|i| [d[i * ch], d[i * ch + 1], d[i * ch + 2]]).collect();
        Map { w, h, px }
    })
}

fn to8(c: Color) -> [f32; 3] {
    let c = c.to_srgba();
    [c.red, c.green, c.blue]
}

fn lum(c: [f32; 3]) -> f32 {
    0.299 * c[0] + 0.587 * c[1] + 0.114 * c[2]
}

/// Strich-Schrift: Linienzüge im Kästchen 0..1 (x rechts, y oben)
fn glyph(c: char) -> &'static [&'static [(f32, f32)]] {
    match c {
        '0' => &[&[(0.5, 1.0), (0.1, 0.8), (0.1, 0.2), (0.5, 0.0), (0.9, 0.2), (0.9, 0.8), (0.5, 1.0)]],
        '1' => &[&[(0.25, 0.75), (0.6, 1.0), (0.6, 0.0)], &[(0.3, 0.0), (0.9, 0.0)]],
        '2' => &[&[(0.12, 0.78), (0.35, 1.0), (0.7, 1.0), (0.9, 0.78), (0.88, 0.58), (0.1, 0.0), (0.92, 0.0)]],
        '3' => &[&[(0.1, 0.88), (0.35, 1.0), (0.75, 1.0), (0.9, 0.8), (0.8, 0.6), (0.45, 0.52)], &[(0.45, 0.52), (0.85, 0.42), (0.92, 0.2), (0.7, 0.0), (0.3, 0.0), (0.08, 0.12)]],
        '4' => &[&[(0.72, 0.0), (0.72, 1.0), (0.08, 0.32), (0.95, 0.32)]],
        '5' => &[&[(0.88, 1.0), (0.15, 1.0), (0.12, 0.55), (0.6, 0.6), (0.9, 0.38), (0.85, 0.12), (0.6, 0.0), (0.12, 0.08)]],
        '6' => &[&[(0.82, 0.95), (0.45, 1.0), (0.12, 0.65), (0.1, 0.25), (0.35, 0.0), (0.72, 0.02), (0.9, 0.28), (0.75, 0.52), (0.4, 0.55), (0.12, 0.38)]],
        '7' => &[&[(0.08, 1.0), (0.92, 1.0), (0.4, 0.0)]],
        '8' => &[&[(0.5, 0.54), (0.18, 0.7), (0.25, 0.95), (0.5, 1.0), (0.75, 0.95), (0.82, 0.7), (0.5, 0.54), (0.12, 0.33), (0.18, 0.06), (0.5, 0.0), (0.82, 0.06), (0.88, 0.33), (0.5, 0.54)]],
        '9' => &[&[(0.88, 0.62), (0.6, 0.45), (0.25, 0.48), (0.1, 0.72), (0.28, 0.98), (0.65, 1.0), (0.9, 0.75), (0.88, 0.3), (0.55, 0.0), (0.18, 0.05)]],
        'A' => &[&[(0.05, 0.0), (0.5, 1.0), (0.95, 0.0)], &[(0.22, 0.38), (0.78, 0.38)]],
        'B' => &[&[(0.12, 0.0), (0.12, 1.0), (0.7, 1.0), (0.85, 0.85), (0.85, 0.65), (0.7, 0.52), (0.12, 0.52)], &[(0.7, 0.52), (0.9, 0.38), (0.9, 0.14), (0.72, 0.0), (0.12, 0.0)]],
        'C' => &[&[(0.9, 0.85), (0.65, 1.0), (0.35, 1.0), (0.1, 0.75), (0.1, 0.25), (0.35, 0.0), (0.65, 0.0), (0.9, 0.15)]],
        'D' => &[&[(0.12, 0.0), (0.12, 1.0), (0.6, 1.0), (0.9, 0.7), (0.9, 0.3), (0.6, 0.0), (0.12, 0.0)]],
        'E' => &[&[(0.88, 1.0), (0.12, 1.0), (0.12, 0.0), (0.88, 0.0)], &[(0.12, 0.52), (0.72, 0.52)]],
        'F' => &[&[(0.88, 1.0), (0.12, 1.0), (0.12, 0.0)], &[(0.12, 0.52), (0.72, 0.52)]],
        'G' => &[&[(0.9, 0.85), (0.65, 1.0), (0.35, 1.0), (0.1, 0.75), (0.1, 0.25), (0.35, 0.0), (0.7, 0.0), (0.9, 0.2), (0.9, 0.45), (0.55, 0.45)]],
        'H' => &[&[(0.12, 0.0), (0.12, 1.0)], &[(0.88, 0.0), (0.88, 1.0)], &[(0.12, 0.52), (0.88, 0.52)]],
        'I' => &[&[(0.5, 0.0), (0.5, 1.0)], &[(0.25, 1.0), (0.75, 1.0)], &[(0.25, 0.0), (0.75, 0.0)]],
        'J' => &[&[(0.85, 1.0), (0.85, 0.25), (0.62, 0.0), (0.35, 0.0), (0.12, 0.22)]],
        'K' => &[&[(0.12, 0.0), (0.12, 1.0)], &[(0.9, 1.0), (0.12, 0.42)], &[(0.38, 0.6), (0.92, 0.0)]],
        'L' => &[&[(0.12, 1.0), (0.12, 0.0), (0.88, 0.0)]],
        'M' => &[&[(0.08, 0.0), (0.08, 1.0), (0.5, 0.35), (0.92, 1.0), (0.92, 0.0)]],
        'N' => &[&[(0.12, 0.0), (0.12, 1.0), (0.88, 0.0), (0.88, 1.0)]],
        'O' => &[&[(0.5, 1.0), (0.12, 0.8), (0.08, 0.5), (0.12, 0.2), (0.5, 0.0), (0.88, 0.2), (0.92, 0.5), (0.88, 0.8), (0.5, 1.0)]],
        'P' => &[&[(0.12, 0.0), (0.12, 1.0), (0.7, 1.0), (0.88, 0.85), (0.88, 0.62), (0.7, 0.48), (0.12, 0.48)]],
        'Q' => &[&[(0.5, 1.0), (0.12, 0.8), (0.08, 0.5), (0.12, 0.2), (0.5, 0.0), (0.88, 0.2), (0.92, 0.5), (0.88, 0.8), (0.5, 1.0)], &[(0.6, 0.25), (0.95, -0.05)]],
        'R' => &[&[(0.12, 0.0), (0.12, 1.0), (0.7, 1.0), (0.88, 0.85), (0.88, 0.62), (0.7, 0.48), (0.12, 0.48)], &[(0.55, 0.48), (0.92, 0.0)]],
        'S' => &[&[(0.88, 0.85), (0.65, 1.0), (0.3, 1.0), (0.12, 0.82), (0.18, 0.6), (0.82, 0.42), (0.9, 0.2), (0.7, 0.0), (0.3, 0.0), (0.1, 0.15)]],
        'T' => &[&[(0.05, 1.0), (0.95, 1.0)], &[(0.5, 1.0), (0.5, 0.0)]],
        'U' => &[&[(0.12, 1.0), (0.12, 0.25), (0.35, 0.0), (0.65, 0.0), (0.88, 0.25), (0.88, 1.0)]],
        'V' => &[&[(0.05, 1.0), (0.5, 0.0), (0.95, 1.0)]],
        'W' => &[&[(0.02, 1.0), (0.25, 0.0), (0.5, 0.65), (0.75, 0.0), (0.98, 1.0)]],
        'X' => &[&[(0.1, 0.0), (0.9, 1.0)], &[(0.1, 1.0), (0.9, 0.0)]],
        'Y' => &[&[(0.08, 1.0), (0.5, 0.5), (0.92, 1.0)], &[(0.5, 0.5), (0.5, 0.0)]],
        'Z' => &[&[(0.1, 1.0), (0.9, 1.0), (0.1, 0.0), (0.9, 0.0)]],
        '-' => &[&[(0.2, 0.5), (0.8, 0.5)]],
        '.' => &[&[(0.45, 0.02), (0.55, 0.02)]],
        '\'' => &[&[(0.5, 1.0), (0.45, 0.75)]],
        _ => &[],
    }
}

/// Name für den Trikotrücken: Nachname, Großbuchstaben, ohne Akzente (Ä → AE)
pub fn shirt_name(full: &str) -> String {
    let last = full.split_whitespace().last().unwrap_or("");
    let mut s = String::new();
    for c in last.chars() {
        let up: String = match c {
            'ä' | 'Ä' => "AE".into(),
            'ö' | 'Ö' => "OE".into(),
            'ü' | 'Ü' => "UE".into(),
            'ß' => "SS".into(),
            'á' | 'à' | 'â' | 'ã' | 'å' | 'Á' | 'À' | 'Â' | 'Ã' | 'Å' => "A".into(),
            'é' | 'è' | 'ê' | 'ë' | 'É' | 'È' | 'Ê' | 'Ë' => "E".into(),
            'í' | 'ì' | 'î' | 'ï' | 'Í' | 'Ì' | 'Î' | 'Ï' => "I".into(),
            'ó' | 'ò' | 'ô' | 'õ' | 'ø' | 'Ó' | 'Ò' | 'Ô' | 'Õ' | 'Ø' => "O".into(),
            'ú' | 'ù' | 'û' | 'Ú' | 'Ù' | 'Û' => "U".into(),
            'ñ' | 'Ñ' => "N".into(),
            'ç' | 'Ç' | 'ć' | 'č' | 'Č' => "C".into(),
            'š' | 'Š' | 'ś' => "S".into(),
            'ž' | 'Ž' | 'ź' | 'ż' => "Z".into(),
            'ł' | 'Ł' => "L".into(),
            _ => c.to_uppercase().collect(),
        };
        s.push_str(&up);
    }
    s.chars().filter(|c| c.is_ascii_uppercase() || "-.'".contains(*c)).take(12).collect()
}

fn seg_dist(p: (f32, f32), a: (f32, f32), b: (f32, f32)) -> f32 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let l2 = dx * dx + dy * dy;
    let t = if l2 > 0.0 { (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / l2).clamp(0.0, 1.0) } else { 0.0 };
    let (qx, qy) = (a.0 + t * dx - p.0, a.1 + t * dy - p.1);
    (qx * qx + qy * qy).sqrt()
}

/// Abdeckung 0..1 eines Texts an Stelle (x, y) [m]: Zeile zentriert bei x=0, Unterkante y0, Höhe h
fn text_cover(text: &str, x: f32, y: f32, y0: f32, h: f32, stroke: f32, aspect: f32) -> f32 {
    let n = text.chars().count();
    if n == 0 || y < y0 - stroke || y > y0 + h + stroke {
        return 0.0;
    }
    let cw = h * aspect;
    let gap = cw * 0.18;
    let total = n as f32 * cw + (n as f32 - 1.0) * gap;
    let left = -total / 2.0;
    let k = ((x - left) / (cw + gap)).floor();
    let mut best = f32::MAX;
    for kk in [k - 1.0, k, k + 1.0] {
        if kk < 0.0 || kk >= n as f32 {
            continue;
        }
        let c = text.chars().nth(kk as usize).unwrap();
        let gx = left + kk * (cw + gap);
        let p = ((x - gx) / cw, (y - y0) / h);
        for line in glyph(c) {
            for w in line.windows(2) {
                // Abstand im Metermaß (x-Achse gestaucht)
                let a = (w[0].0 * cw, w[0].1 * h);
                let b = (w[1].0 * cw, w[1].1 * h);
                best = best.min(seg_dist((p.0 * cw, p.1 * h), a, b));
            }
        }
    }
    // weiche Kante (1 mm)
    ((stroke - best) / 0.0015 + 0.5).clamp(0.0, 1.0)
}

/// Trikot, Hose und Stutzen eines Spielers als ein Bild (UVs der MakeHuman-Figur)
pub fn mh_kit_image(spec: &KitSpec, number: Option<u8>, name: Option<&str>) -> Image {
    let m = map();
    let (cs, csl, csh, cso, co) = (to8(spec.shirt), to8(spec.sleeves), to8(spec.shorts), to8(spec.socks), to8(spec.other));
    // Nummernfarbe: Kontrast zum Trikot
    let num_c = if lum(cs) > 0.55 { [0.06, 0.06, 0.08] } else { [0.97, 0.97, 0.95] };
    let short_num_c = if lum(csh) > 0.55 { [0.06, 0.06, 0.08] } else { [0.97, 0.97, 0.95] };
    let num = number.filter(|n| *n > 0).map(|n| n.to_string()).unwrap_or_default();
    let nm = name.map(shirt_name).unwrap_or_default();
    let dark = |c: [f32; 3], k: f32| [c[0] * k, c[1] * k, c[2] * k];
    let mut d = Vec::with_capacity((m.w * m.h * 4) as usize);
    let tau = std::f32::consts::TAU;
    for i in 0..(m.w * m.h) as usize {
        let [r, g, b] = m.px[i];
        let zone = (r as f32 / 30.0).round() as u8;
        let ang = (g as f32 / 255.0 - 0.5) * tau; // 0 vorn, ±π hinten
        let hgt = b as f32 / 255.0;
        let mut c = match zone {
            1 | 2 => {
                let alt = match spec.pattern.as_str() {
                    "stripes" => ((ang / tau * 18.0 + 100.0).floor() as i32) % 2 == 1,
                    "hoops" => ((hgt * 7.0).floor() as i32) % 2 == 1,
                    "half" => ang > 0.0,
                    _ => false,
                };
                let base = if alt { co } else { cs };
                if zone == 2 { dark(base, 0.72) } else { base }
            }
            3 | 8 => {
                csl
            }
            5 => {
                // seitlicher Streifen in Trikotfarbe
                if (ang.abs() - std::f32::consts::FRAC_PI_2).abs() < 0.07 && hgt > 0.25 { if lum(cs) > 0.0 && (lum(cs) - lum(csh)).abs() > 0.12 { cs } else { dark(csh, 0.75) } } else { csh }
            }
            6 => {
                if hgt > 0.9 { dark(cso, 0.8) } else { cso }
            }
            _ => [0.8, 0.8, 0.8],
        };
        // Rückennummer und Name
        if zone == 1 && (!num.is_empty() || !nm.is_empty()) {
            let back = {
                let mut a = ang - std::f32::consts::PI;
                if a < -std::f32::consts::PI {
                    a += tau;
                }
                a
            };
            if back.abs() < 1.1 {
                let x = back * 0.155; // von hinten gesehen: links → rechts
                let y = hgt * 0.47;
                let cov = text_cover(&num, x, y, 0.13, 0.2, 0.017, 0.55).max(text_cover(&nm, x, y, 0.365, 0.04, 0.0042, 0.62));
                if cov > 0.0 {
                    c = [c[0] + (num_c[0] - c[0]) * cov, c[1] + (num_c[1] - c[1]) * cov, c[2] + (num_c[2] - c[2]) * cov];
                }
            }
            // kleine Nummer vorn auf der Brust (rechts vom Spieler aus gesehen links)
            if ang < -0.15 && ang > -0.75 && !num.is_empty() {
                let x = (ang + 0.45) * 0.15;
                let cov = text_cover(&num, x, hgt * 0.47, 0.30, 0.055, 0.0055, 0.55);
                if cov > 0.0 {
                    c = [c[0] + (num_c[0] - c[0]) * cov, c[1] + (num_c[1] - c[1]) * cov, c[2] + (num_c[2] - c[2]) * cov];
                }
            }
        }
        if zone == 5 && !num.is_empty() && ang > 0.2 && ang < 0.9 {
            let x = (ang - 0.55) * 0.12;
            let cov = text_cover(&num, x, hgt * 0.25, 0.10, 0.065, 0.0065, 0.55);
            if cov > 0.0 {
                c = [c[0] + (short_num_c[0] - c[0]) * cov, c[1] + (short_num_c[1] - c[1]) * cov, c[2] + (short_num_c[2] - c[2]) * cov];
            }
        }
        d.extend_from_slice(&[(c[0] * 255.0) as u8, (c[1] * 255.0) as u8, (c[2] * 255.0) as u8, 255]);
    }
    super::assets::rgba_image(m.w, m.h, d, false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names() {
        assert_eq!(shirt_name("Thomas Müller"), "MUELLER");
        assert_eq!(shirt_name("Kylian Mbappé"), "MBAPPE");
        assert_eq!(shirt_name("Robert Lewandowski"), "LEWANDOWSKI");
    }
}
