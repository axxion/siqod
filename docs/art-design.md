# Art in Siqod: code-made pictures

What Siqod must be able to do for the pictures of a game to be made and drawn in Siqod, with no model files and no painted images. The motivating client is the game Ergenekon; everything below is stated in Siqod's terms, with Siqod-owned tests. It rests on `docs/design.md`, `docs/ui-design.md` (§4) and `docs/tasks.md` (5.6, 5.9); the GPU half is `docs/gpu-design.md`. The tasks are 5.11a to 5.11k.

Markers as in `docs/design.md`: **[open]**, **[measure]**. Planned, not built; it does not preempt the language and measurement work of 6.1.

## 0. What the art is

Every picture is made by code:

1. **Shape.** Each object is a signed distance field (SDF): primitives joined with smooth unions, cut, displaced by noise. A hut, an anvil and a face are each a few dozen lines.
2. **Paint.** A material function gives each surface point a colour from its position, normal and curvature: worn edges, grime in creases, soot, rust, moss.
3. **Surface.** The field becomes either surfels (small discs lying on the surface) or a triangle mesh (surface nets).
4. **Light.** Openness to the sky, openness straight up (for snow) and visibility of nearby fires are baked per element. Sun, shadow, cloud, rain and snow are computed when the picture is drawn.
5. **Look.** Either pixel art (render at 2x, a 2x2 block votes for one palette colour chosen in OKLab with a hue penalty, a rim pixel takes a darker shade of its own colour), or gouache (a five-tone ramp per material leaning violet in shadow and warm in light, band edges broken by brush strokes laid in world space, three edge rules, paper and a chalky finish).
6. **Detail.** Each object carries layers of detail: form, surface, wear, story, true form, structure and light.

Both methods were measured by the client as browser demos at 2 to 9 ms per frame on a GTX 1050 Ti with 64 animated characters, snow and shadows. They need a GPU, which Siqod has not yet (5.9g*). Hence two tracks.

## 1. The two tracks

| | Track A: baked 2.5D on the CPU (first) | Track B: real time on the GPU (after 5.9g) |
|---|---|---|
| Camera | Fixed angle, 8 directions | Free |
| Shapes at run time | Pre-rendered sprite planes | The baked splats or meshes |
| Light | Deferred on the CPU from normal, depth and height planes | Shadow maps and per-fragment light on the GPU |
| Needs from Siqod | Maths, noise, SDF, an offline renderer, typed image planes, a compositor, a frame loop | Everything in A, plus the GPU layer and the shader subset |

Both tracks share everything up to the baked data. Track A is the first deliverable, and its CPU code is also the reference against which Track B's GPU code is checked (the same functions, as shaders, run on `gpu.soft`).

## 2. How the vision shapes the capabilities

- **One reference, the same bytes everywhere.** `gfx`'s rule (`docs/ui-design.md` §4) extends to art. The baker and the CPU lighting produce identical pixels on the interpreter, natively on every host and on wasm. Art is tested with golden PNGs, like `compiler/tests/gfx/`, under `compiler/tests/art/`, and every multiplayer client builds the same world from the same seed.
- **No foreign toolchain.** No Blender, no image editor, no shader compiler from outside. Shaders are a subset of Siqod (`docs/gpu-design.md` §3).
- **The author is a model.** Every capability comes with a headless way to see its result (`siq ui shot` is the precedent) and a numeric check, so a model can tell whether a change helped. The API of the SDF library is itself measured on first-try writing (§5).
- **Effects are visible.** Loading assets is `!fs` (or `fetch` under `!web`), drawing is `!ui`, the GPU is `!gpu`, and everything in between is pure, so the optimizer may parallelize it (design §1).
- **Measure first.** Each item has a budget and an exit test, as in `docs/tasks.md`.

## 3. Already present (no work)

`Buf[T]` packed buffers with copy-on-write; SIMD vectors (`F32x4`, `F64x2`, `I32x4`, `I64x2`, `U8x16`); `std.task` with `par_map` and threads; `std.gfx` (CPU reference renderer, premultiplied RGBA8, banded output, `gfx_par`); `std.png` (encode and decode); `std.compress`; `std.hash`; `comptime embed`; `std.web` canvas output; golden-image testing; `wasm`, Windows, Linux, macOS and Android targets.

