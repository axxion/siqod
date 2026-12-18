// Node's http2 client against the streaming server of src/stream.sq (h2c with prior knowledge): `node node_stream.mjs PORT`.
// A body in, written in pieces as the windows allow; a body out, read as it comes; a response that starts before the request has ended; trailers; a stream the client resets.
import http2 from 'node:http2';

const port = Number(process.argv[2]);
const client = http2.connect(`http://127.0.0.1:${port}`);
client.on('error', (e) => { console.log('connection error', e.message); process.exit(1); });

function pattern(from, n) {
  const b = Buffer.alloc(n);
  for (let i = 0; i < n; i++) b[i] = ((from + i) * 7) % 251;
  return b;
}

function request(method, path, headers = {}) {
  const req = client.request({ ':method': method, ':path': path, ...headers });
  const done = new Promise((resolve) => {
    const chunks = [];
    let head = null;
    let trailers = null;
    req.on('response', (h) => { head = h; });
    req.on('trailers', (t) => { trailers = t; });
    req.on('data', (c) => chunks.push(c));
    req.on('end', () => resolve({ head, trailers, body: Buffer.concat(chunks) }));
    req.on('error', () => resolve({ head, trailers, body: Buffer.concat(chunks), error: true }));
  });
  return { req, done };
}

async function main() {
  // A body of 3 MB in 64 KiB pieces; the server reads it as it comes.
  let { req, done } = request('POST', '/sink');
  const total = 3 << 20;
  for (let at = 0; at < total; at += 65536) {
    if (!req.write(pattern(at, 65536))) await new Promise((r) => req.once('drain', r));
  }
  req.end();
  let r = await done;
  console.log('sink:', r.head[':status'], r.body.toString());
  // A body out of 2 MB, with a length, and one without, with a trailer.
  ({ req, done } = request('GET', '/gen?n=2097152&sized=1'));
  req.end();
  r = await done;
  console.log('gen sized:', r.head[':status'], r.head['content-length'], r.body.length, r.body.equals(pattern(0, 2097152)), JSON.stringify(r.trailers));
  ({ req, done } = request('GET', '/gen?n=1000000'));
  req.end();
  r = await done;
  console.log('gen:', r.head[':status'], r.head['content-length'], r.body.length, r.body.equals(pattern(0, 1000000)), JSON.stringify(r.trailers));
  // The answer begins before the request is over.
  ({ req, done } = request('POST', '/echo'));
  const heard = [];
  req.on('data', (c) => heard.push(c.length));
  for (let i = 0; i < 3; i++) {
    req.write(pattern(i * 100, 100));
    await new Promise((r2) => setTimeout(r2, 150));
  }
  console.log('echo before the end:', heard.reduce((a, b) => a + b, 0));
  req.end();
  r = await done;
  console.log('echo:', r.head[':status'], r.body.length, JSON.stringify(r.trailers));
  // Events.
  ({ req, done } = request('GET', '/sse'));
  req.end();
  r = await done;
  console.log('sse:', r.head[':status'], r.head['content-type'], (r.body.toString().match(/data:/g) || []).length);
  // A body past the limit of the handler: 413.
  ({ req, done } = request('POST', '/limit'));
  req.end(Buffer.alloc(300, 108));
  r = await done;
  console.log('limit:', r.head ? r.head[':status'] : 'reset');
  // A stream the client resets while the handler makes events: the handler stops.
  ({ req, done } = request('GET', '/forever'));
  req.end();
  await new Promise((r2) => req.once('response', r2));
  await new Promise((r2) => setTimeout(r2, 100));
  req.close(http2.constants.NGHTTP2_CANCEL);
  await done;
  let seen = '0';
  for (let k = 0; k < 40 && seen === '0'; k++) {
    await new Promise((r2) => setTimeout(r2, 100));
    ({ req, done } = request('GET', '/cancels'));
    req.end();
    seen = (await done).body.toString();
  }
  console.log('cancelled:', seen === '0' ? 'not seen' : 'seen');
  ({ req, done } = request('GET', '/quit'));
  req.end();
  r = await done;
  console.log('quit:', r.head[':status']);
  client.close();
}
main().catch((e) => { console.log('failed', e); process.exit(1); });
