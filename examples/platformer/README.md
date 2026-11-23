# Platformer

A small side-scroller that is also a living test of the games track: a tile map, gravity, a jump with a coyote time and a buffered press, coins, spikes, an exit flag and a scrolling camera that looks ahead. Everything in the rules is whole numbers (positions in 1/256 pixel, 60 steps a second), so the interpreter, a native program and any other target play the same run to the last bit.

| File | What it is |
|---|---|
| `src/game.sq` | The rules (plain Siqod, with its own tests: `siq test src/game.sq`), and `bot`, a player that finishes the level. |
| `src/play.sq` | The presentation: `controls` (a pad's d-pad or left stick, A or B, together with the keys) and `draw`/`frame`, one frame of 320 by 192 pixels on a `gfx.Canvas` (parallax hills, tiles, coins, spikes, the flag, the player, a bar of coins and deaths). |
| `src/headless.sq` | The run with no window: the bot presses the buttons of a scripted pad (`std.input`'s test backend), the game runs, and the state and the CRC of a frame are printed. `expected.txt` holds the lines. |

```
siq test src/game.sq              # the rules
siq run src/headless.sq           # the interpreter; the same lines as expected.txt
siq build src/headless.sq -o plat # native; ./plat DIR also writes the frames as PNG files
```

`compiler/tests/platformer.rs` runs all of that and compares the lines byte for byte.

## Not here yet

The page and the window entries (a `main.sq` over `std.web`, a `win_main.sq` over `std.window`, as `snake` and `breakout` have) and sound: `play.controls` and `draw` are what they would call.
