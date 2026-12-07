// A WebSocket server over HTTP/2 on node's `http2` (extended CONNECT, RFC 8441), the oracle for src/wscli.sq:
// `node node_ws_server.mjs [CERT KEY]` prints `port N`, serves ordinary routes and WebSocket echoes on the same connections, and at `/quit`
// prints `sessions N` (the connections it saw) and ends.
import http2 from 'node:http2';
import fs from 'node:fs';
import { frame, Reader } from './wsframe.mjs';
const [cert, key] = process.argv.slice(2);
const settings = { enableConnectProtocol: true };
const server = cert ? http2.createSecureServer({ cert: fs.readFileSync(cert), key: fs.readFileSync(key), settings }) : http2.createServer({ settings });
let sessions = 0;
server.on('session', () => { sessions++; });
function text(stream, status, t) {
  stream.respond({ ':status': status, 'content-type': 'text/plain; charset=utf-8' });
  stream.end(t);
}
function websocket(stream, headers) {
  const origin = headers['origin'];
  if (origin !== undefined && origin !== 'http://good.test') { text(stream, 403, 'origin not accepted'); return; }
  if (headers['sec-websocket-version'] !== '13') { text(stream, 426, 'version'); return; }
  const path = headers[':path'];
  if (path !== '/chat' && path !== '/chat2') { text(stream, 404, 'no such WebSocket'); return; }
  const offered = (headers['sec-websocket-protocol'] ?? '').split(',').map((x) => x.trim()).filter((x) => x);
  const fields = { ':status': 200 };
  if (offered.includes('chat')) fields['sec-websocket-protocol'] = 'chat';
  stream.respond(fields);
  const reader = new Reader(true);
  stream.on('data', (d) => {
    for (const m of reader.push(d)) {
      if (m.op === 1) stream.write(frame(1, Buffer.from('echo ' + m.payload.toString('utf8')), false));
      else if (m.op === 2) stream.write(frame(2, m.payload, false));
      else if (m.op === 9) stream.write(frame(10, m.payload, false));
      else if (m.op === 8) { stream.write(frame(8, m.payload, false)); stream.end(); }
    }
  });
  stream.on('error', () => {});
}
server.on('stream', (stream, headers) => {
  const method = headers[':method'];
  if (method === 'CONNECT' && headers[':protocol'] === 'websocket') { websocket(stream, headers); return; }
  const path = headers[':path'];
  const chunks = [];
  stream.on('data', (d) => chunks.push(d));
  stream.on('end', () => {
    if (path === '/hello') text(stream, 200, 'hello');
    else if (path.startsWith('/n/')) text(stream, 200, `n${path.slice(3)}`);
    else if (path === '/quit') {
      text(stream, 200, 'bye');
      setTimeout(() => { console.log(`sessions ${sessions}`); server.close(); process.exit(0); }, 100);
    } else text(stream, 404, 'no');
  });
  stream.on('error', () => {});
});
server.listen(0, '127.0.0.1', () => { console.log(`port ${server.address().port}`); });
