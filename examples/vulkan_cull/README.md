# vulkan_cull

Culling on the card and an indirect draw (C47): 2,000,000 instances, a tenth of them inside a window. A compute stage (`cull` in `src/main.sq`) tests each instance and compacts the visible ones into a list with an atomic counter; the counter is the instance count of the draw command, so `d.render_indirect` draws exactly the visible instances and the count never goes through the host. A frame is the counter reset (`d.write_range`), the culling pass and the draw.

```
siq shader -o spv
siq build src/main.sq -o cull
cull spv                        # 2,000,000 instances, 60 frames, the milliseconds of each pass
cull spv 200000 picture.png     # another count (a multiple of 1000) and the last picture as a PNG
```

On a GTX 1050 Ti: the culling pass 0.34 ms, the indirect draw of 199,712 visible quads 0.35 ms, at 1280 by 720. Without a Vulkan loader or device the program prints `skip: REASON` and exits with 0. `compiler/tests/vulkan/src/cull.sq` runs the same scene on the card and on `gpu.soft` and compares them (`siq topic vulkan4`).
