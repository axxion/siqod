# Topic: ui

`std.ui` (5.6f): a toolkit with a retained tree behind plain calls. One look (light, dark, high contrast), every widget keyboard-operable with a role and a name, the same bytes on every target. Needs `[caps] allow = ["ui"]`; widget calls are `!ui`.

```siqod
use std.ui
use std.ui_widgets
use std.ui_paint
var n=0
var name="Ada"
let u=ui.Ui.new(360,640)
u.begin()
with u.pad(24).gap(12).col(){
u.title("Hello")
u.input("Name",mut name)
if u.primary("Add"){
n+=1
}
u.label("{n} added")
}
u.finish()
print(u.render(2).width)
print(u.dump())
```

- A frame is `u.begin()`, widget calls, `u.finish()`; the program owns the loop. Input is queued (`pointer_move/down/up`, `wheel`, `key_down(code,mods)`, `text_input`, `advance(ms)` is the only clock) and resolved at the next `begin` against the tree the user saw. A widget call returns what happened (`Bool`); editing is a `mut` argument. `Ui` is a handle (copies share the context), so `with u.col(){ }` closes its container; the plain form is `u.col()` ... `u.close()`.
- Containers: `col row stack grid(n) card scroll(name) group(name)`; `list(name,n,row_h)` and `table(name,heads,widths,n)` build only the rows on screen: `for i in u.rows().0..u.rows().1`. Overlays: `dialog(title,mut open)`, `alert(...)` (role alertdialog, modal; mark the safe choice `u.safe().button("Cancel")`), `toast(msg)`; a `select` opens its menu itself.
- Style chain before a widget (reset after it): `w h min_w max_w min_h max_h pad(n) pad_xy gap grow shrink align justify wrap size muted disabled(b) invalid(b,msg) busy(b) hidden(b) untrusted() key(k)`. Units are logical pixels on a 4 px grid; `ui_node.START CENTER END STRETCH BETWEEN`. Children of a column fill its width unless they are text, buttons or boxes.
- Widgets: `label paragraph title heading caption divider space spacer badge(text,tone) spinner(name) icon(glyph,name)`; `button primary danger ghost icon_button(name,glyph)`; `toggle check radio radio_group(name,opts,mut sel) slider(label,mut v,lo,hi) progress(label,pct) input secret select(label,opts,mut sel) tabs(name,names,mut sel) item(label,selected) table_row(cells,selected)`. A `secret` value never appears in the tree, a dump or the picture. Every widget shows normal, hover, pressed, focused (2 px ring), disabled, invalid and busy.
- Look: type 12 14 16 20 24 32 (body 16), spacing 4 8 12 16 24 32 48, radii 0 4 8 16, one accent, text 4.5:1 and control borders 3:1 in every theme (`ui_theme.Theme.light() dark() contrast()`, `u.set_theme(t)`), controls 40 px (`u.set_touch(true)`: 48), no gradients, one soft shadow for overlays only.
- Drawing: `u.render(scale)` (1 or 2) gives a `gfx.Image`; `u.repaint(img,scale)` redraws only `u.damage()` and equals a full render byte for byte. Coordinates are scaled, never the canvas, so text stays sharp. `ui.Ui.lean(w,h)`: `new` with Regular only, no Hebrew: 190 KB less.
- Tests, with no window: `u.tap("Save")`, `u.hover_on(name)`, `u.key_press("Tab")`, `u.text_input(s)`, `u.find(name)`, `u.all(role)`, `u.has(text)`, `u.dump()` (text tree: role "name" = "value" [states] (bounds); `dump_agent()`: no bounds, `#ref`), `u.audit()` (U0301 unnamed, U0302 name lacks the shown text, U0303 icon without description). Names are capped at 256 bytes and shown with hidden characters escaped.
- One path for pointer and tree: `u.act(snapshot,id,action,n,s,origin)` (`ui_node.A_ACTIVATE A_FOCUS A_SET A_INC A_DEC A_SCROLL A_DISMISS A_TEXT A_KEY`; `A_SET` takes `n` for a slider (in range), a switch or check box (0 or 1), a radio, tab, item or row (1), a select (the index) and `s` for a text field (the whole value, replacing it); `A_TEXT` types `s` into a field; `ui_node.supports(node, action, n)` is the table) is refused as `Stale` (the tree changed: `u.snapshot()`), `Missing`, `Disabled`, `Hidden` or `Obscured` (a hit test at the node's centre does not find it) and otherwise does what a click or key would; an action the node does not take is `Unsupported`, so `Ok` always means a widget took it (an action no widget took is a line of `u.problems()`). Disabled and hidden nodes are unreachable. `u.untrusted()` marks content from outside; descendants inherit the lowest origin and nothing raises it. A destructive look (`danger`) is a hint for people, not an authority for an agent.
- Lint (`std.ui_lint`, `siq ui check`): `ui_lint.check(u)` gives findings from the boxes and from what the painter draws, one line each: `U0405 error #ref button "Save": ... fix: ...`. Errors (fail a build): U0402 text overlap, U0405 clipped box or cut text, U0406 contrast (4.5:1 text, 3:1 marks, from the drawing itself), U0407 target under 32 px (44 touch), U0410 covered control, U0411 no focus ring. Warnings: U0401 near-miss alignment, U0403 touching text, U0412 reflow at 320 px (`ui_lint.reflow`), U0421 type sizes, U0424 two primary buttons, U0425 radii, U0426 left edges, U0432 grid. Boxes are advance boxes, not ink. `siq ui check [file.sq] [-- args]` builds and runs a program with `lint`; `ui_lint.screen(name,w,h,theme,touch,body)` checks a body at its size and at 320.
- Scale, density, motion: `u.set_text_scale(100..200)` grows type sizes, line heights and the controls that hold text (a 4 px grid is kept; icons and boxes stay); `u.set_density(ui_theme.COMPACT|COMFORT|TOUCH)` gives 32, 40 or 48 px controls (`set_touch(true)` is TOUCH); `u.set_reduce_motion(b)`. Motion is data for the first animation: `ui_theme.FAST/BASE/SLOW` (100, 200, 300 ms), `Curve.standard()/enter()/exit()` with `.at(t)`, `ui_theme.duration(step, reduce, movement)`. The gallery has cells for 200% text, 320 px wide (`sheet_reflow`) and compact.
- Type: Inter (SIL OFL, `std.ui_font`: `regular()` 400 and `semibold()` 600, Latin, Greek, Cyrillic, tabular digits, serifed I, tailed l) for text, SemiBold for titles, headings, button labels and badges; `gfx.Font.default()` stays Noto Sans. A program that uses `std.ui` carries about 100 KB more than with Noto; one that does not, nothing.
- Right to left: `u.set_rtl(true)` mirrors the layout (a row starts at the right, `START` is the right edge, a check box or switch comes before its label on the right, sliders and bars fill from the right, `ui_node.mirrored_icons()` are drawn mirrored), a text with Hebrew letters is measured with `ui_font.hebrew()` (letters only, no points) and drawn in the visual order of `unicode.bidi_reorder_with`. Not yet: Arabic (its letters join: a shaper is a later stage, so it draws as boxes), the caret of a field over right-to-left text, wrapped Hebrew paragraphs.
- Not yet: a window or the event loop of a platform (`siq topic window`), animation, images, IME, selectable text, screen-reader adapters (5.6g to 5.6q).

## Text and games today (`std.gfx`, `std.web`)

- Text: `let font = gfx.Font.default()` (bundled Noto Sans: Latin, Greek, Cyrillic; no setup) or `gfx.Font.parse(comptime embed("my.ttf"))` (a `Res`: TrueType `glyf` fonts only). `cv.text(font, 16.0, x, baseline_y, "hi", color)` gives the width; `cv.text_top` takes the top of the line; `cv.paragraph(font, size, x, y, width, s, color)` wraps. `font.measure(s, size)`, `font.line_height(size)`, `font.ascent(size)`, `font.wrap(s, size, width)`, `font.x_at(s, size, i)` and `font.index_at(s, size, x)` (caret and click) answer without drawing. Kerning is applied; there is no shaping, bidi or hinting; the baseline is on the pixel grid and glyphs sit at quarter pixels, so a picture is the same bytes on every target. Glyphs are cached in the `Font` (a copy is another handle to it).
- A game in the browser (`siq topic targets`, `--target wasm --web`; `allow = ["web"]`): draw with `gfx.Canvas`, put the pixels on `web.canvas(w, h)` with `el.put_pixels(cv.pixels(), w, h, 0, 0)`, and run `web.frame_loop(|dt| ...)` (`dt` in seconds). Events: `el.on("pointerdown", || ...)`, `web.window_on("keydown", || ...)`, `web.document_on(...)`; inside a handler read `web.event_key()`, `event_code()`, `event_repeat()`, `event_x()` / `event_y()` (pixels of the canvas, however the page scales it), `event_button()`, `event_pointer_id()`, `event_wheel()`, `event_touches()`, or `web.current_event()`. Also `el.request_fullscreen()`, `el.request_pointer_lock()`, `web.device_pixel_ratio()`, `web.window_size()`. All of `std.web`: `siq topic web`.
- Shrinking an image: `draw_image` reads one point of the source, which aliases above about 2x. `cv.draw_image_box(img, x, y, w, h, alpha)` (also on `gfx.Scene`) averages the covered area first (`img.box_down(w, h)`, exact integers, the same everywhere); `img.mips()` and `img.level_for(w, h)` keep a chain for a picture drawn small and often.
- State shared by handlers and frames lives in `Shared[T]`; change a field in place with `s.update(|v| { var w = v; w.score += 1; w })` and take what a frame needs with `s.modify(|v| { var w = v; let out = w.keys; w.keys = []; (w, out) })`.
- Worked games: `examples/snake` and `examples/breakout` (rules in plain Siqod with tests, the page in `main.sq`).
