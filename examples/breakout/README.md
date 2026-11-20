# Breakout

One game source, two programs: a browser page and a window on Windows.

| File | What it is |
|---|---|
| `src/game.sq` | The rules (plain Siqod, with its own tests: `siq test src/game.sq`). |
| `src/play.sq` | The drawing, the sparks and the controls: what the keys and pointer leave for a frame, and one frame of it all. Plain Siqod. |
| `src/main.sq` | The page (`std.web`, `std.audio_web`): events, local storage for the best score, sound. |
| `src/win_app.sq`, `src/win_main.sq` | The window (`std.window`): events, a frame loop paced by the display, the picture on the window's surface. No sound yet. |

## Play it in a window (Windows)

```
siq build src/win_main.sq -o breakout.exe
breakout.exe
```

(`siq run` is the interpreter, which has no windows: build the program and run the executable.) The mouse moves the paddle and a click launches the ball;
the arrows or A and D move it, Space or Enter launch, P or Escape pauses, F toggles fullscreen. Close the window to quit.

## Play it in a browser

```
siq build . --target wasm --web -o dist/breakout.wasm
```

writes `dist/breakout.wasm`, `breakout.js` and `breakout.html`; serve the folder and open `breakout.html`. Mouse, touch, arrows, Space, P, F (fullscreen) and M (mute) work there.

## Tests

`cargo test --release --test window breakout` (from `compiler/`) plays it in a hidden window with posted keys and mouse moves; `--test web the_breakout` plays the page in a headless browser.
