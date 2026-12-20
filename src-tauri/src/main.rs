// Desktop-Hülle: zeigt das Web-Spiel (HTML-Menüs + WASM-Engine) im System-Webview.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod diag;
mod tts;

fn main() {
    tauri::Builder::default()
        .manage(tts::TtsState::default())
        .invoke_handler(tauri::generate_handler![tts::tts_info, tts::tts_say, tts::tts_install, tts::tts_install_status, diag::diag_write])
        .run(tauri::generate_context!())
        .expect("WKick konnte nicht gestartet werden");
}
