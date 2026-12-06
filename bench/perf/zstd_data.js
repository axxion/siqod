// The two files of the zstd benchmark (`bench/perf/zstd.sq`, figures in docs/performance.md), made the same way every time:
// `node zstd_data.js DIR` writes DIR/t.zst, DIR/t.gz, DIR/m.zst, DIR/m.gz (libzstd level 3 with a checksum, zlib's default gzip).
// `t`: 8,000,002 bytes of 200 words (the first ones much more often than the last) with a full stop here and there.
// `m`: about 4,000,000 bytes of runs of random bytes, skewed bytes (cube of a uniform number times 40) and repeated `abcNN` text, 500 to 5,500 each.
const zlib = require("zlib"), fs = require("fs"), path = require("path");
let s = 0x2545f491 >>> 0;
const rnd = () => { s ^= s << 13; s >>>= 0; s ^= s >>> 17; s ^= s << 5; s >>>= 0; return s / 4294967296; };
const dir = process.argv[2] || ".";
const words = [];
for (let i = 0; i < 200; i++) { let w = ""; const n = 2 + Math.floor(rnd() * 9); for (let k = 0; k < n; k++) w += String.fromCharCode(97 + Math.floor(rnd() * 26)); words.push(w); }
let t = "";
const parts = [];
let len = 0;
while (len < 8000000) { const w = words[Math.floor(rnd() * rnd() * rnd() * 200)] + (rnd() < 0.08 ? ". " : " "); parts.push(w); len += w.length; }
t = Buffer.from(parts.join("") + ".\n");
const ms = [];
let mlen = 0;
while (mlen < 4000000) {
  const n = 500 + Math.floor(rnd() * 5000), kind = Math.floor(rnd() * 3), b = Buffer.alloc(n);
  if (kind === 0) { for (let i = 0; i < n;) { const r = 1 + Math.floor(rnd() * 40); const e = Math.min(n, i + r); b.fill(Math.floor(rnd() * 256), i, e); i = e; } }
  else if (kind === 1) { for (let i = 0; i < n; i++) b[i] = Math.floor(Math.pow(rnd(), 3) * 40); }
  else { let x = ""; while (x.length < n) x += "abc" + String(Math.floor(rnd() * 100)).padStart(2, "0"); b.write(x.slice(0, n)); }
  ms.push(b); mlen += n;
}
const m = Buffer.concat(ms);
for (const [name, data] of [["t", t], ["m", m]]) {
  fs.writeFileSync(path.join(dir, name + ".zst"), zlib.zstdCompressSync(data, { params: { [zlib.constants.ZSTD_c_compressionLevel]: 3, [zlib.constants.ZSTD_c_checksumFlag]: 1 } }));
  fs.writeFileSync(path.join(dir, name + ".gz"), zlib.gzipSync(data));
  console.log(name, data.length, fs.statSync(path.join(dir, name + ".zst")).size, fs.statSync(path.join(dir, name + ".gz")).size);
}
