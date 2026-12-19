# Topic: ot (read OpenType and TrueType fonts: `std.ot`)

`std.ot` reads the tables of a font file in place, with no copy, no recursion and no trust: every read is checked against the length of its table, a count never makes a loop longer than the table that holds it, and integers are all it computes, so the numbers are the same on every target. It is the base of the text stack: kerning, and the substitutions of `GSUB` (the Arabic shaper of `siq topic shape_ar` is built on them). No glyph outlines, no `GPOS` mark positioning yet. A font here is `Bytes` (`fs.read_bytes`, `asset`, a string).

```siqod run
use std.ot
fn main(){
let font=base64.decode_bytes("AAEAAAAGAIAAAwAAR1BPUwAAAAAAAABsAAAAUGNtYXAAAAAAAAAAvAAAADRoZWFkAAAAAAAAAPAAAAA2aGhlYQAAAAAAAAEoAAAAJGhtdHgAAAAAAAABTAAAAAxtYXhwAAAAAAAAAVgAAAAGAAEAAAAKAB4ALAABbGF0bgAIAAQAAAAA//8AAQAAAAFrZXJuAAgAAAABAAAAAQAEAAIAAAABAAgAAQAMAAQAAAABABIAAQABAAEAAQAC/9gAAAABAAMAAQAAAAwABAAoAAAABgAEAAEAAABBAFb//wAAAEEAVv///8D/rAABAAAAAAAAAAEAAAABAAAAAAAAXw889QAAA+gAAAAAAAAAAAAAAAAAAAAA/87/OAPoA4QAAAAIAAIAAAAAAAAAAQAAAyD/OABaA+j/zv/YA94AAQAAAAAAAAAAAAAAAAAAAAMB9AAAAoAAFAJYAAoAAFAAAAMAAA==").unwrap()
match ot.open(font){
ok(f)=>{
let a=f.glyph_for(65)
let v=f.glyph_for(86)
print("{f.units_per_em} units, {f.num_glyphs} glyphs, A is glyph {a}, V is glyph {v}")
print("advance of A {f.advance(a)}, kern A V {f.kern_pair(a,v)}, kern V A {f.kern_pair(v,a)}")
print("glyph for a space: {f.glyph_for(32)}")
}
err(e)=>print(e.text())
}
match ot.open(font[0..200]){
ok(_)=>print("opened")
err(e)=>print(e.text())
}
}
```

```output
1000 units, 3 glyphs, A is glyph 1, V is glyph 2
advance of A 640, kern A V -40, kern V A 0
glyph for a space: 0
cmap at 36: the table runs past the file (offset 188, length 52, file 200)
```

## Opening

- `ot.open(data) -> Res[Font, ot.Err]`; `ot.open_index(data, i)` is font `i` of a collection (`ttcf`), `ot.count(data)` how many fonts a file holds (1 for an sfnt, 0 for anything else). Versions `0x00010000`, `OTTO` (`f.is_cff`; no outlines are read) and `true` are accepted.
- `open` checks the directory (every table inside the file, at most 4,096 of them) and then `head`, `hhea`, `maxp`, `hmtx`, `cmap` (required), `OS/2` and `name` (optional, read leniently), `GDEF` and `GPOS` (their lists and counts must fit). `Err{table, offset, why}` names the table and the place in the file; `e.text()` is one line. Nothing is written to the font and nothing is kept but integers, so a `Font` is cheap to copy.
- Fields: `units_per_em`, `num_glyphs`, `x_min..y_max`, `loc_format`, `ascender`, `descender`, `line_gap` (`hhea`), `has_os2` with `typo_ascender`, `typo_descender`, `typo_line_gap`, `win_ascent`, `win_descent`, `x_height`, `cap_height`, `weight_class` (0 when absent), `cmap_format`. `f.family()`, `f.subfamily()` (name IDs 1 and 2, UTF-16 or Mac, "" when absent), `f.table_range("GSUB") -> Opt[(offset, length)]`, `f.table_tags()`.

## Lookups (each `!noalloc`: the compiler checks it, `compiler/tests/ot.rs` counts it; none traps whatever the bytes are)

```
glyph_for(cp) -> Int        cmap formats 0, 4, 6, 12, 13 (full Unicode first); 0 is .notdef; binary search
advance(g)  lsb(g)          hmtx: the last long metric serves the glyphs after it (numberOfHMetrics); 0 for a glyph the font lacks
glyph_class(g)              GDEF GlyphClassDef: 0 none, 1 base, 2 ligature, 3 mark, 4 component
mark_attach_class(g)        GDEF MarkAttachClassDef          mark_set_count()   in_mark_set(set, g) -> Bool
lig_caret_count(g)          LigCaretList: lig_caret_format(g, i) 1 coordinate, 2 contour point, 3 coordinate with a device table (skipped, but it must lie in GDEF)
lig_caret_value(g, i)       the coordinate in design units, or the point number for format 2
attach_point_count(g)  attach_point(g, i) -> Int (-1 when none)        AttachList
kern_pair(l, r) -> Int      GPOS pair adjustment, XAdvance of the first glyph, design units (negative = closer)
kern_placement(l, r) -> Int the XPlacement of the first glyph the same lookups give
```

