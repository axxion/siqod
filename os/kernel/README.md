# `os/kernel` (`siqodos_kernel`)

Phase 2 bare-metal x86-64 Ring 3 microkernel image (`--target uefi-x86_64`) for SiqodOS.

## What It Verifies Live in QEMU+OVMF
1. **Separate Per-Process Ring 3 Address Spaces (`CR3`):** Builds two isolated 4-level PML4 page tables from `os/libs/mm` buddy frames (one for Process 1, one for Process 2), leaving firmware `PML4[0]` untouched and mapping each process under `PML4[1]` with its own `USER | RX` code page (`0x0000_0080_0040_1000`), `USER | RW | NX` data page (`0x0000_0080_0040_2000`), and `USER | RW | NX` stack page (`0x0000_0080_0040_8000..9000`).
2. **Real Ring 3 Entry & `syscall`/`sysretq`:** Loads `GDT + TSS (RSP0 = Higher-Half Kernel Stack)`, configures `IA32_EFER.SCE`, `IA32_STAR`, `IA32_LSTAR` (Ring 0 RX trampoline from `os/libs/user_bin`), and `IA32_FMASK`, and enters Ring 3 via `x86.enter_user(entry, user_rsp, 0x202, 0x23, 0x1B)`.
3. **Two-Process Fault Isolation:** Process 1 attempts an illegal write to Ring 0 Higher-Half (`0xFFFF880000000000`). Hardware switches to `TSS.RSP0` and invokes `@interrupt(14)` (`#PF`); the kernel isolates Process 1, switches `CR3` to Process 2, and resumes Ring 3 execution in Process 2.
4. **First Syscalls & Capability Denial (`os/libs/cap`):** Process 2's capabilities are lowered from `cap.policy.lower_effects` (`FsWrite("/dev/console")` only — no `VmoMap` right). Process 2 invokes `SYS_WRITE` (prints `HELLO_RING3_PROC2`), `SYS_YIELD`, an unauthorized `SYS_VMO_MAP` (denied with `-13` `EACCES`), and `SYS_EXIT(0)`, exiting QEMU with distinct status `qemu-exit: 45` (`EXIT_PASS_PHASE2 = 22`).

## Building & Running in WSL Ubuntu QEMU+OVMF
```sh
siq build os/kernel --target uefi-x86_64 -o KERNELX64.EFI
SIQ_QEMU_EXIT_DEVICE=1 SIQ_QEMU_LOCK=/root/linux-slot.lock SIQ_QEMU_LOCK_WAIT=60 \
  bash compiler/tests/uefi/run_qemu.sh KERNELX64.EFI 45
```
