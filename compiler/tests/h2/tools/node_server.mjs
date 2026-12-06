// A server on node's `http2`, the oracle for src/cli.sq: `node node_server.mjs [CERT KEY]` prints `port N`, serves until `/quit`.
import http2 from 'node:http2';
import fs from 'node:fs';
const [cert, key] = process.argv.slice(2);
function sum(b) { let s = 0; for (const x of b) s = (s * 31 + x) % 1000003; return s; }
function pattern(n) { const b = Buffer.alloc(n); for (let i = 0; i < n; i++) b[i] = (i * 7) % 251; return b; }
const server = cert ? http2.createSecureServer({ cert: fs.readFileSync(cert), key: fs.readFileSync(key) }) : http2.createServer();
server.on('stream', (stream, headers) => {
  const method = headers[':method'];
  const full = headers[':path'];
  const q = full.indexOf('?');
  const path = q < 0 ? full : full.slice(0, q);
  const query = q < 0 ? '' : full.slice(q + 1);
  const chunks = [];
  stream.on('data', (d) => chunks.push(d));
  stream.on('end', () => {
    const body = Buffer.concat(chunks);
    const text = (status, t, extra = {}) => { stream.respond({ ':status': status, 'content-type': 'text/plain; charset=utf-8', ...extra }); if (method === 'HEAD') stream.end(); else stream.end(t); };
    if (path === '/hello') {
      if (method === 'HEAD') { stream.respond({ ':status': 200, 'content-type': 'text/plain', 'content-length': '5' }); stream.end(); } else text(200, 'hello');
    } else if (path === '/echo') text(200, `${method} ${path} q=${query} x=${headers['x-test'] ?? '-'}`);
    else if (path === '/sum') text(200, `len=${body.length} sum=${sum(body)} long=${(headers['x-long'] ?? '').length}`);
    else if (path === '/big') { stream.respond({ ':status': 200, 'content-type': 'application/octet-stream' }); stream.end(pattern(300000)); }
    else if (path === '/empty') { stream.respond({ ':status': 204 }); stream.end(); }
    else if (path.startsWith('/n/')) text(200, `n${path.slice(3)}`);
    else if (path === '/headers') {
      const hs = { ':status': 200 };
      for (let i = 0; i < 30; i++) hs[`x-h-${i}`] = `value-${i}-${'z'.repeat(i)}`;
      stream.respond(hs);
      stream.end('h');
    } else if (path === '/quit') {
      text(200, 'bye');
      setTimeout(() => { server.close(); process.exit(0); }, 100);
    } else text(404, 'no');
  });
});
server.listen(0, '127.0.0.1', () => { console.log(`port ${server.address().port}`); });
