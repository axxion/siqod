# Breakout

One game source, two programs: a browser page and a window on Windows.

| File | What it is |
|---|---|
| `src/game.sq` | The rules (plain Siqod, with its own tests: `siq test src/game.sq`). |
| `src/play.sq` | The drawing, the sparks and the controls: what the keys and pointer leave for a frame, and one frame of it all. Plain Siqod. |
| `src/main.sq` | The page (`std.web`, `std.audio_web`): events, local storage for the best score, sound. |
| `src/sfx.sq` | The sounds (synthesized by `std.audio`, no asset files) and which one an event plays; the page and the window both use it. |
| `src/win_app.sq`, `src/win_main.sq` | The window (`std.window`): events, a frame loop paced by the display, the picture on the window's surface; sound through WASAPI (`std.audio_win`), a game controller through XInput (`std.input_win`). |

## Play it in a window (Windows)

```
siq build src/win_main.sq -o breakout.exe
breakout.exe
```

(`siq run` is the interpreter, which has no windows: build the program and run the executable.) The mouse moves the paddle and a click launches the ball;
the arrows or A and D move it, Space or Enter launch, P or Escape pauses, F toggles fullscreen, M mutes. With a game controller (an Xbox pad or any XInput pad): the d-pad or the left stick moves, A launches, Start starts and pauses, and the pad rumbles when a life is lost. The sounds play through the default audio output; `breakout.exe --mute` plays without sound (and a machine with no audio device is silent by itself). Close the window to quit.

## Play it in a browser

```
siq build . --target wasm --web -o dist/breakout.wasm
```

writes `dist/breakout.wasm`, `breakout.js` and `breakout.html`; serve the folder and open `breakout.html`. Mouse, touch, arrows, Space, P, F (fullscreen) and M (mute) work there.

## Tests

`cargo test --release --test window breakout` (from `compiler/`) plays it in a hidden window with posted keys and mouse moves; `--test web the_breakout` plays the page in a headless browser.
