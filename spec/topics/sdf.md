# Topic: sdf

`std.sdf`: solid objects as signed distance fields, for code-made game art. An object is one `sdf.Sdf` value built by a chain of calls; evaluating it at a point gives the distance to its surface (negative inside). Deterministic (only `+ - * /`, `sqrt` and `std.math`, `std.vec`, `std.noise`): the same bits on every target, so a seed makes the same anvil everywhere. Axes: x right, y up, z toward the viewer; sizes are from the centre; angles in radians. Points are `vec.Vec3` (`siq topic math`).

```siqod run
let wall = sdf.cylinder(1.0, 0.5).at(0.0, 0.5, 0.0).material(1)
let roof = sdf.cone(1.3, 0.35).at(0.0, 1.35, 0.0).material(2)
let door = sdf.cube(0.2, 0.35, 0.25).at(0.0, 0.35, 1.0)
let hut = wall.union(roof).subtract(door)
let p = vec.Vec3.new(0.0, 3.0, 0.0)
print(hut.dist(p).fixed(3))
let h = hut.hit(vec.Vec3.new(0.0, 1.5, 0.0))
print("{h.d.fixed(3)} {h.mat}")
print(hut.normal(vec.Vec3.new(1.0, 0.5, 0.0)).x.fixed(3))
let b = hut.bounds()
print("{b.lo.x.fixed(2)} {b.hi.y.fixed(2)}")
let f = hut.sample_serial(b.lo, 0.25, 12, 10, 12)
print("{f.inside_count()} inside, {f.skipped} of {f.blocks} blocks skipped")
```

```output
1.300
-0.176 2
1.000
-1.30 1.70
197 inside, 8 of 27 blocks skipped
```

```
shapes (centred at the origin; build one, then move it with .at)       SIZES ARE HALF SIZES where a height or box is meant
  sdf.sphere(r)  sdf.ellipsoid(rx,ry,rz)  sdf.cube(hx,hy,hz) (= sdf.box)  sdf.round_box(hx,hy,hz,r) (hx includes the rounding)
  sdf.capsule(a,b,r)  sdf.capsule2(a,b,ra,rb) (a, b: Vec3; radius changes along it)  sdf.torus(major,minor) (in the xz plane)
  sdf.cylinder(r,hh)  sdf.cone(r,hh) (base at y=-hh, tip at y=hh)  sdf.frustum(r_bottom,r_top,hh)  sdf.hex_prism(r,hh) (r: axis to a flat side)
  sdf.plane(normal,offset) (solid below)  sdf.from_fn(|p| dist, bounds)  sdf.union_all([a,b,c])
move      .at(x,y,z)  .translate(v)  .rotate_x(a) .rotate_y(a) .rotate_z(a)  .rotate(quat)  .scale(s) (true distances)
          .scale_xyz(x,y,z) (distance is a lower bound)  .mirror_x() .mirror_y() .mirror_z() (build one half)
          .repeat(period) (endless; 0.0 on an axis: none)  .repeat_n(period,counts) (counts 2.0 = 5 copies)
combine   a.union(b)  a.intersect(b)  a.subtract(b) (a minus b)  a.smooth_union(b,k)  a.smooth_intersect(b,k)  a.smooth_subtract(b,k)
surface   .onion(t) (hollow shell, thickness 2t; open it with subtract)  .inflate(r) (round off, or shrink for r<0)
          .displace(amp,freq,seed) (Perlin noise; amp small against the size)  .displace_by(|p| number, amp)
material  .material(id) (any Int, default 0; the nearest surface's id is reported; a cut face has the cutter's id)
evaluate  s.dist(p) -> Float  s.inside(p)  s.hit(p) -> Hit { d mat other blend }  (blend 0..0.5: weight of `other` near a smooth seam)
          s.normal(p) (central differences, 6 calls)  s.normal_with(p,eps)  s.grad(p) -> Grad { d g } (analytic: sphere, box, plane and
          every operation on them; central differences for the rest)  s.laplacian(p,eps) (about 2/r near a sphere: edges > 0, creases < 0)
          s.bounds() -> Aabb { lo hi } (also .size() .center() .contains(p) .merge(o) .grow(r))
grid      s.sample(origin,cell,nx,ny,nz) -> Field !async  (all cores; the same bytes as .sample_serial(...), whatever the threads)
          s.sample_bounds(cell,margin)  f.at(ix,iy,iz)  f.point(ix,iy,iz)  f.inside_count()  f.blocks  f.skipped  f.data (x fastest)
free      sdf.smooth_min(a,b,k) sdf.smooth_max(a,b,k)  sdf.sphere_dist(p,r) box_dist(p,h,r) capsule_dist cylinder_dist cone_dist torus_dist ...
```

