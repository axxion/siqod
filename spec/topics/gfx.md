# Topic: gfx (drawing with `std.gfx`)

`gfx.Canvas` draws into RGBA pixels the same on every target; `std.ui` hands one to a program through `u.canvas` (`siq topic ui`). Text and fonts: `siq topic ui` (Text and games today); a decoded file is a `png.Image` (`siq topic png`).

- Colours: `gfx.Color.rgb(r,g,b)`, `rgba(r,g,b,a)` (each 0 to 255), `hex(0xRRGGBB)`, `hexa(0xRRGGBBAA)`, `with_alpha(a)`. There is no `gfx.rgb`; and a bare `0xRRGGBBAA` is an `Int`, not a `Color` (E0400): wrap it in `hexa`.
- `var cv=gfx.Canvas.new(w,h)`, `cv.clear(color)`, `cv.fill_rect(x,y,w,h,color)` (the position and size are `Float`: `v.f(n)` inside `u.canvas`), `cv.fill(path,color)`, `cv.stroke(path,color,gfx.Stroke.new(width))`, `cv.text(font,size,x,baseline_y,s,color)`, `cv.draw_image(img,x,y,w,h,smooth,alpha)`, `cv.image()`. `gfx.Path` has `rect` and the other path steps (it is not a method of `Canvas`: a rectangle on a canvas is `fill_rect`).
- `gfx.Image { width, height, px: Buf[U32] }`: pixels are premultiplied (`r | g<<8 | b<<16 | a<<24`); `img.at(x,y)` is a `Color` again, `img.to_rgba()` the straight bytes that `png.Image.rgba` holds, and `gfx.Image.from_rgba(w,h,rgba)` the way back. `img.resize(nw,nh,filter)` makes any size, `filter` a `gfx.Filter`: `Nearest`, `Bilinear`, `Bicubic`, `Lanczos`, `Area` (`siq topic texc`); a size whose area does not fit an `Int` (`gfx.Image.new`) or a side above `gfx.MAX_SIDE` is a panic with a message.
- In `u.canvas(name,alt,|mut cv,v| ..)` the result is the events of the frame, each a `ui_node.CanvasEv { kind: Int, x: Int, y: Int, s: Str, mods: Int, origin: Int }`: `kind` is one of `ui_node.A_DOWN A_UP A_MOVE A_DRAG A_DOUBLE A_SCROLL A_KEY A_TEXT`, `x` and `y` count from the canvas corner (logical pixels), `s` is the key name or the text, `mods` the modifier bits, `origin` where it came from (`u.untrusted()`). There is no `action` field.

```siqod run
use std.gfx
use std.png
use std.ui
use std.ui_node
use std.ui_paint

fn frame(u: ui.Ui) -> List[ui_node.CanvasEv] !ui {
    u.begin()
    let evs = u.canvas("pad", "a pad", |mut cv, v| {
        cv.fill_rect(0.0, 0.0, v.f(40), v.f(20), gfx.Color.hex(0x17685a))
    })
    u.finish()
    evs
}

fn main() {
    var cv = gfx.Canvas.new(4, 2)
    cv.clear(gfx.Color.rgb(0, 0, 0))
    cv.fill_rect(0.0, 0.0, 2.0, 1.0, gfx.Color.hex(0x17685a))
    let img = cv.image()
    print("{img.width}x{img.height} {img.at(0, 0).g} {img.at(3, 1).g}")
    let flat = png.Image { width: img.width, height: img.height, rgba: img.to_rgba() }
    print(png.encode(flat).is_ok())
    // Input is resolved at the next `begin`: draw once, then press, then draw again.
    let u = ui.Ui.new(200, 100)
    let _ = frame(u)
    u.pointer_move(10, 10)
    u.pointer_down(10, 10)
    for e in frame(u) {
        if e.kind == ui_node.A_DOWN {
            print("down at {e.x},{e.y}")
        }
    }
}
```

```output
4x2 104 0
true
down at 10,10
```
