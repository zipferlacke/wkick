// Test-Protokoll der Desktop-App: das Spiel schickt die Zeilen, hier werden sie an eine Datei je
// Sitzung angehängt (~/.local/share/wkick/protokolle/sitzung-….jsonl).
use std::io::Write;
use std::path::PathBuf;

fn dir() -> PathBuf {
    let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
    std::env::var_os("XDG_DATA_HOME").map(PathBuf::from).unwrap_or_else(|| home.join(".local/share")).join("wkick").join("protokolle")
}

/// nur einfache Dateinamen (keine Pfade)
fn clean(name: &str) -> Option<String> {
    let ok = !name.is_empty() && name.len() < 80 && name.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c)) && !name.starts_with('.');
    ok.then(|| name.to_string())
}

/// Zeilen anhängen, gibt den vollständigen Pfad zurück
#[tauri::command]
pub fn diag_write(name: String, text: String) -> Result<String, String> {
    let name = clean(&name).ok_or("ungültiger Dateiname")?;
    let d = dir();
    std::fs::create_dir_all(&d).map_err(|e| e.to_string())?;
    let p = d.join(name);
    let mut f = std::fs::OpenOptions::new().create(true).append(true).open(&p).map_err(|e| e.to_string())?;
    f.write_all(text.as_bytes()).map_err(|e| e.to_string())?;
    if !text.ends_with('\n') {
        f.write_all(b"\n").map_err(|e| e.to_string())?;
    }
    Ok(p.display().to_string())
}

#[cfg(test)]
mod tests {
    #[test]
    fn names() {
        assert!(super::clean("sitzung-2026-12-20_10-00.jsonl").is_some());
        assert!(super::clean("../x").is_none());
        assert!(super::clean(".hidden").is_none());
    }
}
