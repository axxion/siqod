# Topic: sprite

`std.sprite`: the runtime compositor of code-made art. It draws the planes of baked sprites (`siq topic art`, or the frames of a `.sqa` container, `siq topic asset`) into the planes of one art frame (320 x 180 in the pixel look, 640 x 360 in gouache) with a **per-pixel depth test**: a character behind a hut is cut where the hut is nearer, which layer order cannot do. Integers only and one thread: the same bytes on every target. A8 (`std.light`, later) lights the frame's planes.

```siqod run
let ball = sdf.sphere(1.0).at(0.0, 1.0, 0.0).material(1)
let sc = surf.Scene.new().add(ball)
let s = sc.surfels_serial(0.2, 1).bake_serial(sc)
let cam = art.fit(art.camera(50.0, 0, 8, 6.0), ball.bounds(), 2)
let baked = art.bake_serial(cam, s, art.Materials.new().set(1, 0.8, 0.3, 0.2), art.pixel(art.palette_default()))
let cel = sprite.Cel.from_art(baked)
let wall_obj = sdf.cube(1.5, 1.0, 0.15).at(0.0, 1.0, 0.0).material(2)
let ws = surf.Scene.new().add(wall_obj)
let wsur = ws.surfels_serial(0.2, 2).bake_serial(ws)
let wcam = art.fit(art.camera(50.0, 0, 8, 6.0), wall_obj.bounds(), 2)
let wall = sprite.Cel.from_art(art.bake_serial(wcam, wsur, art.Materials.new().set(2, 0.4, 0.5, 0.7), art.pixel(art.palette_default())))
let view = art.camera(50.0, 0, 8, 6.0).size(48, 40).look_at(0.0, 1.0, 0.0)
var f = sprite.Frame.new(48, 40)
let w = sprite.place(view, 0.0, 0.0, 0.0)
sprite.draw(mut f, wall, w.0, w.1, w.2)
// the ball 2 metres nearer along the line of sight, then 2 metres farther
let toward = view.toward
let near = sprite.place(view, toward.x * 2.0, toward.y * 2.0, toward.z * 2.0)
let n = sprite.draw(mut f, cel, near.0, near.1, near.2)
var g = sprite.Frame.new(48, 40)
sprite.draw(mut g, wall, w.0, w.1, w.2)
let far = sprite.place(view, -toward.x * 2.0, -toward.y * 2.0, -toward.z * 2.0)
let m = sprite.draw(mut g, cel, far.0, far.1, far.2)
print("wall {wall.solid_count()} pixels, ball {cel.solid_count()}, nearer wrote {n}, farther wrote {m}")
print("depth at the middle: {f.depth.at(24, 20, 0)} nearer, {g.depth.at(24, 20, 0)} farther")
var lut = sprite.Lut.identity()
lut.recolour(1, vec.Vec3.new(0.8, 0.3, 0.2), vec.Vec3.new(0.2, 0.5, 0.8))
var h = sprite.Frame.new(48, 40)
sprite.draw(mut h, wall, w.0, w.1, w.2)
sprite.draw_lut(mut h, cel, near.0, near.1, near.2, lut)
print("recoloured: {f.albedo.at(24, 20, 0)},{f.albedo.at(24, 20, 2)} became {h.albedo.at(24, 20, 0)},{h.albedo.at(24, 20, 2)}; ids kept: {f.id.same(h.id)}")
let clip = sprite.Clip { name: "walk", fps: 8.0, mode: sprite.PINGPONG, frames: 4, first: 0 }
var steps: List[Int] = []
for i in 0..8 {
    steps.push(clip.step(i.to[Float]() * 0.125 + 0.01))
}
print("steps of a ping-pong clip: {steps}")
```

```output
wall 188 pixels, ball 129, nearer wrote 129, farther wrote 18
depth at the middle: 38942 nearer, 33144 farther
recoloured: 201,47 became 50,187; ids kept: true
steps of a ping-pong clip: [0, 1, 2, 3, 2, 1, 0, 1]
```

