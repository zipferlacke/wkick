// Lädt das WASM-Spiel (Rust/Bevy) und stellt eine kleine JS-API bereit.
// Ohne gebautes WASM (web/pkg fehlt) läuft das UI in einem Vorschau-Modus.

let wasm = null;
export let available = false;

const mb = (n) => (n / 1048576).toFixed(1).replace('.', ',');

/** report(text, fortschritt 0..1 | null) */
export async function init(canvasSelector = '#game', report = () => {}) {
  try {
    report('Lade Spiel-Code (wkick.js) …', 0.02);
    wasm = await import('../pkg/wkick.js');
    // WASM selbst herunterladen, damit wir den Fortschritt anzeigen können
    const url = new URL('../pkg/wkick_bg.wasm', import.meta.url);
    const res = await fetch(url);
    if (!res.ok) throw new Error(`wkick_bg.wasm: HTTP ${res.status}`);
    const total = Number(res.headers.get('content-length')) || 0;
    let bytes;
    if (res.body && total) {
      const reader = res.body.getReader();
      const chunks = [];
      let got = 0;
      for (;;) {
        const { done, value } = await reader.read();
        if (done) break;
        chunks.push(value);
        got += value.length;
        report(`Lade 3D-Engine: ${mb(got)} von ${mb(total)} MB`, 0.05 + 0.6 * (got / total));
      }
      bytes = new Uint8Array(got);
      let o = 0;
      for (const c of chunks) { bytes.set(c, o); o += c.length; }
    } else {
      report('Lade 3D-Engine …', 0.3);
      bytes = new Uint8Array(await res.arrayBuffer());
      report(`3D-Engine geladen: ${mb(bytes.length)} MB`, 0.65);
    }
    report('WebAssembly übersetzen (Browser kompiliert den Spiel-Code) …', 0.7);
    await wasm.default({ module_or_path: bytes });
    available = true;
    report(`Bevy-Renderer starten (WebGL2, Engine ${wasm.version()}) …`, 0.8);
    try {
      wasm.start(canvasSelector);
    } catch (e) {
      // winit nutzt auf dem Web Exceptions zur Ablaufsteuerung – das ist normal
      if (!String(e).includes('Using exceptions for control flow')) throw e;
    }
    report('3D-Stadion aufgebaut', 0.85);
  } catch (e) {
    console.warn('WASM nicht geladen – Vorschau-Modus ohne 3D.', e);
    report('3D-Engine nicht gefunden (web/pkg fehlt) – Menüs laufen trotzdem', 0.85);
    available = false;
  }
  return available;
}

const call = (name, ...args) => (available && wasm[name] ? wasm[name](...args) : undefined);

export const engine = {
  startMatch(cfg, remote = false) { return call('start_match', JSON.stringify(cfg), remote); },
  endMatch() { call('end_match'); },
  setPad(slot, arr) { if (available) wasm.set_pad(slot, new Float32Array(arr)); },
  command(cmd) {
    try { call('command', JSON.stringify(cmd)); return true; } catch (e) { console.warn(e); return false; }
  },
  setPaused(p) { call('set_paused', p); },
  setCamera(m) { call('set_camera', m); },
  setQuality(q) { call('set_quality', q); },
  setRenderScale(f) { call('set_render_scale', f); },
  /** Test-Protokoll der Engine ein/aus, neue Zeilen abholen (JSON je Zeile) */
  setDiag(on) { call('set_diag', !!on); },
  /** Stick „nach oben“: 'attack' = aufs gegnerische Tor, 'camera' = in Blickrichtung der Kamera */
  setStickMode(m) { call('set_stick_mode', m); },
  diag() { return call('take_diag') || ''; },
  version() { return call('version') || ''; },
  /** Stimmung im Stadion 0..1 (aus der Spielsituation) */
  crowdLevel() { const v = call('crowd_level'); return typeof v === 'number' ? v : null; },
  /** gesteuerte Spieler auf dem Bildschirm (je 5 Werte: Platz, Team, x, y, sichtbar) */
  ctlScreen() { return call('ctl_screen') || null; },
  setIntro(on) { call('set_intro', on); },
  hud() { const s = call('hud'); return s ? JSON.parse(s) : null; },
  roster() { const s = call('roster'); return s ? JSON.parse(s) : null; },
  events() { const s = call('take_events'); return s ? JSON.parse(s) : []; },
  loadLog() { const s = call('take_load_log'); return s ? JSON.parse(s) : []; },
  sceneReady() { return available ? !!call('scene_ready') : true; },
  snapshot() { return call('snapshot') || null; },
  replayStart() { call('replay_start'); },
  /** Spieler-Editor: Figur zeigen ({ player, kit, weather }) oder mit null ausblenden */
  preview(spec) { call('preview', spec ? JSON.stringify(spec) : ''); },
  previewView(yaw, zoom) { call('preview_view', yaw, !!zoom); },
  replayFrame(f32) { if (available) wasm.replay_frame(f32); },
  replayStop() { call('replay_stop'); },
  applySnapshot(f32) { if (available) wasm.apply_snapshot(f32); },
};
