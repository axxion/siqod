# Topic: light

`std.light`: deferred lighting and the look pass of code-made art, on the CPU. It takes the planes of one art frame (`sprite.Frame`, `siq topic sprite`) whose albedo is the surface's own colour (baked with `art.flat()`, no light in it), lights it with the sun of an hour of the day, shadows marched over the depth plane, point lights with flicker, snow, wet ground, cloud shadows and fog, gives the colour the look (the palette vote with an outline, or gouache), draws rain on top and upscales with nearest neighbours into `Buf[U32]` pixels for `window.put_pixels`. Bands of rows run on all cores and are joined in order: the same pixels for any number of threads. Scalar `Float` and integers only (no SIMD, no fast math): the same bytes on the interpreter, native code and `wasm`.

```siqod run
// a frame by hand: ground (material 9) and a front-facing wall (material 3); in a game it comes from baked sprites (`siq topic sprite`)
let cam = art.camera(50.0, 0, 8, 8.0).size(48, 32).look_at(0.0, 0.0, 0.0)
var f = sprite.Frame.new(48, 32)
let up = art.oct_encode(vec.Vec3.new(0.0, 1.0, 0.0))
let front = art.oct_encode(vec.Vec3.new(0.0, 0.0, 1.0))
for y in 0..32 {
    for x in 0..48 {
        let q = y * 48 + x
        let v = (16.0 - (y.to[Float]() + 0.5)) / 8.0
        let wall = x >= 20 and x < 30 and y >= 8 and y < 18
        let z = if wall { 1.2 } else { -(cam.up.y * v) / cam.toward.y }
        let n = if wall { front } else { up }
        f.albedo.px[q * 4] = (if wall { 160 } else { 120 }).to[U8]()
        f.albedo.px[q * 4 + 1] = (if wall { 150 } else { 100 }).to[U8]()
        f.albedo.px[q * 4 + 2] = (if wall { 140 } else { 80 }).to[U8]()
        f.albedo.px[q * 4 + 3] = 255.to[U8]()
        f.normal.px[q * 2] = n.0.to[U8]()
        f.normal.px[q * 2 + 1] = n.1.to[U8]()
        f.depth.px[q] = (32768.0 + z * 2048.0).round().to[Int]().to[U16]()
        f.ao.px[q] = 255.to[U8]()
        f.sky.px[q] = 255.to[U8]()
        f.id.px[q] = (if wall { 3 } else { 9 }).to[U8]()
        f.coverage.px[q] = 255.to[U8]()
    }
}
let day = light.Scene.new(10.0).with_look(art.flat()).with_ground([9])
let morning = light.render_serial(f, cam, day)
let dusk = light.render_serial(f, cam, day.at_hour(18.0))
let fire = light.Point.fire(0.0, 1.0, 2.0)
let night = light.render_serial(f, cam, day.at_hour(23.0).add(fire))
let rain = light.render_serial(f, cam, day.with_weather(light.Weather.raining(0.8)).at_time(0.5))
print("sun at 6:00 {light.sun(6.0).dir.x > 0.5}, noon elevation {(light.sun(12.0).elevation * 100.0).round() / 100.0}, moon at 0:00 {light.sun(0.0).moon}")
print("ground pixel: morning {morning[28 * 48 + 5].to[Int]() & 255}, dusk {dusk[28 * 48 + 5].to[Int]() & 255}, night by the fire {night[28 * 48 + 24].to[Int]() & 255}")
print("pixels {morning.len()}, rain differs from dry: {rain != morning}")
let big = light.render_serial(f, cam, day.with_zoom(2))
print("zoom 2 gives {light.size(f, day.with_zoom(2)).0} by {light.size(f, day.with_zoom(2)).1}: {big.len()} pixels")
```

```output
sun at 6:00 true, noon elevation 1.0, moon at 0:00 true
ground pixel: morning 113, dusk 63, night by the fire 247
pixels 1536, rain differs from dry: true
zoom 2 gives 96 by 64: 6144 pixels
```

