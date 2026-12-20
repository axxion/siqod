# Topic: art

`std.art`: the baker. From the surfels or the mesh of `std.surf` (`siq topic surf`) it draws pictures of an object seen from a fixed pitch in N directions, as separate planes, in two looks: pixel art and gouache. Deterministic: the same bytes on every target and for any number of threads (`!async` forms run on all cores, `_serial` forms on one, same result). Orthographic camera, y up; direction 0 looks from +z toward -z.

```siqod run
let hut = sdf.cylinder(0.6, 0.4).at(0.0, 0.4, 0.0).material(1).union(sdf.cone(0.8, 0.3).at(0.0, 1.1, 0.0).material(2))
let mats = art.Materials.new().set(1, 0.6, 0.45, 0.3).set(2, 0.7, 0.3, 0.2)
let scene = surf.Scene.new().add(hut)
let s = scene.surfels_serial(0.12, 1).bake_serial(scene)
let cam = art.fit(art.camera(50.0, 0, 8, 12.0), hut.bounds(), 2)
let sprite = art.bake_serial(cam, s, mats, art.pixel(art.palette_default()))
let c = cam.h / 2
print("{cam.w}x{cam.h} frame, {sprite.solid_count()} solid pixels")
print("centre: depth {sprite.depth_m(cam.w / 2, c).fixed(2)} m, material {sprite.id.at(cam.w / 2, c, 0)}")
let side = art.bake_serial(cam.facing(2), s, mats, art.gouache())
print("direction 2: {side.solid_count()} solid pixels")
```

```output
32x36 frame, 285 solid pixels
centre: depth 0.57 m, material 2
direction 2: 297 solid pixels
```

```
camera    art.camera(pitch_deg, dir, dirs, scale) (scale: art pixels per metre; frame 64 x 64 at the origin)   .look_at(x,y,z)  .size(w,h)  .facing(dir)
          art.fit(cam, bounds, margin) (target = middle of bounds, a frame that holds it from every direction)   cam.project(p) -> (x, y, depth)  cam.unproject(x, y, z)
yaw       art.camera_yaw(pitch, yaw_deg, scale): any yaw (degrees clockwise from above; any number, art.norm_yaw wraps it; dirs 0)   cam.with_yaw(y)   art.fit_yaw(cam, bounds, margin) (holds it from every yaw)
          art.bake_yaw(cam, s, mats, look, yaw) -> Sprite !async: an exact re-bake, no blend. Yaw 360 k / dirs (dirs a power of 2) is direction k's sprite; yaw and yaw +- 360 are one sprite; `siq topic sprite` picks the nearest direction
          cam.nudge(dx, dy): the picture moved by pixels, the baked pivot with it: exact sub-pixel cels by re-baking (`sprite.draw_at` resamples one cel instead)
materials art.Materials.new().set(id, r, g, b).glow(id, k).ground(id)   (ids of Sdf.material, 0 to 65535; colours 0 to 1; unset = grey)
picture   art.bake(cam, surfels, mats, look) -> Sprite !async   (= art.look(art.render(cam, surfels, mats), look))   art.bake_serial(..) look_serial render_serial
          art.render_mesh(cam, mesh, mats) -> Hi !async   (triangles with a z-buffer; also art.render_mesh_serial)
batch     art.job(cam, surfels)   art.render_batch(jobs, mats) -> List[Hi] !async   art.bake_batch(jobs, mats, look) -> List[Sprite] !async (_serial too): each job's art.render / art.bake bytes, in order, at any thread count
          one parallel stage over every job's projection and one over all their bands (a loop of art.bake keeps few bands busy); cameras may differ in yaw and size; jobs are baked in runs of under 64 MiB of pictures
          hi = the picture at twice the art resolution, FRAG = 12 numbers a sample (F_Z F_NRM F_RGB F_AO F_SKY F_EMIT F_MAT F_FLAG): hi.get(x, y, art.F_AO)
looks     art.pixel(palette)  art.palette_default()  art.Palette.hex(["#1c1a22", ..])  art.Palette.new(colors)   art.gouache()  l.with_light(art.light())  l.with_paper(false)  l.with_seed(n)   l.with_brush(b)
brush     art.Brush.new() = today's strokes: .with_size(14.0, 3.5) .with_fine_size(6.0, 1.5) .with_angle(deg) / .with_direction(0.84, 0.54) .with_weights(7, 3) (tenths) .with_contrast(gain 2.4, strength 0.55) .with_edges(true); `std.light` reads the Scene's look
sheet     art.sheet(|pose| obj, poses, cam, look, mats, cell) -> Sheet !async   (also sheet_serial)   sh.frame(pose, dir) -> Sprite   sh.frames[pose * dirs + dir]   sh.w sh.h
planes    sprite.albedo (RGBA, alpha 255 on the object)  .normal (octahedral, 2 bytes)  .depth (16 bits)  .ao  .sky  .emissive  .id  .coverage   each a `plane.Plane[U8]` / `[U16]` (`siq topic plane`)
          p.at(x, y, channel) (also for the U16 depth: p.at(x, y, 0))   sprite.solid(x, y)  solid_count()  depth_m(x, y)  normal_at(x, y) -> Vec3
colour    art.oklab(rgb) -> Vec3 (L, a, b)  art.from_oklab(lab)  art.pick(palette, target, base, pull) -> index  art.oct_encode(n) -> (Int, Int)  art.oct_decode(bx, by)  art.brush(world, normal, scale, seed)
picture   art.contact(sprites, cols, zoom, pad, bg) -> png.Image (albedo over bg)   art.view(sprite, "normal", zoom) -> png.Image   art.paper()
container  art.add_sprite(mut w, sprite, name, object, clip, frame, anchors)   art.sheet_to_asset(mut w, sheet, name, object, clip)   art.pivot(sprite)   art.contact_planes(albedo planes, cols, zoom, pad, bg)   (`siq topic asset`)
```

