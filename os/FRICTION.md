# Siqod Language & Tooling Friction Log (`os/`)

Observations collected while writing hardware-independent OS packages under `os/libs/`.
Classes: `gap` (missing language/stdlib capability), `sheet` (missing/unclear spec sheet info), `diag` (poor diagnostic), `slip` (minor inconsistency), `note` (ergonomic observation).
Rule: Every new entry must be verified with a minimal probe on the current `bin/siq.exe` before logging.

---

## F-001 (`gap` -> CLOSED / FALSE REPORT): Hex formatting on `U64`
- **Status:** Closed (false report).
- **Resolution:** Verified directly on `bin/siq.exe`: `U64.hex()` works natively for values above `Int.max` (e.g., `(0xFFFFFFFF80000000).to[U64]().hex()` produces `"ffffffff80000000"`). `os/libs/kernel_core/src/pf.sq` has been updated to use `cr2.hex()` directly.

## F-002 (`sheet` -> CLOSED / FALSE REPORT): `prop` parameter types for `U8`/`U16`/`U32`/`U64`
- **Status:** Closed (false report).
- **Resolution:** Verified directly on `bin/siq.exe`: `prop` supports `U8`, `U16`, `U32`, and `U64` parameters natively. `arch_x86`, `boot_parse`, `hw_model`, and `kernel_core` property tests have been updated to take typed unsigned parameters directly without `Int` masking workarounds.

## F-003 (`note`): `std.bytebuf` and `Buf[U8]` vs `List[U8]` for unsigned 64-bit binary structs
- **Status:** Open note (adopted `std.bytebuf` / `Buf[U8]` in new packages such as `os/libs/klog`, `os/libs/hw_model/src/virtio_blk.sq`, and `os/libs/fs`).
- **Observation:** `std.bytebuf` and `Buf[U8]` provide O(1) 1-byte-per-byte builders and in-place `put_u16_le`/`put_u32_le`/`put_i64_le` + `u16_le`/`u32_le`/`i64_le` readers, which we now use for packed byte buffers (e.g. GOP framebuffer, VirtIO-blk headers, CAS filesystem blocks). Existing `arch_x86`/`boot_parse`/`ipc`/`virtqueue`/`elf_loader` modules keep `List[U8]` where APIs directly operate on `U64` addresses above `Int.max` (`>= 2^63`), since `Buf[U8].i64_le` / `put_i64_le` operate on signed `Int` rather than `U64`.

## F-004 (`gap`): Unsigned integer `.to[U8/U16/U32/U64]()` conversions are not `!nopanic`
- **Status:** Open (verified on current `bin/siq.exe` during Phase 3 `os/kernel` build).
- **Minimal example:**
  ```siqod
  use std.x86
  @interrupt(128)
  fn handler(p:U64)!ring0!unsafe!noalloc!nopanic{
    unsafe{
      let port=(p&0xFFFF).to[U16]()   // E0513: `to` is not `!nopanic`
      let v=x86.in32(port).to[U64]()  // E0513: `to` is not `!nopanic`
    }
  }
  ```
- **Observation:** Both lossless widening (`U8/U16/U32 -> U64`) and masked/wrapping narrowing (`U64 -> U8/U16/U32`) fail `E0513` inside `!nopanic` `@interrupt` handlers. Providing `!nopanic` lossless widening or `trunc_u8`/`trunc_u16`/`trunc_u32` (or `wrap_to`) would eliminate the need to reinterpret `Ptr[U16]`/`Ptr[U32]` slots in syscall dispatchers.

## F-005 (`diag`): `@arena(N)` below `1 MiB` on `--target x86_64-none` compiles cleanly but OOMs on the first allocation
- **Status:** Open (verified on current `bin/siq.exe` during Phase 6 `os/user/shell.sq` QEMU run).
- **Minimal example:**
  ```siqod
  use std.bytebuf
  @arena(65536)
  fn main() {
    let _b = bytebuf.new() // runtime trap: `error: out of memory`
  }
  ```
- **Observation:** The freestanding/`x86_64-none` allocator carves `CHUNK = 1 << 20` (`1 MiB`) on the first small allocation, so any `@arena(N)` with `0 < N < 1048576` compiles without warning but traps with `out of memory` at runtime. Emitting a compile-time warning or error when `0 < arena_bytes < CHUNK` (or clamping `CHUNK` to `arena_bytes`) would prevent silent runtime OOMs in small Ring 3 binaries.
