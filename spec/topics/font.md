# Topic: font

More of `std.glyph` (`siq topic glyph` is the atlas and the drawing): an atlas that grows and evicts for large or changing character sets, bold and italic, text in runs of faces, kerning, and atlases baked at build time. All of it is integers after the glyphs are cut, so the pixels are the same on the interpreter, natively (any thread count) and on wasm.

```siqod run
let font = gfx.Font.default()
var a = glyph.Atlas.dynamic(font, glyph.Opts.new(10), glyph.Dyn.new().with_grid(4, 1, 2)).unwrap()
print("{a.len()} glyphs, cell {a.cell()}, {a.w} by {a.h}")
for s in ["abc", "def", "ghijk", "abc"] {
    let n = a.prepare(s)
    print("{s}: {n} drawn, {a.len()} held, {a.w} by {a.h}, a {a.has(97)}")
}
```

```output
2 glyphs, cell (14, 18), 56 by 18
abc: 3 drawn, 5 held, 56 by 18, a true
def: 3 drawn, 8 held, 56 by 36, a true
ghijk: 5 drawn, 9 held, 56 by 36, a false
abc: 3 drawn, 9 held, 56 by 36, a true
```

```
dynamic   glyph.Atlas.dynamic(font, glyph.Opts.new(size).with_outline(r).with_chars(codes), glyph.Dyn.new().with_grid(cols, rows, max_rows).with_evict(true)) -> Res[Atlas, Str]
          an `Atlas` as `build` makes (same fields, same `quads`, `draw`, `draw_plane`), but empty: `with_chars` are drawn at the start (none: only `?` and the space)
prepare   a.prepare("text") -> how many glyphs were drawn anew (a call on a built atlas does nothing); call it before `quads`/`draw`/`width` of that text, e.g. once a frame with the text of the frame
          a.prepare_codes(list)   a.cell() -> (w, h) of one cell   a.generation: counts the changes of the planes (upload the plane to the GPU again when it moved)
styles    glyph.Opts.new(size).with_style(bold, italic)   a.bold  a.italic          kerning   .with_kerning(true)   a.kerned   a.kern(a, b) -> pixels   a.kern_text()
runs      glyph.Run.new("text").bold().italic().with_face(glyph.Face.BoldItalic).with_color(c)     glyph.Family.new(regular).with_atlas(face, atlas)   glyph.Family.build(font, opts)   glyph.Family.dynamic(font, opts, dyn)
          fam.prepare(runs) (a `var`)   fam.width(runs)   fam.lines(runs, style)   fam.measure(runs, style)   fam.quads(runs, x, y, style) -> [RunQuad {quad, face, run, color}]   fam.atlas(face)
          glyph.draw_runs(mut cv, fam, x, y, runs, style) -> width     glyph.draw_runs_plane(mut p, fam, x, y, runs, style)
bake      glyph_bake.bake(atlas, "source") -> Res[Bytes, asset.Err]   glyph_bake.load(bytes) -> Res[Atlas, Str]   glyph_fs.read(path)   glyph_fs.write(path, atlas, "source")   glyph.Atlas.from_parts(table, kern, bold, italic, kerned, fill, edge)
cli       siq font bake FONT.ttf|default -o OUT.sqa --size N [--outline R] [--chars TEXT] [--chars-file FILE] [--range 0x20-0x7e] [--bold] [--italic] [--kerning] [--std DIR]
```

## A dynamic atlas

