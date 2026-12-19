# Topic: surf

`std.surf`: from an `sdf.Sdf` (`siq topic sdf`) the points on its surface (surfels) or a triangle mesh, and the light that does not move baked into every one of them: ambient occlusion, openness to the sky, visibility of point lights. Deterministic: the same bytes on every target and for any number of threads (`!async` forms run on all cores, `_serial` forms on one, same result). Y up.

```siqod run
let slab = sdf.cube(2.0, 0.5, 2.0).at(0.0, -0.5, 0.0)
let ball = sdf.sphere(0.5).at(0.0, 1.0, 0.0)
let scene = surf.Scene.new().add(slab).add(ball).light(0.0, 4.0, 3.0, 8.0)
let s = surf.surfels_serial(ball, 0.1, 7).bake_serial(scene)
var top = 0
var bottom = 0
for i in 0..s.n {
    if s.normal(i).y > s.normal(top).y {
        top = i
    }
    if s.normal(i).y < s.normal(bottom).y {
        bottom = i
    }
}
print(s.n)
print("top: ao {s.get(top, surf.AO).fixed(2)} up {s.get(top, surf.UP).fixed(2)} light {s.get(top, surf.LIGHT).fixed(2)}")
print("bottom: ao {s.get(bottom, surf.AO).fixed(2)} up {s.get(bottom, surf.UP).fixed(2)} light {s.get(bottom, surf.LIGHT).fixed(2)}")
let m = surf.mesh_serial(ball, 0.25)
print("{m.n} vertices, {m.tri_count()} triangles")
```

```output
307
top: ao 1.00 up 1.00 light 1.00
bottom: ao 0.50 up 0.00 light 0.00
56 vertices, 108 triangles
```

```
sample    surf.surfels(obj,cell,seed) -> Surfels !async   (about one surfel per cell x cell of surface; cell = spacing; same seed, same points)
          surf.mesh(obj,cell) -> Mesh !async   (surface nets: a vertex per grid cell the surface crosses, two triangles per crossed edge)
          surf.surfels_serial(..) surf.mesh_serial(..) (no !async)   obj needs bounds: no plane, no endless repeat
scene     surf.Scene.new().add(obj).add(obj2).light(x,y,z,k).sky_dir(x,y,z).with_range(reach,far)
          light k = shadow softness (4 soft, 16 hard); at most 4 lights; sky default straight up; reach 0.6 (AO probes), far 12 (shadow rays)
          sc.surfels(cell,seed) sc.mesh(cell) (every object, OBJ = its index; _serial forms too)   sc.dist(p) (nearest object, boxes skip far ones)
bake      s.bake(scene) -> Surfels !async    m.bake(scene) -> Mesh !async    s.bake_serial(scene) m.bake_serial(scene)   (a new value; s is not changed)
read      s.n  s.cell  s.get(i, field) -> Float  s.pos(i) s.normal(i) -> Vec3  s.concat(o)    m.tri_count()  m.tris (3 indices per triangle, counter-clockwise from outside)
          s.data / m.data: Buf[F64], STRIDE = 20 numbers per element
```

The record, the same for a surfel and a mesh vertex (offsets are `surf.NAME`):

| Offset | Name | Meaning |
|---|---|---|
| 0..2 | `POS` | position |
| 3..5 | `NRM` | unit normal (gradient of the field) |
| 6 | `CURV` | mean curvature, `1 / r` on a sphere (Laplacian / 2) |
| 7 | `RADIUS` | 0.75 cell: the size to splat |
| 8, 9, 10 | `MAT` `OTHER` `BLEND` | material id, the other material across a smooth seam, its weight 0 to 0.5 (`Sdf.hit`) |
| 11 | `OBJ` | index of the object in the scene |
| 12 | `AO` | ambient occlusion: 5 probes along the normal up to `reach`, each shut by `(h - d) / h`; 1 open, 0 shut |
| 13 | `SKY` | soft visibility along the sky direction (a ray of at most 32 steps, `k = 6`) |
| 14 | `UP` | the same straight up (+y) |
| 15..18 | `LIGHT + j` | soft visibility of light `j` (0 where there is no light) |
| 19 | `KIND` | 0 surfel, 1 mesh vertex |

Before the bake `AO SKY UP` are 1 and the lights 0.

- A surfel is a candidate in every cell of a grid over the bounds (moved by a hash of the cell and the seed), pulled onto the surface by up to three steps along the gradient, and dropped if another is within 0.6 cell; the order is by block layer, then y, x, z, so the result does not depend on threads.
- `cell` small enough for the thinnest part: a post of radius 0.05 has no surfel at `cell` 0.3. About 250,000 surfels or mesh vertices bake in 1.3 s on 8 cores (`docs/performance.md`).
- The light is baked once; the renderer multiplies it by `n . l`, distance and colour.

| Wrong | Right |
|---|---|
| `bake.light(s, scene)`, `surf.bake(s, scene)` | `s.bake(scene)` |
| `surf.surfels(obj, cell)` | `surf.surfels(obj, cell, seed)` |
| a fifth `.light(..)` | at most four lights |
| `surf.surfels(plane, 0.1, 1)` | give the object bounds: `sdf.cube(..)` for the ground |
| `s.data[i * 12 + 8]` | `s.get(i, surf.MAT)` |
| `surf.surfels(..)` in a function without `!async` | declare `!async`, or use `surf.surfels_serial` |

- `surfels` and `mesh` take a `cell` whose grid has at most `sdf.MAX_SAMPLES` samples; a smaller one (or NaN) traps with a message. Any `seed` is fine (the hash wraps).
