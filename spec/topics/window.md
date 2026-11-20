# Topic: window (a window on the desktop)

`std.window` (effect `!ui`; `[caps] allow = ["ui"]`) opens one window with a picture on it, runs a frame loop and gives key, mouse, wheel and text events, in the shape of `std.web`: the same accessors and `frame_loop`, so a game's rules and drawing run in a page and in a window and only the few lines that wire events differ. Windows (Win32 over `user32`/`gdi32`) and macOS (AppKit over the Objective-C runtime, Apple Silicon), both written in Siqod over the system's own libraries, no C compiler; Linux and Android follow with the same API. The backend is chosen by the target the program is built for (`Int.os_windows()` and `Int.os_macos()` in the library, known at lowering), so one `main` builds for both: `siq build file.sq --target macos` is cross-built from any host; a build for another target links no window code and `open` answers `err`; `siq check` works everywhere. Build a native program with `siq build file.sq` and run the executable (`siq run` is the interpreter, which has no windows: `open` answers `err`).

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
open      window.open(title, w, h) -> Res[Int, Str] (the HWND, on a Mac the NSWindow) | open_with(title, w, h, visible) | set_title(s) | close() | set_visible(b)
loop      window.frame_loop(|dt| ...) -> Int: runs until the window is closed (a page returns at once: make it the last call); dt seconds, 0.0 first, at most 0.25
fixed     window.fixed_step(hz, |step| update, |alpha| draw) -> Int: the rules run `hz` times a second (`step` = 1/hz s, at most 5 a frame, a longer frame is cut), `draw` once a frame with `alpha` 0.0..1.0 to interpolate; the same name in `std.web`; `time.Stepper` is the accumulator (`stepper(hz).frame(dt, update, draw)`)
surface   w x h surface pixels, shown scaled to fit the client area, centered, black bars, nearest neighbour; window.put_pixels(cv.pixels(), w, h, 0, 0) shows a gfx.Image
events    window.on("keydown"|"keyup"|"input"|"pointermove"|"pointerdown"|"pointerup"|"wheel"|"resize"|"focus"|"blur"|"close"|"dpichange", || ...)
read      in a handler: event_key() ("a", " ", "Enter", "ArrowLeft") event_code() ("KeyA", "Space", "ArrowLeft") event_repeat() event_text() ("input")
          event_x() event_y() (surface pixels) event_button() (0 main 1 middle 2 secondary) event_buttons() event_wheel() -> (across, down) event_movement() current_event()
window    set_fullscreen(b) toggle_fullscreen() is_fullscreen() set_cursor_visible(b) client_size() surface_size() window_size() device_pixel_ratio() now() frame_time()
tests     window.capture() -> Buf[U32] reads the client area back; native_handle() -> Int is the HWND (the NSWindow on a Mac), so a test can PostMessageW keys and clicks (call the view's keyDown:/mouseDown: with synthetic NSEvents)
```

- Handlers are closures `|| ->() !ui` (no other effect in them: E0488); keep state in `Shared[T]` and let the frame closure act on it, as in a page. Handlers of an event run in the order registered, on the program's thread between frames.
- The process is per-monitor DPI aware: the client area is `w * device_pixel_ratio()` device pixels; events and `put_pixels` use surface pixels, so nothing else changes on a dense display.
- One window per program; a second `open` is `err`. A session with no desktop (a Windows service; a Mac over ssh, where there is no window server session) answers `err`: handle it, do not unwrap in a test.
- macOS: run the executable from Terminal in the logged-in session (it opens a regular app window with a Quit menu: command-Q closes it like the close button; no `.app` bundle needed). The picture is a layer of the view (resize-aspect gravity, nearest filter: the fit is the compositor's), `device_pixel_ratio()` is `backingScaleFactor` (2.0 on Retina), event places are mapped back to surface pixels, `code` names are the page's (`"KeyA"`, `"ArrowLeft"`) from the hardware key code, `key` is the layout's character, `input` is typed text (no IME composition), the wheel is in notches of 100 for a wheel and pixels for a trackpad (`down` positive scrolls down). The loop pumps `nextEventMatchingMask:` and waits for events up to 1/60 s (not tied to the display's refresh), and `toggle_fullscreen` is the native full screen (it takes a moment). `capture()` is computed from the surface with the layer's fit, not read from the screen.
- Sound is `std.audio_win` (`siq topic audio`), game controllers `std.input` (`siq topic input`); a window's handlers may not play sounds (`!ui` only): play in the frame closure.
- Not yet: touch and pen, the clipboard, IME composition, several windows, the other systems. `!ui` is the effect of the whole stack; widgets (`std.ui`) come later on this window.
- Worked games on one source: `examples/snake` and `examples/breakout` (`game.sq`/`play.sq` shared, `main.sq` the page, `win_main.sq` the window).
