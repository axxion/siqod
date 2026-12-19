# Topic: shape_ar (Arabic shaping: joining, mark order, the stages of `GSUB`: `std.shape_ar`)

`std.shape_ar` shapes Arabic. Without a font: for a run of code points each character's contextual form (`isol`, `init`, `medi`, `fina`; for Syriac alaph `med2`, `fin2`, `fin3`), the marks of a cluster in the order UAX #53 asks for, the lam-alef pairs, and the OpenType features each character takes. With one (`shape_font`, below): glyphs from the `GSUB` of the font (`siq topic ot`). Integers only; the same answers on every target. Positions (`GPOS`) are step 4 of the plan, `docs/tasks.md` 9.815.

```siqod run
use std.shape_ar

fn main() {
    // beh, fatha, hamza above, lam, shadda, alef, space, beh, ZWNJ, beh
    var cs = shape_ar.codes("\u{628}\u{64E}\u{654}\u{644}\u{651}\u{627} \u{628}\u{200C}\u{628}")
    var info = cs.map(|_| 0)
    let n = shape_ar.shape(mut cs, mut info)
    print("{n} characters")
    for i in 0..n {
        let f = shape_ar.form_name(info[i] & 7)
        let flags = (if info[i] & 8 != 0 { "p" } else { "-" }) + (if info[i] & 16 != 0 { "n" } else { "-" }) + (if info[i] & 128 != 0 { "L" } else { "-" }) + (if info[i] & 256 != 0 { "A" } else { "-" })
        print("{cs[i].hex()} {f} {flags}")
    }
    var mk = cs.map(|_| 0)
    shape_ar.masks(info, 0, n, 0, mut mk)
    var names: List[Str] = []
    for k in 0..20 {
        if mk[0] & (1 << k) != 0 {
            names.push(shape_ar.feature_name(k))
        }
    }
    print(names.join(" "))
    print("{shape_ar.type_name(shape_ar.joining_type(0x640))} {shape_ar.group_name(shape_ar.joining_group(0x644))} {shape_ar.type_name(shape_ar.joining_type(0x64E))}")
    var syr = shape_ar.codes("\u{715}\u{710} \u{712}\u{710}\u{712}")
    var si = syr.map(|_| 0)
    shape_ar.analyze(syr, mut si)
    print(si.map(|v| shape_ar.form_name(v & 7)).join(" "))
}
```

```output
10 characters
628 init -n--
654 none ----
64e none ----
644 medi pnL-
651 none ----
627 fina p--A
20 none ----
628 isol ----
200c none ----
628 isol ----
locl ccmp init rlig calt rclt liga curs kern mark mkmk
C Lam T
isol fin3 none init med2 isol
```

The hamza went before the fatha (the marks were reordered by `shape`), the lam and the alef are flagged as a pair (`L`, `A`) and not merged, and the ZWNJ made the last two letters isolated.

## The calls

```
joining_type(c) joining_group(c)   Int, !noalloc: JT_U 0, JT_T 1, JT_R 2, JT_L 3, JT_D 4, JT_C 5; JG_NONE 0, JG_ALEF 1, JG_LAM 2, JG_ALAPH 3, JG_DALATH_RISH 4
type_name(t)  group_name(g)  group_count()  codes(s)->List[Int]
analyze(cs, mut out) -> n   analyze_range(cs, lo, hi, mut out)    the info of each character into `out` (made by the caller); -1 if it does not fit
reorder_marks(mut cs) -> runs changed        shape(mut cs, mut out): reorder_marks then analyze
feature_mask(info, options)   masks(info, lo, hi, options, mut out)   feature_name(k)  feature_names()  form_name(f)
```

`analyze`, `reorder_marks`, `shape`, `feature_mask` and `masks` are `!noalloc`: they read a `List[Int]` of code points and write into lists the caller made. A value that is not a Unicode scalar (negative, a surrogate, above U+10FFFF) is a non-joining character: no trap.

## What `info` holds

Bits 0 to 2: the form (0 none, 1 isol, 2 init, 3 medi, 4 fina, 5 med2, 6 fin2, 7 fin3). Then `JOINS_PREV` 8, `JOINS_NEXT` 16, `LAM` 32 and `ALEF` 64 (the joining group), and `LAM_ALEF_LAM` 128 and `LAM_ALEF_ALEF` 256 on the two characters of a pair: a character of group Lam followed, past transparent marks, by one of group Alef. The pair is only reported (`rlig` forms it).

## The joining rules (Unicode 16 chapter 9, in logical order)

