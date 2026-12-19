# Topic: gpos (glyph positions from the `GPOS` table: `std.ot`)

`GPOS` gives the advance and the offset of each glyph of a run: pair kerning, single adjustments, cursive joins, and marks placed on bases, ligatures and other marks. `std.ot` applies it on integers in font units, the same numbers on every target; it follows `GSUB` (`siq topic ot`) and `std.shape_ar.shape_font` (`siq topic shape_ar`) runs both for Arabic.

```siqod run
use std.ot
fn run(f: ot.Font, cps: List[Int]) -> ot.GBuf {
    var buf = ot.gbuf()
    for cp in cps {
        let g = f.glyph_for(cp)
        buf.push(g, 0, 1, f.glyph_class(g), 0)
    }
    f.gpos_start(mut buf)
    let plan = f.gpos_plan(ot.tag("latn"), 0, [ot.tag("kern"), 1, ot.tag("mark"), 1, -1]).unwrap()
    f.gpos_apply(plan, 0, false, mut buf).unwrap()
    f.gpos_finish(false, mut buf)
    buf
}

fn main() {
    let f = ot.open(base64.decode_bytes("AAEAAAAMAIAAAwBAR0RFRgAWAAUAAALcAAAAGkdQT1M0syqjAAAC+AAAAKxPUy8yQXhEkgAAAUgAAABgY21hcANvA7MAAAG8AAAASGdseWb/aihFAAACEAAAAGRoZWFkLbltkgAAAMwAAAA2aGhlYQMtAbMAAAEEAAAAJGhtdHgG4AAAAAABqAAAABJsb2NhADwAWgAAAgQAAAAMbWF4cAAHAAUAAAEoAAAAIG5hbWUAmVzIAAACdAAAADxwb3N0ALgAfAAAArAAAAAsAAEAAAABAACyFy68Xw889QADA+gAAAAA50yWVAAAAADnTJZUAAAAAAAKAAoAAAADAAIAAAAAAAAAAQAAAyD/OAAAAoAAAP/2AAoAAQAAAAAAAAAAAAAAAAAAAAQAAQAAAAUAAwABAAAAAAACAAAAAAAAAAAAAAAAAAAAAAADAksBkAAFAAQAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAEEAAAAAAAAAAAAAAAA/Pz8/AAAAQQMBAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAACAAAgH0AAACgAAAAmwAAAAAAAAAAAAAAAAAAgAAAAMAAAAUAAMAAQAAABQABAA0AAAACAAIAAIAAABBAFYDAf//AAAAQQBWAwD////A/6wAAAABAAAAAAAEAAAABAADAAAACgAUAB4AKAAyAAEAAAAAAAoACgACAAAxNTMKCgAAAQAAAAAACgAKAAIAADE1MwoKAAABAAAAAAAKAAoAAgAAMTUzCgoAAAEAAAAAAAoACgACAAAxNTMKCgAAAQAAAAAACgAKAAIAADE1MwoKAAAAAAQANgABAAAAAAABAAEAAAABAAAAAAACAAEAAQADAAEECQABAAIAAgADAAEECQACAAIABFRSAFQAUgACAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAUAAAAkADkAjQBDAAEAAAAMAAAAAAAAAAEAAQAEAAEAAQADAAMAAAABAAAAEAAYAAoAAgAgACgAAURGTFQAFgACa2VybgAibWFyawAoACAAAAACAAAAAQAmAAQAAAABACoAAAABAAAAAAABAAEAAP//AAIAAAABAAEAGAAEAAAAAQAeAAEAHgAmAAEALgAYAAEAAQABAAEAAv+wAAIAIAAmAAEAAgADAAQAAQACAAEAAgACAAAAFgAAABwAAQFAAvgAAQEsAwIAAQB4ArwAAQBkArI=").unwrap()).unwrap()
    let av = run(f, [0x41, 0x56])
    print("A V: advances {av.xa}")
    let ac = run(f, [0x41, 0x301])
    print("A acute: advances {ac.xa}, offset of the mark {ac.xo[1]} {ac.yo[1]}")
}
```

```output
A V: advances [560, 620]
A acute: advances [640, 0], offset of the mark -440 60
```

## The calls

