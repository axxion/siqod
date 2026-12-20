# Topic: noise

`std.noise`: integer hashes, noise, Voronoi cells and seeded random streams for code-made worlds, textures and games. Deterministic: integer hashing (PCG, never a `sin` hash) and `+ - * /` on floats, so a seed makes the same rock, terrain or loot on every target (`siq topic math`). A `seed` is any `Int`: another seed is an unrelated field. Positions are `Float`; scale them to scale the features (`x * 0.05` for features 20 units wide).

```siqod run
print(noise.value2(1.5, 2.5, 7))
print(noise.perlin2(1.5, 2.5, 7))
print(noise.fbm2(1.5, 2.5, 7, 4))
let c = noise.voronoi2(1.5, 2.5, 7)
print(c.id)
print(c.dist)
var rng = noise.Mulberry32.new(42)
print(rng.next_u32())
print(rng.below(100))
var r64 = noise.Rng64.new(42)
print(r64.next_float())
print(noise.hash2(10, 20, 1))
```

```output
0.5507355906884186
-0.5
-0.11341601640376163
4051755425
0.46851059541997053
2581720956
44
0.7415648787718233
1096668776
```

```
hashes    hash1(x,seed) hash2(x,y,seed) hash3(x,y,z,seed) -> Int 0..4294967295 | unit2 unit3 -> Float 0.0..1.0
value     value2(x,y,seed) value3(x,y,z,seed)      0.0..1.0, smooth random values on the integer lattice
gradient  perlin2 perlin3 simplex2 simplex3        about -1.0..1.0, 0 on the lattice (perlin), no grid look (simplex)
fractal   fbm2(x,y,seed,octaves) fbm3(x,y,z,seed,octaves)   octaves (at most 64) of perlin: x2 frequency, x0.5 amplitude, about -1..1
          fbm2_with(x,y,seed,octaves,lacunarity,gain)  fbm3_with(...)
voronoi   voronoi2(x,y,seed) voronoi3(x,y,z,seed) -> noise.Cell { dist edge id x y z }
streams   noise.Mulberry32.new(seed) and noise.Rng64.new(seed): next_float() 0.0..1.0, below(n) 0..n, range(lo,hi), chance(p), gauss()
          Mulberry32: next_u32() (the JavaScript mulberry32: same numbers)   Rng64 (SplitMix64): next_u64() -> U64, next_int(), split()
```

- Voronoi: one feature point per lattice cell of side 1. `dist` is the distance to the nearest point, `edge` the distance to the nearest border between two cells (thin cracks where it is small), `id` a hash of the nearest cell (0..4294967295; the same for the whole cell: pick a biome, a colour or a material by `c.id % n`), `x y z` the nearest point (`z` is 0 in 2D).
- A stream is a value with state: `var r = noise.Rng64.new(seed)`, then `r.next_float()`. One stream per part of the world (`r.split()`), so adding a rock does not change the trees. `below(n)` and `range` are one multiply or modulo, a bias far below what a game shows.
- `fbm` of one octave is `perlin`; every octave is shifted so that the lattice zeros of the octaves do not line up.
- Positions beyond 2^50 lose their fraction; NaN positions give cell 0. Seeds are used by their low 32 bits in the hashes (`Rng64` uses all 64).
- Height maps: `let h = noise.fbm2(x * 0.01, y * 0.01, seed, 5)`; caves: `noise.simplex3(...) > 0.4`; cracks: `c.edge < 0.03`; a flagstone floor: `noise.voronoi2(x * 0.2, y * 0.2, seed).id`.