- The table is ArabicShaping.txt: Joining_Type U, T, R, L, D, C and the 105 groups, for every script it lists (Arabic, Syriac, N'Ko, Mandaic, Mongolian, Adlam, ...). What it does not list is T if it is Mn, Me or Cf, else U. So the bidi isolates are U (the file says so), the other bidi controls, ZWSP, the Arabic letter mark and the combining grapheme joiner are T. 6,312 bytes. Only Arabic and Syriac forms have features here; for other scripts the tags are the same rule and no more.
- A transparent character has form none and is skipped when looking for the neighbours. A character joins the one before it when it is R, D or C and that one is L, D or C; joins the next one when L, D or C and that one is R, D or C. D and C (tatweel) are `isol`, `init`, `medi` or `fina` by what they join; R is `fina` or `isol`; L is `init` or `isol`.
- U (a space, a digit, hamza, ZWNJ, Latin) has form none and ends the join. ZWJ has form none and joins both neighbours (`ZWJ beh` is `fina`, `beh ZWJ` is `init`, `alef ZWJ` stays `isol`).
- Alaph (group Alaph, right-joining): `fina` when it joins the letter before and the word ends, `med2` when it joins and the word goes on (the next character that is not transparent is not U). At the end of a word after a right-joining letter that does not join it: `fin3` after dalath or rish (group Dalath_Rish), else `fin2`; in any other place `isol`.

## Marks

`reorder_marks` puts each run of marks (combining class not 0) in the order of UAX #53 (AMTRA): by class, stably, the shadda first; then the modifier combining marks (U+0654, 0655, 0658, 06DC, 06E3, 06E7, 06E8, 08CA, 08CB, 08CD to 08CF, 08D3, 08F3) that begin the marks of class 230, then those that begin the marks of class 220, in front of everything. So `alef fatha hamza-above` is `alef hamza-above fatha`, `beh fatha shadda` is `beh shadda fatha`, and canonically equal spellings give one order. A modifier mark behind another mark of its class stays. U+08D9 counts as a mark below (its class is a recorded mistake). A starter ends a run, so ZWJ, ZWNJ and CGJ keep marks apart. Classes: `std.unicode` (15.0) plus the 12 code points of 16.0; a run longer than 64 stays.

## Shaping with a font

```
shape_font(font, cps, lang, options) -> Res[Shaped, ot.Err]     Shaped{gid, cl, fallback}: glyphs in logical order, each with its cluster
stage_spec(options)                                              the stages as `ot.gsub_plan` takes them
```

`font` is an `ot.Font` (`siq topic ot`), `lang` the tag of a language system (`ot.tag("URD ")`) or 0. The steps: composites (U+0622 to U+0626, 06C0, 06C2, 06D3) are split when the font lacks the glyph and made from a letter and the mark after it when it has it; marks are ordered; joining forms; characters become glyphs; then the stages of `GSUB`, each a pass over the whole run, a stage's lookups in the order of the lookup list (once each), only on glyphs whose character takes the feature: `rvrn`; `rtla` `rtlm`; `ccmp` `locl` (one stage); `isol`, `fina`, `fin2`, `fin3`, `medi`, `med2`, `init` (one stage each); `rlig`; `calt`; `liga` `clig` `mset` `rclt` `abvm` `blwm`. `cswh` and `dlig` only with `OPT_DISCRETIONARY`. A font with none of `isol fina medi init` gets the Presentation Forms after `rlig`: each letter takes the glyph of the form it has (U+FE70 to FEFF, FB50 and on, from the table `fb_table`), lam and alef become the lam-alef glyph (isolated or final) if the font has U+FEF5 to FEFC. Joiners and other default ignorable characters end as the glyph of the space (as nothing if the font has none; `OPT_KEEP_IGNORABLES` 4 keeps their glyphs).

Clusters: `cl[i]` is the index in `cps` of the first character the glyph stands for; they never decrease; a ligature takes the least of its parts, marks that were reordered share one. `OPT_GRAPHEME_CLUSTERS` 8 gives a mark or joiner the cluster of the character before it (cluster level 0). An `Err` names the table that did not fit or a lookup past its work limit; nothing traps.

Checked against a reference shaper on two faces (`docs/arabic-validation.md`): 3,920 records (vocalised, Persian, Urdu, Kurdish, Latin and digits, ZWJ, ZWNJ, language tags, each stage off in turn) give its glyph ids and clusters, except one sequence it composes where UAX #53 says not to (32 records). Not checked: `locl`, `isol`, `calt`, `liga` (the faces do not use them), a lam-alef ligature (neither face has one). Not done: `stch`, the required feature of a language system, 3-letter and shadda-vowel Presentation Form ligatures, feature variations.

## Features (data)

`feature_mask` gives bit k for the k-th tag of `feature_names()`: `locl ccmp isol fina fin2 fin3 medi med2 init rlig calt rclt liga dlig cswh mset curs kern mark mkmk`. Every character takes `locl ccmp rlig calt rclt liga kern mark mkmk`, the feature of its form, `curs` if it joins a neighbour; `dlig cswh` with `OPT_DISCRETIONARY` (1), `mset` with `OPT_LEGACY` (2). The bit order is not the order of application: the stages above are. `locl` depends on the language system; `med2 fin2 fin3` are of `syrc`.

## Cost

Measured natively (x64): 1 MB of Arabic takes 43 ms to `shape` (21 ms `analyze`, 1 ms the masks); the functions without a font allocate nothing (`siq profile --allocs`); a program that uses them is 22,528 bytes larger natively and 20,035 on wasm.