## 4. Track A: capabilities in dependency order

The scenes the exits use are Siqod's own, in `compiler/tests/art/`: a **forge-like scene** (about a dozen SDF objects: a hut, a hearth, an anvil, bellows, a bearded head, props; about 240,000 surfels) and a **reference character** (a skeleton of SDF primitives with a few clothing layers). The client's own objects are an external check against a Siqod release, never a Siqod test.

### A1. Float vectors and deterministic float functions — `std.vec`, `std.math` (5.11a)
- `Vec2`, `Vec3` and `Vec4` over `F32` and `Float`; `Mat3` and `Mat4` in column-major order; `Quat`. Operations: dot, cross, normalize, length, lerp, `smoothstep`, clamp, min and max, mix, transform, inverse, orthographic and look-at matrices. The `F32` forms run on `F32x4`. This is P8 of `docs/gpu-design.md`.
- `sin`, `cos`, `atan2`, `exp`, `log`, `pow`, `cbrt`, `sqrt` and `floor`/`fract`, written in Siqod with fixed algorithms. No libm and no fused multiply-add, so every target gives the same bits, as `gfx` already does for `+ - * / sqrt`.
- **Scope.** First the `F64` forms (`Float`, deterministic today). The `F32` forms (and `Vec` over `F32`) wait for P7, the language question of whether `F32` arithmetic stays single precision (`docs/design.md` §3.1, `[?]`): while floats are held as doubles, `F32` results would not be bit-reproducible against a GPU. Until then, art that must match a GPU uses `F64` on the CPU.
- Why: the SDF, the noise, OKLab (`cbrt`, `pow`) and the light all depend on them; equal bits on every target is what makes art goldens and the shared world possible.
- Exit: a table of 10,000 inputs per function gives identical bits on the interpreter, natively on Windows and Linux, and on wasm. Errors stay within 2 ulp of a correctly rounded result, so the functions are both accurate and reproducible.
- **Status (2026-11-18): done for `F64`** (5.11a; the `F32` forms are `std.vec32`, 5.11a1, done 2026-11-23: same API and algorithms over `F32`, 153 operations checked bit for bit against numpy's `float32`). `std.math` has `sin cos tan asin acos atan atan2 exp log powf cbrt` and `floor ceil round trunc fract`, each at most 1 ulp from the correctly rounded result in 100,000 inputs (`asin` and `acos`: 2), with the same bits on the interpreter, native Windows and Linux, wasm, linux-arm64 and the Python mirror. `std.vec` has `Vec2 Vec3 Vec4 Quat Mat3 Mat4`, with operators for the way graphics code writes them (5.11a2: `v * 2.0`, `2.0 * v`, `v / 2.0`, `-v`, `pos += vel * dt`, `m * v`, `m * n`, `q * v`; `scale`, `neg`, `transform` and `rotate` are the same operations by name), and `Mat3` and `Mat4` hold fixed arrays (5.6c5f), so a product allocates only its result. `Float.ln`, `exp` and `powf` of `core` are the same functions, and `Float` gained the methods `sqrt sin cos ...`. Sheet: `siq topic math`. Tests, accuracy and speed: `docs/tasks.md` Log, `compiler/tests/art/`.

### A2. Deterministic noise and hashing — `std.noise` (5.11b)
- An integer hash of 2 and 3 coordinates (PCG or xxhash style; never a `sin` hash). Value noise and gradient noise in 2D and 3D, fBm, Voronoi (cell distance, edge distance, cell id), and a seeded random stream.
- Why: the shape of every rock, flagstone, crack and fur tuft comes from it; two players must see the same rock.
- Exit: golden values; the same world fingerprint (a hash of a generated region) on every target.
- **Status (2026-11-18): done** (5.11b). `std.noise`: PCG hashes of 1, 2 and 3 coordinates, value, Perlin and simplex noise in 2D and 3D, fBm, Voronoi cells with distance, border distance and id, `Mulberry32` (the JavaScript generator, checked in node) and `Rng64` (SplitMix64). The goldens and the world fingerprint (terrain with biomes, a block of rock) come from a Python mirror and are equal on every target that ran. Sheet: `siq topic noise`.

### A3. An SDF modelling library — `std.sdf` (5.11c)
- Primitives: sphere, ellipsoid, box and rounded box, capsule with two radii, cylinder, cone, torus, hexagonal prism.
- Operations: union, intersection, subtraction, smooth min and max with `k`, onion, displacement, repetition, and transforms (translate, rotate, scale with a corrected distance).
- Evaluation: a result that carries a material id; a bounding box per object; the gradient (normal); the Laplacian (curvature, which drives wear and grime); and block-skipping evaluation of a field on a grid, where one sample per empty 4x4x4 block decides whether the block is skipped.
- Exit: the forge-like scene's objects written in Siqod give distances equal to a reference table within float tolerance; evaluation of the scene fits its budget on one core. The first-try measurement of §5 is run.
- **Status (2026-11-20): library and tests done, measurement ready** (5.11c). `std.sdf` is one `Sdf` tree built by a method chain (`sdf.sphere(1.0).at(0.0, 1.0, 0.0).union(...)`) with the primitives and operations above, `hit` (distance and material with a blend across smooth seams), `normal`, an analytic `grad`, `laplacian`, `bounds` and `sample` (block skipping, parallel, the same bytes for any thread count); four objects of our own (a yurt, an anvil, a bellows, a stylized head) and every primitive and operation are goldens equal on the interpreter, natively and on wasm, against an independent Python mirror; `siq topic sdf`. The 12 object tasks, their reference table and the checker are in `bench/art/sdf_tasks/`; the model runs (first try, after diagnostics, tokens, misspelled names) are not made, and the one-core budget of the forge-like scene is `[measure]`. Speed: `docs/performance.md`.

### A4. Surface extraction and the light bake — `std.sdf.surf` (5.11d)
- A surfel sampler: candidate points on a grid, Newton steps onto the surface, de-duplication by a spatial hash, normal and curvature per surfel. A surface-nets mesher.
- The bake: ambient occlusion by probes along the normal, openness to the sky straight up by marching upward, and soft visibility of point lights by marching toward them. Every element is the same 20-float record for surfels and mesh vertices.
- Work is split by object and by block with `task.par_map`, in a fixed order, so the output is identical whatever the thread count.
- Budget **[measure]**: the forge-like scene (about 240,000 elements) bakes in under 5 s on 8 cores.
- Exit: the hash of the baked buffers matches across targets and thread counts.
- **Status (2026-11-20): done** (5.11d). `std.surf` (flat std layout: not `std.sdf.surf`): `surf.surfels(obj, cell, seed)`, `surf.mesh(obj, cell)`, `s.bake(scene)` with a `surf.Scene` of objects, up to four point lights and a sky direction, one record of 20 `F64` numbers per surfel or vertex (position, normal, curvature, radius, material and blend, object, AO, sky, up, four lights, kind); the sampler, the mesher and the bake are `par_map` stages of a fixed cut put together in order, so the bytes are those of the serial forms. A Python mirror (`tools/proto_surf.py`) writes the 12 golden lines of a ball, a slab with a ball over it (the AO has a closed form) and the forge scene at a coarse cell, equal on the first run on the interpreter and natively; the fine forge scene is held equal natively at 1, 2 and 8 threads and on `wasm`. The scene of 257,000 surfels (or 279,000 mesh vertices) samples and bakes in 1.3 s on 8 threads and 4.3 s on one (`docs/performance.md`). `examples/art/forge_surfels` draws it. Open: the `F32` records (after 5.9g0a).

### A5. The offline renderer, the baker — `std.art.bake` (5.11e)
- Orthographic camera at a fixed pitch (50° for the first client), 8 directions. Hard discs (surfels) or triangles with a z-buffer, rendered at twice the art resolution. The raster code can be the same as `gpu.soft`'s (`docs/gpu-design.md` G1).
- Output per pixel, as separate planes: albedo after the palette or ramp; a normal (octahedral, 2 x 8 bits); depth or height (16 bits); AO and sky openness (8 bits each); emissive; material id; coverage.
- The two looks (pixel and gouache, §0) as library functions. The gouache brush is laid on the object in world space, so a sprite rendered from another direction keeps the same strokes.
- Animation: for each character pose (bones and angles), render the frames of each direction.
- Exit: the 8-direction sheets of the reference character and of the forge-like scene are byte-identical PNGs on every target, golden under `compiler/tests/art/`; any change to the baker fails the test.
- **Status (2026-11-20): done** (5.11e). `std.art` (flat std layout: not `std.art.bake`): `art.camera(pitch, dir, dirs, scale)` and `art.fit`, `art.render` (surfels as tilted hard discs) and `art.render_mesh` (triangles, z-buffer) at twice the art resolution on all cores in a fixed order, the planes of a `art.Sprite` (albedo, octahedral normal, 16-bit depth, AO, sky, emissive, material id, coverage; `art.PlaneU8` and `art.PlaneU16` stand in for `gfx.Plane[T]` until A6), `art.pixel(palette)` (OKLab vote with a hue penalty, a darker rim) and `art.gouache()` (five-tone ramps, world-space brush strokes, three edge rules, paper), `art.sheet(obj_fn, poses, cam, look, mats, cell)` for the frames of every direction of every pose. The OKLab, palette and octahedral arithmetic is mirrored in Python (`tools/golden_art.py`), the planes are hashed (equal on the interpreter, native at 1, 2 and 8 threads and `wasm`), and the four contact sheets of the forge scene and the reference character (2 poses by 8 directions) in both looks are golden PNGs `compiler/tests/art/golden/bake_*.png` made by `examples/art/bake_sheet`. A direction of the forge scene (257,000 surfels, 212 x 210 pixels) takes 45 to 95 ms on 8 threads and the 64-frame walk of the figure 1.3 to 2.0 s (`docs/performance.md`); nothing is optimized yet. Open: `F32` records, bones (A10).
- **Status (2026-11-29): the game's four needs C30 to C33** (5.12o to 5.12r, see the Log). Free yaw is an exact re-bake (`art.camera_yaw`, `art.bake_yaw`, `art.fit_yaw`), and `sprite.view_dir` picks the nearest of N baked directions (no blend: depth, normals and ids do not blend); sub-pixel placement is `sprite.draw_at` (a quarter pixel, a hard silhouette, the planes kept apart) or `Camera.nudge` and a re-bake; `art.render_batch` and `art.bake_batch` bake many jobs in one parallel pass; the gouache brush is `art.Brush` on the look (the defaults give the bytes the look always had), read by the baker and by `std.light`.

### A6. Typed image planes, atlases and the asset container — `std.plane`, `std.atlas`, `std.asset` (5.11f)
- `plane.Plane[T]` for `U8`, `U16` and `F32` (it was planned as `gfx.Plane[T]`), cutting rows into bands as `gfx` does.
- A rectangle packer for atlases. A container that holds the planes, the frame table (direction, clip, frame, pivot, bone anchors for attachments) and a content hash, compressed with `std.compress`.
- Loading through `comptime embed` for small sets, and `!fs` or `fetch` for streamed regions.
- Exit: a round-trip test; a region of 300 objects loads in under 50 ms natively **[measure]**.
- **Status (2026-11-20): done** (5.11f). `std.plane` (flat std layout: not in `gfx`): `plane.Plane[T]` for `U8`, `U16` and `F32` with strides and views, blit, crop, flips, nearest and bilinear sampling, `map` and a `par_map` over bands of 16 rows (the same bytes for any thread count) and PNG for `U8`; `std.atlas`: a MaxRects packer with fixed tie-breaks, padding, extrusion and named regions; `std.asset`: the `.sqa` container (header with version and required flags, index of sections and records that a later version may extend, planes with a filter and zlib, the frame table with pivots and anchors, metadata, CRC-32s and the SHA-256 of the file), whose reader never traps (fuzzed) and loads a region by the index; `siq topic plane`, `siq topic asset`. The layout is written twice (the topic and `tools/golden_asset.py`, equal bytes), the container of the forge scene and the reference character is a golden equal on the interpreter, native at 1, 2 and 8 threads and `wasm`, and `examples/art/bake_sheet` writes it, reads it and redraws the golden contact sheets from it. The index of a region of 300 objects in 8 directions (2,400 frames) opens in 1 to 4 ms and its albedo planes read in 27 to 37 ms raw on one thread and in 49 ms zlib-compressed on 8 (`Asset.load_u8`); a serial zlib region takes 150 to 250 ms (the files are 11 times smaller), so the 50 ms exit holds for raw containers and parallel loads, not for every plane of a compressed region on one core; `docs/performance.md`. Open: a binary `fetch` for the browser.

### A7. The runtime compositor — `std.sprite` (5.11g)
- Draws sprite planes into frame planes with a per-pixel depth test, so that a character walking behind a hut is cut correctly. That is not possible with layer order alone.
- Layered characters for clothing and equipment: each body part is a separate sprite on the same skeleton, recoloured through a lookup table. Frame selection by direction and animation clock. Visibility culling.
- Budget **[measure]**: an art frame of 320x180 (pixel look) or 640x360 (gouache), 400 sprites, under 3 ms on one core.
- **Status (2026-11-20): done** (5.11g). `std.sprite` (flat std layout: not `std.art.sprite`): `sprite.Frame` (the planes of one art frame, the types of `art.Sprite`), `sprite.Cel` (a drawable picture with its pivot and the depth of its origin), `sprite.draw` with a per-pixel depth test (the nearer wins, a later draw wins a tie, hard edges, clipping), `sprite.Lut` (recolouring by material id), `Cel.flip` (with reflected normals), `draw_many` (cull, stable nearest-first sort), clips (`LOOP`, `ONCE`, `PINGPONG`), `SpriteSet` (from `art.sheet` or from a `.sqa` container, lazily, with named clips), `Character` (layers on one skeleton, each with its own lookup); `siq topic sprite`. 400 sprites compose in 0.45 ms at 320 x 180 and 1.4 ms at 640 x 360 on one core (`docs/performance.md`). `examples/art/village_frame` writes golden contact sheets of a village (a yurt, an anvil and a hearth baked from SDFs, a walker cut by them) and `examples/art/village_win` lets you walk in it in a window. Open: normals are mirrored by `Cel.flip` only; bands on all cores (not needed for the budget).

### A8. CPU deferred lighting and post — `std.art.light` (5.11h)
- From the frame planes:
  - The sun's direction and colour by time of day.
  - Shadows marched over the height plane in screen space.
  - Point lights such as forge, torch and campfire, with flicker.
  - AO and sky light.
  - Snow where the normal faces up and the sky is open; wetness and puddles; cloud shadows.
- Then the look pass (palette by vote with outline, or the gouache edge rules and paper) and a nearest-neighbour upscale to the surface.
- Runs in bands on all cores (`gfx_par`), with the inner loops on `F32x4` (or `F64x2` until P7).
- Budget **[measure]**: 4 ms at 640x360 on 8 cores. If that misses, the art resolution drops before the look changes.
- **On the GPU (5.11h1, 2026-12-06):** `std.lightgpu` is this pass as `@shader` functions for the flat look: the same lighting within 1 of 255 of the CPU path on `gpu.soft` and on Vulkan, 0.7 to 2.1 ms at 1280x720 on a GTX 1050 Ti (`docs/gpu-design.md` G3a, `siq topic lightgpu`); the palette and gouache looks, `zoom` and `checker` are on the GPU too (5.11h2: the pixel look identical to the CPU path on 6 scenes, gouache within 1 of 255 but for one pixel in 7 scenes; 4 to 5 ms at 1280x720 for the vote, 2 to 3 for gouache), and the snow's sparkle is a ring of columns that costs 3.4 ms a third of a second instead of 105 ms (5.11h3).
- Exit: golden frames for noon, dusk, night, rain and snow; identical bytes across targets.
- **Status (2026-11-23): built; the budget is met for dusk and eight lamps only in the opt-in checker look and for eight lamps (12.0 ms, at the line) in the plain look; noon is not (8.1 ms plain, 6.5 ms checker, 4 wanted)** (third round in `docs/performance.md`: shared objects per pixel removed, bands cut for the thread count, a fixed-point brush, `Scene.with_checker`). **Status of 2026-11-21: built, the budget is missed** (5.11h; goldens, tests and the window demo are done, the budget stays open as in 5.11c). `std.light` (flat std layout: not `std.art.light`): `light.sun(hour)` (sun, then moon, with the sky and horizon colours by keyframes of the hour), `light.Point` (`fire`, `torch`, flicker from two value noises of the time), `light.Weather` (`raining`, `snowing`, cloud, fog, wind), `light.Scene` (the hour, the time, the lamps, the weather, the look, the shadow settings, the ground ids, the zoom) and `light.render` / `render_serial` (a frame in bands of 8 rows by `task.par_map`, joined in order: the same pixels for any number of threads). The albedo of the frame is the surface's own colour (`art.flat()`, a new look that bakes no light); `std.light` lights it, gives it the look and upscales it into `Buf[U32]` for `window.put_pixels`. `std.art` shares `pick`, `brush`, `ramp`, `ink` and `nearest` with it (made public). Goldens: hashes of the lit frames (interpreter, native at 1, 2 and 8 threads, `wasm`) and contact sheets `compiler/tests/art/golden/light_pixel.png` and `light_gouache.png`. **Budget (updated 2026-11-21, `docs/performance.md`): still missed, 1.3 to 1.5 times faster than the first build.** What was done: no heap allocation per pixel, the depth plane read in place, the zoom applied in the join, bands in an interleaved order, `art.byte` and `light.vnoise` with fewer conversions, the shadow march in 16.16 fixed point (not bit-identical: 0 to 0.05% of the pixels moved, goldens re-recorded and equal on the interpreter, native at 1, 2 and 8 threads and `wasm`), and idle pool threads that look every 4 ms and then every 16 ms (a paused window 44% of a core before, 4% now). Gouache at 640 x 360 on 8 threads: noon 10.4 ms (4 wanted), dusk with the forge 14.0 ms (8 wanted), eight lamps 29.9 ms (12 wanted). At 320 x 180: gouache noon 2.4 ms and dusk 3.8 ms, pixel look noon 2.7 ms are inside 4 ms; rain 5.2 to 5.5 ms, pixel dusk 5.6 ms and eight lamps 8.0 to 9.6 ms are not. The window lights its 320 x 180 frame (zoom 3) in 5.2 ms (it was 6.4 to 6.9). SIMD was not used: the march is bound by the operations of a step, not by the lanes (`docs/performance.md`). The way back to the budget is the one this document names, a smaller art frame with the same look, or a cheaper look at the large size (the next steps are listed in `docs/performance.md`). Open: the sun is a directional light with no sky dome, no bounce light, no soft shadow from lamps beyond the depth march, no sprites that cast shadows from their own height (the depth plane is all there is).

### A9. Window, frame loop and input — already planned (5.11i)
No new work: 5.6h (window, surface, event loop at the display's rate; open), 5.9a (audio; open), 5.9b (gamepad; open). None of these is done today. Track A only adds a target: a `gfx.Surface` that receives the upscaled frame every vsync, and frame timing readable by the program for its own budget display. 5.11i is this line's check: a frame loop of A7 and A8 on the first window of 5.6h1.

### A10. Animation runtime — library or game code (5.11j)
- A skeleton with parent indices, offsets and per-bone rotations; world matrices from a pose; blending between poses; clips with keys and easing; a small state machine.
- Analytic two-bone IK, plus a search-based placement for landing a tool on a target (a hammer on an anvil).
- Exit: a scripted walk and a scripted strike of the reference character give the same bone matrices as the golden on every target.
- **Status (2026-11-21): done** (5.11j). `std.anim` (flat std layout): skeleton, poses, clips with step, linear and smooth keys, forward kinematics, blends, layers and an additive layer, root motion, a state machine with cross fades, `two_bone` and FABRIK IK, `place` (a pattern search that lands a tool on a target), and the skinning of surfels and meshes (`anim.bind`, `anim.skin`) into the baker (`anim.sheet`: a sprite sheet of a clip). `F64` with `+ - * /`, `sqrt`, `sin` and `cos` in a fixed order, so the matrices and the skinned points are the same bits on every target; the goldens are hash records checked against an independent Python transcription and golden PNG contact sheets of a skinned walk. See `siq topic anim` and the Log of `docs/tasks.md`.

### A11. Tools for a model working on art — `siq` (5.11k)
- `siq art shot FILE --object NAME --dir N --level L --look gouache`: render one object, scene or frame to a PNG headlessly. The art counterpart of `siq ui shot`.
- `siq art diff A.png B.png`: pixel difference, a perceptual measure (SSIM), and a heat map, so a model can tell whether a change moved what it meant to move.
- `siq art bench`: time per stage (field, surfels, bake, raster, light, look), written to `docs/performance.md`.
- A content-hashed asset cache, so a change to one object re-bakes only that object. Watch mode with hot reload of asset scripts (`siq art shot --watch`, `asset_fs.Watcher`: 5.11k1).
- **Status (2026-11-22): done, with hot reload (5.11k1)** (5.11k). `siq art shot|diff|hash|bench|cache` (`selfhost/src/arttool.sq`), `art.shot_args` (`art.Shot`) and `asset_fs.Cache` (the cache of baked `.sqa` containers keyed by the parts of a bake and the hash of the library); the pattern is `examples/art/shot_scene`, the stage benchmark `bench/art/stages.sq` and its numbers `docs/performance.md`. See `siq topic arttools` and the Log of `docs/tasks.md`. Hot reload (5.11k1): `asset_fs.Watcher` (polling over `fs.metadata`, a hash for what moved), `siq art shot --watch` and the palette of `examples/art/village_win`.

## 5. The AI-first exit: first try, measured

A3's API is judged by what a model writes, as 5.6b judged `std.ui` and 6.1 the language:

- **Object tasks.** 12 tasks, each a short text (at most 64 words) such as "a four-legged table with a round top", "an anvil: a block, a horn, a waist", "a mug with a handle", "a hut with a conical roof and a door cut out". A model writes the SDF function from the topic sheet alone. Score, per task: it compiles; sampled distances at 200 probe points agree with a reference object's within a tolerance (sign agreement on at least 95% of them, and mean absolute error below a stated fraction of the object's size); the silhouette from three directions has an intersection-over-union above a threshold **[measure]**. Report first-try rate, the rate after one round of diagnostics, tokens, and the library functions models misspell or misuse; those become better names, better messages or aliases.
- The harness is the 6.1 one (`bench/gen/eval61/` protocol: 3 samples per task, a table), with its own task directory; results go to `docs/token-economy.md`.
- The shader-side measurement (G2) is in `docs/gpu-design.md` §5.

## 6. Order

Language and measurement first (6.1 is not preempted). Then:

1. A1, A2 (the numeric ground; A1 on `F64` first).
2. A3, A4, A5 (the baker), together with G0 and G1 of the GPU plan (`gpu.soft` can share the baker's raster). **First milestone:** the forge-like scene and the reference character's 8-direction sheets rendered by Siqod, byte-identical to their goldens.
3. A6, A7, A8 with 5.6h. **Second milestone:** a playable region at the fixed pitch with day, night, snow and a forge's light, at 60 Hz on the development machine.
4. A10, A11: production speed for a catalogue of hundreds of objects.
5. G2 onward (shaders, Vulkan, browser) when the GPU stages open: the free camera, on the same art source, with the `F32` forms of A1 after P7.

## 7. Risks

- **CPU speed of A8.** At 640x360 it is a few million operations per frame, which needs `F32x4` loops and threads. If the budget misses, the pixel look at 320x180 stays well inside it. The gouache look at full screen is the heaviest part and is not planned for the CPU.
- **Determinism of floats** is a library discipline (A1), not a compiler guarantee, until P7. Any use of a platform function breaks the goldens.
- **Size of the baked data.** 8 directions, many clips and many layers multiply. Layered characters and atlases with shared parts keep it bounded; it must be measured on the first real region.
- **Track B depends on the GPU stages**, which `ui-design.md` already marks as the place where shaders stop being foreign text.
