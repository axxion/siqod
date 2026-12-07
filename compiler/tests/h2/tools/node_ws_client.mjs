// A client on node's `http2` for WebSocket over HTTP/2 (RFC 8441), the oracle for src/wssrv.sq: `node node_ws_client.mjs PORT [ROOT.pem]`
// prints the lines src/wscli.sq prints.
import http2 from 'node:http2';
import fs from 'node:fs';
import { frame, Reader } from './wsframe.mjs';
const [port, ca] = process.argv.slice(2);
const session = ca ? http2.connect(`https://localhost:${port}`, { ca: fs.readFileSync(ca) }) : http2.connect(`http://127.0.0.1:${port}`);
session.on('error', (e) => { console.log('session error', e.message); process.exit(1); });
function sum(b) { let s = 0; for (const x of b) s = (s * 31 + x) % 1000003; return s; }
function pattern(n) { const b = Buffer.alloc(n); for (let i = 0; i < n; i++) b[i] = (i * 7) % 251; return b; }
function request(path) {
  return new Promise((resolve, reject) => {
    const r = session.request({ ':method': 'GET', ':path': path });
    const chunks = [];
    let h;
    r.on('response', (x) => { h = x; });
    r.on('data', (d) => chunks.push(d));
    r.on('end', () => resolve({ status: h[':status'], body: Buffer.concat(chunks) }));
    r.on('error', reject);
    r.end();
  });
}
const show = (name, x) => `${name}: ${x.status} ${x.body.toString('utf8')}`;
if (!session.remoteSettings.enableConnectProtocol) {
  await new Promise((r) => session.once('remoteSettings', r));
}
// A WebSocket stream: what the server answered with, and a way to send and to wait for messages.
async function open(path, origin) {
  const headers = { ':method': 'CONNECT', ':protocol': 'websocket', ':scheme': ca ? 'https' : 'http', ':path': path, ':authority': ca ? `localhost:${port}` : `127.0.0.1:${port}`, 'sec-websocket-version': '13', 'sec-websocket-protocol': 'chat, other', origin };
  const stream = session.request(headers, { endStream: false });
  const head = await new Promise((resolve, reject) => { stream.on('response', resolve); stream.on('error', reject); });
  if (head[':status'] !== 200) { stream.close(); return { status: head[':status'] }; }
  const reader = new Reader(false);
  const queue = [];
  let wake = null;
  stream.on('data', (d) => { for (const m of reader.push(d)) queue.push(m); if (wake) { wake(); wake = null; } });
  stream.on('end', () => { queue.push({ op: -1, payload: Buffer.alloc(0) }); if (wake) { wake(); wake = null; } });
  stream.on('error', () => {});
  return {
    status: 200,
    protocol: head['sec-websocket-protocol'] ?? '',
    send(op, payload) { stream.write(frame(op, payload, true)); },
    async next() { while (queue.length === 0) await new Promise((r) => { wake = r; }); return queue.shift(); },
    stream,
  };
}
console.log(show('hello', await request('/hello')));
const w = await open('/chat', 'http://good.test');
console.log(`ws: protocol ${w.protocol} h2 true`);
w.send(1, Buffer.from('hello'));
let m = await w.next();
console.log(`text: ${m.payload.toString('utf8')}`);
console.log(show('during', await request('/n/1')));
w.send(2, pattern(100000));
m = await w.next();
console.log(`binary: ${m.payload.length} sum ${sum(m.payload)}`);
w.send(1, Buffer.from('a'.repeat(70000)));
m = await w.next();
console.log(`long: ${m.payload.length} ${m.payload.toString('utf8').slice(0, 10)}`);
w.send(9, Buffer.from('p1'));
m = await w.next();
console.log(`pong: ${m.op === 10 ? m.payload.toString('utf8') : '?'}`);
const closeBody = Buffer.concat([Buffer.from([1000 >> 8, 1000 & 255]), Buffer.from('bye')]);
w.send(8, closeBody);
m = await w.next();
w.stream.end();
console.log(`closed: ${m.op === 8}`);
console.log(show('after', await request('/n/2')));
const w2 = await open('/chat2', 'http://good.test');
w2.send(1, Buffer.from('again'));
m = await w2.next();
console.log(`second: ${m.payload.toString('utf8')}`);
w2.send(8, Buffer.from([1000 >> 8, 1000 & 255]));
await w2.next();
w2.stream.end();
const bad = await open('/chat', 'http://bad.test');
console.log(`refused: Handshake("the server answered ${bad.status}, not 200")`);
console.log(show('after refusal', await request('/n/3')));
console.log('protocol h2');
await request('/quit').catch(() => {});
session.close();
