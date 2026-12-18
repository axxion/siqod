# gpusort

Sorting splats by depth on the card with `std.gpusort` (`siq topic gpusort`): a stable 32-bit radix sort of keys with values, as compute stages with workgroup memory, barriers and atomics. The program gives 262,144 splats a depth, uses the bits of the depth as the key (a positive float orders as its bits do) and the splat's index as the value, sorts near to far on the card and checks the result against the CPU reference.

```
siq shader -o spv
siq build src/main.sq -o sorter
sorter spv
```

`siq shader` writes the five modules of the library (`spv/gpusort.radix_count.spv` and the others) because the program uses `std.gpusort`. Without a Vulkan loader or device the program sorts 300 splats on `gpu.soft` instead, prints `skip: REASON` and exits with 0. On the GTX 1050 Ti the sort of a million pairs takes 5.3 ms of GPU time (the test of `siq topic vulkan` prints it; the first sort of a program, with its preparation, is slower).
