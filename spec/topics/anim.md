# Topic: anim

`std.anim`: the animation runtime of code-made art. A **skeleton** of bones, **poses**, **clips** of keys, forward kinematics, blends, root motion, a small state machine, two-bone and FABRIK **inverse kinematics**, a search that lands a tool on a target, and the **skinning** of baked surfels and meshes (`siq topic surf`) by bone matrices, so that `std.art` (`siq topic art`) bakes each frame of a clip into a sprite sheet. Only `+ - * /`, `sqrt` and `std.math`'s `sin`/`cos`, in a fixed order, no random numbers: the same bone matrices, skinned points and sprite planes on the interpreter, native code (any number of threads) and wasm.

```siqod run
var sk = anim.Skeleton.new()
sk = sk.bone("hip", -1, 0.0, 1.0, 0.0)
sk = sk.bone("knee", 0, 0.0, -0.5, 0.0)
sk = sk.bone("foot", 1, 0.0, -0.5, 0.0)
var clip = anim.Clip.new("swing", 1.0, true)
clip = clip.rot_key(0, 0.0, anim.rot_x(0.0), anim.SMOOTH)
clip = clip.rot_key(0, 0.5, anim.rot_x(-1.0), anim.SMOOTH)
clip = clip.rot_key(0, 1.0, anim.rot_x(0.0), anim.LINEAR)
clip = clip.pos_key(0, 0.0, 0.0, 1.0, 0.0, anim.LINEAR)
clip = clip.pos_key(0, 1.0, 0.0, 1.0, 2.0, anim.LINEAR)
let at = anim.fk(sk, clip.sample(sk, 0.5))
print("foot at 0.5 s: {at[2].pos.y.fixed(3)} {at[2].pos.z.fixed(3)}")
print("travel over 2.5 s: {clip.travel(sk, 0.0, 2.5).z.fixed(2)} m")
let reach = anim.two_bone(sk, sk.pose(), 0, 1, 2, vec.Vec3.new(0.0, 0.3, 0.4), vec.Vec3.new(0.0, 1.0, 3.0))
let w = anim.fk(sk, reach)
print("foot on the target: {w[2].pos.y.fixed(3)} {w[2].pos.z.fixed(3)}, knee at z {w[1].pos.z.fixed(2)}")
var m = anim.Machine.new(sk).state("rest", anim.Clip.new("rest", 1.0, true), 1.0).state("swing", clip, 1.0)
m.go("swing", 0.2)
m.update(0.1)
print("{m.current()} fading: {m.fading()}")
```

```output
foot at 0.5 s: 0.460 1.841
travel over 2.5 s: 5.00 m
foot on the target: 0.300 0.400, knee at z 0.46
swing fading: true
```

```
skeleton  anim.Skeleton.new().bone(name, parent, x, y, z) (parent -1 for a root; parents come first; the offset is in the parent's frame; the rest pose has no rotation)   .bone_rot(.., quat)
          sk.len()  sk.find(name) -> Int (-1)  sk.pose() the rest pose  sk.mask(bone) 1.0 for the bone and the bones under it, else 0.0  sk.rest / sk.inv (world rest transforms and inverses)
xf        anim.Xf { pos, rot } a unit quaternion then a translation (no scale)   a.mul(b) (b first)   a.apply(point)   a.turn(direction)   a.inverse()   a.to_list() 12 numbers, the 3 by 4 matrix by rows
          anim.rot_x/rot_y/rot_z(angle)   anim.euler(x, y, z)   anim.axis_angle(x, y, z, angle)   anim.qmul(a, b)   anim.qid()   (quaternions are std.vec's Quat)
pose      anim.Pose { pos, rot } (the local position and rotation of each bone)   p.with_rot(i, q)   p.with_pos(i, x, y, z)   anim.fk(sk, pose) -> List[Xf] (the world)
          anim.skin_mats(sk, world) -> List[Xf]: world[i] * inverse(rest[i]), the matrices that carry the rest pose to the pose   anim.anchor(world, bone, x, y, z) -> Vec3 (a hand holds a tool)
clip      anim.Clip.new(name, length, looped)   .rot_key(bone, t, quat, ease)   .pos_key(bone, t, x, y, z, ease) (keys of a bone in ascending time; the ease is how the segment that STARTS at the key is passed:
          anim.STEP holds the key until the next, LINEAR a line (rotations: normalized, the shorter way), SMOOTH smoothstep)   .with_root(bone)   .sample(sk, t) wraps a looped clip, holds a stopped one
          unkeyed bones keep the rest pose   .sample_at(sk, t) no wrap   anim.clip_mats(sk, clip, frames, stay) -> the skin matrices of `frames` poses spread over one run (frame k at length * k / frames; stay: root travel out)
root      clip.travel(sk, t0, t1) -> Vec3: the ground distance (x, z) the root bone's position track moved from t0 to t1, loops added   anim.in_place(sk, pose, root) takes the travel out of a pose (the height stays)
blend     anim.blend(a, b, w)   anim.layer(base, over, mask, w) (bone i goes toward over by mask[i] * w)   anim.additive(base, delta, reference, w) (what delta changed from reference is added to base by w)
machine   anim.Machine.new(sk).state(name, clip, speed) (the first is current)   m.go(name, fade_seconds) (0: a cut; same or unknown name: nothing)   m.update(dt)   m.pose()   m.current()   m.fading()   m.done()
ik        anim.two_bone(sk, pose, root, mid, end, target, pole) -> Pose (analytic: the end on the target if it is in reach, else straight toward it; the mid bone toward the world point pole)
          anim.fabrik(points, target, iters, tol) -> List[Vec3] (the first point fixed, lengths kept)   anim.ik_chain(sk, pose, [bones], target, iters, tol) -> Pose (bone i+1 a child of bone i)
search    anim.place(sk, pose, dofs, tip_bone, offset, target, rounds) -> (Pose, distance left): dofs are anim.Dof { bone, axis, lo, hi } (an axis of the bone's own frame, extra radians within lo..hi); a pattern search, step 0.4 halving each round
skinning  anim.bind(sk, surfels, falloff) -> Binding (up to 4 bones a point: the nearest segments, weight t * t with t = 1 - (d - nearest) / falloff metres)   anim.bind_mesh(sk, mesh, falloff)   anim.bind_data(sk, buf, n, falloff)
          anim.skin(surfels, binding, mats) -> Surfels   anim.skin_mesh(mesh, binding, mats) -> Mesh   (position and normal carried and blended; the light baked at the rest pose stays)
sheet     anim.sheet(rest_surfels, binding, poses, camera, look, materials) -> art.Sheet !async (frame pose * dirs + dir, one fitted frame for all)   anim.sheet_serial(...)
```

Bake the rest pose once (`scene.surfels(cell, seed).bake(scene)`, parts in the rest pose), bind it once, then `anim.clip_mats` and `anim.sheet`: the walk of `examples/art/walk_sheet` (a rigged character of 20 bones, `rig.sq`) is 64 sprites (8 poses by 8 directions) in a fraction of a second. A game moves the sprite by `clip.travel` and plays the sheet by the clip's clock (`siq topic sprite`). Nothing here knows about a window or about time: the caller passes seconds.
