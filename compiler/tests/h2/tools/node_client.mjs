// A client on node's `http2`, the oracle for src/srv.sq: `node node_client.mjs PORT [ROOT.pem]` prints the lines src/cli.sq prints.
import http2 from 'node:http2';
import fs from 'node:fs';
const [port, ca] = process.argv.slice(2);
const session = ca ? http2.connect(`https://localhost:${port}`, { ca: fs.readFileSync(ca) }) : http2.connect(`http://127.0.0.1:${port}`);
session.on('error', (e) => { console.log('session error', e.message); process.exit(1); });
function sum(b) { let s = 0; for (const x of b) s = (s * 31 + x) % 1000003; return s; }
function pattern(n) { const b = Buffer.alloc(n); for (let i = 0; i < n; i++) b[i] = (i * 7) % 251; return b; }
function clip(t) { return t.length > 40 ? '-' : t; }
function request(method, path, headers = {}, body = null) {
  return new Promise((resolve, reject) => {
    const r = session.request({ ':method': method, ':path': path, ...headers });
    const chunks = [];
    let h;
    r.on('response', (x) => { h = x; });
    r.on('data', (d) => chunks.push(d));
    r.on('end', () => resolve({ status: h[':status'], headers: h, body: Buffer.concat(chunks) }));
    r.on('error', reject);
    if (body) r.write(body);
    r.end();
  });
}
function show(name, x) { return `${name}: ${x.status} len ${x.body.length} sum ${sum(x.body)} text ${clip(x.body.toString('utf8'))}`; }
console.log(show('hello', await request('GET', '/hello')));
console.log(show('echo', await request('GET', '/echo?a=1&b=two', { 'x-test': 'abc def' })));
console.log(show('post', await request('POST', '/sum', { 'content-type': 'application/octet-stream' }, pattern(70000))));
console.log(show('big', await request('GET', '/big')));
console.log(show('empty', await request('GET', '/empty')));
console.log(show('notfound', await request('GET', '/nope')));
const h = await request('HEAD', '/hello');
console.log(`head: ${h.status} len ${h.body.length} content-length ${h.headers['content-length'] ?? '-'}`);
const many = await Promise.all([0, 1, 2, 3, 4, 5, 6, 7].map((i) => request('GET', `/n/${i}`)));
many.forEach((x, i) => console.log(show(`n${i}`, x)));
const hs = await request('GET', '/headers');
const names = Object.keys(hs.headers).filter((k) => k.startsWith('x-h-')).sort();
let vals = 0;
for (const k of names) vals += hs.headers[k].length;
console.log(`headers: ${hs.status} ${names.length} x-h fields, ${vals} bytes of values, first ${names[0]}, last ${names[names.length - 1]}`);
for (let i = 0; i < 3; i++) console.log(show(`again${i}`, await request('GET', '/hello')));
console.log(show('frame', await request('POST', '/sum', { 'x-long': 'v'.repeat(3000) }, pattern(16384))));
console.log('protocol h2');
await request('GET', '/quit').catch(() => {});
session.close();
