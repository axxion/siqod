// The lines `src/main.sq icu` must print (`expected_icu.txt`), made by Node's ICU (`Intl.PluralRules`, `Intl.NumberFormat`,
// `toLocaleUpperCase`: CLDR data), independent of `std.i18n`. `node tools/golden_i18n.js > expected_icu.txt`; the lists are those of
// `src/main.sq`. Written for Node 24 (ICU 78, CLDR 48).
const zlib = require('zlib');

const PLURAL = 'en de nl sv fi et gl ur it ca es fr pt tr hu el bg az nb no nn da is hi bn fa ru uk pl cs sk ro ar he lt lv sl hr sr bs ja zh ko vi th id ms'.split(' ');
const SAMPLES = '0 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 19 20 21 22 23 24 25 26 31 32 35 42 51 52 61 62 71 72 81 91 99 100 101 102 103 104 105 111 112 113 114 121 122 1000 1001 1000000 2000000 1000001 0.0 0.5 0.1 1.0 1.1 1.5 2.0 2.5 3.5 5.0 10.0 11.5 12.0 21.0 21.5 22.5 1.00 1.10 0.00 2.10 100.0 101.5 1.2 5.1 0.21'.split(' ');
const ORDINAL = 'en sv it ca fr hu ro vi ms uk de tr ru'.split(' ');
const ORD_N = [...Array(41).keys(), 100, 101, 102, 103, 111, 112, 113, 121, 122, 123, 1000, 1001];
const NUMBER = 'en ja zh ko th ms de nl it ca gl es pt tr el az da ro is hr sr bs vi id sl sv fi nb no nn lt ru uk cs sk et hu bg pl lv fr hi'.split(' ');
const NUMS = ['0', '7', '-5', '1234', '12345', '123456', '1234567', '1234567.891', '-0.5', '0.05', '100000000', '-1234.50', '99999', '1000.0', '0.00'];
const CASE_LANGS = 'en tr az de ru uk pl'.split(' ');
const STRINGS = ['istanbul ığdır IŞIK İ ı I i', 'Straße ß ſ ÀÉÎÕÜ àéîõü ÿŸ ŁÓDŹ łódź ĳĲ', 'Ωμέγα ΩΜΈΓΑ ωμέγα άέήίόύώ', 'Привет Мир ЁЖ ёж ѐ ў', 'µ ÿ Ÿ'];

function fd(text) {
  const i = text.indexOf('.');
  return i < 0 ? 0 : text.length - i - 1;
}

for (const l of PLURAL) {
  const out = [];
  for (const t of SAMPLES) {
    const v = fd(t);
    const pr = new Intl.PluralRules(l, { minimumFractionDigits: v, maximumFractionDigits: v });
    out.push(`${t}=${pr.select(Number(t))}`);
  }
  console.log(`p ${l} ${out.join(' ')}`);
}
for (const l of ORDINAL) {
  const pr = new Intl.PluralRules(l, { type: 'ordinal' });
  console.log(`o ${l} ${ORD_N.map(n => `${n}=${pr.select(n)}`).join(' ')}`);
}
for (const l of NUMBER) {
  const out = [];
  for (const t of NUMS) {
    const v = fd(t);
    out.push(`${t}=>${new Intl.NumberFormat(l, { minimumFractionDigits: v, maximumFractionDigits: v }).format(Number(t))}`);
  }
  console.log(`n ${l} ${out.join(' | ')}`);
}
for (const l of CASE_LANGS) {
  for (const s of STRINGS) {
    console.log(`u ${l} ${s} => ${s.toLocaleUpperCase(l)}`);
    console.log(`l ${l} ${s} => ${s.toLocaleLowerCase(l)}`);
  }
}
// Every character of the ranges `std.i18n` maps (Basic Latin to Latin Extended-A but U+0149, Greek U+0386 to U+03CE but U+0390 and U+03B0,
// Cyrillic U+0400 to U+0481 and U+048A to U+04BF): the lines `CODE UPPER LOWER` of the characters that change, as the code points, and
// their count and CRC-32.
function supported(c) {
  return (c >= 32 && c <= 383 && c !== 329) || (c >= 902 && c <= 974 && c !== 912 && c !== 944) || (c >= 1024 && c <= 1153) || (c >= 1162 && c <= 1215);
}
for (const l of ['en', 'tr']) {
  let text = '';
  let count = 0;
  for (let c = 32; c < 1280; c++) {
    if (!supported(c)) continue;
    const s = String.fromCodePoint(c);
    const u = s.toLocaleUpperCase(l), lo = s.toLocaleLowerCase(l);
    if (u !== s || lo !== s) {
      count++;
      text += `${c} ${[...u].map(x => x.codePointAt(0)).join(',')} ${[...lo].map(x => x.codePointAt(0)).join(',')}\n`;
    }
  }
  console.log(`r ${l} ${count} ${zlib.crc32(Buffer.from(text, 'utf8'))}`);
}
