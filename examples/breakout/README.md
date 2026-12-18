# Breakout

One game source, two programs: a browser page and a window on the desktop (Windows, macOS, Linux).

| File | What it is |
|---|---|
| `src/game.sq` | The rules (plain Siqod, with its own tests: `siq test src/game.sq`). |
| `src/play.sq` | The drawing, the sparks and the controls: what the keys and pointer leave for a frame, and one frame of it all. Plain Siqod. |
| `src/main.sq` | The page (`std.web`, `std.audio_web`): events, local storage for the best score, sound. |
| `src/sfx.sq` | The sounds (synthesized by `std.audio`, no asset files) and which one an event plays; the page and the window both use it. |
| `src/win_app.sq`, `src/win_main.sq` | The window (`std.window`): events, a frame loop paced by the display, the picture on the window's surface; sound through WASAPI (`std.audio_win`), a game controller through XInput (`std.input_win`). |

## Play it in a window (Windows, macOS, Linux)

```
siq build src/win_main.sq -o breakout.exe
breakout.exe
```

On a Mac (Apple Silicon) the same entry builds with `--target macos` (cross-built from any host, the Mac only runs it; `siq build` on the Mac needs no flag):

```
siq build src/win_main.sq --target macos -o breakout
./breakout            # from Terminal, in the logged-in desktop session
```

The window is AppKit through the Objective-C runtime (the macOS backend of `std.window`): the picture is a layer of the view, a Retina screen gives the 2x ratio, and Command-Q or the close button closes it.

On Linux the same entry builds with `--target linux` (or `linux-arm64`; `siq build` on Linux needs no flag) and opens an X11 window (Xorg, XWayland under Wayland and WSLg, `Xvfb`): `./breakout` needs `$DISPLAY`, and answers `no window` without one. The protocol is spoken by `std.window` itself over the display's socket; the executable links the C library for the socket, `poll` and the clock only.

(`siq run` is the interpreter, which has no windows: build the program and run the executable.) The mouse moves the paddle and a click launches the ball;
the arrows or A and D move it, Space or Enter launch, P or Escape pauses, F toggles fullscreen, M mutes. With a game controller (an XInput pad in the window, a pad of the standard mapping in the page): the d-pad or the left stick moves, A launches, Start starts and pauses, and the pad rumbles when a life is lost. The sounds play through the default audio output; `breakout.exe --mute` plays without sound (and a machine with no audio device is silent by itself). Close the window to quit.

## Play it in a browser

```
siq build . --target wasm --web -o dist/breakout.wasm
```

writes `dist/breakout.wasm`, `breakout.js` and `breakout.html`; serve the folder and open `breakout.html`. Mouse, touch, arrows, Space, P, F (fullscreen) and M (mute) work there.

## Tests

`cargo test --release --test window breakout` (from `compiler/`) plays it in a hidden window with posted keys and mouse moves; `--test web the_breakout` plays the page in a headless browser.
