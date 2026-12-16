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
- **Status:** Open note (adopted `std.bytebuf` / `Buf[U8]` in new packages such as `os/libs/klog`).
- **Observation:** `std.bytebuf` and `Buf[U8]` provide O(1) 1-byte-per-byte builders and in-place `put_u16_le`/`put_u32_le`/`put_i64_le` + `u16_le`/`u32_le`/`i64_le` readers, which we now use for packed byte buffers (e.g. GOP framebuffer). Existing `arch_x86`/`boot_parse`/`ipc`/`virtqueue`/`elf_loader` modules keep `List[U8]` where APIs directly operate on `U64` addresses above `Int.max` (`>= 2^63`), since `Buf[U8].i64_le` / `put_i64_le` operate on signed `Int` rather than `U64`.