Every glyph has a cell of the same size (`size + size / 4 + 2 * outline + 2` wide, more for bold and italic, the font's height tall; an ink larger than its cell is cut at it), in the order of the cells, row after row. When no cell is free a row is added at the bottom (`rows` doubles, up to `max_rows`): the plane grows and no glyph moves. When no row can be added, with `evict` the least recently used glyph gives its cell (a use is `prepare` meeting the glyph, counted per distinct character in order of first appearance, so the order of use is exact and has no ties; the `?` stays); without it the new glyph stays out and is drawn as `?`.

- A text never evicts its own glyphs: with more different characters than cells the last ones stay out. Size the atlas for one frame's text.
- The same texts in the same order give the same planes and table (`to_text` lists by code). A glyph is cut by the same code as `build` cuts it: the bitmaps are equal.
- Layout asks the atlas for advances: `prepare` the text first, or the characters count as `?`. A miss rasterizes one glyph; a hit costs a lookup.
- A dynamic atlas is an ordinary `Atlas` value: `quads`, `draw`, `draw_plane`, `glyph_bake.bake` (a snapshot) take it. `var a = ...; a.prepare(s)` changes `a` (copies are separate atlases).

## Bold and italic

There is no bold or italic face in the bundled font. `Opts.with_style(bold, italic)` makes them from the regular glyphs by integer rules (no rasterizer involved, written again in `tools/golden_glyph.py`): bold adds to each coverage the coverage of the `k = (size + 11) / 12` pixels to its left (at most 255) and widens the advance by `k`; italic shears the glyph about the baseline: a row whose middle is `d` pixels above it moves `d / 4` pixels to the right, in eighths of a pixel, mixing the two pixels it falls between with weights in eighths (rounded); the advance is the regular one. For a real face give the other font to `build` (`gfx.Font.parse(bytes)`, also `comptime embed`) and leave the styles off. `Family` holds the atlases of one size by face; a face with no atlas is drawn with the nearest (bold italic: bold, else italic, else regular).

```siqod run
let o = glyph.Opts.new(12).with_chars(glyph.chars_of("Hello bold and italic AT"))
let fam = glyph.Family.build(gfx.Font.default(), o).unwrap()
let runs = [glyph.Run.new("Hello "), glyph.Run.new("bold").bold(), glyph.Run.new(" and "), glyph.Run.new("italic").italic()]
let st = glyph.Style.new(gfx.Color.hex(0xffffff))
print("{fam.width(runs)} wide, {fam.measure(runs, st)}, {fam.quads(runs, 0, 0, st).len()} quads")
print("{fam.atlas(glyph.Face.Regular).width("bold")} {fam.atlas(glyph.Face.Bold).width("bold")} {fam.atlas(glyph.Face.Italic).width("bold")}")
let k = glyph.Atlas.build(gfx.Font.default(), o.with_kerning(true)).unwrap()
let p = glyph.Atlas.build(gfx.Font.default(), o).unwrap()
print("AT: {p.width("AT")} plain, {k.width("AT")} kerned ({k.kern(65, 84)} for A T)")
let bytes = glyph_bake.bake(k, "bundled").unwrap()
let back = glyph_bake.load(bytes).unwrap()
print("baked: {back.to_text() == k.to_text()} {back.fill.crc() == k.fill.crc()} {back.width("AT")}")
```

```output
113 wide, (113, 17), 18 quads
24 28 24
AT: 15 plain, 14 kerned (-1 for A T)
baked: true true 14
```

## Runs

A text is a list of `Run`s: each a piece of text in a face and, with `with_color`, its own colour (else the colour of the style). The runs are one text: they wrap at spaces across runs (a space belongs to the run it was written in), align, scale, get the outline and the shadow of the `Style` together, and `\n` ends a line wherever it is. One regular run lays out exactly as `Atlas.quads` does. A line is as tall as the tallest atlas's line and sits on the largest ascent. 

## Kerning

Off by default, so every layout above stays as it was. With `with_kerning(true)` the atlas keeps the font's pair values (`GPOS` `kern` pairs of the characters in the set, or a `kern` table) rounded to whole pixels (half up), and `width`, `wrap`, `measure`, `quads` add the value of the pair before the second glyph. No pair across a control character, a line end, or two faces of a `Family`; a character the atlas lacks (drawn as `?`) has no pairs. A dynamic atlas learns the pairs of the texts it is `prepare`d with (`kern` of a pair it has not seen is 0). `build` looks up every pair of the set (the square of its size): use a small set for kerning on the interpreter.

## Baked atlases

`glyph_bake.bake` puts the planes `fill` and `edge`, the table, the kerning pairs and the flags in a `std.asset` container (compressed, the same bytes on every target); `load` reads it back as an `Atlas` with no font and no rasterizer: the same table, planes and kerning, so the same pixels as the run-time path, and a start without rasterizing a glyph. `siq font bake` runs this at build time: it builds a small program on `std.glyph_fs.cli` for this system, runs it and removes it (`target/siq-font-bake`); the arguments reach it through a file, so non-ASCII `--chars` survive a Windows shell. `--chars-file` takes the characters a game's strings use (`siq font bake default -o ui.sqa --size 16 --outline 1 --chars-file strings.txt --kerning`). Load with `glyph_fs.read("ui.sqa")` (files; not on wasm), or embed it in the program: `glyph_bake.load(comptime embed("ui.sqa"))` (also on wasm), as the font itself can be: `gfx.Font.parse(comptime embed("f.ttf"))`.

The library cannot `comptime embed` the bundled font: the library inside the compiler is text and the compiler reads embeds for programs only, so `Font.default()` keeps its Base64 copy (`siq topic glyph`). A baked atlas needs neither.

- `Atlas.from_parts` rebuilds an atlas from `to_text()`, `kern_text()` and two planes (a hand-made container): `err` for a missing line, a glyph outside the planes, no space.
- Checked against a Python mirror (`compiler/tests/art/tools/golden_glyph.py more`, kerning by fontTools).
