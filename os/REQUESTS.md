# Compiler Requests (`os/` -> Main Siqod Compiler Track)

This file tracks every compiler/stdlib feature required by `os/` (Phases 0–4).
All compiler implementation is owned by the main Siqod compiler track (`docs/tasks.md` 9.566+); `os/` does not touch `selfhost/`, `compiler/`, `spec/`, or `docs/tasks.md`.

---

## REQ-001: `--target uefi-x86_64` PE32+ Application Output
- **Status:** Delivered (`docs/tasks.md` 9.566+)
- **Why:** Required to produce `\EFI\BOOT\BOOTX64.EFI` for both WSL Ubuntu QEMU+OVMF and real x86-64 UEFI PC boot.
- **Details:**
  - PE32+ image with `Subsystem = 10` (`IMAGE_SUBSYSTEM_EFI_APPLICATION`), no `.idata` (DLL imports) and no `.rsrc` (Windows manifest).
  - Relocatable (valid `.reloc` or RIP-relative PIC) so UEFI firmware can load at any physical address.
  - Entry point using Microsoft x64 ABI: `efi_main(image_handle: Ptr[U8], system_table: Ptr[U8]) -> U64`.
- **Minimal example:**
```siqod
@no_mangle
pub fn efi_main(image_handle: Ptr[U8], system_table: Ptr[U8]) -> U64 {
let _h = image_handle
let _st = system_table
0
}
```

---

## REQ-002: Typed Privileged x86-64 Operations (`std.x86`)
- **Status:** Accepted / Designed as typed `std.x86` on compiler track (`docs/tasks.md` 9.566+)
- **Why:** Phase 1–2 kernel code needs safe, typed access to x86-64 hardware control instructions without raw stringly-typed inline assembly.
- **Required primitives (Phase 1):**
  - Port I/O: `in8(port: U16) -> U8`, `out8(port: U16, val: U8)`, `in16`/`out16`, `in32`/`out32` (COM1 serial, legacy 8259 PIC masking).
  - Descriptor tables: `lgdt(base: U64, limit: U16)`, `lidt(base: U64, limit: U16)`, `ltr(selector: U16)`.
  - Control registers & TLB: `read_cr0/cr2/cr3/cr4() -> U64`, `write_cr0/cr3/cr4(val: U64)`, `invlpg(va: U64)`.
  - MSRs & CPUID: `rdmsr(msr: U32) -> U64`, `wrmsr(msr: U32, val: U64)`, `cpuid(leaf: U32, subleaf: U32) -> (U32, U32, U32, U32)`.
  - Interrupt & halt control: `cli()`, `sti()`, `hlt()`, `pause()`.
- **Required primitives (Phase 2):**
  - Ring 3 & SMP: `swapgs()`, `syscall` / `sysretq` entry/return framing, atomic `cmpxchg64` / `xadd64` (or `std.atomic` on freestanding).
- **Minimal example:**
```siqod
use std.x86

pub fn com1_write_byte(b: U8) !unsafe {
unsafe {
while (x86.in8(0x3FD) & 0x20) == 0 {
x86.pause()
}
x86.out8(0x3F8, b)
}
}
```

---

## REQ-003: x86-64 `@interrupt(N)` ISR Framing
- **Status:** Accepted / In progress on compiler track (`docs/tasks.md` 9.566+)
- **Why:** Currently `interrupt_handlers` is wired only for `freestanding-riscv64`. Phase 1 needs x86-64 exception (`#PF`, `#GP`, `#DF`) and Local APIC timer interrupt handlers.
- **Details:**
  - Saves/restores all clobbered general-purpose registers, distinguishes exceptions with vs. without hardware error codes, returns via `iretq`.
  - Enforces `!noalloc !nopanic` on handler bodies.
- **Minimal example:**
```siqod
@interrupt(32)
fn apic_timer_isr() !noalloc !nopanic !unsafe {
// Acknowledge Local APIC EOI register at 0xFEE000B0
}
```

---