- A sprite is `cam.w` by `cam.h` art pixels; the picture it comes from is `2 x` that, and each art pixel is the vote of its 2 x 2 samples.
- **Pixel look**: each solid sample picks a palette colour by `pick` (nearest in OKLab, a penalty for leaving the surface's hue); the colour most samples agree on wins; a pixel on the silhouette (a neighbour with fewer than 2 solid samples) takes the palette colour nearest a darker shade. **Gouache**: a five-tone ramp per material (shadow leans violet, light leans warm) chosen by the light, band edges broken by brush strokes laid in WORLD space (a sprite from another direction keeps the same strokes), a dark seam on the silhouette and where a thing meets a ground material (`.ground(id)`), a warm edge where a surface is nearer than the one above or left of it, a cool one where it is behind, then paper grain (`with_paper(false)` for none).
- The albedo plane has the preview light (`art.light()`, in the world) baked in; the other planes keep the surface's own data, for the deferred lighting of A8.
- Depth is toward the camera: `32768 + metres * DEPTH_PER_M` (2048), 0 where empty. `coverage` is the share of the 4 samples on the object (0, 63, 127, 191, 255); alpha is 255 where at least 2 are.
- Surfels are drawn as hard discs tilted like the surface (an ellipse on the screen), so pick `cell` no larger than about 0.7 art pixel at the picture's 2x scale (`cell * scale <= 0.7`), else holes. A pinhole in under 1% of a surface is normal.
- **Brush**: strokes are lattice noise along a direction (two octaves, `length` x `width` and a finer one), `strength` is how far a full stroke moves a tone's band edge (0 = none: the shape options then change nothing), `edges` off drops the dark seam, the warm and the cool edge. Only gouache reads it; a default brush gives the bytes the look always had. Sizes stay at least 0.5 pixel. 64 characters (8 poses x 8 yaws, 52 x 96, 4,759 surfels): `bake_batch` 60 ms against 107 ms for a loop of `bake` on 8 threads, 123 against 140 on 2, equal on 1 (`bench/art/batch.sq`).
- `art.sheet` takes a function from a pose (a `List[Float]`: angles, a phase) to the posed `Sdf`: build the figure from parts with `rotate_x(angle).at(...)`. Frames share one size, fitted to every pose in every direction. Bones are A10, not here.
- Cost (native, 8 threads): a 212 x 210 frame of the forge scene (257,000 surfels) about 35 ms to render and 9 ms (gouache) or 59 ms (pixel) for the look; a figure frame of 70 x 112 (sheet of 64) 20 to 30 ms. Sample and bake once, draw every direction from the same `Surfels`.

| Wrong | Right |
|---|---|
| `art.camera(50.0, 8, 0, 12.0)` | `art.camera(pitch, dir, dirs, scale)`: direction 0 of 8 |
| `cam.rotate(k)` | `cam.facing(k)` |
| `art.render(cam, scene, ...)` | `art.render(cam, surfels, mats)`: sample and bake first (`surf`) |
| `art.bake(s, cam, mats, look)` | `art.bake(cam, s, mats, look)` |
| `sprite.albedo[x, y]` | `sprite.albedo.at(x, y, channel)` |
| `art.pick(pal, rgb)` | `art.pick(pal, target, base, pull)` |
| `art.sheet(obj, ...)` with a built `Sdf` | `art.sheet(\|pose\| build(pose), poses, cam, look, mats, cell)` |
| `art.render(..)` in a function without `!async` | declare `!async`, or use `art.render_serial` |

To look at what a bake made without a window, and to cache it, see `siq topic arttools` (`siq art shot`, `diff`, `bench`, the cache).
