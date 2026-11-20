# Topic: window (a window on the desktop)

`std.window` (effect `!ui`; `[caps] allow = ["ui"]`) opens one window with a picture on it, runs a frame loop and gives key, mouse, wheel and text events, in the shape of `std.web`: the same accessors and `frame_loop`, so a game's rules and drawing run in a page and in a window and only the few lines that wire events differ. Windows only so far (Win32 over `user32`/`gdi32`, no C compiler; macOS, Linux and Android follow with the same API): `siq check` works everywhere, a program that uses it builds for Windows only. Build a native program with `siq build file.sq` and run the executable (`siq run` is the interpreter, which has no windows).

```siqod
use std.gfx

fn main() !ui {
    let opened = window.open("Demo", 320, 240)
    match opened {
        err(e) => print("no window: {e}")
        ok(_) => {
            let held: Shared[Bool] = Shared.new(false)
            window.on("keydown", || {
                if window.event_code() == "Space" {
                    held.set(true)
                } else if window.event_key() == "Escape" {
                    window.close()
                }
            })
            window.on("keyup", || held.set(false))
            var cv = gfx.Canvas.new(320, 240)
            let _loop = window.frame_loop(|_dt| {
                cv.clear(if held.get() { gfx.Color.rgb(250, 200, 40) } else { gfx.Color.rgb(20, 24, 40) })
                window.put_pixels(cv.pixels(), 320, 240, 0, 0)
            })
        }
    }
}
```

```
open      window.open(title, w, h) -> Res[Int, Str] (the HWND) | open_with(title, w, h, visible) | set_title(s) | close() | set_visible(b)
loop      window.frame_loop(|dt| ...) -> Int: runs until the window is closed (a page returns at once: make it the last call); dt seconds, 0.0 first, at most 0.25
surface   w x h surface pixels, shown scaled to fit the client area, centered, black bars, nearest neighbour; window.put_pixels(cv.pixels(), w, h, 0, 0) shows a gfx.Image
events    window.on("keydown"|"keyup"|"input"|"pointermove"|"pointerdown"|"pointerup"|"wheel"|"resize"|"focus"|"blur"|"close"|"dpichange", || ...)
read      in a handler: event_key() ("a", " ", "Enter", "ArrowLeft") event_code() ("KeyA", "Space", "ArrowLeft") event_repeat() event_text() ("input")
          event_x() event_y() (surface pixels) event_button() (0 main 1 middle 2 secondary) event_buttons() event_wheel() -> (across, down) event_movement() current_event()
window    set_fullscreen(b) toggle_fullscreen() is_fullscreen() set_cursor_visible(b) client_size() surface_size() window_size() device_pixel_ratio() now() frame_time()
tests     window.capture() -> Buf[U32] reads the client area back; native_handle() -> Int is the HWND, so a test can PostMessageW keys and clicks
```

- Handlers are closures `|| ->() !ui` (no other effect in them: E0488); keep state in `Shared[T]` and let the frame closure act on it, as in a page. Handlers of an event run in the order registered, on the program's thread between frames.
- The process is per-monitor DPI aware: the client area is `w * device_pixel_ratio()` device pixels; events and `put_pixels` use surface pixels, so nothing else changes on a dense display.
- One window per program; a second `open` is `err`. A Windows session with no desktop (a service) answers `err`: handle it, do not unwrap in a test.
- Sound is `std.audio_win` (`siq topic audio`), game controllers `std.input` (`siq topic input`); a window's handlers may not play sounds (`!ui` only): play in the frame closure.
- Not yet: touch and pen, the clipboard, IME composition, several windows, the other systems. `!ui` is the effect of the whole stack; widgets (`std.ui`) come later on this window.
- Worked games on one source: `examples/snake` and `examples/breakout` (`game.sq`/`play.sq` shared, `main.sq` the page, `win_main.sq` the window).
