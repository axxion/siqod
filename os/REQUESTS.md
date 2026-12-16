# Compiler Requests (`os/` -> Main Siqod Compiler Track)

This file tracks every compiler/stdlib feature required by `os/` (Phases 0–2).
All compiler implementation is owned by the main Siqod compiler track (`docs/tasks.md` 9.566+); `os/` does not touch `selfhost/`, `compiler/`, `spec/`, or `docs/tasks.md`.

---

## REQ-001: `--target uefi-x86_64` PE32+ Application Output
- **Status:** Accepted / In progress on compiler track (`docs/tasks.md` 9.566+)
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
- **Status:** Open request (verified on current `bin/siq.exe` / commit `8115d263`)
- **Why:**
  1. `x86.enter_user(rip, rsp, rflags, cs, ss)` (`8115d263`) and `IA32_LSTAR` (`syscall` entry) require a `U64` code address of a Siqod function. On `--target uefi-x86_64`, `Ptr.of(f)` is refused with `E0218` (`Ptr.of is for programs with an operating system`), while `x86.handler_addr(f)` only accepts `@interrupt` functions (`E0530`).
  2. The `uefi-x86_64` prologue compares `rsp` unsigned (`CC_B`) against `D_UEFI_STACK`. Switching `main` permanently onto a lower-address kernel stack (or setting an exact guard-page boundary on a Higher-Half kernel stack) needs `uefi.set_stack_limit(lowest_valid_rsp: U64)`.
- **Minimal example:**
```siqod
use std.x86
fn kernel_cont() !ring0 !unsafe {
unsafe { x86.out8(0xF4, 21) }
}
fn main() !ring0 !unsafe {
unsafe {
// Currently `Ptr.of(kernel_cont)` fails with E0218 on uefi-x86_64:
x86.enter_user(x86.fn_addr(kernel_cont), 0xFFFF880000105000, 0x002, 0x08, 0x10)
}
}
```
- **Why:** Local APIC registers (`0xFEE00000`), I/O APIC (`0xFEC00000`), and GOP framebuffer writes must not be reordered, coalesced, or elided by the SIR optimizer.
- **Minimal example:**
```siqod
pub fn lapic_eoi(lapic_base: U64) !noalloc !nopanic !unsafe {
unsafe {
let eoi: Ptr[U32] = Ptr.from_addr(lapic_base + 0xB0)
eoi.write_volatile(0)
}
}
```
