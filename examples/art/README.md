# Code-made art

Pictures made by Siqod code alone (`docs/art-design.md`): no model files, no painted images. Each folder is a package; run the programs with `siq run src/NAME.sq` or build them with `siq build src/NAME.sq -o NAME` (the baking is parallel: `SIQ_THREADS=n` chooses the cores).

| Folder | What it is |
|---|---|
| `forge_surfels` | The forge scene of signed distance fields (`std.sdf`) sampled as surfels with the light baked in (`std.surf`), drawn as a picture. |
| `bake_sheet` | The baker (`std.art`): the forge scene and a reference character seen from 8 directions in the pixel and gouache looks, as contact sheets; the planes of a sprite; the `.sqa` container (`std.asset`). |
| `village_frame` | The runtime compositor (`std.sprite`): a yurt, an anvil and a hearth baked once, a walker of two layers recoloured per villager, composed into art frames with a per-pixel depth test (she is cut by the yurt where it is nearer) and written as contact sheets; `bench` times 400 sprites; `asset FILE` composes the same frame from a container; `light DIR` lights the village (`std.light`) in six variants and both looks as contact sheets; `lightbench` times the lighting. |
| `walk_sheet` | The animation runtime (`std.anim`): a rigged character of 20 bones, its parts sampled into surfels once and carried by the bones of a walk cycle, baked from 8 directions into contact sheets (`walk_pixel.png`, `walk_gouache.png`); `strike` writes a hammer strike. |
| `village_win` | The same village in a window (Windows, macOS, Linux): you walk in it, lit by `std.light` (`[` `]` the hour, `N`, `R`, `S`, `L`, `G`), the hour written on the picture with `std.glyph`. Edit `palette.txt` while it runs: only the building whose colour changed is baked again (hot reload, `siq topic arttools`). |
| `shot_scene` | `siq art shot src/shot_scene.sq --object anvil --dir 2 --level 1 --look gouache --out anvil.png`: one object of the forge scene rendered headless to a PNG through the content-hashed cache of baked containers (`asset_fs.Cache`); `siq art diff A.png B.png --heat heat.png` compares two shots; `--watch` runs it again when its source (or a `--watch-file`) changes (`siq topic arttools`). |
| `village_win` | The same village in a window (Windows, macOS, Linux): you walk in it, lit by `std.light` (`[` `]` the hour, `N`, `R`, `S`, `L`, `G`). |

## Walk in the village (Windows)

```
cd examples/art/village_win
siq build src/win_main.sq -o village.exe
village.exe
```

(`siq run` is the interpreter, which has no windows: build the program and run the executable.) The village bakes for a few seconds (no light in its colours), then a window of 960 x 540 opens: the village of 320 x 180 art pixels, three screen pixels each, lit every frame by `std.light` on all cores. The arrow keys or W A D walk the villager in the blue tunic (up is away from you); she walks behind the yurt, the hearth and the anvil and in front of them, cut pixel by pixel where they are nearer than she is. The light is yours:

| key | |
|---|---|
| `[` `]` | the hour of the day, a quarter of an hour a press (hold to run through the day: dawn, noon, dusk, the moon) |
| `N` | night or day at once |
| `R` | rain on or off (both with `S` is sleet) |
| `S` | snow on or off |
| `L` | the forge's light on or off |
| `G` | gouache or the palette look (`village.exe --gouache` starts in gouache) |
| `F`, `Escape` | fullscreen, quit |

The title shows the hour and the milliseconds the frame took to light, to compose and in all.

On Linux the window is an X11 one (`std.window`'s backend of 5.6h3; `$DISPLAY` needed): `./village --auto --frames 40 --verify` runs a scripted walk in a shown window and, at the end, compares the picture the X server holds of it (`GetImage`) with the one put on it (`compiler/tests/art.rs` does this under a private `Xvfb`). `village.exe --hidden --auto --frames 120` runs a scripted walk through the hours and the weather in a window that is not shown and prints the frame times. `village_frame light DIR` (`siq run src/village_frame.sq light DIR` in that directory) writes the contact sheets of six lightings of the village, `village_light_pixel.png` and `village_light_gouache.png` (golden copies: `compiler/tests/art/golden/light_*.png`), and `village_frame lightbench` times the lighting.

`village_win/src/village.sq` and `walker.sq` are the files of `village_frame/src` and of `compiler/tests/art/src` (a test keeps them equal): change the master in the tests' directory and copy it.
