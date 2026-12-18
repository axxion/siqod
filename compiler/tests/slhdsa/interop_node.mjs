// The node half of the interoperability check of `std.slhdsa` (item 9.482), run by `tests/slhdsa.rs` when node has SLH-DSA (node 24 with OpenSSL 3.5): with the directory of `src/interop.sq` and the keys
// OpenSSL made from the same seeds (`NAME.key.pem`, `NAME.pub.pem`), node verifies the two signatures made in Siqod (deterministic and hedged, empty context) and writes a signature of its own
// (`NAME.nsig`), which the Siqod program then verifies.
import crypto from 'node:crypto';
import fs from 'node:fs';

const dir = process.argv[2];
let failed = 0;
for (const name of ['SHAKE-128s', 'SHAKE-128f', 'SHAKE-192s', 'SHAKE-192f', 'SHAKE-256s', 'SHAKE-256f']) {
  const pub = crypto.createPublicKey(fs.readFileSync(`${dir}/${name}.pub.pem`));
  const priv = crypto.createPrivateKey(fs.readFileSync(`${dir}/${name}.key.pem`));
  const msg = fs.readFileSync(`${dir}/${name}.msg`);
  const v1 = crypto.verify(null, msg, pub, fs.readFileSync(`${dir}/${name}.sig.det`));
  const v2 = crypto.verify(null, msg, pub, fs.readFileSync(`${dir}/${name}.sig.hed`));
  const nsig = crypto.sign(null, msg, priv);
  fs.writeFileSync(`${dir}/${name}.nsig`, nsig);
  const own = crypto.verify(null, msg, pub, nsig);
  for (const [what, ok] of [['verifies the deterministic signature', v1], ['verifies the hedged signature', v2], ['verifies its own signature', own]]) {
    console.log(`node SLH-DSA-${name} ${what}: ${ok ? 'ok' : 'FAIL'}`);
    if (!ok) failed++;
  }
}
process.exit(failed ? 1 : 0);