```
scene     light.Scene.new(hour) (clear, pixel look, default palette, zoom 1)   .at_hour(h)   .at_time(seconds) (flicker, clouds, rain and sparkle move with it)   .with_sun(s)
          .with_weather(w)   .add(point) (up to 256; the first 16 cast shadows)   .clear_points()   .with_look(art.pixel(palette) | art.gouache() | art.flat())   .with_ground([ids])   .with_zoom(n)
          .with_shadows(steps, soft, bias)   .with_seed(n)   .with_exposure(k)   .with_checker(on) (opt-in cheaper look, see `docs/performance.md`)
          fields: sun points weather look steps soft bias dist thick point_steps ground zoom seed exposure checker
sun       light.sun(hour) -> light.Sun { dir (toward the sun, world axes), color (with its strength), sky (the shade's light), horizon (fog), elevation 0..1, moon }
          rises at 5.5 in the east (+x), noon the highest, sets at 18.5 in the west (-x), always a little toward the viewer (+z); 18.5 to 5.5 the moon (cool, dim); Sun.none() is dark
point     light.Point.new(x, y, z, color, radius) | .fire(x, y, z) | .torch(x, y, z)   .with_color(c)   .with_radius(r, falloff)   .with_flicker(amount, rate, seed)   .with_intensity(k)   .level(time)
          world metres; it ends at its radius; the flicker is two value noises of the time (never below 0); an occluder between it and a pixel is found by marching the depth plane
weather   light.Weather.clear() | .raining(k) | .snowing(k)   .with_cloud(k)   .with_fog(k)   .with_wet(k)   fields: rain snow wet cloud fog wind (all 0..1, the wind in m/s)
          rain: streaks (slanting, falling), wet ground with puddles that mirror the sky, an overcast sky; snow: white where the normal faces up and the sky is open, ragged edge,
          sparkle in the sun; cloud: shadows that drift with the wind (the sun dims as it grows); fog: toward the horizon colour, more with distance up the screen
render    light.render(frame, cam, scene) -> Buf[U32] !async (all cores)   light.render_serial(...) (one thread, the same pixels)   light.size(frame, scene) -> (w * zoom, h * zoom)
          light.render_into(mut buf, frame, cam, scene) !async: the same pixels into a buffer you keep from frame to frame (a new 1920 x 1080 one costs 1.4 ms of zeroed pages a frame)
          var cache = light.Cache.new()   light.render_cached(mut cache, mut buf, frame, cam, scene) !async: the pixels of render_into, lit again only where something changed
          cache.stats() -> (bands kept, bands lit with their static half kept, bands lit whole)   cache.clear()
          light.to_plane(px, w, h) -> plane.Plane[U8] (RGBA)   light.to_image(px, w, h) -> png.Image   light.pick(scene, target, base, pull) -> palette index (the vote of art.pick from tables)
```

The camera is the one that made the frame (the sprites' scale, direction 0): the sun and the lamps are in world metres and the depth plane (`32768 + z * 2048`) is read against it. Shadows are rays marched over the depth plane toward the sun (`steps` samples, closer together near the receiver, a per-pixel start, `soft` the widening of the edge, `bias` metres against self shadow, `thick` how thick a thing is, `dist` the longest shadow): a surface nearer than the ray by less than `thick` blocks it. Ground ids (`with_ground`) are where puddles form and where the gouache look draws its dark seams. The look pass reuses `std.art`: the palette vote is `art.pick` (cube roots from a table), a lit pixel with a much farther neighbour is a silhouette and takes the rim colour (`art.ink`), gouache cuts the light into five tones with brush strokes laid in the world (`art.ramp`), tinted by the light's colour, with the edge rules and the paper. The strokes are the look's brush (`art.gouache().with_brush(b)`, `siq topic art`; the default is the old bytes). Coloured light (moon, low sun) frees the vote from the surface's hue so that a moonlit roof goes blue. Empty pixels show the horizon colour.

**The cache.** A pixel is lit in two halves: the static one (world place, normal, the sun's shadow and each lamp's, snow, puddles, the gouache brush, the edge rules) depends on the planes, the camera, the sun's direction and the lamps' places; the dynamic one (the colours of sun, sky and lamps, clouds, flicker, snow's sparkle, rain, the look) on the rest. `render_cached` keeps each band's pixels and static half and the last frame's planes (its buffers, not copies: pass a new frame each time, or a copy), compares the planes exactly, and lights again only what a change reaches: the dynamic half where a colour, a flicker or a cloud moved, the static half where a plane changed or a shadow's ray crosses a changed depth. The pixels are always those of `render`. 640 x 360 gouache, 8 threads: a still frame 0.2 ms at noon, 2.3 at dusk with the fire flickering, 3.6 in rain (`render_into`: 5.0, 5.6, 7.9). A change of camera, snow, wet, shadow settings, look or lamp place lights the bands as `render_into` does, at its cost (`at_hour` moves the sun at every call: round the hour to a minute); a sprite next to a lamp or in a low sun's long shadows shades a wide wedge, lit again. In `window.frame_loop(|dt| ...)` a captured `var cache` works; a closure that is kept holds it and the buffer in `Shared`s: `var c = held.modify(|v| (light.Cache.new(), v))`, render, `held.set(c)`.

`examples/art/village_frame` (`light`) writes golden contact sheets of the village in six variants (noon, dusk and night with the forge, rain, snow, a snowy night) in both looks and times the lighting (`lightbench`, `still` `moving` `cold` for the cache); `examples/art/village_win` is the village in a window with `[` `]` for the hour, `N` night, `R` rain, `S` snow, `L` the forge, `G` gouache. Speed is in `docs/performance.md`. GPU: `siq topic lightgpu`.
