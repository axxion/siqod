# `os/boot` (`siqodos_boot`)

Phase 1 bare-metal x86-64 UEFI kernel image (`--target uefi-x86_64`) for SiqodOS.

## What It Exercises (Live on QEMU+OVMF and Real x86-64 UEFI Hardware)
1. **UEFI Handover (`std.uefi`):** Captures GOP linear framebuffer, ACPI RSDP, and UEFI Memory Map via `uefi.exit_with_boot_info()` with `@arena(0)` (heap in `LOADER_DATA` pages surviving exit).
2. **Post-Exit COM1 Serial & GOP Console:** Drives COM1 (`0x3F8`/`0x3FD`) directly via `std.x86` `in8`/`out8` and renders a live boot banner + status directly to the UEFI GOP framebuffer using `klog` and `std.uefi.Framebuffer`.
3. **Boot Table Parsing:** Parses the firmware's raw UEFI memory map with `boot_parse.uefi_mem` and ACPI RSDP with `boot_parse.acpi`.
4. **GDT + 64-bit TSS Loading:** Builds the 56-byte SiqodOS GDT (`arch_x86.gdt`) with a 104-byte TSS + dedicated 16 KiB IST1 stack (`#DF`), loads it with `lgdt`, `reload_cs(0x08)`, `load_ds/es/ss(0x10)`, and `ltr(0x28)`.
5. **IDT & Diagnostic Exception Handlers:** Installs `@interrupt(6)` (`#UD`), `@interrupt(8)` (`#DF` on IST1), `@interrupt(13)` (`#GP`), `@interrupt(14)` (`#PF`), and `@interrupt(32)` (Local APIC timer) via `x86.Idt` and `x86.handler_addr`, decoding live `#PF` faults with `kernel_core.pf.format_diagnostic`.
6. **PML4 Page Tables & `CR3` Switch:** Clones the active PML4 into a fresh 4 KiB page, adds a new `W^X`-enforced 4 KiB mapping (`arch_x86.pml4.make_leaf_entry`), switches `CR3` via `x86.write_cr3`, and verifies reads/writes through the new virtual mapping.
7. **8259 PIC Masking & Local APIC Timer Interrupt:** Masks legacy 8259 PICs, enables Local APIC via `IA32_APIC_BASE` + SVR (`0x1FF`), arms the Local APIC timer on vector 32, sleeps with `x86.hlt()` until 5 interrupts fire, and exits cleanly via `isa-debug-exit` (`out8(0xF4, 21)`).

## Building & Running in WSL Ubuntu QEMU+OVMF
```sh
siq build os/boot --target uefi-x86_64 -o BOOTX64.EFI
SIQ_QEMU_EXIT_DEVICE=1 SIQ_QEMU_LOCK=/root/linux-slot.lock SIQ_QEMU_LOCK_WAIT=60 \
  bash compiler/tests/uefi/run_qemu.sh BOOTX64.EFI 45
```