```
depth     a sprite's depth plane is 32768 + z * 2048 (z metres toward the camera from ITS camera's focus), 0 where empty. A Cel keeps the depth of its own origin
          (dbase), so the origin placed at a point whose depth in the FRAME's camera is d metres (cam.project(point).2) lands at sd - dbase + d * 2048 (1 to 65535)
          the frame's camera must have the sprites' scale and direction 0 (art.camera(50.0, 0, 8, scale).size(w, h).look_at(..)); aim it at the scene's middle: depth is 16 bits (+-16 m)
frame     sprite.Frame.new(w, h) (planes: albedo RGBA, normal 2 bytes octahedral, depth U16, ao, sky, emissive, id, coverage; nothing drawn = 0)   f.clear()   f.copy()   f.same(g)   f.crcs()
          f.image(zoom, bg) -> png.Image   f.view("depth" | "normal" | "id" | ..., zoom)   f.pixels(zoom, bg) -> Buf[U32] for window.put_pixels (zoom whole pixels, rows copied)
cel       sprite.Cel.from_art(art_sprite)   sprite.Cel.make(albedo, normal, depth, ao, sky, emissive, id, coverage, pivot_x, pivot_y, dbase, dir, dirs, anchors)
          c.w c.h c.px c.py (pivot, whole pixels) c.dbase c.dir c.anchors   c.solid_count()   c.visible(x, y, fw, fh) (culling)   c.anchor(name, x, y) -> Opt[(Int, Int)]
          c.flip() mirrors about the pivot (normals reflected across the camera's right axis; flipping twice is the cel again, normals within a degree)
          c.swayed(light.sway(wind, t, phase, 1.0)) bends a plant, root pinned
draw      sprite.draw(mut frame, cel, x, y, depth) -> pixels written   sprite.draw_lut(mut frame, cel, x, y, depth, lut)   sprite.place(cam, wx, wy, wz) -> (x, y, depth)
          a pixel is written where the cel holds the object and is nearer than or as near as the frame: every plane, hard edges, no blending; a later draw wins a tie, so layers stack
          the part outside the frame is cut (clipping), a row of the cel is looked at from its first to its last solid pixel only, runs are copied plane by plane
subpixel  sprite.draw_at(mut frame, cel, x: Float, y: Float, depth, smooth) -> pixels written (also draw_at_lut, Item.at): the rounded pivot lands on (x, y) kept to a quarter pixel (sprite.SUB = 4); whole x, y = draw, byte for byte
          c.shifted(qx, qy, smooth) (steps 0 to 3; the cel moved right/down, a pixel more): a new pixel is the object if at least half its weight is on object pixels (the silhouette stays hard); depth, normal, id, coverage are never mixed
          (those of the heaviest texel, the nearer on a tie); smooth also averages albedo, ao, sky, emissive over object texels only (no fringe; a palette look: keep false). sprite.Shifts.of(cel, smooth).draw(mut frame, x, y, depth): the 16 cels made once
          cost (36 x 66 cel): shifted 0.07 ms, so draw_at of 400 moved cels 29 ms against 2.3 ms for draw; Shifts.draw 2.5 ms. cam.project(p) gives the float place; art `cam.nudge` re-bakes an exact sub-pixel cel
lut       sprite.Lut.identity()   l.set(id, r, g, b) (64 is 1.0 up to 255)   l.tint(id, r, g, b)   l.recolour(id, from_rgb, to_rgb)   l.get(id)   (the albedo of material id: min(255, (c * m + 32) / 64); ids are kept)
batch     sprite.Item.new(cel, x, y, depth).with_lut(lut)   sprite.draw_many(mut frame, items) -> (items drawn, pixels written): culls what misses the frame, nearest first, a stable sort
clips     sprite.Clip { name, fps, mode, frames, first }   c.step(t) (LOOP, ONCE, PINGPONG)   c.length()   sprite.heading(dx, dz, 8) -> the direction of a sheet for a walk along (dx, dz)
yaw       sprite.view_dir(yaw, dirs) -> the nearest direction (a half step goes to the later one; any yaw, wrapped: -22.5 and 337.5 are direction 0 of 8)   sprite.yaw_error(yaw, dirs) <= 180 / dirs   sprite.dir_yaw(dir, dirs)
          sprite.view_yaw(cam_yaw, facing_deg) = the view of a figure facing facing_deg (atan2(dx, dz) in degrees); .cel_yaw(clip, step, yaw, flip): no blend of two directions, the view jumps 360 / dirs where the choice changes
          for the exact view bake at that yaw (`art.bake_yaw`, `siq topic art`): sprite.Cel.from_art makes a cel of dirs 0 and its yaw, flip uses it (runtime only: a container keeps dir and dirs)
sets      sprite.SpriteSet.new(dirs)   .add_sheet(name, fps, mode, art_sheet)   .add_clip(name, fps, mode, cels)   .clip(name) -> Int   .cel(clip, step, dir, flip)   .cel_at(clip, t, dir, flip)
          a set read from a container: sprite.from_asset(asset, object, dirs, lazy) -> Res (frames grouped by Frame.clip, ordered by step and direction; lazy reads a cel when first used)
          .preload(clip) !async   .evict(clip) -> Int   .resident()   (a mirror is made once and kept)
container sprite.add_sprite(mut writer, art_sprite, name, object, clip, frame)   sprite.add_cel(...)   sprite.describe_clip(mut writer, object, clip, name, fps, mode)
          the depth of a cel's origin goes in the anchor `depth` (a cel read from a frame without it has dbase 0); clips are named by the metadata `sprite.OBJECT.CLIP.name|fps|mode`
characters sprite.Character.new()   .add(name, set, lut) (layers on one skeleton, the first lowest)   .set_lut(name, lut)   .items(clip, t, dir, flip, x, y, depth, fw, fh)   .draw(mut frame, clip, t, dir, flip, x, y, depth)
          every layer of a character is a set baked with one camera (a shared `art.fit`), so that pivots and depths line up; a layer's `bias` nudges its depth
```

Sprites baked with `art.sheet` have a different frame size per object, so bake the layers of one character with one camera: fit it to the whole figure and use `fc.facing(d)` for each layer (`examples/art/village_frame/src/village.sq`, `walker_sets`). Normals are not mirrored by a draw, only by `Cel.flip` (a mirrored baked direction lights better than a mirrored picture). `examples/art/village_frame` writes golden contact sheets and times 400 sprites; `examples/art/village_win` is a window in which arrow keys or WASD walk a villager around the village at the display's rate (`siq build src/win_main.sq -o village.exe` in that directory).