## REQ-004: Volatile MMIO Read/Write (`Ptr.read_volatile` / `Ptr.write_volatile`)
- **Status:** Delivered (`std.x86` / `Ptr`)

---

## REQ-005: Bare-Metal Function Address (`x86.fn_addr`) & Custom Stack Limit (`uefi.set_stack_limit`)
- **Status:** Accepted / In progress on compiler track
- **Why:**
  1. `x86.enter_user(rip, rsp, rflags, cs, ss)` and `IA32_LSTAR` (`syscall` entry) require a `U64` code address of a Siqod function. On `--target uefi-x86_64`, `Ptr.of(f)` is refused with `E0218`, while `x86.handler_addr(f)` only accepts `@interrupt` functions (`E0530`).
  2. The `uefi-x86_64` prologue compares `rsp` unsigned (`CC_B`) against `D_UEFI_STACK`. Switching `main` or SMP AP cores permanently onto dedicated kernel stacks needs `uefi.set_stack_limit(lowest_valid_rsp: U64)`.
- **Minimal example:**
```siqod
use std.x86
fn kernel_cont() !ring0 !unsafe {
unsafe { x86.out8(0xF4, 21) }
}
fn main() !ring0 !unsafe {
unsafe {
x86.enter_user(x86.fn_addr(kernel_cont), 0xFFFF880000105000, 0x002, 0x08, 0x10)
}
}
```

---

## REQ-006: `@naked` (Prologue-Free Entry) Function Attribute
- **Status:** Delivered (`docs/tasks.md` 9.637; verified in `os/kernel` `lstar_entry`)
- **Why:** `IA32_LSTAR` `syscall` entry, SMP Application Processor (AP) 64-bit entry points after SIPI, and low-level context-switch stubs enter with no valid compiler stack frame (`RSP` is either still the user stack or a freshly loaded per-CPU stack). Without `@naked`, the compiler emits a prologue and stack-limit check (`D_UEFI_STACK`) before `swapgs` and stack switching can run, forcing `os/libs/user_bin` to emit hand-encoded byte trampolines.
- **Minimal example:**
```siqod
use std.x86
@naked
pub fn lstar_entry() !ring0 !unsafe !noalloc !nopanic {
unsafe {
x86.swapgs()
// Switch to per-CPU kernel stack and dispatch without compiler prologue/epilogue
}
}
```

---

## REQ-007: Freestanding Ring 3 User-Space Target (`--target x86_64-none` / ELF64)
- **Status:** Delivered (`docs/tasks.md` 9.638; verified with `os/user/hello_user.sq` and `kernel_core.elf_loader`)
- **Why:** Currently `os/kernel` embeds flat x86-64 machine-code programs from `os/libs/user_bin` for Ring 3 services (IPC clients, VirtIO-blk driver, filesystem service). Compiling pure Siqod packages like `os/libs/fs` (`cas_fs`) and `os/libs/hw_model` (`virtio_blk`) directly into freestanding Ring 3 ELF64 binaries (no UEFI boot services, no `std.io` host syscalls, custom syscall runtime) will allow full Siqod user-space services without hand-encoded binaries.
- **Minimal example:**
```siqod
// Compiled with: siq build --target x86_64-none os/services/fs_svc
use cas_fs.cas_fs
pub fn _start() -> ! {
// Ring 3 service loop using `x86.syscall`
}
```

---

## REQ-008: Portable SIMD Vector Operations (`std.simd` / SSE4.2 + AVX2)
- **Status:** Open request (Phase 4 AI runtime preparation)
- **Why:** Phase 4's built-in local inference runtime (quantized Q4/Q8 matrix-vector multiplication, RMSNorm, softmax, attention scoring) requires 128-bit/256-bit packed `F32` and `I8`/`I32` SIMD operations (`f32x8` FMA, `i8x32` dot-product / `vpmaddubsw`) to approach or exceed Rust/C++ bare-metal throughput without external C libraries.
- **Minimal example:**
```siqod
use std.simd
pub fn dot_f32x8(a: simd.F32x8, b: simd.F32x8, acc: simd.F32x8) -> simd.F32x8 {
simd.fma_f32x8(a, b, acc)
}
```

