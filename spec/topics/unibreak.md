# Topic: unibreak

Where a word, a sentence or a line ends, and three more properties of a code point: `std.unicode` (`use std.unicode`; the case, normalization and grapheme parts are in `siq topic unicode`). UAX #29 word and sentence boundaries, UAX #14 line break opportunities, `Alphabetic`, `Script` and `Numeric_Value`. Pure Siqod, tables read in place (a program that calls `line_breaks` carries about 56 KB of table, `word_breaks` 25, `sentence_breaks` 24, `script` 14, `numeric_value` 18, `is_alphabetic` 7; the rest of the module costs nothing), the same answers on the interpreter, every native target and `wasm`.

```siqod run
use std.unicode

fn main() {
    let text = "Dr. Li's price: $3,500.25 (50% off)? No! See e.g. page 3.14."
    print(unicode.words(text).join("|"))
    for s in unicode.sentences(text) {
        print("[{s}]")
    }
    print(unicode.line_segments("A well-known 日本語 text (really).").join("|"))
    var cut = ""
    var width = 0
    for piece in unicode.line_segments("The quick brown fox jumps over the lazy dog") {
        if width + unicode.str_width(piece) > 16 {
            print(cut.trim_end())
            cut = ""
            width = 0
        }
        cut += piece
        width += unicode.str_width(piece)
    }
    print(cut)
    print("{unicode.script('é')} {unicode.script('я')} {unicode.script('日')} {unicode.script('1')} {unicode.is_alphabetic('é')}")
    print("{unicode.numeric_value('½').unwrap()} {unicode.numeric_value('Ⅻ').unwrap()} {unicode.numeric_value('千').unwrap()}")
    print("{unicode.line_must_breaks("a\nb\r\nc")}")
}
```

```output
Dr|Li's|price|3,500.25|50|off|No|See|e.g|page|3.14
[Dr. ]
[Li's price: $3,500.25 (50% off)? ]
[No! ]
[See e.g. page 3.14.]
A |well-|known |日|本|語 |text |(really).
The quick brown
fox jumps over
the lazy dog
Latin Cyrillic Han Common true
(1, 2) (12, 1) (1000, 1)
[0, 2, 5]
```

## Breaks

```
unicode.word_breaks(s)  sentence_breaks(s)  line_breaks(s) -> List[Int]    byte offsets from 0 to s.len; "" is [0]
unicode.word_segments(s)  sentences(s)  line_segments(s) -> List[Str]      the pieces between them, in order: they join back into s
unicode.words(s) -> List[Str]          the word segments that hold a letter (Alphabetic) or a number: no spaces, no punctuation
unicode.line_must_breaks(s) -> List[Int]    only the required breaks: after \n, \r\n, \r, a vertical tab, a form feed, U+0085, U+2028, U+2029
```

An offset is always the start of a character; a piece is a candidate: a text editor puts pieces on a line while they fit (`str_width` of a piece with its trailing spaces, as in the example) and cuts where `line_must_breaks` says. A line break can fall inside a grapheme cluster (between a Latin letter and an emoji modifier), so move a cursor with `graphemes`, not with these.

