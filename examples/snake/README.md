# Snake

One game source, two programs: a browser page and a window on Windows.

| File | What it is |
|---|---|
| `src/game.sq` | The rules, the drawing and the key handling: plain Siqod, no page and no window in it. |
| `src/main.sq` | The page (`std.web`, `std.audio_web`): events, local storage for the best score, sound. |
| `src/win_app.sq`, `src/win_main.sq` | The window (`std.window`): events, a frame loop paced by the display, the picture on the window's surface. No sound yet. |

## Play it in a window (Windows)

```
siq build src/win_main.sq -o snake.exe
snake.exe
```

(`siq run` is the interpreter, which has no windows: build the program and run the executable.) Arrows or WASD steer, Space, Enter or a click starts,
P pauses, F toggles fullscreen, Escape closes. The window scales its 640 by 480 picture to fit and follows the monitor's DPI.

## Play it in a browser

```
siq build . --target wasm --web -o dist/snake.wasm
```

writes `dist/snake.wasm`, `snake.js` and `snake.html`; serve the folder (`python -m http.server`) and open `snake.html`. Arrows or WASD steer (or swipe),
Space or Enter starts, P pauses.

## Tests

`cargo test --release --test window snake` (from `compiler/`) plays it in a hidden window with posted keys; `--test web the_snake` plays the page in a headless browser.