- Every call returns a new object: `let leg = sdf.cube(0.05, 0.4, 0.05)` can be placed four times (`leg.at(0.5, 0.4, 0.5)`, ...) and joined with `union`.
- Order matters: `sdf.cone(0.3, 0.5).rotate_z(1.57).at(2.0, 0.0, 0.0)` turns the cone about its own centre, then moves it. Rotate before `at`.
- `smooth_union(b, k)`: the seam blends over a width `k` (the surface bulges by up to `k / 4`); the cheap polynomial blend of the demos. `k = 0.0` is a plain union.
- Distances are exact for sphere, box, capsule, cylinder, cone, torus, hex prism, plane and for `union` outside the objects; approximate for an ellipsoid, `smooth_*`, `onion` inside, `displace` and `scale_xyz` (a lower bound or a near estimate: right sign, right zero, fine for tracing and baking, not for exact offsets).
- `at` and `translate` take `x, y, z` and a `Vec3`; there is no `sdf.sphere(r, center)`.
- Grid blocks: a block of 4x4x4 samples whose middle is farther than 1.25 times its radius from the surface is skipped (its samples all hold the middle's distance: the sign is right, the size within the radius). Use `sample_bounds(0.05, 0.2)` to cover an object with a margin.
- Cost (native, one core): a primitive 15-60 ns, each translate or smooth union about 20 ns more, a 20-primitive object about 1 us per distance, six times that for `normal`. Keep objects at 100 nodes or fewer per point; sample a grid once and reuse it.

| Wrong | Right |
|---|---|
| `sdf.box(2.0, 1.0, 1.0)` for a 2 by 1 by 1 box | `sdf.cube(1.0, 0.5, 0.5)`: half sizes |
| `sdf.sphere(1.0).at(Vec3.new(1.0, 0.0, 0.0))` | `.at(1.0, 0.0, 0.0)` or `.translate(vec.Vec3.new(1.0, 0.0, 0.0))` |
| `sdf.union(a, b)` | `a.union(b)` (`sdf.union_all([a, b, c])` for a list) |
| `a.add(b)`, `a.merge(b)`, `a.join(b)` | `a.union(b)` |
| `a.minus(b)`, `a.diff(b)`, `a.cut(b)` | `a.subtract(b)` |
| `s.distance(p)`, `s.sd(p)`, `s.eval(p)` | `s.dist(p)` |
| `s.rotate(1.5)` | `s.rotate_y(1.5)` (`rotate` takes a `vec.Quat`) |
| `s.scale(1.0, 2.0, 1.0)` | `s.scale_xyz(1.0, 2.0, 1.0)` (`scale` takes one number) |
| `sdf.cylinder(r, height)` | `sdf.cylinder(r, height / 2.0)`: half height |
| `s.sample(...)` in a function without `!async` | declare `!async`, or use `sample_serial` |

- A grid of more than `sdf.MAX_SAMPLES` (2^28) samples (`sample`, `sample_serial`, and the grids `surf` makes from a `cell`) traps with a message, as does a NaN or tiny `cell` that would make one.
