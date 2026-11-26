# vulkan_cube

A lit, textured cube spinning in a `std.window` window, drawn by `std.vulkan` (task 5.9g3b): the device is opened for the window (`vulkan.open_window`), the cube is drawn into an image of ours with the SPIR-V that `siq shader` writes for the shader functions in `src/cube.sq`, and `d.present(sc, image)` blits the picture onto the swap chain and shows it. The swap chain follows a resize of the window.

```
siq shader -o spv
siq build src/main.sq -o cube
cube spv                  # a window until it is closed
cube spv --auto 40        # 40 frames and a resize in the middle, the pictures checked against gpu.soft, then it exits
```

Without a Vulkan loader, a device that can present, or a desktop the program prints `skip: REASON` and exits with 0. Presenting is written for Windows so far (`VK_KHR_win32_surface`). `compiler/tests/vulkan_window.rs` builds and runs the `--auto` mode.
