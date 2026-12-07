// Client für die PHP-Lobby (server/api.php): Spiele anbieten, finden, beitreten,
// und WebRTC-Verbindungsdaten austauschen (Signaling per Polling).
import { settings } from '../state.js';

export const PROTOCOL = 1;

export function lobbyUrl() {
  return (settings.lobbyUrl || '').trim();
}

async function api(action, body = {}) {
  const url = lobbyUrl();
  if (!url) throw new Error('Kein Lobby-Server eingestellt (Einstellungen → Lobby-Server).');
  const res = await fetch(url, {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ a: action, v: PROTOCOL, ...body }),
  });
  let j;
  try { j = await res.json(); } catch { throw new Error(`Lobby-Server antwortet nicht korrekt (${res.status})`); }
  if (!res.ok || j.error) throw new Error(j.error || `Fehler ${res.status}`);
  return j;
}

export const lobby = {
  list: () => api('list'),
  host: (name, isPublic, code) => api('host', { name, public: isPublic, code: code || '' }),
  join: (lobbyId, code, name) => api('join', { lobby: lobbyId || '', code: code || '', name }),
  send: (lobbyId, token, data) => api('send', { lobby: lobbyId, token, data }),
  poll: (lobbyId, token, since) => api('poll', { lobby: lobbyId, token, since }),
  state: (lobbyId, token, state) => api('state', { lobby: lobbyId, token, state }),
  ice: () => api('ice'),
};

/** Wiederholtes Abfragen neuer Nachrichten */
export class Poller {
  constructor(lobbyId, token, onMessages, onInfo) {
    Object.assign(this, { lobbyId, token, onMessages, onInfo, since: 0, stopped: false, delay: 400 });
    this.loop();
  }
  async loop() {
    while (!this.stopped) {
      try {
        const r = await lobby.poll(this.lobbyId, this.token, this.since);
        if (r.messages?.length) {
          this.since = r.messages[r.messages.length - 1].id;
          this.onMessages(r.messages.map((m) => m.data));
        }
        this.onInfo?.(r);
        this.delay = 400;
      } catch (e) {
        this.onInfo?.({ error: e.message });
        this.delay = Math.min(4000, this.delay * 2);
      }
      await new Promise((res) => setTimeout(res, this.delay));
    }
  }
  stop() { this.stopped = true; }
}
