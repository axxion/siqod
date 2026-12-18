# Snake

One game source, two programs: a browser page and a window on the desktop (Windows, macOS, Linux).

| File | What it is |
|---|---|
| `src/game.sq` | The rules, the drawing and the key handling: plain Siqod, no page and no window in it. The score and the best score are set from a glyph atlas (`std.glyph`, `siq topic glyph`): pixel-grid text with an outline, built once; the titles are vector text. |
| `src/main.sq` | The page (`std.web`, `std.audio_web`): events, local storage for the best score, sound. |
| `src/sfx.sq` | The sounds (synthesized by `std.audio`, no asset files) and which one a frame plays; the page and the window both use it. |
| `src/win_app.sq`, `src/win_main.sq` | The window (`std.window`): events, a frame loop paced by the display, the picture on the window's surface; sound through WASAPI (`std.audio_win`), a game controller through XInput (`std.input_win`). |

## Play it in a window (Windows, macOS, Linux)

```
siq build src/win_main.sq -o snake.exe
snake.exe
```

On a Mac (Apple Silicon) the same entry builds with `--target macos` (cross-built from any host, the Mac only runs it; `siq build` on the Mac needs no flag):

```
siq build src/win_main.sq --target macos -o snake
./snake            # from Terminal, in the logged-in desktop session
```

The window is AppKit through the Objective-C runtime (the macOS backend of `std.window`): the picture is a layer of the view, a Retina screen gives the 2x ratio, and Command-Q or the close button closes it.

On Linux the same entry builds with `--target linux` (or `linux-arm64`; `siq build` on Linux needs no flag) and opens an X11 window (Xorg, XWayland under Wayland and WSLg, `Xvfb`): `./snake` needs `$DISPLAY`, and answers `no window` without one. The protocol is spoken by `std.window` itself over the display's socket; the executable links the C library for the socket, `poll` and the clock only.

(`siq run` is the interpreter, which has no windows: build the program and run the executable.) Arrows or WASD steer, Space, Enter or a click starts,
P pauses, F toggles fullscreen, Escape closes. With a game controller (an XInput pad in the window, a pad of the standard mapping in the page): the d-pad or the left stick steers, A starts, Start starts and pauses. The sounds play through the default audio output; `snake.exe --mute` plays without sound (and a machine with no audio device is silent by itself). The window scales its 640 by 480 picture to fit and follows the monitor's DPI.

## Play it in a browser

```
siq build . --target wasm --web -o dist/snake.wasm
```

writes `dist/snake.wasm`, `snake.js` and `snake.html`; serve the folder (`python -m http.server`) and open `snake.html`. Arrows or WASD steer (or swipe),
Space or Enter starts, P pauses.

## Tests

`cargo test --release --test window snake` (from `compiler/`) plays it in a hidden window with posted keys; `--test web the_snake` plays the page in a headless browser.
