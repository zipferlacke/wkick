// Online-Sitzung: Lobby + WebRTC + Spielprotokoll.
// Host = Heim (Slot 0, simuliert), Gast = Auswärts (Slot 1, zeigt nur an).
import { lobby, Poller } from './lobby.js';
import { Peer } from './peer.js';
import { engine } from '../engine.js';
import { match, setPaused, stopMatch, startMatch } from '../game.js';
import { banner, confirm } from '../wuefl.js';
import * as ui from '../ui.js';
import { input } from '../input.js';
import { ballModeOf } from '../screens/controls.js';
import { settings } from '../state.js';
import { buildSetup, seasonOf } from '../data.js';

let propId = 0;

export class Session extends EventTarget {
  static async host(name, isPublic, code) {
    const r = await lobby.host(name, isPublic, code);
    const s = new Session('host', r.lobby, r.token, { code: r.code, name });
    await s.connect();
    return s;
  }

  static async join(lobbyId, code, name) {
    const r = await lobby.join(lobbyId, code, name);
    const s = new Session('guest', r.lobby, r.token, { name, oppName: r.host_name });
    await s.connect();
    return s;
  }

  constructor(role, lobbyId, token, info) {
    super();
    Object.assign(this, {
      role, lobbyId, token, code: info.code, myName: info.name, oppName: info.oppName || '',
      connected: false, mySel: null, oppSel: null, ms: null, readyMe: false, readyOpp: false,
      remotePad: null, lastSnap: null, roster: null, pendingEvents: [], peer: null, poller: null, closed: false,
    });
  }

  emit(type, detail) { this.dispatchEvent(new CustomEvent(type, { detail })); }
  get side() { return this.role === 'host' ? 0 : 1; }

  async connect() {
    let ice = [];
    try { ice = (await lobby.ice()).iceServers || []; } catch { /* Standard-STUN */ }
    this.peer = new Peer(this.role, (data) => lobby.send(this.lobbyId, this.token, data).catch((e) => console.warn(e)), ice);
    this.peer.addEventListener('open', () => this.onOpen());
    this.peer.addEventListener('close', () => this.onPeerClose());
    this.peer.addEventListener('message', (e) => this.onMessage(e.detail));
    this.peer.addEventListener('fast', (e) => this.onFast(e.detail));
    this.peer.addEventListener('state', (e) => this.emit('status', e.detail));
    this.poller = new Poller(this.lobbyId, this.token, (msgs) => {
      for (const m of msgs) {
        if (m.type === 'joined' && this.role === 'host') {
          this.oppName = m.name || 'Gast';
          this.emit('status', 'Gegner gefunden – verbinde …');
          this.peer.start();
        } else {
          this.peer.onSignal(m).catch((e) => console.warn('Signal', e));
        }
      }
    }, (info) => {
      if (info.error) this.emit('status', 'Lobby: ' + info.error);
    });
    this.emit('status', this.role === 'host' ? 'Warte auf Gegner …' : 'Verbinde …');
  }

  onOpen() {
    this.connected = true;
    this.poller?.stop();
    if (this.role === 'host') lobby.state(this.lobbyId, this.token, 'playing').catch(() => {});
    this.send({ t: 'hello', name: this.myName, assist: settings.assist?.[input.lastDevice] || 'semi', hold: ballModeOf(input.lastDevice) === 'hold', mode: ballModeOf(input.lastDevice) });
    this.sendSel();
    if (this.role === 'host' && this.ms) this.send({ t: 'ms', ms: this.ms });
    this.emit('status', 'Verbunden');
    this.emit('change');
  }

  onPeerClose() {
    if (this.closed) return;
    this.closed = true;
    banner('Verbindung zum Gegner verloren.', 'error', 6000);
    if (match.active) { stopMatch(); ui.show('main', {}, { replace: true }); }
    this.emit('closed');
  }

  send(obj) { this.peer?.send(obj); }
  sendFast(kind, f32) { this.peer?.sendFast(kind, f32); }

  setSel(sel) {
    this.mySel = sel;
    this.readyMe = false;
    this.sendSel();
    this.send({ t: 'ready', ready: false });
    this.emit('change');
  }

  /** Auswahl inkl. kompletter Mannschaftsdaten schicken – der Gegner braucht das Paket nicht */
  sendSel() {
    if (!this.mySel) return;
    let setup = null;
    let altKit = null;
    try { setup = buildSetup(this.mySel); altKit = seasonOf(this.mySel)?.kits?.away || null; } catch { /* */ }
    this.send({ t: 'sel', sel: { ...this.mySel, name: setup?.name, shirt: setup?.kit?.shirt }, setup, altKit });
  }
  setReady(r) { this.readyMe = r; this.send({ t: 'ready', ready: r }); this.emit('change'); }

  /** Spieleinstellung ändern: der Gegner muss zustimmen */
  proposeSettings(ms) {
    const id = ++propId;
    this.send({ t: 'ms_propose', id, ms });
  }

  proposeRules(rules) {
    const id = ++propId;
    this.send({ t: 'rules_propose', id, rules });
  }

