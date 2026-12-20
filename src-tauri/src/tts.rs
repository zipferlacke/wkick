// Kommentator-Stimme über Piper (lokale neuronale Sprachausgabe, https://github.com/OHF-Voice/piper1-gpl).
//
// Die System-Sprachausgabe (Web Speech) läuft unter Linux im Webview-Prozess und stockt, sobald das
// Spiel die CPU auslastet. Piper läuft hier als eigener Prozess: Text rein, WAV raus; abgespielt wird
// im Spiel über WebAudio (eigener Audio-Thread, ruckelt nicht).
//
// Einrichtung: in der App (Einstellungen → Kommentator → „Natürliche Stimmen einrichten“, siehe
// tts_install) oder scripts/tts/install_piper.sh. Beides legt ein Python-venv mit piper-tts an und lädt
// deutsche Stimmen von Hugging Face (rhasspy/piper-voices).
// Gesucht wird:
//   Programm: $WKICK_PIPER, ~/.local/share/wkick/piper-venv/bin/piper, ~/.local/bin/piper
//             (nicht „piper“ im PATH: unter Fedora ist das das Programm für Gaming-Mäuse)
//   Stimmen:  $WKICK_PIPER_VOICE (.onnx), sonst ~/.local/share/wkick/stimmen/*.onnx
//
// Es können mehrere Stimmen gleichzeitig laufen (zwei Kommentatoren) – je Stimme ein Prozess.
//
// Der Prozess bleibt offen (Modell nur einmal laden): eine Zeile Text auf stdin → Piper schreibt eine
// WAV-Datei ins Ausgabeverzeichnis und meldet „Wrote <Pfad>“ auf stderr.

use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::collections::HashMap;
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError};
use std::sync::{LazyLock, Mutex};
use std::time::Duration;

pub struct Piper {
    child: Child,
    stdin: ChildStdin,
    wrote: Receiver<PathBuf>,
}

impl Drop for Piper {
    fn drop(&mut self) {
        let _ = self.child.kill();
    }
}

#[derive(Default)]
pub struct TtsState(pub Mutex<HashMap<String, Piper>>);

fn data_dir() -> PathBuf {
    let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
    std::env::var_os("XDG_DATA_HOME").map(PathBuf::from).unwrap_or_else(|| home.join(".local/share")).join("wkick")
}

fn venv_bin(name: &str) -> PathBuf {
    if cfg!(windows) {
        data_dir().join("piper-venv").join("Scripts").join(format!("{name}.exe"))
    } else {
        data_dir().join("piper-venv").join("bin").join(name)
    }
}

pub fn find_program() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("WKICK_PIPER").map(PathBuf::from) {
        return p.is_file().then_some(p);
    }
    let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
    [venv_bin("piper"), home.join(".local/bin/piper")].into_iter().find(|p| p.is_file())
}

/// alle eingerichteten Stimmen (Dateiname ohne .onnx → Pfad)
pub fn find_voices() -> Vec<PathBuf> {
    if let Some(p) = std::env::var_os("WKICK_PIPER_VOICE").map(PathBuf::from) {
        return if p.is_file() { vec![p] } else { vec![] };
    }
    let mut all: Vec<PathBuf> = std::fs::read_dir(data_dir().join("stimmen"))
        .map(|rd| {
            rd.filter_map(|e| e.ok().map(|e| e.path()))
                .filter(|p| p.extension().is_some_and(|x| x == "onnx") && p.with_extension("onnx.json").is_file())
                .collect()
        })
        .unwrap_or_default();
    all.sort();
    all
}

pub fn find_voice() -> Option<PathBuf> {
    let all = find_voices();
    let pref = all.iter().position(|p| p.to_string_lossy().contains("thorsten"));
    pref.map(|i| all[i].clone()).or_else(|| all.first().cloned())
}

/// Name der Stimme für die Anzeige (Dateiname ohne .onnx)
pub fn voice_name(p: &Path) -> String {
    p.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default()
}

/// „Wrote /pfad/123.wav“ aus einer Piper-Logzeile
pub fn parse_wrote(line: &str) -> Option<PathBuf> {
    let i = line.find("Wrote ")?;
    let p = line[i + 6..].trim();
    (!p.is_empty()).then(|| PathBuf::from(p))
}

