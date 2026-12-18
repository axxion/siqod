# Platformer

A small side-scroller that is also a living test of the games track: a tile map, gravity, a jump with a coyote time and a buffered press, coins, spikes, an exit flag and a scrolling camera that looks ahead. Everything in the rules is whole numbers (positions in 1/256 pixel, 60 steps a second), so the interpreter, a native program and any other target play the same run to the last bit.

| File | What it is |
|---|---|
| `src/game.sq` | The rules (plain Siqod, with its own tests: `siq test src/game.sq`), and `bot`, a player that finishes the level. |
| `src/play.sq` | The presentation: `controls` (a pad's d-pad or left stick, A or B, together with the keys) and `draw`/`frame`, one frame of 320 by 192 pixels on a `gfx.Canvas` (parallax hills, tiles, coins, spikes, the flag, the player, a bar of coins and deaths). |
| `src/light_headless.sq` | The art lit by `std.light` (`play.draw_lit`: torches in view and the coins are point lights), headless, native only; the CRCs of its frames are in `expected_light.txt`. |
| `src/headless.sq` | The run with no window: the bot presses the buttons of a scripted pad (`std.input`'s test backend), the game runs, and the state and the CRC of a frame are printed. `expected.txt` holds the lines. |
| `src/hero.sq`, `src/sprites.sq` | The art, made by code: the hero is a rig of 20 bones with a walk of 8 poses and a jump (`std.anim`, parts of signed distance fields), the tiles (earth, grass, coins that turn, a spike, the flag) are objects of the same kind; `sprites.bake()` bakes them once with `std.art` in the pixel look (a fraction of a second natively; the page bakes it too before its first frame), and `sprites.compose` draws the visible ones into an art frame with `std.sprite` (a per-pixel depth test: the hero is in front of the blocks). `play.draw_art` puts that frame on the canvas, between the same backdrop and bar as `draw`. The page and the window draw with it (`--plain` in the window draws the shapes); the rules do not know. |
| `src/art_headless.sq` | The run with the art: bakes it, plays the bot, prints the CRCs of the baked planes and of the frames (`expected_art.txt`). Native only: the interpreter takes minutes to bake the hero. |
| `src/main.sq` | The page (`std.web`, `std.audio_web`): keys, a frame loop, the best time in local storage, sound. |
| `src/win_app.sq`, `src/win_main.sq` | The window (`std.window`): keys, a frame loop paced by the display, a game controller through XInput (`std.input_win`), sound through WASAPI (`std.audio_win`), the best time with `std.save`. |
| `src/sfx.sq` | The sounds (synthesized by `std.audio`, no asset files) and which one an event plays; the page and the window both use it. |

```
siq test src/game.sq              # the rules
siq run src/headless.sq           # the interpreter; the same lines as expected.txt
siq build src/headless.sq -o plat # native; ./plat DIR also writes the frames as PNG files
```

`compiler/tests/platformer.rs` runs all of that and compares the lines byte for byte (the art run, `siq build src/art_headless.sq -o art; ./art [DIR]`, natively only).

## Play it

Arrows or A and D run, Space, Up, W or Z jump (let go early for a short hop), Enter or R plays again at the flag, F is fullscreen, M mutes. A pad: the d-pad or the left stick runs, A or B jumps.

```
siq build src/win_main.sq -o platformer.exe      # a window (add --target macos or linux; `--mute` plays without sound)
siq build . --target wasm --web -o dist/platformer.wasm   # a page: serve dist/ and open platformer.html
```

The best time (in steps of 1/60 s) is kept in local storage in the page and in the game's data directory (`std.save`) in a window. `compiler/tests/web.rs` and `window.rs` play both entries (run, then a press of Space that is let go within a frame still jumps).

## Not here yet

The tiles are one plain colour per kind, baked with the default pixel palette (the colours snap to it, so the coins are orange rather than gold); the hills are not art. A pad in the page works (`std.input_web`, the Gamepad API: pads of the standard mapping only; the browser shows a pad to a page after a first button press). The level lit by `std.light` (`src/light_headless.sq`, `expected_light.txt`) is a headless run on native programs: a dusk, flickering torches on the ground and a small light on each coin; the page and the window still draw the unlit art (`play.draw_lit` is what they would call, at the cost of a lit frame each).
