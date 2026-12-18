# Topic: window (a window on the desktop)

`std.window` (effect `!ui`; `[caps] allow = ["ui"]`) opens one window with a picture on it, runs a frame loop and gives key, mouse, wheel and text events, in the shape of `std.web`: the same accessors and `frame_loop`, so a game's rules and drawing run in a page and in a window and only the few lines that wire events differ. Windows (Win32 over `user32`/`gdi32`), macOS (AppKit over the Objective-C runtime, Apple Silicon) and Linux (the X11 protocol spoken over the display's socket, x86-64 and AArch64), written in Siqod over the system's own libraries, no C compiler; Android and Wayland follow with the same API. The backend is chosen by the target the program is built for (`Int.os_windows()`, `Int.os_macos()` and `Int.os_linux()` in the library, known at lowering), so one `main` builds for all three: `siq build file.sq --target macos` is cross-built from any host; a build for another target links no window code and `open` answers `err`; `siq check` works everywhere. Build a native program with `siq build file.sq` and run the executable (`siq run` is the interpreter, which has no windows: `open` answers `err`).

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
timing    in the callback `window.frame_cpu_us()` (work of the frame before, to the end of the callback) and `window.frame_us()` (its start to the next start, the display's interval when the work fits) in microseconds, 0 at first (native windows; not in `std.web`); `time.frame_stats(cap)` keeps the last `cap`: `.push(cpu_us, total_us)` gives a new one, `cpu_median() cpu_p95() cpu_worst() total_median() total_p95() total_worst() total_mean() fps() line()` ("cpu 3.2 ms (p95 4.1) frame 16.7 ms (p95 17.0, worst 18.2) 60 fps"); `examples/art/village_win --hud` shows it lit at 640 x 360 and 1280 x 720
surface   w x h surface pixels, shown scaled to fit the client area, centered, black bars, nearest neighbour; window.put_pixels(cv.pixels(), w, h, 0, 0) shows a gfx.Image
events    window.on("keydown"|"keyup"|"input"|"pointermove"|"pointerdown"|"pointerup"|"wheel"|"resize"|"focus"|"blur"|"close"|"dpichange", || ...)
read      in a handler: event_key() ("a", " ", "Enter", "ArrowLeft") event_code() ("KeyA", "Space", "ArrowLeft") event_repeat() event_text() ("input")
          event_x() event_y() (surface pixels) event_button() (0 main 1 middle 2 secondary) event_buttons() event_wheel() -> (across, down) event_movement() current_event() event_pointer_id() event_pointer_type() ("mouse" "touch" "pen") event_pressure()
window    set_fullscreen(b) toggle_fullscreen() is_fullscreen() set_cursor_visible(b) set_cursor("pointer") -> Bool (Windows, macOS) client_size() surface_size() window_size() device_pixel_ratio() = scale_factor() now() frame_time()
          follow_client_size(b) set_surface_size(w, h) request_pointer_lock() exit_pointer_lock() pointer_locked() clipboard_text() set_clipboard_text(s) -> Bool (Windows, macOS, X11 with INCR) primary_text() (X11) pasteboard_text(name) set_pasteboard_text(name, s) drop_pasteboard(name) (a private macOS pasteboard) attach_pointers(ptr) (`topic input`)
tests     window.capture() -> Buf[U32] reads the client area back (capture_system(): what the system holds, `PrintWindow` or the X server's `GetImage`); native_handle() -> Int is the HWND (the NSWindow on a Mac, the X window id on Linux), so a test can PostMessageW keys and clicks (call the view's keyDown:/mouseDown: with synthetic NSEvents; on Linux send events to the window with `SendEvent` on the socket native_display() -> Int)
```

- Handlers are closures `|| ->() !ui` (no other effect in them: E0488); keep state in `Shared[T]` and let the frame closure act on it, as in a page. Handlers of an event run in the order registered, on the program's thread between frames.
- The process is per-monitor DPI aware: the client area is `w * device_pixel_ratio()` device pixels; events and `put_pixels` use surface pixels, so nothing else changes on a dense display. For a picture drawn at the device's own pixels (1:1 at 300%, no stretch) call `window.follow_client_size(true)`: the surface is then `client_size()` and follows each `resize`, `dpichange` and fullscreen (Windows).
- One window per program; a second `open` is `err`. A session with no desktop (a Windows service; a Mac over ssh, where there is no window server session) answers `err`: handle it, do not unwrap in a test.
- macOS: run the executable from Terminal in the logged-in session (it opens a regular app window with a Quit menu: command-Q closes it like the close button; no `.app` bundle needed). The picture is a layer of the view (resize-aspect gravity, nearest filter: the fit is the compositor's), `device_pixel_ratio()` is `backingScaleFactor` (2.0 on Retina), event places are mapped back to surface pixels, `code` names are the page's (`"KeyA"`, `"ArrowLeft"`) from the hardware key code, `key` is the layout's character, `input` is typed text (no IME composition), the wheel is in notches of 100 for a wheel and pixels for a trackpad (`down` positive scrolls down). The loop pumps `nextEventMatchingMask:` and waits for events up to 1/60 s (not tied to the display's refresh), and `toggle_fullscreen` is the native full screen (it takes a moment). `capture()` is computed from the surface with the layer's fit, not read from the screen.
- Linux: X11 (any server: Xorg, XWayland under Wayland and WSLg, `Xvfb`), `$DISPLAY` as `:N` or `unix:N` (a local socket, the socket file or the abstract name), the cookie of `$XAUTHORITY` or `~/.Xauthority` is sent when there is one; `open` answers `err` with the reason when there is no display. A program that opens a window is a dynamic executable (the C library gives the socket, `poll` and the clock); the protocol itself is Siqod. The picture is sent with `PutImage` (24-bit colour in 32 bits; a surface shown scaled is scaled by the library first), so a display over a network is slow; `device_pixel_ratio()` is 1.0 (no per-window scale is read), `code` names come from the server's keycodes (evdev), `key` from the keysyms of the server's mapping with shift, lock, number lock and level 3 (no compose or dead keys), a held key is a repeat (`event_repeat()`), the close button arrives as `close` (`WM_DELETE_WINDOW`), `set_fullscreen` asks the window manager (`_NET_WM_STATE`; with none, nothing changes), and frames are paced by a 60 Hz timer. `screen_size()` is the root window's. Not done: Wayland (`5.6h2`), MIT-SHM, XInput2 (touch, smooth scrolling, raw motion), IME, cursors other than hidden, scale factors.
- Sound is `std.audio_win` (`siq topic audio`), game controllers `std.input` (`siq topic input`); a window's handlers may not play sounds (`!ui` only): play in the frame closure.
- Windows: touch and pen arrive as `pointerdown`/`move`/`up` with `event_pointer_id()` (above 1), `event_pointer_type()` and `event_pressure()`; the pointer lock holds and hides the cursor, `event_movement()` is the move since the last event, and a lost focus lets it go; fullscreen is borderless (no display mode change). Not yet: IME composition, several windows, Wayland, Android. `!ui` is the effect of the whole stack; widgets (`std.ui`) come later on this window.
- Worked games on one source: `examples/snake` and `examples/breakout` (`game.sq`/`play.sq` shared, `main.sq` the page, `win_main.sq` the window).
- Text on the picture (a score, a menu, a clock): `std.glyph`, `siq topic glyph`; `examples/snake` sets its score with it, `examples/art/village_win` the hour.
