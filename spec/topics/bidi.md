# Topic: bidi

The Unicode Bidirectional Algorithm (UAX #9) in `std.unicode` (`use std.unicode`; the rest of the module is in `siq topic unicode` and `siq topic unibreak`): which characters run right to left, the embedding level of each, and the order a line is drawn in. Text mixing Hebrew or Arabic with Latin, numbers and brackets is stored in logical (typing) order; a renderer needs the levels or the visual order. Pure Siqod on tables read in place (Unicode 16.0.0, `unicode.bidi_version()`), the same answers on the interpreter, every native target and `wasm`.

```siqod run
use std.unicode

fn main() {
    let text = "abc \u{5D0}\u{5D1}\u{5D2} def"
    print("{unicode.bidi_levels(text)}")
    print("{unicode.bidi_order(text)}")
    print(unicode.bidi_reorder(text))
    let hebrew = "(\u{5D0}\u{5D1}) 12"
    print("{unicode.bidi_paragraph_level(hebrew)} {unicode.bidi_levels(hebrew)}")
    print(unicode.bidi_reorder(hebrew))
    print(unicode.bidi_reorder_with(hebrew, 0))
    let quote = "a\u{2067}\u{5D0}b\u{2069}c"
    print("{unicode.bidi_levels(quote)}")
    print("{unicode.bidi_class('\u{627}')} {unicode.bidi_class('7')} {unicode.bidi_class('\u{2067}')} {unicode.bidi_mirror('(')}")
}
```

```output
[0, 0, 0, 0, 1, 1, 1, 0, 0, 0, 0]
[0, 1, 2, 3, 6, 5, 4, 7, 8, 9, 10]
abc גבא def
1 [1, 1, 1, 1, 1, 2, 2]
12 (בא)
(בא) 12
[0, 0, 1, 2, 0, 0]
AL EN RLI )
```

## Functions

```
unicode.bidi_class(c) -> Str            the Bidi_Class: L R AL EN ES ET AN CS NSM BN B S WS ON LRE LRO RLE RLO PDF LRI RLI FSI PDI
unicode.bidi_paragraph_level(s) -> Int   0 or 1 for the first paragraph (P2, P3): the first strong character, isolates skipped; 0 if none
unicode.bidi_levels(s) -> List[Int]      the embedding level of every character: even is left to right, odd right to left
unicode.bidi_order(s) -> List[Int]       the indexes of all the characters in visual order, left to right as drawn
unicode.bidi_reorder(s) -> Str           s in visual order, the characters of right-to-left runs replaced by their mirror image
unicode.bidi_mirror(c) -> Char           Bidi_Mirroring_Glyph: `(` for `)`, `<` for `>`, `«` for `»`; c itself without one
unicode.bidi_levels_with(s, dir)  bidi_order_with(s, dir)  bidi_reorder_with(s, dir)    dir 0: left to right, 1: right to left, 2: first strong
```

Indexes count characters (`Str.chars()`), not bytes. `dir` any other than 0 or 1 is 2. The one-argument forms take the paragraph level from the text (the direction of a text field with no setting of its own); `_with` is for a known base direction (a Hebrew interface: 1).

## What is done

- The explicit levels and the isolates: embeddings and overrides (LRE RLE LRO RLO PDF), isolates (LRI RLI FSI PDI, FSI looks at what is inside it), the depth limit of 125 with the overflow counters, matching isolate initiators and PDIs.
- The weak types W1 to W7 (marks, European and Arabic numbers, separators and terminators), N0 (paired brackets: 63 deep, `〈` U+2329 equal to U+3008), N1, N2, I1 and I2, run on each isolating run sequence.
- L1: separators, and white space and isolate controls before them or at the end of the line, go back to the paragraph level. L2: reordering. L4: the mirror images, in `bidi_reorder`.
- A text is cut into paragraphs after each paragraph separator (class B: `\n`, `\r`, U+0085, U+2029; `\r\n` is one separator); each has its own level, takes the separator with it, and is one line. `bidi_levels` and `bidi_order` give the paragraphs one after the other.
- The characters the algorithm removes (X9: BN, `LRE LRO RLE RLO PDF`: joiners, the soft hyphen, the embedding controls) take the level of the character before them: `bidi_order` and `bidi_reorder` keep them beside it (no width, so a ZWJ still joins an emoji sequence), and they do not change the order of the others.

## What is not

- Shaping (joining Arabic letters, ligatures) and L3 (combining marks over a reversed base) are the renderer's. Breaking a text into lines is `unicode.line_breaks`: run the functions above on the text of each line.
- Unassigned code points have the class of their block (DerivedBidiClass: AL in the Arabic blocks, R in the Hebrew ones, ET in the currency block, BN for noncharacters).
- `Bidi_Mirrored` without a mirror glyph (`∑`) is not a property here: `bidi_mirror` returns the same character.

## Cost

A program that calls `bidi_class` carries about 16 KB, `bidi_levels` 45 KB (`bidi_order` and `bidi_reorder` share it, the latter adds the 3 KB mirror table), nothing for a program that does not call them. The tables are 6.2 KB of classes, 1.2 KB of brackets and 3.4 KB of mirrors.

## Checked against

The Rust crate `unicode-bidi` 0.3.18 (Unicode 16.0.0: the class of every code point but 3,970 unassigned ones it has no default for, and 360,000 random texts of every class, with the base direction automatic, left to right and right to left, brackets, isolates, overrides and nesting past 125), Chrome's layout (ICU: the visual order of 6,000 texts; it differs in 16 texts nested over 70 deep and in the pairs of U+2329 and U+232A), and cases written by hand. The crate puts the paired brackets of `a א RLI ا PDI ( 1 )` on the wrong side (it looks for the strong type before a bracket only in its own level run, not in the isolating run sequence): UAX #9, ICU and this module agree. The official BidiTest.txt and BidiCharacterTest.txt were not on the machine.

## After the order

The forms of Arabic letters (initial, medial, final, isolated), the order of the marks above and below them and the features a shaper asks of a font are `siq topic shape_ar` (`std.shape_ar`); they are computed on the logical text, before this algorithm reorders a line.
