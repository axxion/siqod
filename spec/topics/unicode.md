# Topic: unicode

`std.unicode`: the Unicode database for text (`use std.unicode`): general category and other properties of a code point, the full case mappings (with Turkish and Azeri), case folding, normalization (NFC, NFD, NFKC, NFKD), grapheme clusters and display width (word, sentence and line breaks, `Alphabetic`, `Script` and `Numeric_Value` are in `siq topic unibreak`, bidirectional text in `siq topic bidi`). `Str` is UTF-8 and `Str.upper`/`lower` act on ASCII only; this module is the explicit, locale-free alternative. Pure Siqod: the tables are text in the library read in place (nothing is built at run time, and a program that does not call a function carries none of its table), so the answers are the same on the interpreter, every native target and `wasm`.

Source text (E0008, UTS #55, CVE-2021-42574): code is ASCII (E0001), comments and texts take any UTF-8 except the characters that change how a file reads without showing: bidirectional controls (U+061C, U+200E, U+200F, U+202A to U+202E, U+2066 to U+2069), invisible characters (U+200B to U+200D, U+2060 to U+2064, U+206A to U+206F, U+FEFF) and tag characters (U+E0000 to U+E007F). In a text or a char literal write one as the escape `\u{200D}` (an emoji with a joiner, a regional flag; `siq fix` does it and the value is the same), in a comment drop it. Line ends: the only ones are LF and CRLF; a lone CR, VT (U+000B), FF (U+000C), NEL (U+0085), LS (U+2028) and PS (U+2029) are E0008 in a comment, a text, a char literal and code (other tools show them as line breaks, so a comment could look like code or the reverse), the fix is the escape in a text, nothing in a comment, a LF or a space in code. `siq fmt` refuses such a file. U+200E, U+200F and U+061C are refused too, stricter than UTS #55. Diagnostics show them as `<U+202E>`.

```siqod run
use std.unicode

fn main() {
    print(unicode.upper("Straße"))
    print(unicode.lower("ΟΔΟΣ"))
    print(unicode.upper_tr("istanbul ığdır"))
    print(unicode.lower_tr("ISPARTA İZMİR"))
    print(unicode.casefold("Straße") == unicode.casefold("STRASSE"))
    let composed = unicode.nfc("e\u{301}")
    print("{composed} {composed.chars().len()} {unicode.nfd(composed).chars().len()}")
    print(unicode.nfkc("ﬁ ① Ａ"))
    let text = "e\u{301}🇹🇷👨\u{200D}👩\u{200D}👧\r\n각"
    print("{text.chars().len()} chars, {unicode.grapheme_count(text)} graphemes")
    for g in unicode.graphemes(text) {
        print("{g.chars().len()} {unicode.str_width(g)}")
    }
    print("{unicode.category('ğ')} {unicode.category('٣')} {unicode.digit_value('٣').unwrap()} {unicode.str_width("日本語")}")
}
```

```output
STRASSE
οδος
İSTANBUL IĞDIR
ısparta izmir
true
é 1 2
fi 1 A
12 chars, 5 graphemes
2 1
2 2
5 2
2 0
1 2
Ll Nd 3 6
```

## Case

```
unicode.upper(s)  lower(s)  title(s)  casefold(s)        full mappings of a text (it can get longer)
unicode.upper_tr(s)  lower_tr(s)  title_tr(s)  casefold_tr(s)     Turkish and Azeri
unicode.title_first(s)   the first character in title case, the rest as it is          unicode.eq_fold(a, b)   caseless and normalization-free match
unicode.upper_char(c)  lower_char(c)  title_char(c)  fold_char(c) -> Char     simple mappings: one code point
unicode.is_cased(c)  is_case_ignorable(c)
```

`upper("straße")` is `STRASSE`, `ﬁ` is `FI`, `ǆ` is `Ǆ`; `lower("İ")` is `i` and a dot above; a capital sigma is `ς` at the end of a word (after a cased letter, not before one, case-ignorable characters skipped) and `σ` elsewhere; `title` is Python's `str.title` (a letter after a cased letter is lower case, any other is title case: `they're` is `They'Re`, split words yourself or use `title_first`). `casefold` is the full folding for comparing (`ß` is `ss`); `eq_fold` also normalizes (NFD of the folding of the NFD), so `é` equals `E` plus a combining acute. The `_tr` forms: `i` is `İ`, `ı` is `I` in upper case; `I` is `ı`, `İ` is `i` in lower case, and `I` followed by a combining dot above (past marks that are neither starters nor above) is `i` with the dot dropped; folding takes `I` to `ı` and `İ` to `i`. Lithuanian rules and the locale-sensitive word break of `title` are not there. `i18n.upper("tr", s)` is the older table-free subset (Latin, Greek, Cyrillic); this module covers all of Unicode.

## Normalization

```
unicode.nfc(s)  nfd(s)  nfkc(s)  nfkd(s)    unicode.is_nfc(s)  is_nfd(s)  is_nfkc(s)  is_nfkd(s)
```

NFC composes (`é`), NFD splits and puts marks in canonical order, NFKC and NFKD also replace compatibility characters (`ﬁ` is `fi`, `Ⅳ` is `IV`, a full-width `Ａ` is `A`, `①` is `1`). Hangul is computed (a syllable and its jamo). Text below U+00C0 (NFD), U+00A0 (NFKD, NFKC) or U+0300 (NFC) is returned as it is without a scan. Compare or hash text in NFC when it comes from users: `é` can be one code point or two.

## Grapheme clusters

```
unicode.graphemes(s) -> List[Str]     unicode.grapheme_count(s)     unicode.grapheme_breaks(s) -> List[Int]   byte offsets from 0 to s.len
unicode.width(c) -> Int  0, 1 or 2     unicode.str_width(s) -> Int
```

The user-perceived characters of UAX #29: a letter with its marks, `\r\n`, Hangul written in jamo, a flag (pairs of regional indicators), an emoji with a skin tone, a variation selector or a zero width joiner sequence (a family), an Indic conjunct (`क्ष`), a prepended mark. Use them to move a cursor, cut text to a length or count what a person sees. `width` is the columns on a terminal: 0 for controls, marks, format characters (a zero width joiner) and the jamo that continue a Hangul syllable, 2 for East Asian Wide and Fullwidth (CJK, Hangul syllables, most emoji), 1 otherwise (ambiguous included). `str_width` is the sum over clusters of the widest code point, 2 for a cluster with U+FE0F or two regional indicators.

## Properties

```
unicode.category(c) -> Str  "Lu" "Ll" "Nd" "Zs" ...  "Cn" unassigned     unicode.combining_class(c) -> Int
unicode.is_letter  is_upper  is_lower  is_title  is_mark  is_digit  is_number  is_punct  is_symbol  is_control  is_space  (c) -> Bool
unicode.digit_value(c) -> Opt[Int]   0 to 9 for a decimal digit of any script
unicode.version()  "15.0.0"          unicode.grapheme_version()  "17.0"
```

`is_upper` and `is_lower` are the categories `Lu` and `Ll` (not the Unicode properties Uppercase and Lowercase, which also hold for `Ⅳ` or `ª`); `is_space` is the property White_Space (so is `c.is_whitespace()` of `Char`, without the module; `Char.is_space` is its ASCII part).

## Exactness

Unicode 15.0.0 (the version of Python 3.12's `unicodedata`, the source of the tables and, with its `str` methods, the independent check): category, combining class, decompositions, composition (the primary composites are the canonical pairs that `NFC` leaves composed: the exclusions are measured, not listed), simple and full case mappings, case folding, decimal digits and East Asian Width. For every code point and for 160,000 pseudo-random sequences the answers equal Python's (`compiler/tests/unicode`: blocks of 65536 code points compared by checksum, the four normalization forms, `upper`, `lower` with final sigma, `title`, `casefold`, category, combining class, digits). Cased and Case_Ignorable are not in `unicodedata`: they are measured from what CPython's `str.title` and `str.lower` do, which is what they use them for. Node's ICU (Unicode 17) is the check of the Turkish mappings, White_Space and the grapheme clusters, for every code point assigned in 15.0 and for sequences; the two Unicode versions differ for U+0295 and U+1171E (Cased, Case_Ignorable), U+019B, U+0264, U+A7D3 and U+A7D5 (an upper case added in 16), which the test leaves out.

Not exact: grapheme cluster data (Grapheme_Cluster_Break, Extended_Pictographic, Indic_Conjunct_Break) is not in Python, so it was read off node's `Intl.Segmenter` (Unicode 17.0, the rules of UAX #29 including GB9c for Indic conjuncts) by probing every code point; the segmentation is then Unicode 17's, and code points added after 15.0 that have a grapheme behavior are known to it although `category` says `Cn`. The simple mappings of the few characters whose full mapping is longer (`ᾳ` to `ᾼ`, `ẞ` folds to `ß`) follow the rules of the generator, and no file of the database was used to confirm them. `width` of an emoji sequence and of ambiguous characters is a convention (no terminal agrees). Not there: collation (sorting by the rules of a language: `i18n` has the locale names; compare normalized text for equality), bidi, Lithuanian case rules, character names (word, sentence and line breaks and the properties `Script`, `Alphabetic` and `Numeric_Value` are in `siq topic unibreak`). The tables (about 130 KB of text) are made by `compiler/tests/unicode/tools/gen_unicode.py` from Python and node with no download; a test makes them again and compares.
