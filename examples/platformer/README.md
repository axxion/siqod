# Platformer

A small side-scroller that is also a living test of the games track: a tile map, gravity, a jump with a coyote time and a buffered press, coins, spikes, an exit flag and a scrolling camera that looks ahead. Everything in the rules is whole numbers (positions in 1/256 pixel, 60 steps a second), so the interpreter, a native program and any other target play the same run to the last bit.

| File | What it is |
|---|---|
| `src/game.sq` | The rules (plain Siqod, with its own tests: `siq test src/game.sq`), and `bot`, a player that finishes the level. |
| `src/play.sq` | The presentation: `controls` (a pad's d-pad or left stick, A or B, together with the keys) and `draw`/`frame`, one frame of 320 by 192 pixels on a `gfx.Canvas` (parallax hills, tiles, coins, spikes, the flag, the player, a bar of coins and deaths). |
| `src/headless.sq` | The run with no window: the bot presses the buttons of a scripted pad (`std.input`'s test backend), the game runs, and the state and the CRC of a frame are printed. `expected.txt` holds the lines. |
| `src/main.sq` | The page (`std.web`, `std.audio_web`): keys, a frame loop, the best time in local storage, sound. |
| `src/win_app.sq`, `src/win_main.sq` | The window (`std.window`): keys, a frame loop paced by the display, a game controller through XInput (`std.input_win`), sound through WASAPI (`std.audio_win`), the best time with `std.save`. |
| `src/sfx.sq` | The sounds (synthesized by `std.audio`, no asset files) and which one an event plays; the page and the window both use it. |

```
siq test src/game.sq              # the rules
siq run src/headless.sq           # the interpreter; the same lines as expected.txt
siq build src/headless.sq -o plat # native; ./plat DIR also writes the frames as PNG files
```

`compiler/tests/platformer.rs` runs all of that and compares the lines byte for byte.

## Play it

Arrows or A and D run, Space, Up, W or Z jump (let go early for a short hop), Enter or R plays again at the flag, F is fullscreen, M mutes. A pad: the d-pad or the left stick runs, A or B jumps.

```
siq build src/win_main.sq -o platformer.exe      # a window (add --target macos or linux; `--mute` plays without sound)
siq build . --target wasm --web -o dist/platformer.wasm   # a page: serve dist/ and open platformer.html
```

The best time (in steps of 1/60 s) is kept in local storage in the page and in the game's data directory (`std.save`) in a window. `compiler/tests/web.rs` and `window.rs` play both entries (run, then a press of Space that is let go within a frame still jumps).

## Not here yet

A game controller in the page (5.9b2), tiles and the player drawn as `std.sprite` cels (that pipeline is for baked 3D art with depth and normal planes, not a 2D tile map: the tiles are drawn with `gfx` paths and rectangles), and a netplay game's headless test.
