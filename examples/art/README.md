# Code-made art

Pictures made by Siqod code alone (`docs/art-design.md`): no model files, no painted images. Each folder is a package; run the programs with `siq run src/NAME.sq` or build them with `siq build src/NAME.sq -o NAME` (the baking is parallel: `SIQ_THREADS=n` chooses the cores).

| Folder | What it is |
|---|---|
| `forge_surfels` | The forge scene of signed distance fields (`std.sdf`) sampled as surfels with the light baked in (`std.surf`), drawn as a picture. |
| `bake_sheet` | The baker (`std.art`): the forge scene and a reference character seen from 8 directions in the pixel and gouache looks, as contact sheets; the planes of a sprite; the `.sqa` container (`std.asset`). |
| `village_frame` | The runtime compositor (`std.sprite`): a yurt, an anvil and a hearth baked once, a walker of two layers recoloured per villager, composed into art frames with a per-pixel depth test (she is cut by the yurt where it is nearer) and written as contact sheets; `bench` times 400 sprites; `asset FILE` composes the same frame from a container. |
| `village_win` | The same village in a window (Windows): you walk in it. |

## Walk in the village (Windows)

```
cd examples/art/village_win
siq build src/win_main.sq -o village.exe
village.exe
```

(`siq run` is the interpreter, which has no windows: build the program and run the executable.) The village bakes for a few seconds, then a window of 960 x 540 opens (`village.exe --gouache` is the gouache look at 640 x 360 art pixels, 1280 x 720 on the screen). The arrow keys or W A S D walk the villager in the blue tunic (up is away from you); she walks behind the yurt, the hearth and the anvil and in front of them, cut pixel by pixel where they are nearer than she is. F is fullscreen, Escape closes the window. The title shows the milliseconds the frame took to compose and to compose and put on the window.

`village.exe --hidden --auto --frames 120` runs a scripted walk in a window that is not shown and prints the frame times.

`village_win/src/village.sq` and `walker.sq` are the files of `village_frame/src` and of `compiler/tests/art/src` (a test keeps them equal): change the master in the tests' directory and copy it.
