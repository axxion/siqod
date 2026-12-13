// The node side of the interop run of the hybrid group (item 9.445, `compiler/tests/tls_hybrid.rs`): a TLS 1.3 server or client of node with the groups given (OpenSSL names, as `ecdhCurve`).
//   node tls_interop_node.js server CERT KEY GROUPS COUNT   prints `port N`, serves COUNT connections, answers `hi`
//   node tls_interop_node.js client PORT CERT GROUPS         prints `group NAME` (what node says was used) and the answer
const tls = require('tls');
const fs = require('fs');
const a = process.argv.slice(2);
if (a[0] === 'server') {
  let left = parseInt(a[4], 10);
  const srv = tls.createServer({ key: fs.readFileSync(a[2]), cert: fs.readFileSync(a[1]), ecdhCurve: a[3], minVersion: 'TLSv1.3' }, (s) => {
    s.on('data', () => { s.end('hi'); });
    s.on('error', () => {});
    s.on('close', () => { if (--left <= 0) srv.close(); });
  });
  srv.on('tlsClientError', (e) => { console.log('refused ' + e.message); if (--left <= 0) srv.close(); });
  srv.listen(0, '127.0.0.1', () => console.log('port ' + srv.address().port));
} else {
  const c = tls.connect({ port: parseInt(a[1], 10), host: '127.0.0.1', ca: fs.readFileSync(a[2]), servername: 'localhost', ecdhCurve: a[3], minVersion: 'TLSv1.3' }, () => {
    const g = c.getEphemeralKeyInfo();
    console.log('group ' + (g && g.name ? g.name : '?'));
    c.write('hello');
  });
  let got = false;
  c.on('data', (d) => { got = true; console.log('data ' + d.toString().slice(0, 2)); c.end(); });
  c.on('error', (e) => { if (!got) console.log('refused ' + e.message); });
}