---

## REQ-009: Kernel Syscall Interface for Ring 3 VirtIO-net & Interrupt-Driven Drivers
- **Status:** Design note / OS-side syscall plan (depends on REQ-007 `--target x86_64-none` for full Siqod Ring 3 drivers)
- **Why:** Connecting `os/libs/hw_model` (`virtio_net`) + `os/libs/net_stack` as a real Ring 3 user-mode network service over QEMU `-netdev user,id=n0 -device virtio-net-pci,netdev=n0` requires two kernel syscalls beyond the current VirtIO-blk polling subset:
  1. **`SYS_DMA_ALLOC(pages: U64, hint_va: U64) -> Res[(U64, U64), Errno]`** (requires `Device(bdf)` `RIGHT_WRITE`): allocates physically contiguous zeroed DMA pages (for dual RX + TX virtqueues and ring packet buffers) and maps them RW+NX into the driver's `PML4[1]` user space, returning `(user_va, phys_addr)`.
  2. **`SYS_IRQ_WAIT(dev_handle: U64, timeout_ns: U64) -> Res[U64, Errno]`** (requires `Device(bdf)` `RIGHT_READ`): blocks the Ring 3 driver until its bound PCI IRQ / MSI-X vector fires (woken from the kernel IOAPIC/LAPIC ISR with EOI + interrupt mask) or `timeout_ns` expires, avoiding busy-polling in RX loops.

---

## REQ-010: Ring 3 User-Space Raw Syscall Intrinsic (`9.639`)
- **Status:** Open request (next compiler item for full Siqod Ring 3 services)
- **Why:** On `--target x86_64-none`, `io.print`/`io.eprint` (`SYS_WRITE=10`) and `proc.exit` (`SYS_EXIT=0`) work out of the box, but `x86.syscall` requires `!ring0`. To replace the remaining hand-encoded Ring 3 IPC / VirtIO-blk / VirtIO-net driver binaries in `os/libs/user_bin` with pure Siqod programs compiled via `--target x86_64-none`, user-space code needs a non-`!ring0` raw syscall intrinsic.
- **Requested signature (e.g. `std.sys.syscall5` or `std.x86.user_syscall`):**
```siqod
// Available on `--target x86_64-none` WITHOUT `!ring0`:
// Register ABI: rax = num, rdi = a0, rsi = a1, rdx = a2, r10 = a3;
// Clobbers rcx, r11; returns rax (negative two's-complement errno on error).
pub fn syscall5(num: U64, a0: U64, a1: U64, a2: U64, a3: U64) -> U64 !unsafe !noalloc !nopanic
```
- **Exact SiqodOS syscall numbers (`os/libs/kernel_core/src/syscall.sq`):**
  - `0`  `SYS_EXIT(code)`
  - `1`  `SYS_YIELD()`
  - `2`  `SYS_IPC_SEND(chan, word_or_buf, cap_grant_rights, cap_count)`
  - `3`  `SYS_IPC_RECV(chan, buf_va, cap_len)`
  - `4`  `SYS_CAP_DERIVE(slot, new_rights)`
  - `5`  `SYS_CAP_REVOKE(slot)`
  - `6`  `SYS_VMO_MAP(vmo_slot, va, prot)`
  - `7`  `SYS_VMO_UNMAP(va)`
  - `8`  `SYS_SLEEP_NS(ns)`
  - `10` `SYS_WRITE(buf_va, len)`
  - `11` `SYS_PCI_READ(pci_config_addr)`
  - `12` `SYS_DEV_IO((op << 16) | port, val)`
  - `13` `SYS_DMA_INFO()`
  - `14` `SYS_DMA_ALLOC(pages, hint_va)`
  - `15` `SYS_IRQ_WAIT(dev_bdf, timeout_ticks)`
