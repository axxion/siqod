# Topic: ui (placeholder)

The user-interface stack (`std.gfx`, `std.ui`, effect `!ui`) is being built (docs/ui-design.md, task 5.6). This sheet becomes the model's rules, the widget list and one worked screen when task 5.6w lands. Until then:

- `!ui` is the effect `std.ui` needs; a package must allow it in `[caps]`.
- `siq api std.gfx` lists what exists today (software rendering, images, paths); `siq api std.ui` lists the widgets when they exist.
- Build UI programs for a target with `siq topic targets`.
- A native window with a picture, keys and a mouse exists on Windows: `siq topic window` (`std.window`, the first stage of 5.6h).

## Text and games today (`std.gfx`, `std.web`)

- Text: `let font = gfx.Font.default()` (bundled Noto Sans: Latin, Greek, Cyrillic; no setup) or `gfx.Font.parse(comptime embed("my.ttf"))` (a `Res`: TrueType `glyf` fonts only). `cv.text(font, 16.0, x, baseline_y, "hi", color)` gives the width; `cv.text_top` takes the top of the line; `cv.paragraph(font, size, x, y, width, s, color)` wraps. `font.measure(s, size)`, `font.line_height(size)`, `font.ascent(size)`, `font.wrap(s, size, width)`, `font.x_at(s, size, i)` and `font.index_at(s, size, x)` (caret and click) answer without drawing. Kerning is applied; there is no shaping, bidi or hinting; the baseline is on the pixel grid and glyphs sit at quarter pixels, so a picture is the same bytes on every target. Glyphs are cached in the `Font` (a copy is another handle to it).
- A game in the browser (`siq topic targets`, `--target wasm --web`; `allow = ["web"]`): draw with `gfx.Canvas`, put the pixels on `web.canvas(w, h)` with `el.put_pixels(cv.pixels(), w, h, 0, 0)`, and run `web.frame_loop(|dt| ...)` (`dt` in seconds). Events: `el.on("pointerdown", || ...)`, `web.window_on("keydown", || ...)`, `web.document_on(...)`; inside a handler read `web.event_key()`, `event_code()`, `event_repeat()`, `event_x()` / `event_y()` (pixels of the canvas, however the page scales it), `event_button()`, `event_pointer_id()`, `event_wheel()`, `event_touches()`, or `web.current_event()`. Also `el.request_fullscreen()`, `el.request_pointer_lock()`, `web.device_pixel_ratio()`, `web.window_size()`. All of `std.web`: `siq topic web`.
- Shrinking an image: `draw_image` reads one point of the source, which aliases above about 2x. `cv.draw_image_box(img, x, y, w, h, alpha)` (also on `gfx.Scene`) averages the covered area first (`img.box_down(w, h)`, exact integers, the same everywhere); `img.mips()` and `img.level_for(w, h)` keep a chain for a picture drawn small and often.
- State shared by handlers and frames lives in `Shared[T]`; change a field in place with `s.update(|v| { var w = v; w.score += 1; w })` and take what a frame needs with `s.modify(|v| { var w = v; let out = w.keys; w.keys = []; (w, out) })`.
- Worked games: `examples/snake` and `examples/breakout` (rules in plain Siqod with tests, the page in `main.sq`).