- Absent means 0 (or -1 for `attach_point`): a font with no `GDEF` has class 0 everywhere, a structure that does not fit reads as absent. A glyph number outside the font, or a code point above U+10FFFF, is 0.
- `kern_pair` follows the `kern` feature of the `latn` script, else `DFLT` (default language system only), through lookup type 2 (pair adjustment, formats 1 and 2: a pair set by glyph, or a matrix of classes) and type 9 (extension) holding it. The lookups apply in index order and add; in one lookup the first subtable that holds the pair gives its value, as the specification says. Coverage formats 1 and 2, ClassDef formats 1 and 2 and the sizes of a `ValueRecord` (device and variation offsets are skipped) are handled; lookup flags and mark filtering do not matter between two spaced base glyphs. A font with no such feature kerns 0 (`f.kern_subtables()` is 0).
- Design units are `units_per_em` to the em: the pixels are `kern * size / units_per_em`, the rounding is the caller's (`std.ui` does not use this yet).

## GSUB (glyph substitution)

```
plan = f.gsub_plan(script_tag, lang_tag, spec) -> Res[GPlan, Err]     which lookups run, stage by stage
f.gsub_apply(plan, stage, mut buf) -> Res[Int, Err]                     substitutions made
f.gsub_has(script, lang, tag) -> Bool      f.has_class_defs()      buf = ot.GBuf{gid, cl, mask, cls, zw} (lists), buf.push(g, cl, mask, cls, zw)
```

`spec` lists stages as pairs `tag, bit` (a feature tag, the bit of `GBuf.mask` the glyphs of that feature have) ending each stage with `-1`. The plan takes the language system of `lang` (0: the default) of the script (else `DFLT`, `dflt`, `latn`) and, for each stage, the lookups of its features: once each, in the order of the lookup list, with the bits of every feature of the stage that lists the lookup. `gsub_apply` runs one stage: each lookup over the whole run, on the glyphs whose mask has a bit of the lookup. A font with no `GSUB` has empty stages.

Lookup types 1 (single, formats 1 and 2), 2 (multiple; an empty sequence takes the glyph out), 3 (alternate: the first), 4 (ligature), 5 and 6 (context and chaining context, formats 1, 2 and 3, backtrack nearest first), 7 (extension) and 8 (reverse chaining, run from the end). Flags: ignore bases, ligatures, marks, the mark filtering set, the mark attachment type (classes from `GDEF`; `GBuf.cls` for a font without them). Nested lookups go to depth 6; the records see the positions of the match as earlier records left them. `zw` 1 (ZWJ) is passed by nothing, `zw` 3 (ZWNJ) by contexts only (a ligature stops at it), `zw` 2 (other ignorable) always. A ligature merges the clusters of its parts (with the marks it skipped) into the least; glyphs of a multiple substitution keep the cluster and mask of the glyph. Not done: feature variations, the required feature of a language system on its own.

Limits: 4,096 lookups in a plan, 64 glyphs in a rule, work of 300 steps per glyph and lookup and a run of 32 times its first length: past them `Err`, never a trap (`compiler/tests/shape_gsub.rs`: 2,000 changed copies of small fonts of every lookup type and 1,000 of each of two real faces).

## Limits and cost

- Counts that a loop follows are bounded by the length of their table, and walks of the `GPOS` lists by 256 listed lookups and 1,024 subtables; a name is read up to 256 characters. The tests cut a font at every byte, put `0xFF` over each table, point offsets into themselves and run a seeded fuzz of 5,000 changes: a font or an `Err`, never a trap, none slow.
- The lookups allocate nothing (`siq profile --allocs` counts the same for 10 and 400,000 rounds). The library is shaken by use: a program that calls `glyph_for`, `advance` and `kern_pair` pays for those and for `open`, which checks every table: measured, 61,440 bytes more natively (53,248 to 114,688) and 57,384 on wasm; a lookup alone is a few hundred bytes. Read the font once, keep the `Font`.
- Checked against an independent reader on the faces of `std.ui` (every code point, every ASCII kern pair, every advance) and on fonts made byte by byte in the tests. `GSUB` is checked on made fonts of every lookup type and against a reference shaper on two real faces (`docs/arabic-validation.md`); no font tool is needed or used here.
- Not here yet: `GSUB`, mark and cursive positioning, Arabic joining, outlines and rasterizing, subsetting. They are the next steps of the shaping plan (`docs/tasks.md`).
