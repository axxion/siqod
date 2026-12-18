// The lines `src/main.sq` prints for the line breaks of ICU (6.6c1): the tags sline_num, sline_gen, sline_q, sline_h and sline_a, on pseudo-random sequences (the
// same generator as the other golden scripts). Node has no line break iterator; Chrome has `Intl.v8BreakIterator` (Chrome 156: ICU of
// Unicode 17), so this script runs in a Chrome page or console: `await runIcuLines(false)` gives the lines of `expected.txt`,
// `runIcuLines(true)` those of `expected_quick.txt`. Under node it prints nothing and exits with 77 (the test skips).
// Where ICU (Unicode 17) and this library (Line_Break 16.0.0) part, the pools hold no such text: a Hebrew letter followed by a break-after
// character that is no hyphen (`HL SHY` and the like).
(function () {
  const M64 = (1n << 64n) - 1n;
  const enc = new TextEncoder();
  function fnv(s) {
    let h = 0xcbf29ce484222325n;
    for (const b of enc.encode(s)) h = ((h ^ BigInt(b)) * 0x100000001b3n) & M64;
    return BigInt.asIntN(64, h).toString();
  }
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
  function sizes(it, s) {
    it.adoptText(s);
    let out = '';
    let prev = it.first();
    let p = it.next();
    while (p !== -1) {
      out += [...s.slice(prev, p)].length + ',';
      prev = p;
      p = it.next();
    }
    return out;
  }
  function seqs(lines, tag, count, per, make, answer) {
    let parts = '';
    for (let i = 0; i < count; i++) {
      parts += answer(make(i)) + '|';
      if ((i + 1) % per === 0) {
        lines.push(`${tag} ${Math.floor(i / per)} ${fnv(parts)}`);
        parts = '';
      }
    }
  }
  const pools = {
    sline_num: ['31,32,24,25,2B,2212,B0,2F,2C,2E,2D,28,29,5B,5D,61,41,3F,21,2044,3B,3A,A0,200D,301,200B,3042,1100,AC00,20,5F,2116,23', 21000, 10],
    sline_gen: ['61,41,20,28,29,5B,5D,A0,200B,200D,2060,301,D,A,85,2028,B,C,3042,4E00,3001,3002,AC00,1100,1161,11A8,1F600,1F3FB,1F1E6-1F1E8,2014,F0B,E01,E33,915,94D,93E,25CC,3C3,2026,3F,21,7C,A7,A9,FE0F,1F468,E0100,AD,2E80,FF5E,F3C,F3D', 23000, 10],
    sline_q: ['61,41,20,2D,28,29,5B,5D,22,27,AB,BB,2018,2019,201C,201D,FF02,FF07,A0,200B,200D,2060,301,D,A,85,B,C,3042,4E00,3001,3002,FF08,FF09,AC00,1100,1161,11A8,1F600,1F3FB,2010,2013,2014,F0B,E01,3C3,2026,3F,21,7C,AD,2E80,FF5E,3000,F3C,F3D,2E3A', 25000, 10],
    sline_h: ['61,41,5D0,5D1,20,2D,2010,2013,3C3,28,29,22,2C,2E,31,3F,3042,AC00,301,A0,200D', 27000, 10],
    sline_a: ['1B05,1B06,1B44,1B45,1B50,1BF2,A984,A9C0,A9D0,11003,11005,11046,25CC,61,20,28,1B35,2D,1100,1161,200D,301', 29000, 8],
  };
  function run(quick) {
    const nseq = quick ? 1000 : 20000;
    const it = new Intl.v8BreakIterator('en', { type: 'line' });
    const lines = [];
    for (const [tag, [spec, seed, max]] of Object.entries(pools)) {
      const p = pool(spec);
      seqs(lines, tag, nseq, nseq / 4, (i) => seqOf(p, seed + i, max), (s) => sizes(it, s));
    }
    return lines;
  }
  if (typeof Intl.v8BreakIterator !== 'function') {
    if (typeof process !== 'undefined') {
      process.stderr.write('no Intl.v8BreakIterator here (run it in Chrome)\n');
      process.exit(77);
    }
    return;
  }
  globalThis.runIcuLines = async (quick) => run(quick).join('\n');
})();