```
plan = f.gpos_plan(script, lang, spec) -> Res[GPlan, Err]     as `gsub_plan`: tags and bits, `-1` ends the one stage
f.gpos_start(mut buf)                                         after the substitutions: xa = advance from hmtx, ya xo yo = 0
f.gpos_apply(plan, 0, rtl, mut buf) -> Res[Int, Err]          the lookups, in the order of the lookup list, each over the whole run
f.gpos_finish(rtl, mut buf)                                   attached glyphs take the offsets of what they hang on
```

`buf` is an `ot.GBuf` (`gid cl mask cls zw`, `cls` from `GDEF` as in `GSUB`), in logical order; `rtl` says the run is right to left. After `gpos_start` it also has `xa ya xo yo`: advance and offset of each glyph, in design units, with the offsets still relative to the glyph attached to until `gpos_finish`. What a shaper does to the advances (marks with no width, joiners) it does before `gpos_finish`. `open` reads only the `kern` lookups: a font whose other `GPOS` lookups are broken opens, and `gpos_plan` or `gpos_apply` gives the `Err`. `gpos_apply` returns how many subtables acted.

## The lookups

- 1 single and 2 pair (formats 1 and 2) apply a ValueRecord: XPlacement and YPlacement move the glyph, XAdvance widens the advance; YAdvance (the advance of vertical text) and the device and variation offsets are read past. A pair goes on after its second glyph when that glyph has a record of its own, else from it.
- 3 cursive: the entry anchor of the glyph meets the exit anchor of the one before. In a right-to-left run the earlier glyph is shifted and its advance cut; the flag `RightToLeft` of the lookup says which of the two is the parent (the one the other's height follows); a glyph that gets a new parent reverses the chain it was in.
- 4 mark to base, 5 mark to ligature, 6 mark to mark: the mark goes to the anchor of its class on the nearest base (not a mark), the component of the ligature it sat on (`GBuf.lp`, else the last one) or the mark before it (the flags of the lookup but not the ignore flags apply; both marks belong to one ligature component or one base). Anchor formats 1 to 3: the coordinates only.
- 7 and 8 contexts, 9 extension: as in `GSUB`, the nested lookups are positioning lookups.
- Skipping: the flags of the lookup (ignore bases, ligatures, marks, the mark filtering set, the mark attachment type), `GDEF` classes; ZWNJ and the other default ignorable glyphs are always passed, a ZWJ unless the feature has the bit `ot.POS_MANUAL_JOINERS` in its `spec` entry (`mark`, `mkmk` in Arabic) and in the backtrack and lookahead of a context.

## What the reference shaper does, and so does this

- The vertical offset of a glyph that is attached (to a base, ligature or mark, or by a cursive join) is settled when the lookup that attached it ends: a later lookup that moves the base does not move the mark, and a mark attached to a mark that is attached only later keeps no offset of the second. The horizontal offsets follow the chain in `gpos_finish`, which adds the advances in between.
- A mark-to-base lookup passes over a later part of a multiple substitution that its Coverage lacks, and takes the part before.
- A mark-attaching lookup that fails for a glyph leaves it to the next lookup, which may attach it elsewhere; the last that acts wins.

## In the Arabic shaper

`shape_font` positions after `GSUB`: the advance of each glyph is its `hmtx` advance, then the lookups of `abvm blwm curs dist kern`, and `mark mkmk` (which do not pass a ZWJ), run in the order of the lookup list over all glyphs; then marks (class mark of `GDEF`, else of Unicode) get advance 0, joiners advance and offset 0, and attached glyphs take the offsets of their bases (`ot.gpos_finish`, right to left). `xa ya xo yo` are the reference shaper's `x_advance y_advance x_offset y_offset` of the same run in cluster level 0 and logical order. A font with no `GPOS` has only the advances and the zero-width marks; the placing of marks by glyph boxes that the reference shaper does then is not done (no outlines are read).

## Limits and checks

A structure that does not fit inside a subtable makes only that subtable not apply; a plan that does not fit, or work past 300 steps per glyph and lookup, is an `Err`. Every offset is checked against the table; 4,000 changed copies of the made fonts and 4,000 of the two real faces shape or give an `Err`, never a trap. Checked against a reference shaper (`docs/arabic-validation.md`): 5,000 random strings on two faces and 3,840 + 80 sentences, each positioning stage alone, and 2,332 records on ten made fonts of every lookup type, left to right too; the numbers equal. Not done: vertical text, positions of fonts without `GPOS` (marks then keep zero width and no offset), feature variations, the ligature components of the fallback ligatures of `shape_ar`.
