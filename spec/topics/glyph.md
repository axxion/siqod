# Topic: glyph

`std.glyph`: text for games and menus on the pixel grid. A `glyph.Atlas` is built once from a `gfx.Font` (`gfx.Font.default()` is the bundled Noto Sans: Latin with the Turkish letters, Greek, Cyrillic; `Font.parse(bytes)` reads another TrueType file, also `comptime embed`) at one pixel size: each character of a set is rasterized by the coverage rasterizer of `std.gfx`, cut to its ink and packed with `std.atlas` into one 8-bit plane. Drawing copies those coverages in a colour, so a string is the same pixels anywhere on a surface, on the interpreter, natively (any thread count) and on wasm. Layout is by whole pixels (the advance of each glyph rounded to a pixel, kerning only when asked for), left to right; `std.gfx`'s `Canvas.text` is the vector path for large or moving text.

```siqod run
let a = glyph.Atlas.build(gfx.Font.default(), glyph.Opts.new(10).with_chars(glyph.chars_of("Güç 2D!"))).unwrap()
print("{a.len()} glyphs, line {a.line}, 'Güç 2D!' is {a.width("Güç 2D!")} pixels wide")
var p: plane.Plane[U8] = plane.Plane.new(48, 14, 4)
let _w = glyph.draw_plane(mut p, a, 1, 0, "Güç 2D!", gfx.Color.rgb(255, 255, 255))
for y in 0..14 {
    var row = ""
    for x in 0..48 {
        let c = p.at(x, y, 3)
        row = row + (if c > 160 { "#" } else if c > 40 { "+" } else { " " })
    }
    print(row.trim_end())
}
let box = glyph.Style.new(gfx.Color.hex(0xffffff)).with_box(40, glyph.Align.Center)
print("{a.wrap("Güç 2D! Güç", 40)} {a.measure("Güç 2D! Güç", box)} {a.quads("Güç", 5, 5, box).len()}")
```

```output
7 glyphs, line 14, 'Güç 2D!' is 37 pixels wide



     +                  +
  +##+#+  +++         +#+#+  ####+ +#
  #+     +  +   ++        #  #   #+ #
 +#     +#  ++ #+++      +#  #   ++ #
 ++  ##++#  ++++         #+  #   +# #
 +#   +++#  ++++        #+   #   ++ +
  #+  +++#  #++#       #+    #  +#
  +####+ ####+ +##+   +####  ####+ +#
                ++
                +#
                +
["Güç 2D!", "Güç"] (37, 28) 3
```

```
build     glyph.Atlas.build(font, glyph.Opts.new(size).with_outline(r).with_chars(codes)) -> Res[Atlas, Str]   size 1..=256, outline 0..=8 (the radius the atlas can draw), default set glyph.latin()
          (ASCII, Latin-1, Latin Extended-A, common punctuation, the euro: what the font lacks is left out; a space is always there)   glyph.range(lo, hi)   glyph.chars_of(text) -> codes
atlas     a.len()   a.has(code)   a.glyph(code) -> Opt[Glyph {code, x, y, w, h, ox, oy, adv}]   a.advance(code)   a.glyphs   a.fill, a.edge: plane.Plane[U8] (1 channel of coverage; edge only with an outline)
          a.w a.h (power of two)   a.ascent a.descent a.line (pixels)   a.to_text()   a missing character is drawn as `?` (nothing, with a space's advance, when the atlas has no `?`; a combining mark U+0300 to U+036F: nothing, no width); a tab is 4 spaces; other controls have no width
style     glyph.Style.new(color)  .with_scale(n) (1..=16, whole pixels, nearest)  .with_box(w, glyph.Align.Left|Center|Right) (wraps at w)  .with_align(al)  .with_outline(color)  .with_shadow(dx, dy, color)
          passes: all shadows, then all outlines, then all glyphs; an outline needs an atlas built with_outline (else it is ignored); the shadow is of the outline when there is one
draw      glyph.draw(mut cv, a, x, y, "text", color) -> width    glyph.draw_with(mut cv, a, x, y, text, style)    x, y is the top left of the text (first line), pixels of the surface, the transform of the canvas is ignored
          on a gfx.Canvas: its clip box, mask and colour space apply, blending is the canvas's (premultiplied)   glyph.draw_plane(mut p, a, x, y, text, color)   glyph.draw_plane_with(...): an RGBA plane.Plane[U8] (straight alpha, as to_png has it)
layout    a.width(text) (widest line, scale 1)   a.wrap(text, w) -> lines   a.lines(text, style)   a.measure(text, style) -> (w, h) at the style's scale and box   a.quads(text, x, y, style) -> [Quad {code, dx, dy, w, h, sx, sy, sw, sh}] (for a GPU: the rectangle of the atlas and where it goes)
```

