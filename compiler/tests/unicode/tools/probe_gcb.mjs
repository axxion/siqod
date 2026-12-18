// Grapheme_Cluster_Break (and Indic_Conjunct_Break) of every code point, found by what node's Intl.Segmenter does with it:
// Python's unicodedata has no such property. Prints `ICU_VERSION UNICODE_VERSION` on the first line, then `start value` lines, a line
// where the value changes. value = gcb + 16 * incb (see gen_unicode.py).
// L, V and T are found by what they join with (U+1100, U+1161, U+11A8). gcb: 0 Other, 1 CR, 2 LF, 3 Control, 4 Extend, 5 ZWJ, 6 Regional_Indicator, 7 Prepend, 8 SpacingMark, 9 L, 10 V, 11 T, 12 LV, 13 LVT, 14 Extended_Pictographic.
// incb: 0 none, 1 Consonant, 2 Linker, 3 Extend.
const seg = new Intl.Segmenter('en', { granularity: 'grapheme' });
const one = (s) => {
  let n = 0;
  for (const _ of seg.segment(s)) {
    n++;
    if (n > 1) return false;
  }
  return true;
};
const S = (cp) => String.fromCodePoint(cp);
const RI = /^\p{Regional_Indicator}$/u;
const PICT = /^\p{Extended_Pictographic}$/u;
const KA = '\u{915}';
const VIRAMA = '\u{94D}';
const EMOJI = '\u{1F600}';
const ZWJ = '\u{200D}';
function gcb(cp) {
  if (cp === 0x0d) return 1;
  if (cp === 0x0a) return 2;
  if (cp >= 0xac00 && cp <= 0xd7a3) return 0; // syllables are computed
  const x = S(cp);
  if (RI.test(x)) return 6;
  if (PICT.test(x)) return 14;
  if (cp === 0x200d) return 5;
  const before = one('a' + x);
  const after = one(x + 'a');
  if (after) return 7;
  // L, V and T (the Hangul jamo and, since Unicode 16, the Kirat Rai vowel signs): what joins what.
  if (one(x + '\u{1100}')) return 9;
  if (one(x + '\u{1161}')) return 10;
  if (one(x + '\u{11A8}')) return 11;
  if (before) {
    return one(EMOJI + x + ZWJ + EMOJI) ? 4 : 8;
  }
  if (!one(x + '\u{301}')) return 3;
  return 0;
}
function incb(cp, g) {
  const x = S(cp);
  if (g === 0 && one(KA + VIRAMA + x)) return 1;
  if (g === 4 || g === 5) {
    if (one(KA + x + KA)) return 2;
    if (one(KA + VIRAMA + x + KA)) return 3;
  }
  return 0;
}
console.log(process.versions.icu + ' ' + process.versions.unicode);
let prev = -1;
const regions = [[0, 0x323af], [0xe0000, 0xe0fff]];
let next = 0;
const emit = (cp, v) => {
  if (v !== prev) {
    console.log(cp.toString(16) + ' ' + v);
    prev = v;
  }
};
for (const [lo, hi] of regions) {
  if (lo > next) emit(next, 0);
  for (let cp = lo; cp <= hi; cp++) {
    if (cp >= 0xd800 && cp <= 0xdfff) {
      emit(cp, 3);
      continue;
    }
    const g = gcb(cp);
    emit(cp, g + 16 * incb(cp, g));
  }
  next = hi + 1;
}
emit(next, 0);
