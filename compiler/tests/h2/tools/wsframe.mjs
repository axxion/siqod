// RFC 6455 framing for the node peers of the WebSocket-over-HTTP/2 tests (written for the tests; it shares nothing with std/ws.sq).
import crypto from 'node:crypto';

// One frame as bytes; `mask` is true for a client.
export function frame(op, payload, mask, fin = true) {
  const n = payload.length;
  const head = [(fin ? 0x80 : 0) | op];
  const m = mask ? 0x80 : 0;
  if (n < 126) head.push(m | n);
  else if (n < 65536) head.push(m | 126, n >> 8, n & 255);
  else {
    head.push(m | 127, 0, 0, 0, 0, (n >>> 24) & 255, (n >> 16) & 255, (n >> 8) & 255, n & 255);
  }
  if (!mask) return Buffer.concat([Buffer.from(head), payload]);
  const key = crypto.randomBytes(4);
  const out = Buffer.from(payload);
  for (let i = 0; i < n; i++) out[i] ^= key[i & 3];
  return Buffer.concat([Buffer.from(head), key, out]);
}

// Takes bytes in pieces and gives whole messages: { op, payload } for text (1), binary (2), ping (9), pong (10) and close (8).
export class Reader {
  constructor(masked) {
    this.buf = Buffer.alloc(0);
    this.masked = masked;
    this.parts = [];
    this.kind = 0;
  }
  push(data) {
    this.buf = Buffer.concat([this.buf, data]);
    const out = [];
    for (;;) {
      if (this.buf.length < 2) break;
      const fin = (this.buf[0] & 0x80) !== 0;
      const op = this.buf[0] & 15;
      const m = (this.buf[1] & 0x80) !== 0;
      if (m !== this.masked) throw new Error('a frame with the wrong mask bit');
      let n = this.buf[1] & 127;
      let at = 2;
      if (n === 126) { if (this.buf.length < 4) break; n = this.buf.readUInt16BE(2); at = 4; }
      else if (n === 127) { if (this.buf.length < 10) break; n = Number(this.buf.readBigUInt64BE(2)); at = 10; }
      const total = at + (m ? 4 : 0) + n;
      if (this.buf.length < total) break;
      let payload = Buffer.from(this.buf.subarray(at + (m ? 4 : 0), total));
      if (m) { const key = this.buf.subarray(at, at + 4); for (let i = 0; i < n; i++) payload[i] ^= key[i & 3]; }
      this.buf = this.buf.subarray(total);
      if (op >= 8) { out.push({ op, payload }); continue; }
      if (op !== 0) this.kind = op;
      this.parts.push(payload);
      if (fin) { out.push({ op: this.kind, payload: Buffer.concat(this.parts) }); this.parts = []; }
    }
    return out;
  }
}
