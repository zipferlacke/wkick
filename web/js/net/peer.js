// WebRTC-Verbindung zwischen zwei Rechnern. Zwei Datenkanäle:
//  "rel"  – zuverlässig & geordnet (Befehle, Ereignisse, Teamwahl)
//  "fast" – unzuverlässig (Spielzustand, Eingaben – nur der neueste zählt)

const TYPES = { snap: 1, pad: 2 };
const NAMES = { 1: 'snap', 2: 'pad' };

export class Peer extends EventTarget {
  /** role: 'host' | 'guest'; sendSignal(obj) schickt Daten über die Lobby */
  constructor(role, sendSignal, iceServers) {
    super();
    this.role = role;
    this.sendSignal = sendSignal;
    this.pc = new RTCPeerConnection({ iceServers: iceServers?.length ? iceServers : [{ urls: 'stun:stun.l.google.com:19302' }] });
    this.rel = null;
    this.fast = null;
    this.pendingIce = [];
    this.pc.onicecandidate = (e) => { if (e.candidate) this.sendSignal({ type: 'ice', c: e.candidate.toJSON() }); };
    this.pc.onconnectionstatechange = () => {
      const s = this.pc.connectionState;
      this.dispatchEvent(new CustomEvent('state', { detail: s }));
      if (s === 'failed' || s === 'closed' || s === 'disconnected') this.dispatchEvent(new Event('close'));
    };
    this.pc.ondatachannel = (e) => this.setupChannel(e.channel);
  }

  emit(type, detail) { this.dispatchEvent(new CustomEvent(type, { detail })); }

  setupChannel(ch) {
    ch.binaryType = 'arraybuffer';
    if (ch.label === 'rel') this.rel = ch; else this.fast = ch;
    ch.onopen = () => { if (this.rel?.readyState === 'open' && this.fast?.readyState === 'open') this.emit('open'); };
    ch.onclose = () => this.emit('close');
    ch.onmessage = (e) => {
      if (typeof e.data === 'string') {
        try { this.emit('message', JSON.parse(e.data)); } catch { /* ignorieren */ }
      } else {
        const buf = e.data;
        const type = new DataView(buf).getUint8(0);
        this.emit('fast', { kind: NAMES[type], data: new Float32Array(buf, 4) });
      }
    };
  }

  async start() {
    if (this.role !== 'host') return;
    this.setupChannel(this.pc.createDataChannel('rel', { ordered: true }));
    this.setupChannel(this.pc.createDataChannel('fast', { ordered: false, maxRetransmits: 0 }));
    const offer = await this.pc.createOffer();
    await this.pc.setLocalDescription(offer);
    this.sendSignal({ type: 'offer', sdp: offer.sdp });
  }

  async onSignal(msg) {
    if (msg.type === 'offer' && this.role === 'guest') {
      await this.pc.setRemoteDescription({ type: 'offer', sdp: msg.sdp });
      const ans = await this.pc.createAnswer();
      await this.pc.setLocalDescription(ans);
      this.sendSignal({ type: 'answer', sdp: ans.sdp });
      await this.flushIce();
    } else if (msg.type === 'answer' && this.role === 'host') {
      await this.pc.setRemoteDescription({ type: 'answer', sdp: msg.sdp });
      await this.flushIce();
    } else if (msg.type === 'ice') {
      if (this.pc.remoteDescription) await this.pc.addIceCandidate(msg.c).catch(() => {});
      else this.pendingIce.push(msg.c);
    }
  }

  async flushIce() {
    for (const c of this.pendingIce) await this.pc.addIceCandidate(c).catch(() => {});
    this.pendingIce = [];
  }

  send(obj) {
    if (this.rel?.readyState === 'open') this.rel.send(JSON.stringify(obj));
  }

  sendFast(kind, f32) {
    if (this.fast?.readyState !== 'open') return;
    // Puffer nicht volllaufen lassen (alte Zustände sind wertlos)
    if (this.fast.bufferedAmount > 64 * 1024) return;
    const buf = new ArrayBuffer(4 + f32.length * 4);
    new DataView(buf).setUint8(0, TYPES[kind]);
    new Float32Array(buf, 4).set(f32);
    this.fast.send(buf);
  }

  close() {
    try { this.rel?.close(); this.fast?.close(); this.pc.close(); } catch { /* */ }
  }
}
