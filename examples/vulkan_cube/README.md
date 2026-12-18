# vulkan_cube

A lit, textured cube spinning in a `std.window` window, drawn by `std.vulkan` (task 5.9g3b): the device is opened for the window (`vulkan.open_window`), and each frame is drawn straight into an image of the swap chain (`d.begin_frame(sc)`, a write of the frame's uniforms into the buffer of its slot, `d.end_frame(sc, frame, ...)`; two frames are in flight) with the SPIR-V that `siq shader` writes for the shader functions in `src/cube.sq`. The swap chain follows a resize of the window.

```
siq shader -o spv
siq build src/main.sq -o cube
cube spv                  # a window until it is closed
cube spv --auto 40        # 40 frames and a resize in the middle; the pictures are read back from the swap chain and checked against gpu.soft
cube spv --bench 300      # frame times at 1920 by 1080: the cube, then 64 cubes (src/crowd.sq), into the swap chain and into a picture of their own
cube spv --forge 300 [W H SM [apart]]   # frame times of the forge-like scene (src/forge.sq: 5,992 surfels, 64 moving characters, a shadow map of SM by SM; default 1920 by 1080 and 128; `apart` lifts the ground's coplanar quads by a millimetre or three), then the last frame captured and compared with gpu.soft
```

Without a Vulkan loader, a device that can present, or a desktop the program prints `skip: REASON` and exits with 0. Presenting is written for Windows so far (`VK_KHR_win32_surface`). `compiler/tests/vulkan_window.rs` builds and runs the `--auto` mode; the figures of `--bench` and `--forge` are in `docs/performance.md`.
