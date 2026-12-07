// Desktop-Hülle: zeigt das Web-Spiel (HTML-Menüs + WASM-Engine) im System-Webview.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    tauri::Builder::default()
        .run(tauri::generate_context!())
        .expect("WKick konnte nicht gestartet werden");
}