- Lines end at `\n` (a `\r` is dropped); with a box width `w` they wrap at spaces (a word wider than the line is cut where it overflows, the spaces at a cut are dropped). `Align` puts a line's left edge, centre or right end in the box (`with_box`), or at the point `x` when there is no box (`with_align`: a menu title centred on the screen's middle). The centre is `(w - line) >> 1`, in whole pixels.
- Scale n is the picture at scale 1 with every pixel n times as large (so is the advance, the outline and the line height; a shadow offset is in surface pixels, give `n * dx` to keep it in proportion). An outline and a shadow reach past `measure`'s box.
- An atlas from `build` is fixed once built: list the characters a game shows (`glyph.chars_of` of its strings, `glyph.range(32, 126)`), one atlas for each size; building 300 glyphs takes some 30 milliseconds natively, seconds on the interpreter. Large or changing sets (CJK, user text) use `Atlas.dynamic`, which grows and evicts; bold, italic, runs of faces, kerning and baked atlases (`siq font bake`) are in `siq topic font`.
- In the frame loop of a window: build the atlas before the loop, `var cv = gfx.Canvas.on(gfx.Image { width: w, height: h, px: pixels })` over the pixels of a frame (`light.render` gives them), draw the score and the menu, `window.put_pixels(cv.pixels(), w, h, 0, 0)`. On an art frame's planes (`siq topic sprite`) draw after lighting, on the picture: text is not lit. `examples/snake` (score) and `examples/art/village_win` (clock) do this.
- Turkish: `ğ ü ş ı ö ç İ Ğ Ü Ş Ö Ç` are in `glyph.latin()` (Latin Extended-A); `s.len()`, `s[a..b]`, `s.chars()`, `s.rev()` count characters, not bytes. `Str.upper()`/`lower()` act on ASCII only (`"I".lower()` is `i`, `ı` and `ğ` are left alone): Turkish case is `i18n.upper("tr", "ışık")` = `IŞIK`, `i18n.lower("tr", "İSTANBUL")` = `istanbul` (`az` too; `"en"` is Unicode's default: `lower` of `İ` is `i` and U+0307). Text that may be decomposed (`g` and U+0306) goes through `glyph.compose(s)` first: the 161 compositions of Latin-1 and Latin Extended-A join (`ğ`, `ş`, `İ`, `ç`, `ö`, `ü`, ...); a combining mark an atlas lacks has no width and draws nothing. `Str` sorting is by code point (`ç` after `z`).
- `glyph.Text` is a laid-out text as a value, for menus, dialogue and text fields: `glyph.Text.new(family, runs, style)` (runs of faces and colours, a box width that wraps and aligns: the lines of `Family.quads`) or `glyph.Text.plain(atlas, "text", style)`. Indices are characters of the runs one after the other (`len()`; a `` is dropped, a line feed counts) and mean the place before that character; coordinates are pixels of the text at the style's scale, top left 0, 0 (add where it is drawn).
```
t.size() -> (w, h)   t.len()   t.line_count()   t.lines() -> [Str]   t.line_range(i) -> (start, end)   t.line_of(index) -> line   t.quads(x, y) -> [RunQuad]
t.hit_test(x, y) -> index of the nearest place (above: first line, below: last, left of a line: its start, right: its end)
t.caret_rect(index) -> Rect {x, y, w, h} (w is the scale, h a line)   t.selection_rects(a, b) -> [Rect] (one for each line touched, either order)
glyph.draw_text(mut cv, t, x, y) -> width   glyph.draw_text_plane(mut p, t, x, y)     the same pixels as draw_runs / draw_runs_plane
```
  A cut space and a line feed belong to no line: the place after the last character of a cut line is on that line, the place after the space on the next. Up in a field: `t.hit_test(c.x, c.y - t.line / 2)` of the caret `c`, down: `t.hit_test(c.x, c.y + t.line + t.line / 2)`. A `Text` keeps its family as it was: with a dynamic one, `prepare` the runs before `Text.new`. Line breaks are at spaces and line feeds; a word wider than the box is cut where it overflows (no hyphens, no other break rules).
- Bitmap pixel fonts are made the same way: `Font.parse` of a TrueType pixel font at its design size gives hard-edged glyphs. Not here: ligatures, right-to-left, colour emoji (kerning is optional: `with_kerning`).
- The pictures and numbers are tested against an independent Python mirror (`compiler/tests/art/tools/golden_glyph.py`): `siq topic plane` for `std.atlas`, `siq topic window` for the window.
- A copy of a `gfx.Font` is another handle to the same glyph cache. The interface font of `std.ui` (`siq topic ui`, Inter in `std.ui_font`) has tabular digits, a serifed I and a tailed l.
- `glyph.range(lo, hi)` takes code points 0 to 1114111; a bound outside traps.