impl Piper {
    pub fn start(program: &Path, voice: &Path, out_dir: &Path, length_scale: f32) -> Result<Piper, String> {
        std::fs::create_dir_all(out_dir).map_err(|e| e.to_string())?;
        let mut child = Command::new(program)
            .arg("-m")
            .arg(voice)
            .arg("--output-dir")
            .arg(out_dir)
            .arg("--length-scale")
            .arg(format!("{length_scale:.2}"))
            .arg("--sentence-silence")
            .arg("0.1")
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("Piper startet nicht ({}): {e}", program.display()))?;
        let stdin = child.stdin.take().ok_or("kein stdin")?;
        let stderr = child.stderr.take().ok_or("kein stderr")?;
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            for line in BufReader::new(stderr).lines() {
                let Ok(line) = line else { break };
                if let Some(p) = parse_wrote(&line) {
                    if tx.send(p).is_err() {
                        break;
                    }
                }
            }
        });
        Ok(Piper { child, stdin, wrote: rx })
    }

    /// Text sprechen → WAV-Bytes (die Datei wird danach gelöscht)
    pub fn say(&mut self, text: &str, timeout: Duration) -> Result<Vec<u8>, String> {
        if let Ok(Some(st)) = self.child.try_wait() {
            return Err(format!("Piper ist beendet ({st})"));
        }
        // alte, nicht abgeholte Meldungen verwerfen
        while let Ok(p) = self.wrote.try_recv() {
            let _ = std::fs::remove_file(p);
        }
        let line = text.replace(['\n', '\r'], " ");
        writeln!(self.stdin, "{}", line.trim()).map_err(|e| e.to_string())?;
        self.stdin.flush().map_err(|e| e.to_string())?;
        match self.wrote.recv_timeout(timeout) {
            Ok(p) => {
                let bytes = std::fs::read(&p).map_err(|e| e.to_string());
                let _ = std::fs::remove_file(&p);
                bytes
            }
            Err(RecvTimeoutError::Timeout) => Err("Piper antwortet nicht".into()),
            Err(RecvTimeoutError::Disconnected) => Err("Piper ist beendet".into()),
        }
    }
}

#[derive(serde::Serialize)]
pub struct TtsInfo {
    pub available: bool,
    /// Standardstimme
    pub voice: String,
    /// alle eingerichteten Stimmen
    pub voices: Vec<String>,
    pub hint: String,
    /// Einrichtung kann die App selbst (Desktop)
    pub can_install: bool,
}

pub fn info() -> TtsInfo {
    let voices: Vec<String> = find_voices().iter().map(|v| voice_name(v)).collect();
    let can_install = true;
    match (find_program(), find_voice()) {
        (Some(_), Some(v)) => TtsInfo { available: true, voice: voice_name(&v), voices, hint: String::new(), can_install },
        (None, _) => TtsInfo { available: false, voice: String::new(), voices, hint: "Natürliche Stimmen sind noch nicht eingerichtet".into(), can_install },
        (_, None) => TtsInfo { available: false, voice: String::new(), voices, hint: "Keine Stimme geladen".into(), can_install },
    }
}

#[tauri::command]
pub fn tts_info() -> TtsInfo {
    info()
}

/// Text → WAV (rohe Bytes, im Spiel ein ArrayBuffer). `voice`: Name der Stimme (sonst Standard)
#[tauri::command]
pub fn tts_say(state: tauri::State<'_, TtsState>, text: String, voice: Option<String>) -> Result<tauri::ipc::Response, String> {
    let all = find_voices();
    let path = voice
        .as_deref()
        .and_then(|n| all.iter().find(|p| voice_name(p) == n).cloned())
        .or_else(find_voice)
        .ok_or("keine Piper-Stimme gefunden")?;
    let key = voice_name(&path);
    let mut g = state.0.lock().map_err(|_| "gesperrt")?;
    if !g.contains_key(&key) {
        let prog = find_program().ok_or("Piper nicht gefunden")?;
        let out = std::env::temp_dir().join(format!("wkick-tts-{}-{key}", std::process::id()));
        g.insert(key.clone(), Piper::start(&prog, &path, &out, 0.92)?);
    }
    let res = g.get_mut(&key).unwrap().say(&text, Duration::from_secs(10));
    if res.is_err() {
        // beim nächsten Mal neu starten
        g.remove(&key);
    }
    res.map(tauri::ipc::Response::new)
}

// ------------------------------------------------------------------ Einrichtung in der App

#[derive(Clone, Default, serde::Serialize)]
pub struct InstallStatus {
    pub running: bool,
    pub done: bool,
    pub step: String,
    /// 0..1 über alle Schritte
    pub progress: f32,
    pub error: String,
}