Words (UAX #29): `can't`, `3.14`, `1,000`, `a_b`, `a.b` and `e.g` are one segment; a space, a punctuation mark, a line end and a symbol are segments of their own (`"a  b"` is `a`, two spaces, `b`); a flag is one segment; Katakana runs together; `\r\n` is one. The standard cuts Chinese, Japanese (but not Katakana), Thai, Lao, Khmer and Burmese text between every character and knows no dictionary: `日本` is two words here (ICU in browsers and in node uses a dictionary and gives `日本` as one), so use it for Latin, Greek, Cyrillic, Hebrew, Arabic, Indic and Korean text and expect characters elsewhere. Sentences (UAX #29): after `.`, `?`, `!` and the full stops of other scripts with the closing quotes and spaces that follow, and at a line end; not after `3.14`, not after `e.g.` or `one.` when a lower case letter follows, so `Mr. Smith` is two sentences and `Hello world. ok` is one: there is no list of abbreviations. Lines (UAX #14, strict): after a space (the spaces stay on the piece they end), after a hyphen, between ideographs and next to a dash; never before `.`, `,`, `)`, `!` or a combining mark, nor after `(`; `$1,000.50`, `(3)` and `50%` stay whole; a Hangul syllable written in jamo, a flag, a no-break space and a word joiner are not cut. Thai, Lao, Khmer and Burmese words are not found (the standard needs a dictionary: the pieces are the characters), and a break is allowed between any two Japanese or Chinese ideographs.

## Properties

```
unicode.is_alphabetic(c) -> Bool       the property Alphabetic: letters, and the marks and numerals that belong to words (`ª`, `Ⅳ`, the vowel signs of Devanagari)
unicode.script(c) -> Str               Script by its long name: Latin Greek Cyrillic Han Hiragana Katakana Hangul Arabic Hebrew Devanagari Thai ...; Common (digits, spaces, most punctuation), Inherited (combining marks), Unknown (unassigned)
unicode.numeric_value(c) -> Opt[(Int, Int)]    Numeric_Value as a numerator and a denominator: ٣ is (3, 1), ½ is (1, 2), ⑩ is (10, 1), 千 is (1000, 1), the Tibetan half is (-1, 2); none for the rest
unicode.word_class(c)  sentence_class(c)  line_class(c) -> Str    Word_Break, Sentence_Break and Line_Break as the standards name them: "ALetter", "Numeric", "ATerm", "Close", "AL", "ID", "OP", "BA", "SA" ...
unicode.break_version()  "17.0.0"      unicode.line_version()  "16.0.0"
```

`line_class` is the class in the data (`AI`, `SG`, `XX`, `SA`, `CJ` as they are; the algorithm reads them as `AL`, `AL`, `AL`, `CM` for marks and `AL` otherwise, and `NS`).

## Exactness

The tables are not in Python or node, so they come from files that were on the machine (nothing is downloaded): Word_Break, Sentence_Break and Alphabetic of Unicode 17.0.0 from the Rust crate `unicode-segmentation` 1.13.3 in the cargo registry, Line_Break, Script and Numeric_Value of Unicode 16.0.0 from Perl's `unicore`; `compiler/tests/unicode/tools/gen_break.py` reads them and `gen_unicode.py` writes `unicode_data.sq`. Checks (`compiler/tests/unicode`, equal on every target): the official WordBreakTest and SentenceBreakTest of 17.0.0 (1,944 and 512 tests, the crate carries them), the crate itself on 20,000 random sequences for each of words, sentences and lines, node's `Intl.Segmenter` for every code point in context and on sequences (not for the code points ICU cuts by its own rules: full stops and colons between letters, the scripts of its dictionaries), Chrome's `Intl.v8BreakIterator` for lines (`tools/golden_icu_line.js`, needs Chrome), and Python's reading of the sources for every code point. Lines: the official LineBreakTest.txt of 16.0.0 passes in full (16,672 tests; the word, sentence and grapheme files run too, with the few tests that differ by Unicode version listed in `conformance.sq`); besides, the crate `unicode-linebreak` (Unicode 15.0, so its pools hold no text that LB15a to LB15d, LB19, LB19a, LB20a, LB21a, LB25 and LB28a changed) and ICU in Chrome (`Intl.v8BreakIterator`, Unicode 17: pools of numbers, of quotation marks with East Asian text, of Hebrew letters and hyphens, of Balinese and Javanese Aksara, of ordinary text) agree with this implementation on 20,000 random sequences each, and the rules of 15.1 and later were written from the text of UAX #14 and settled against ICU where the crate has none. The one disagreement left is a Hebrew letter followed by a break-after character that is not a hyphen (`HL SHY`): ICU does not cut after it, this library (Line_Break 16.0.0, where LB21a is `HL (HY | BA outside East Asia) x`) does; Unicode 17 narrows it to the hyphens, a class this data does not have, and the pools avoid it. Not there: collation (6.6c3: the UCA needs the DUCET weight table, some 30,000 entries and the contractions, and no copy of it was on the machine; probing `Intl.Collator` gives an order of single code points but no weights, expansions or contractions), bidi (UAX #9), dictionary word breaks, tailored breaks of a language, `Script_Extensions`, character names.
