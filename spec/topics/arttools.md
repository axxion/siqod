# Topic: arttools

`siq art`: the tools for working on code-made art (`siq topic art`) without a window: `shot` renders one object or frame to a PNG, `diff` and `hash` say whether a change moved what it meant to, `bench` times the stages, `cache` counts and clears the content-hashed cache of baked containers that `std.asset_fs` keeps. The library half is two small APIs, `art.shot_args` (the settings of a shot) and `asset_fs.Cache` (the cache).

```siqod run
let s = art.shot_args(["--object", "anvil", "--dir", "3", "--look", "gouache", "--size", "40x36", "--out", "a.png", "extra"]).unwrap()
print("{s.object} dir {s.dir} level {s.level} {s.look} {s.w}x{s.h} zoom {s.zoom} -> {s.out}, rest {s.rest}, cache [{s.cache_dir}]")
match art.shot_args(["--look", "neon"]) {
    ok(_) => print("accepted")
    err(e) => print(e)
}
let c = asset_fs.Cache.new("target/art-cache", "library-1")
print("{c.key(["anvil", "0"]) == c.key(["anvil", "0"])} {c.key(["anvil", "0"]) == c.key(["anvil", "1"])} {c.key(["a", "b"]) == c.key(["ab"])}")
print("{c.key(["anvil", "0"]) == asset_fs.Cache.new("target/art-cache", "library-2").key(["anvil", "0"])}")
var p: plane.Plane[U8] = plane.Plane.new(4, 4, 4)
p.seti(1, 1, 0, 200)
var w = asset.Writer.new()
let _id = w.add("hut/albedo", p)
let off = asset_fs.Cache.new("", "")
let got = off.fetch(["hut"], asset.Opts.new(), || w).unwrap()
print("hit {got.1}, red {got.0.plane_u8(0).unwrap().at(1, 1, 0)}")
```

```output
anvil dir 3 level 0 gouache 40x36 zoom 1 -> a.png, rest ["extra"], cache []
`--look` is pixel, gouache or flat, not `neon`
true false false
false
hit false, red 200
```

## shot

```
siq art shot [FILE.sq|DIR] [--object NAME] [--dir N] [--level L] [--look pixel|gouache|flat] [--size WxH] [--zoom Z] [--out FILE.png]
             [--no-cache | --cache DIR] [--std DIR] [-- ARGS...]
```