static INSTALL: LazyLock<Mutex<InstallStatus>> = LazyLock::new(Default::default);

fn set_status(f: impl FnOnce(&mut InstallStatus)) {
    if let Ok(mut s) = INSTALL.lock() {
        f(&mut s);
    }
}

/// Hugging-Face-Pfad einer Stimme („de_DE-thorsten-high“ → de/de_DE/thorsten/high/…)
pub fn voice_url(name: &str) -> Option<String> {
    let mut it = name.splitn(2, '-');
    let lang = it.next()?;
    let rest = it.next()?;
    let (speaker, quality) = rest.rsplit_once('-')?;
    let family = lang.split('_').next()?;
    if !["x_low", "low", "medium", "high"].contains(&quality) || speaker.is_empty() || !name.chars().all(|c| c.is_ascii_alphanumeric() || "_-".contains(c)) {
        return None;
    }
    Some(format!("https://huggingface.co/rhasspy/piper-voices/resolve/main/{family}/{lang}/{speaker}/{quality}/{name}.onnx"))
}

fn run(cmd: &mut Command, what: &str) -> Result<(), String> {
    let out = cmd.output().map_err(|e| format!("{what}: {e}"))?;
    if out.status.success() {
        Ok(())
    } else {
        let err = String::from_utf8_lossy(&out.stderr);
        let tail: String = err.lines().rev().take(6).collect::<Vec<_>>().into_iter().rev().collect::<Vec<_>>().join("\n");
        Err(format!("{what} fehlgeschlagen: {tail}"))
    }
}

/// Download mit Fortschritt über das Python des venv (kein zusätzliches Programm nötig)
const DOWNLOAD_PY: &str = r#"
import sys, urllib.request, os
url, dst = sys.argv[1], sys.argv[2]
tmp = dst + '.part'
with urllib.request.urlopen(url, timeout=60) as r, open(tmp, 'wb') as f:
    total = int(r.headers.get('Content-Length') or 0); n = 0
    while True:
        b = r.read(1 << 16)
        if not b: break
        f.write(b); n += len(b)
        print(n, total, flush=True)
os.replace(tmp, dst)
"#;

fn download(py: &Path, url: &str, dst: &Path, p0: f32, p1: f32, label: &str) -> Result<(), String> {
    if dst.is_file() {
        return Ok(());
    }
    let mut child = Command::new(py)
        .arg("-c")
        .arg(DOWNLOAD_PY)
        .arg(url)
        .arg(dst)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| e.to_string())?;
    if let Some(out) = child.stdout.take() {
        for line in BufReader::new(out).lines().map_while(Result::ok) {
            let mut it = line.split_whitespace().filter_map(|x| x.parse::<f64>().ok());
            if let (Some(n), Some(t)) = (it.next(), it.next()) {
                let f = if t > 0.0 { (n / t) as f32 } else { 0.0 };
                set_status(|s| {
                    s.progress = p0 + (p1 - p0) * f;
                    s.step = format!("{label} ({:.0} MB)", n / 1e6);
                });
            }
        }
    }
    let st = child.wait().map_err(|e| e.to_string())?;
    if !st.success() {
        let mut e = String::new();
        if let Some(mut er) = child.stderr.take() {
            use std::io::Read;
            let _ = er.read_to_string(&mut e);
        }
        return Err(format!("Download {label} fehlgeschlagen: {}", e.lines().last().unwrap_or("")));
    }
    Ok(())
}