  async onMessage(m) {
    switch (m.t) {
      case 'hello': this.oppName = m.name || this.oppName; this.oppAssist = m.assist; this.oppHold = m.hold; this.oppMode = m.mode || null; this.emit('change'); break;
      case 'sel': this.oppSel = m.sel; this.oppSetup = m.setup; this.oppAltKit = m.altKit; this.readyOpp = false; this.emit('change'); break;
      case 'ready': this.readyOpp = !!m.ready; this.emit('change'); break;
      case 'ms': this.ms = m.ms; this.emit('change'); break;
      case 'ms_propose': {
        const ok = await confirm('Einstellungen ändern?', `${this.oppName || 'Dein Gegner'} möchte die Spieleinstellungen ändern (z. B. Wechsel, Wetter, Halbzeitlänge). Einverstanden?`, 'Annehmen', 'Ablehnen');
        if (ok) { this.ms = m.ms; this.readyMe = false; this.readyOpp = false; this.send({ t: 'ms_accept', id: m.id, ms: m.ms }); this.emit('change'); }
        else this.send({ t: 'ms_reject', id: m.id });
        break;
      }
      case 'ms_accept': this.ms = m.ms; this.readyMe = false; this.readyOpp = false; banner('Einstellungen übernommen', 'success'); this.emit('change'); break;
      case 'ms_reject': banner('Der Gegner hat die Änderung abgelehnt.', 'warning'); this.emit('change'); break;
      case 'rules_propose': {
        const txt = m.rules.max_subs < 0 ? 'unbegrenzt' : m.rules.max_subs;
        const ok = await confirm('Regeländerung', `${this.oppName || 'Dein Gegner'} schlägt vor: Wechsel erlaubt = ${txt}. Einverstanden?`, 'Annehmen', 'Ablehnen');
        if (ok) {
          if (this.role === 'host') engine.command({ t: 'set_rules', rules: m.rules });
          this.send({ t: 'rules_accept', id: m.id, rules: m.rules });
          banner('Regel geändert', 'success');
        } else this.send({ t: 'rules_reject', id: m.id });
        break;
      }
      case 'rules_accept':
        if (this.role === 'host') engine.command({ t: 'set_rules', rules: m.rules });
        banner('Der Gegner hat zugestimmt.', 'success');
        break;
      case 'rules_reject': banner('Der Gegner hat abgelehnt.', 'warning'); break;
      case 'start':
        if (this.role === 'guest') {
          const devices = input.list().map((d) => ({ device: d.id, slot: 1, team: 1 }));
          startMatch(m.cfg, { mode: 'guest', session: this, myTeam: 1, assignments: devices }).then(() => this.send({ t: 'loaded' }));
        }
        break;
      case 'loaded': this._loaded?.(); break;
      case 'events': this.pendingEvents.push(...m.evs); break;
      case 'roster': this.roster = m.roster; break;
      case 'command':
        // Gast darf nur seine eigene Mannschaft steuern
        if (this.role === 'host' && m.cmd && m.cmd.team === 1 && m.cmd.t !== 'set_rules') engine.command(m.cmd);
        // eigene Steuerung (Passhilfe, Ball-Modus) darf der Gast für seinen Slot ändern
        if (this.role === 'host' && m.cmd && ['set_assist', 'set_ball_mode', 'skip_interruption'].includes(m.cmd.t) && m.cmd.slot === 1) engine.command(m.cmd);
        break;
      case 'pause':
        if (match.active && match.paused !== !!m.paused) setPaused(!!m.paused, { remote: true });
        break;
      case 'bye':
        this.closed = true;
        banner(`${this.oppName || 'Der Gegner'} hat das Spiel verlassen.`, 'warning', 6000);
        if (match.active) { stopMatch(); ui.show('main', {}, { replace: true }); }
        this.emit('closed');
        break;
      default:
    }
  }

  onFast({ kind, data }) {
    if (kind === 'snap' && this.role === 'guest') {
      this.lastSnap = data;
      engine.applySnapshot(data);
    } else if (kind === 'pad' && this.role === 'host') {
      this.remotePad = Array.from(data);
    }
  }

  /** Host: Spiel starten (beide bereit) */
  start(cfg) {
    const me = input.lastDevice || 'kb1';
    cfg.controllers = [{ slot: 0, team: 0, assist: settings.assist?.[me] || 'semi', hold_ball: ballModeOf(me) === 'hold', ball_mode: ballModeOf(me) },
      { slot: 1, team: 1, assist: this.oppAssist || 'semi', hold_ball: !!this.oppHold, ball_mode: this.oppMode || (this.oppHold ? 'hold' : 'standard') }];
    this.send({ t: 'start', cfg });
    const devices = input.list().map((d) => ({ device: d.id, slot: 0, team: 0 }));
    const waitFor = new Promise((r) => { this._loaded = r; });
    startMatch(cfg, { mode: 'host', session: this, myTeam: 0, assignments: devices, waitFor });
  }

  close() {
    if (!this.closed) this.send({ t: 'bye' });
    this.closed = true;
    this.poller?.stop();
    if (this.role === 'host' && !this.connected) lobby.state(this.lobbyId, this.token, 'closed').catch(() => {});
    setTimeout(() => this.peer?.close(), 200);
  }
}