Builds the program natively (the bake is too slow for the interpreter) and runs it with the settings as its arguments, then removes the executable; the status is the program's. Headless: nothing opens a window. The settings are **fixed**: the same options give the same bytes on every target and for any number of threads. `art.shot_args(env.args())` reads them into an `art.Shot`: `object` (a name the script knows), `dir` (0 to 7, the camera's direction), `level` (how fine the bake is, 0 the coarsest; the script decides what it means), `look` (`shot.art_look()` is the `art.Look`), `w` and `h` (0: the script's own), `zoom` (screen pixels per art pixel in the PNG), `out`, `cache_dir`, `salt`, and `rest` (the arguments it did not take). A bad option is an `err` the script prints before it exits with status 2.

`examples/art/shot_scene` is the pattern: `siq art shot src/shot_scene.sq --object anvil --dir 2 --level 1 --look gouache --out anvil.png` bakes an object of the forge scene from all 8 directions, writes the PNG of the one asked for and says `(baked)` or `(cache hit)`. What the model looks at next is the PNG; `diff` tells it what changed.

## diff and hash

```
siq art diff A B [--tol N] [--min-ssim X] [--heat OUT.png]
siq art hash FILE.png...
```

`A` and `B` are PNG files or 64-digit **frame hashes** (the SHA-256 of `WxH:` and the RGBA bytes, which `hash` prints and a golden can be kept as: then only the hashes are compared). For two pictures it prints both hashes, then:

```
pixels: 222 of 988 differ by more than 0 (22.46%); 222 differ at all
largest step: 204 at 13,22; mean step: 9.9251
box: 4,8 to 21,33
ssim: 0.746163
heat map: heat.png
result: different
```

(the hearth of `shot_scene` from direction 1 and from direction 2)

- A **step** is the largest difference of a pixel's four channels. `--tol N` (0 to 255) leaves steps up to N out of the count (a lossy path, a dithering seed) but they stay in `differ at all` and in the SSIM.
- **SSIM** is of the luminance (premultiplied by alpha), the mean over 8 by 8 blocks of `(2 mx my + C1)(2 cov + C2) / ((mx^2 + my^2 + C1)(vx + vy + C2))`, `C1 = 6.5025`, `C2 = 58.5225`: 1 for the same picture, near 0 for unrelated ones. It is computed with `+ - * /` alone, so every target prints the same digits. `--min-ssim X` fails a picture below X even when the steps are within the tolerance.
- The **heat map** has the size of the pictures: an unchanged pixel is a quarter-bright copy of B, a step within the tolerance is blue, a larger one runs red (small) to yellow to white (255). Look at it to see *where*.
- **Status**: 0 when no step is beyond the tolerance and the SSIM reaches `--min-ssim` (`same` or `similar`), 1 when they differ (a different size is a difference), 2 for a bad command line or an unreadable file.

## bench

```
siq art bench [FILE.sq] [--filter NAME]... [--list] [--json] [--save NAME] [--compare NAME] [--fail] [--millis N]
```

Builds the program natively and runs it with those options. The program times its stages with `std.bench`'s `Config` (`var cfg = bench.config()`, `cfg.run("stage", |n| { for _ in 0..n { ... } })`, `cfg.finish()`), so that its set-up, a baked scene, is made once and not timed; the report, the baselines and `--compare` are those of `siq bench` (`siq topic bench`). `bench/art/stages.sq` times the field, the surfels, the light bake, the raster, both looks, the sprite compositor and the light pass; the numbers are in `docs/performance.md`.

With `--watch [--interval MS] [--max-runs N] [--for SECONDS] [--watch-file FILE]...` (the options and the loop of `siq art shot --watch`, `siq topic hotreload`) it times the stages again when a file changes: a change to the program's source builds it first, a change to a `--watch-file` file only runs it, a file saved with the same bytes runs nothing; each run prints its report and `watch: run N: status S`, and `--save`/`--compare` work as in one run. It ends after `--max-runs` runs or `--for` seconds and removes the executable.

## the cache

```
siq art cache [stats|clear] [--dir DIR]
```

`asset_fs.Cache.new(dir, salt)` is a directory of `.sqa` containers (`siq topic asset`) named by a hash of what made them. `cache.fetch(parts, opts, || writer)` gives `(asset, hit)`: the file of the key of `parts` when it is there and checks (the SHA-256 of the file and every plane's CRC-32), else the container the closure makes, written atomically (`fs.write_atomic`) and read back from its own bytes; a damaged file is baked again and replaced. With `dir` empty the cache is off (every call bakes, nothing is written). `cache.fetch_cels(parts, dirs, || sprites)` is the same for the cels of baked sprites (`art.bake`, `art.bake_batch`): `(cels, hit)`, `examples/art/bake_cache` (6.4 s baked, 0.11 s read).

- The **key** is the SHA-256 of the format, the salt and the parts, each length-prefixed (`["a", "b"]` is not `["ab"]`). A part is what the bytes depend on: the object's name, the numbers of its look, `asset_fs.digest(comptime embed("anvil.sq"))` of its source. A change to one part is a miss for that object alone; every other file stays.
- The **salt** is everything else the bytes depend on: `siq art shot` passes `--salt`, the SHA-256 of every file of the standard library it built with (of the directory `--std` names, if given), of the `.sq` files under `src` of the program's package and its `siq.toml`, and of a `--salt TEXT` you give. A new compiler or library, or an edit to the program (its materials, camera, levels), re-bakes everything and nothing stale is read; the parts then only need to name what differs between objects. A program run by `siq run` has no salt (the default is empty): pass one, or keep the cache off.
- The cache is `target/art-cache` of the package (`siq art shot` passes `--cache`; `art.Shot.cache_dir` is empty, the cache off, unless given). A container is the same bytes for the same bake on every target, so a cache filled on one machine is right on another and can be shared or committed. `siq art cache` counts the files and their bytes; `clear` removes them.
- `fetch` bakes in the closure's effects (`!async` for the baker). It is for programs with `std.fs` (not `--target wasm`).

## hot reload

`siq art shot ... --watch [--interval MS] [--max-runs N] [--for SECONDS] [--watch-file FILE]...` builds and runs the program, then runs it again when its source or a watched file changes; `asset_fs.Watcher` is the library half and `examples/art/village_win` reloads its `palette.txt` in a running window. See `siq topic hotreload`.

## What is not here

A running **compiled** program does not change its own code: what reloads while a window runs is data it reads (a palette, a table), and a script change goes through `siq art shot --watch`, which rebuilds. `siq art diff` compares two pictures; a model that wants to know whether a frame is still the golden keeps the frame hash and compares the hash.
