// The lines `src/main.sq` prints for what node's ICU answers: Turkish case mapping, White_Space, Cased and Case_Ignorable, and the
// grapheme clusters of Intl.Segmenter (the independent check of std.unicode, 6.6c). Node has Unicode 17, the tables of the case
// mappings 15: the code points Python's unicodedata (15.0.0) does not assign are left out of the lines that look at every code point
// (`assigned` below, asked of Python), and the grapheme tables are 17's. `PYTHON` names it (`python` when it is not set). Usage: node golden_node.mjs [quick]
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
const py = execFileSync(process.env.PYTHON || 'python', ['-I', '-c', 'import unicodedata as u\nprint("".join("1" if u.category(chr(c))!="Cn" else "0" for c in range(0x110000)))'], { maxBuffer: 1 << 24 }).toString().trim();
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
// 6.6c1: word and sentence breaks. ICU (CLDR) does not join letters over a full stop, a colon and the like, so those code points are left out
// of the lines (the official tests in golden_break.py and the Rust crate in tools/oracle cover them).
const wseg = new Intl.Segmenter('en', { granularity: 'word' });
const sseg = new Intl.Segmenter('en', { granularity: 'sentence' });
const sizesOf = (sg, s) => {
  let out = '';
  for (const g of sg.segment(s)) out += [...g.segment].length + ',';
  return out;
};
const wExc = (cp) => cp === 46 || cp === 58 || cp === 8228 || cp === 65043 || cp === 65106 || cp === 65109 || cp === 65294 || cp === 65306 || cp === 65438 || cp === 65439 ||
  /^[\p{Script=Thai}\p{Script=Lao}\p{Script=Khmer}\p{Script=Myanmar}\p{Script=Han}\p{Script=Hiragana}\p{Script=Katakana}\p{Script=Hangul}\p{Script=Tai_Le}\p{Script=New_Tai_Lue}\p{Script=Tai_Tham}\p{Script=Tai_Viet}\p{Script=Ahom}]$/u.test(String.fromCodePoint(cp));
const noData = (cp) => (cp > 205743 && cp < 917504) || cp > 921599;
blocks('wctx', (cp) => {
  if (noData(cp) || wExc(cp)) return '';
  const x = S(cp);
  const w = (s) => sizesOf(wseg, s);
  return w('a' + x + 'a') + w(x + '1') + w('1' + x + '1') + w('\u{5d0}' + x + '\u{5d0}') + w('\u{30a2}' + x + '\u{30a2}') + w(x + ' ');
}, true);
blocks('sctx', (cp) => {
  if (noData(cp)) return '';
  const x = S(cp);
  const s = (t) => sizesOf(sseg, t);
  return s('a' + x + ' A') + '/' + s('1' + x + '1') + '/' + s('A' + x + 'B') + '/' + s(x + '\u{22} a') + '/' + s('a. ' + x + 'b');
}, false);
const wnpool = pool('61,62,5D0,5D1,E9,31,32,20,2C,27,22,5F,2D,30A2,30A4,301,200D,1F1E6-1F1E9,AD,D,A,B,85,1F600,2019,3B,FF0C,2018,2F,203F,66C,66B,2044,B7,2D0');
seqs('sword_n', nseq, nseq / 4, (i) => seqOf(wnpool, 17000 + i, 10), (s) => sizesOf(wseg, s));
const spool = pool('61,62,41,42,31,32,2E,3F,21,20,22,27,29,28,2C,3A,D,A,85,2029,301,AD,5D0,3002,FF0E,2026,AB,BB,2018,2019,203C,E9,C9,2D,3B,55B,2024,A0,3000,1680,5F,2E2E,589,61C,200B');
seqs('ssent', nseq, nseq / 4, (i) => seqOf(spool, 19000 + i, 12), (s) => sizesOf(sseg, s));
