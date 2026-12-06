// The lines `src/main.sq` prints for what node's ICU answers: Turkish case mapping, White_Space, Cased and Case_Ignorable, and the
// grapheme clusters of Intl.Segmenter (the independent check of std.unicode, 6.6c). Node has Unicode 17, the tables of the case
// mappings 15: the code points Python's unicodedata (15.0.0) does not assign are left out of the lines that look at every code point
// (`assigned` below, asked of Python), and the grapheme tables are 17's. Usage: node golden_node.mjs [quick]
import { execFileSync } from 'node:child_process';
const quick = process.argv.includes('quick');
const stride = quick ? 64 : 1;
const nseq = quick ? 1000 : 20000;
const M64 = (1n << 64n) - 1n;
const enc = new TextEncoder();
function fnv(s) {
  let h = 0xcbf29ce484222325n;
  for (const b of enc.encode(s)) h = ((h ^ BigInt(b)) * 0x100000001b3n) & M64;
  return BigInt.asIntN(64, h).toString();
}
// The code points Python (Unicode 15.0.0) gives the category Cn, as a bitmap.
const py = execFileSync('python', ['-I', '-c', 'import unicodedata as u\nprint("".join("1" if u.category(chr(c))!="Cn" else "0" for c in range(0x110000)))'], { maxBuffer: 1 << 24 }).toString().trim();
const assigned = (cp) => py[cp] === '1';
let rs = 0n;
let rstate = 0n;
function rnd() {
  rstate = (rstate * 6364136223846793005n + 1442695040888963407n) & M64;
  return Number((rstate >> 33n) & 0x7fffffffn);
}
function pool(spec) {
  const out = [];
  for (const part of spec.split(',')) {
    const ends = part.split('-');
    const lo = parseInt(ends[0], 16);
    const hi = ends.length === 2 ? parseInt(ends[1], 16) : lo;
    for (let c = lo; c <= hi; c++) out.push(c);
  }
  return out;
}
function seqOf(p, seed, max) {
  rstate = BigInt(seed);
  const n = 1 + (rnd() % max);
  let s = '';
  for (let k = 0; k < n; k++) s += String.fromCodePoint(p[rnd() % p.length]);
  return s;
}
function blocks(tag, f, onlyAssigned) {
  for (let b = 0; b < 17; b++) {
    const parts = [];
    for (let cp = b * 65536; cp < b * 65536 + 65536; cp++) {
      if (cp % stride === 0 && !(cp >= 0xd800 && cp <= 0xdfff) && (!onlyAssigned || assigned(cp))) parts.push(f(cp));
    }
    console.log(`${tag} ${b} ${fnv(parts.join(''))}`);
  }
}
function seqs(tag, count, per, make, answer) {
  let parts = [];
  for (let i = 0; i < count; i++) {
    parts.push(answer(make(i)));
    parts.push('|');
    if ((i + 1) % per === 0) {
      console.log(`${tag} ${Math.floor(i / per)} ${fnv(parts.join(''))}`);
      parts = [];
    }
  }
}
const seg = new Intl.Segmenter('en', { granularity: 'grapheme' });
function clusterSizes(s) {
  let out = '';
  for (const g of seg.segment(s)) out += [...g.segment].length + ',';
  return out;
}
const S = (cp) => String.fromCodePoint(cp);
blocks('space', (cp) => (/^\p{White_Space}$/u.test(S(cp)) ? '1' : '0'), false);
blocks('cased_n', (cp) => (cp === 0x295 || cp === 0x1171e ? '' : /^\p{Cased}$/u.test(S(cp)) ? '1' : '0'), true);
blocks('ci_n', (cp) => (cp === 0x295 || cp === 0x1171e ? '' : /^\p{Case_Ignorable}$/u.test(S(cp)) ? '1' : '0'), true);
blocks('lower_tr', (cp) => S(cp).toLocaleLowerCase('tr') + '/', true);
blocks('upper_tr', (cp) => (cp === 0x19b || cp === 0x264 || cp === 0xa7d3 || cp === 0xa7d5 ? '' : S(cp).toLocaleUpperCase('tr') + '/'), true);
const tr = pool('49,69,130,131,307,301,323,300,41,61,3A3,DF,1C5,2D,20,5A,7A,345');
seqs('slower_tr', nseq, nseq / 4, (i) => seqOf(tr, 11000 + i, 10), (s) => s.toLocaleLowerCase('tr'));
seqs('supper_tr', nseq, nseq / 4, (i) => seqOf(tr, 11000 + i, 10), (s) => s.toLocaleUpperCase('tr'));
const gcb = pool('61,62,D,A,1,7F,AD,200B,301,E0020,200C,200D,1F1E6-1F1EF,600,D4E,903,E33,1100,115F,A960,1161,D7B0,11A8,D7CB,AC00,AC01,AC1C,1F3FB,1F600,2764,A9,1F468,1F469,FE0F,915,94D,9CD,995,93C,D15,D4D,D24,B15,B4D,B3C,308,34F,E0001,1103,20');
seqs('sgraph', nseq * 2, nseq / 2, (i) => seqOf(gcb, 13000 + i, 10), clusterSizes);
blocks('graph1', (cp) => {
  if ((cp > 205743 && cp < 917504) || cp > 921599) return '-';
  return clusterSizes('a' + S(cp) + 'a') + clusterSizes(S(cp)) + clusterSizes('\u{915}\u{94D}' + S(cp)) + clusterSizes('\u{1F600}' + S(cp) + '\u{200D}\u{1F600}') + clusterSizes(S(cp) + '\u{1161}');
}, false);
