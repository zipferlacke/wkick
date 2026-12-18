// Kommentator-Stimme über Piper (lokale neuronale Sprachausgabe, https://github.com/OHF-Voice/piper1-gpl).
//
// Die System-Sprachausgabe (Web Speech) läuft unter Linux im Webview-Prozess und stockt, sobald das
// Spiel die CPU auslastet. Piper läuft hier als eigener Prozess: Text rein, WAV raus; abgespielt wird
// im Spiel über WebAudio (eigener Audio-Thread, ruckelt nicht).
//
// Einrichtung: scripts/tts/install_piper.sh (Python-venv mit piper-tts + deutsche Stimme).
// Gesucht wird:
//   Programm: $WKICK_PIPER, ~/.local/share/wkick/piper-venv/bin/piper, ~/.local/bin/piper, piper im PATH
//   Stimme:   $WKICK_PIPER_VOICE (.onnx), sonst ~/.local/share/wkick/stimmen/*.onnx (bevorzugt „thorsten“)
//
// Der Prozess bleibt offen (Modell nur einmal laden): eine Zeile Text auf stdin → Piper schreibt eine
// WAV-Datei ins Ausgabeverzeichnis und meldet „Wrote <Pfad>“ auf stderr.

use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError};
use std::sync::Mutex;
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
pub struct TtsState(pub Mutex<Option<Piper>>);

fn data_dir() -> PathBuf {
    let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
    std::env::var_os("XDG_DATA_HOME").map(PathBuf::from).unwrap_or_else(|| home.join(".local/share")).join("wkick")
}

fn find_in_path(name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path).map(|d| d.join(name)).find(|p| p.is_file())
}

pub fn find_program() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("WKICK_PIPER").map(PathBuf::from) {
        return p.is_file().then_some(p);
    }
    let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
    [data_dir().join("piper-venv/bin/piper"), home.join(".local/bin/piper")]
        .into_iter()
        .find(|p| p.is_file())
        .or_else(|| find_in_path("piper"))
}

pub fn find_voice() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("WKICK_PIPER_VOICE").map(PathBuf::from) {
        return p.is_file().then_some(p);
    }
    let dir = data_dir().join("stimmen");
    let mut all: Vec<PathBuf> = std::fs::read_dir(&dir)
        .ok()?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "onnx"))
        .collect();
    all.sort();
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
    pub voice: String,
    pub hint: String,
}

pub fn info() -> TtsInfo {
    match (find_program(), find_voice()) {
        (Some(_), Some(v)) => TtsInfo { available: true, voice: voice_name(&v), hint: String::new() },
        (None, _) => TtsInfo { available: false, voice: String::new(), hint: "Piper nicht gefunden – scripts/tts/install_piper.sh ausführen".into() },
        (_, None) => TtsInfo { available: false, voice: String::new(), hint: format!("keine Stimme in {}", data_dir().join("stimmen").display()) },
    }
}

#[tauri::command]
pub fn tts_info() -> TtsInfo {
    info()
}

/// Text → WAV (rohe Bytes, im Spiel ein ArrayBuffer)
#[tauri::command]
pub fn tts_say(state: tauri::State<'_, TtsState>, text: String) -> Result<tauri::ipc::Response, String> {
    let mut g = state.0.lock().map_err(|_| "gesperrt")?;
    if g.is_none() {
        let prog = find_program().ok_or("Piper nicht gefunden")?;
        let voice = find_voice().ok_or("keine Piper-Stimme gefunden")?;
        let out = std::env::temp_dir().join(format!("wkick-tts-{}", std::process::id()));
        *g = Some(Piper::start(&prog, &voice, &out, 0.92)?);
    }
    let res = g.as_mut().unwrap().say(&text, Duration::from_secs(10));
    if res.is_err() {
        // beim nächsten Mal neu starten
        *g = None;
    }
    res.map(tauri::ipc::Response::new)
}

#[cfg(test)]
mod tests {
    use super::*;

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
