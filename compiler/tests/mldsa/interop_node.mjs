// The node half of the interoperability check of `std.mldsa` (item 9.481), run by `tests/mldsa.rs` when node has ML-DSA (node 24 with OpenSSL 3.5): with the directory of `src/interop.sq`
// (its files `NN.seed.txt`, `NN.pk`, `NN.msg`, `NN.sig.det`, `NN.sig.hed`), node checks the public key of the seed, verifies the two signatures made in Siqod and writes a signature of its own (`NN.nsig`), which the Siqod
// program then verifies. The keys are built as DER here (a public key is SEQUENCE { SEQUENCE { OID 2.16.840.1.101.3.4.3.n }, BIT STRING }, a private key is PKCS #8 with the 32-byte seed).
import crypto from 'node:crypto';
import fs from 'node:fs';

const dir = process.argv[2];
const len = (n) => (n < 128 ? Buffer.from([n]) : n < 256 ? Buffer.from([0x81, n]) : Buffer.from([0x82, n >> 8, n & 255]));
const tlv = (tag, body) => Buffer.concat([Buffer.from([tag]), len(body.length), body]);
let failed = 0;
for (const [nn, oid] of [['44', 0x11], ['65', 0x12], ['87', 0x13]]) {
  const algid = tlv(0x30, Buffer.from([0x06, 0x09, 0x60, 0x86, 0x48, 0x01, 0x65, 0x03, 0x04, 0x03, oid]));
  const seed = Buffer.from(fs.readFileSync(`${dir}/${nn}.seed.txt`, 'utf8').trim(), 'hex');
  const pk = fs.readFileSync(`${dir}/${nn}.pk`);
  const msg = fs.readFileSync(`${dir}/${nn}.msg`);
  const spki = tlv(0x30, Buffer.concat([algid, tlv(0x03, Buffer.concat([Buffer.from([0]), pk]))]));
  const pkcs8 = tlv(0x30, Buffer.concat([Buffer.from([0x02, 0x01, 0x00]), algid, tlv(0x04, tlv(0x80, seed))]));
  const pub = crypto.createPublicKey({ key: spki, format: 'der', type: 'spki' });
  const priv = crypto.createPrivateKey({ key: pkcs8, format: 'der', type: 'pkcs8' });
  const same = crypto.createPublicKey(priv).export({ format: 'der', type: 'spki' }).equals(spki);
  const v1 = crypto.verify(null, msg, pub, fs.readFileSync(`${dir}/${nn}.sig.det`));
  const v2 = crypto.verify(null, msg, pub, fs.readFileSync(`${dir}/${nn}.sig.hed`));
  const nsig = crypto.sign(null, msg, priv);
  fs.writeFileSync(`${dir}/${nn}.nsig`, nsig);
  const own = crypto.verify(null, msg, pub, nsig);
  for (const [what, ok] of [['public key of the seed', same], ['verifies the deterministic signature', v1], ['verifies the hedged signature', v2], ['verifies its own signature', own]]) {
    console.log(`node ML-DSA-${nn} ${what}: ${ok ? 'ok' : 'FAIL'}`);
    if (!ok) failed++;
  }
}
process.exit(failed ? 1 : 0);
