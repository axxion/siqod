# Arabic shaping: how it is validated

The Arabic shaper (`std.shape_ar`, item 9.815 of `docs/tasks.md`) is checked against three things: rules written from the Unicode data by code that shares nothing with it, fonts made byte by byte, and the output of a reference shaper on real faces. This page says what each covers and how to make the third, because that one needs a program and fonts that are not in the tree.

## What runs without anything private

- **T0**, the joining forms and the order of marks of 66 code point sequences (`compiler/tests/shape_ar/t0.txt`, `src/t0.sq`). The golden lines are written by `tools/gen_t0.py` from `ArabicShaping.txt`, `UnicodeData.txt` and `PropList.txt` of the Unicode Character Database 16.0.0 (`SIQ_UCD=dir`; the test `t0_is_what_the_generator_writes` compares them when the files are there). The mark order is the steps of UAX #53: canonical order, the shadda first, then the modifier combining marks that begin the marks of class 230 and of class 220.
- **GSUB on made fonts** (`compiler/tests/shape_gsub`): every lookup type (1 to 8, extension included), formats 1 to 3 of the contexts, the lookup flags (ignore marks, ligatures, the mark filtering set, the mark attachment type), nested lookups that add or remove glyphs, joiners, masks, stages, the fallback to the Presentation Forms, composites; and a seeded fuzz of 2,000 changed copies of such fonts.
- **GPOS on fonts made by a font library** (`gpos_fonts.txt`, `gpos_cases.txt`, `src/gpos_cases.sq`, `tools/gen_gpos_cases.py`): ten small fonts whose tables a library encodes from feature-file text (so the encoder is not the reader's), the numbers of the reference shaper for 2,332 runs of fixed and seeded texts (default features, and `curs`, `kern`, `mark`, `mkmk` switched off one at a time: 65 of 412 toggled runs change with `kern` off, 112 with `mark`, 26 with `mkmk`, 136 with `curs`; 340 runs are left-to-right Latin ones through the positioning calls alone, which tests `rtl` false, with and without the flag `RightToLeft` of the cursive lookup; 24 switch on a feature of the font in `GSUB` and `GPOS`, `shape_font_on`). Pair adjustment of both formats, single, every ValueRecord bit, extension, cursive attachment with and without `RightToLeft`, mark to base (anchor formats 1 to 3), mark to ligature, mark to mark with a filtering set and an attachment type, contexts and chained contexts with nested lookups, lookups ordered so that a mark attaches before the glyph it hangs on, a font without `GDEF`, joiners: all six numbers and the cluster equal in every record. A seeded fuzz of 4,000 changed copies of these fonts (and of 4,000 of the two real faces, `GPOS` included) shapes or gives an `Err`.

## The golden file of a reference shaper

The tests that compare with real faces read two environment variables and say "skipped" without them:

- `SIQ_ARABIC_FONTS=dir`: a directory with the two faces (`Amiri-Regular.ttf` and `NotoSansArabic-Variable.ttf`; for a variable face the default instance is read).
- `SIQ_ARABIC_GOLDEN=file` (and `SIQ_ARABIC_GOLDEN2` for the second set below): a golden file turned into lines by `compiler/tests/shape_gsub/tools/golden_to_tsv.py` (with `--pos` for the positions).
- `SIQ_ARABIC_GOLDEN3=file`: random strings made by `compiler/tests/shape_gsub/tools/gen_golden_random.py fontdir count seed` (the default run and `curs`, `kern`, `mark`, `mkmk` switched off, on both faces).

Run them with `cargo test --release --test shape_gsub two_real_faces` (the seed compiler as in `CONTRIBUTING.md`).

### Format (JSON Lines, one object per sample)

```
{"id":"ar-0007","font":"Face-Regular.ttf","font_sha256":"<64 hex digits>","upem":1000,
 "cps":[1576,1604,1575],"script":"arab","lang":"ARA ","dir":"rtl","cluster_level":0,
 "features":[],"shaper":"<name and version>","order":"logical",
 "g":[{"gid":0,"cl":0,"ax":0,"ay":0,"dx":0,"dy":0}]}
```

`cps` are decimal code points. `g` lists the glyphs of the run; with `"order":"visual"` they are in the order a right-to-left run is drawn (the first glyph is the last character's), with `"logical"` the first glyph is the first character's. `gid`, `cl` (cluster), `ax ay` (advance), `dx dy` (offset) are integers in font design units (`upem` to the em), no floats. Record the font hash and the shaper version in every line: a different version makes a different file, and a difference between two versions is read, not hidden. `cluster_level` is the cluster mode the shaper was asked for: 0 puts a mark in the cluster of its letter (the files here use it, and `shape_font` is called with `OPT_GRAPHEME_CLUSTERS` to match), 1 gives each character its own.

The comparison order is the glyph ids and clusters first (`GSUB`, what `shape_font` makes), then advances, then offsets (`GPOS`, step 4 of the plan). With `golden_to_tsv.py --pos` four more columns follow (`ax ay dx dy`: advances and offsets), and the tests compare all six numbers of every glyph.

### Making the file

With the reference shaper's command line tool (`<shaper>` is its name, `<face>` a font file):

```
<shaper> --font-file=<face> --unicodes="U+0644,U+064E,U+0627" --direction=rtl --script=arab \
         --language=<tag> --cluster-level=0 --font-size=upem --output-format=json
<shaper> --version
```

or the same calls through its library for the whole list of sequences. Take the sequences from `compiler/tests/shape_ar/t0.txt` (66) and from sentences of your own; a sample of vocalised running text is the most useful (every letter in every form, all the common marks), then the cases a sentence does not reach: single letters, ZWJ and ZWNJ, Persian, Urdu and Kurdish letters, digits mixed with Latin, and the language tags `URD `, `SND `, `KUR `, `ARA `. Put the tag you used in `lang`. Hash each face with `sha256sum`.

### State of the check

First set (`SIQ_ARABIC_GOLDEN`): 80 samples (40 vocalised sentences, two faces, no language tag): the same glyph ids, clusters, advances and offsets, sample by sample (80 of 80, six numbers each); the greeting of the single-line reference file is reproduced by the naskh face (the sans face is not the one that made it: glyph numbers differ).

Second set (`SIQ_ARABIC_GOLDEN2`, the file has `example_group`, `language`, `cluster_level` and the features switched off): 3,840 records = 91 examples (the 66 sequences of `t0.txt`, 10 lines mixing Arabic, Latin and digits, 5 Persian, 5 Urdu, 5 Sorani Kurdish sentences) x two faces x the language tags that apply (`ar`, and `fa`, `ur`, `ckb`, `ps`, `syr`, `nqo`) x runs (default; one feature switched off in turn: `ccmp locl isol fina medi init rlig calt liga kern mark mkmk curs`; cluster level 0 and 1). The run is `shape_font_off`, the tag mapped to the OpenType language system (`ARA `, `FAR `, `URD `, `KUR `, `PAS `, `SYR `, `NKO `), cluster level 1 as `shape_font` without `OPT_GRAPHEME_CLUSTERS`. Result: 3,808 of 3,840 records equal in glyph ids AND clusters; the 32 others are the one known difference below. Per group and face: the 66 sequences 2,528 of 2,560 (98.75%), the mixed lines, the Persian, Urdu and Sorani sentences 320 of 320 each (100%), for both faces. A face that lacks a code point gives glyph 0 for it in both, and the same run.

What the toggles validate: with a stage switched off the glyph ids still equal the reference for `ccmp`, `fina`, `medi`, `init` and `rlig`, the stages that change the output of these faces (switching them off changes 95, 174, 98, 173 and 132 of the 240 records of a face), so each of those stages is checked on its own. `locl`, `isol`, `calt`, `liga` and `curs` change nothing in these two faces on this corpus (the faces have no `isol` feature at all): nothing validates those stages here, and `locl` with a language tag is untested. Positions (step 4) are compared in every record, in all six numbers: the three positioning stages `kern`, `mark`, `mkmk` change 34, 116 and 20 of the 240 toggled records (naskh face 14, 18 and 9 of 120, sans face 20, 98 and 11 of 120) and each is validated alone by its toggled run; `curs` changes none (0 of 240: the sentences do not reach the cursive lookup of the naskh face, the sans face has none). Cluster level 1 differs from level 0 in 46 of 240 default records of a face, and all of them agree.

Result for the positions, by group and face (default run / `kern` off / `mark` off / `mkmk` off, over the languages and cluster levels; records equal in glyph ids, clusters, advances and offsets): the 66 sequences 237 of 240 / 79 of 80 / 79 of 80 / 79 of 80 on each face; the mixed Arabic, Latin and digit lines, the Persian, Urdu and Sorani sentences 30 of 30 / 10 of 10 / 10 of 10 / 10 of 10 on each face. Overall 3,808 of 3,840 records; the 32 others are the known difference below (their glyph ids already differ, so no positions are compared).

Third set (`SIQ_ARABIC_GOLDEN3`): 500 random strings (letters, marks, tatweel, joiners, spaces and Latin letters) on each face, shaped with the default features and with each of `curs`, `kern`, `mark`, `mkmk` off: 5,000 of 5,000 records equal in all six numbers and the cluster. Switching a stage off changes, of the 500 strings of a face: naskh face `curs` 4, `kern` 30, `mark` 349, `mkmk` 102; sans face `curs` 0, `kern` 58, `mark` 469, `mkmk` 265. So the cursive lookup of the naskh face is exercised by only 4 strings, and the other cursive paths are validated on the made fonts above.

What the data taught `GPOS` (all in the code and the sheets, each found by a record that differed): the vertical offset of a glyph attached to a base, ligature or mark, or by a cursive connection, is settled when the lookup that attached it ends (a later lookup that moves the base does not move it, and a mark attached before the mark it hangs on keeps none of that mark's vertical offset), the horizontal offsets follow the chain at the end; YAdvance is not applied in horizontal text; a mark-to-base lookup passes over a later part of a multiple substitution its Coverage lacks; the ligature id and parts that a ligature or multiple substitution leaves decide the component of a mark on a ligature and which marks are alike; a ZWJ or ZWNJ is passed in the backtrack and lookahead of a context but not in its input (the first versions of `GSUB` passed a ZWNJ in the input: 20 of 5,000 random records showed it).

Known differences:

1. An alef, the superscript alef (U+0670) and a maddah (U+0653) in a row: the reference composes the alef with the maddah across the superscript alef into U+0622. `shape_font` does not: UAX #53 says an implementation may not, and the reference's own source notes that its renumbering of the marks makes it do so for some obscure sequences. 32 records of the second set (16 per face).
2. Left to the made fonts, because neither face does it by `GSUB`: the lam-alef ligature (both faces keep two glyphs, as the reference does), the Presentation Forms fallback, composites a face lacks.
3. Not done, not compared: a font with no `GPOS` (the reference then places marks by the boxes of the glyphs, which needs outlines; here the marks only lose their advance), vertical text, the ligature components of the lam-alef ligature that the Presentation Forms fallback makes.

Not done: `stch`, the required feature of a language system, `GSUB` feature variations (the default instance is read), the fallback ligatures of three letters.
