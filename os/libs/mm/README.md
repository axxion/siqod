# `mm`

Pure, hardware-independent physical memory manager for SiqodOS:

- `buddy`: Binary buddy frame allocator (`4 KiB` base frames up to `2^max_order` contiguous blocks), recursive split and buddy coalescing, double-free and interior-free detection, and **Zero-on-Free** frame scrubbing (verified on host-simulated backing storage).

Zero `unsafe` code, zero capabilities required (`caps.allow = []`).