fn install(voices: Vec<String>) -> Result<(), String> {
    let base = data_dir();
    std::fs::create_dir_all(base.join("stimmen")).map_err(|e| e.to_string())?;
    let py = venv_bin(if cfg!(windows) { "python" } else { "python3" });
    if find_program().is_none() || !py.is_file() {
        set_status(|s| {
            s.step = "Python-Umgebung anlegen".into();
            s.progress = 0.02;
        });
        let sys_py = ["python3", "python"]
            .into_iter()
            .find(|p| Command::new(p).arg("--version").output().map(|o| o.status.success()).unwrap_or(false))
            .ok_or("Python 3 fehlt – bitte installieren (Fedora: sudo dnf install python3)")?;
        run(Command::new(sys_py).args(["-m", "venv"]).arg(base.join("piper-venv")), "Python-venv anlegen")?;
        set_status(|s| {
            s.step = "Piper installieren (pip, einmalig ~60 MB)".into();
            s.progress = 0.08;
        });
        let pip = venv_bin("pip");
        run(Command::new(&pip).args(["install", "--disable-pip-version-check", "--upgrade", "pip"]), "pip aktualisieren")?;
        run(Command::new(&pip).args(["install", "--disable-pip-version-check", "piper-tts"]), "piper-tts installieren")?;
    }
    let n = voices.len().max(1) as f32;
    for (i, v) in voices.iter().enumerate() {
        let url = voice_url(v).ok_or(format!("unbekannte Stimme {v}"))?;
        let p0 = 0.25 + 0.7 * i as f32 / n;
        let p1 = 0.25 + 0.7 * (i + 1) as f32 / n;
        let dir = base.join("stimmen");
        download(&py, &format!("{url}.json"), &dir.join(format!("{v}.onnx.json")), p0, p0, &format!("Stimme {v}"))?;
        download(&py, &url, &dir.join(format!("{v}.onnx")), p0, p1, &format!("Stimme {v}"))?;
    }
    set_status(|s| {
        s.step = "Probe sprechen".into();
        s.progress = 0.97;
    });
    let prog = find_program().ok_or("Piper wurde nicht installiert")?;
    let voice = find_voice().ok_or("keine Stimme")?;
    let mut p = Piper::start(&prog, &voice, &std::env::temp_dir().join("wkick-tts-probe"), 1.0)?;
    p.say("Test", Duration::from_secs(60)).map(|_| ())
}

/// Piper + Stimmen im Hintergrund einrichten (Fortschritt: tts_install_status)
#[tauri::command]
pub fn tts_install(voices: Vec<String>) -> Result<(), String> {
    {
        let mut s = INSTALL.lock().map_err(|_| "gesperrt")?;
        if s.running {
            return Ok(());
        }
        *s = InstallStatus { running: true, step: "Start".into(), ..Default::default() };
    }
    std::thread::spawn(move || {
        let r = install(voices);
        set_status(|s| {
            s.running = false;
            match r {
                Ok(()) => {
                    s.done = true;
                    s.progress = 1.0;
                    s.step = "Fertig".into();
                }
                Err(e) => s.error = e,
            }
        });
    });
    Ok(())
}

#[tauri::command]
pub fn tts_install_status() -> InstallStatus {
    INSTALL.lock().map(|s| s.clone()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn urls() {
        assert_eq!(voice_url("de_DE-thorsten-high").unwrap(), "https://huggingface.co/rhasspy/piper-voices/resolve/main/de/de_DE/thorsten/high/de_DE-thorsten-high.onnx");
        assert_eq!(voice_url("de_DE-eva_k-x_low").unwrap(), "https://huggingface.co/rhasspy/piper-voices/resolve/main/de/de_DE/eva_k/x_low/de_DE-eva_k-x_low.onnx");
        assert!(voice_url("../x").is_none());
        assert!(voice_url("de_DE-kerstin-ultra").is_none());
    }

    #[test]
    fn wrote_line() {
        assert_eq!(parse_wrote("INFO:piper_tts.__main__:Wrote /tmp/x/123.wav"), Some(PathBuf::from("/tmp/x/123.wav")));
        assert_eq!(parse_wrote("DEBUG: something"), None);
    }

    /// Ersatz-Piper (Shell-Skript mit demselben Verhalten): Zeile rein → Datei + „Wrote …“ auf stderr
    #[test]
    fn persistent_process() {
        let dir = std::env::temp_dir().join(format!("wkick-tts-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let fake = dir.join("piper");
        std::fs::write(
            &fake,
            "#!/bin/sh\nwhile [ $# -gt 0 ]; do [ \"$1\" = --output-dir ] && OUT=$2; shift; done\nn=0\nwhile IFS= read -r line; do n=$((n+1)); printf 'RIFF%s' \"$line\" > \"$OUT/$n.wav\"; echo \"INFO:piper_tts.__main__:Wrote $OUT/$n.wav\" >&2; done\n",
        )
        .unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        let voice = dir.join("de_DE-test.onnx");
        std::fs::write(&voice, b"x").unwrap();
        let mut p = Piper::start(&fake, &voice, &dir.join("out"), 1.0).unwrap();
        let a = p.say("Tor für Bayern!", Duration::from_secs(5)).unwrap();
        let b = p.say("zweiter\nSatz", Duration::from_secs(5)).unwrap();
        assert_eq!(a, "RIFFTor für Bayern!".as_bytes());
        assert_eq!(b, b"RIFFzweiter Satz");
        assert!(std::fs::read_dir(dir.join("out")).unwrap().next().is_none(), "Dateien aufgeräumt");
        drop(p);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
