# `klog`

Pure, hardware-independent kernel logging and UEFI GOP framebuffer console for SiqodOS:

- `ring`: Fixed-capacity ring buffer with monotonic sequence numbers, overwrite-oldest semantics, and dropped-entry accounting.
- `gop_fb`: Linear 32-bpp RGBX framebuffer backed by `Buf[U8]` (`std.bytebuf` / `put_u32_le`), compact 5x7 bitmap font renderer, scrolling text console, and golden SHA-256 pixel digest verification.
- `sink`: Dual-sink kernel logger routing structured entries simultaneously to `ring.RingLog`, `hw_model.uart16550` (`PortIo`), and `gop_fb.GopConsole`.

Zero `unsafe` code, zero capabilities required (`caps.allow = []`).
