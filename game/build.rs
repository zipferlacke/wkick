//! Packt alle Bewegungsdateien (GF + eigene, Format .anim) in eine Datei, die das Spiel einbindet
//! (wie scripts/assets/pack_anims.py).
use std::{env, fs, path::Path};

fn walk(dir: &Path, prefix: &str, out: &mut Vec<(String, String)>) {
    let Ok(rd) = fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        let name = e.file_name().to_string_lossy().to_string();
        if p.is_dir() {
            walk(&p, &format!("{prefix}/{name}"), out);
        } else if name.ends_with(".anim") || name.ends_with(".anim.util") {
            let bytes = fs::read(&p).unwrap();
            out.push((format!("{prefix}/{name}"), String::from_utf8_lossy(&bytes).to_string()));
        }
    }
}

fn main() {
    println!("cargo:rerun-if-changed=data/gf/animations");
    println!("cargo:rerun-if-changed=data/wkick/animations");
    let mut v = vec![];
    walk(Path::new("data/gf/animations"), "media/animations", &mut v);
    walk(Path::new("data/wkick/animations"), "media/animations/wkick", &mut v);
    v.sort();
    let mut s = String::new();
    for (p, t) in v {
        s.push_str("### ");
        s.push_str(&p);
        s.push('\n');
        s.push_str(&t);
        if !t.ends_with('\n') {
            s.push('\n');
        }
    }
    let out = Path::new(&env::var("OUT_DIR").unwrap()).join("animations.pack");
    fs::write(out, s).unwrap();
}
