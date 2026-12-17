# `os/kernel` (`siqodos_kernel`)

Phase 5 bare-metal x86-64 SMP + 4-QoS Tickless + `@naked` LSTAR + Disk ELF64 + VirtIO-net + Ring 3 Microkernel image (`--target uefi-x86_64`) for SiqodOS.

## What It Verifies Live in QEMU+OVMF (`-cpu qemu64,+smep,+smap -smp 4` + VirtIO-blk + VirtIO-net `-netdev user`)
1. **Native `@naked fn lstar_entry()` (`REQ-006`) & Hardware SMEP/SMAP (`F004_EFAULT_GUARD_OK`):** Uses `@naked` + `x86.fn_addr(lstar_entry)` for `IA32_LSTAR` (zero hand-encoded LSTAR trampoline bytes) and `IA32_FMASK = 0x40700` (clears `AC/DF/IF/TF`). Enables `CR4.SMEP` (bit 20) and `CR4.SMAP` (bit 21) (`CR4 = 0x300668`), unmaps the low 2 MiB (`PD[0] = 0`) in user PML4s, routes every syscall through `kernel_core.syscall.validate_raw_syscall`, and validates user pointers via 4-level PML4 `copy_from_user_to_com1`.
2. **Live VirtIO-net + `os/libs/net_stack` (`NET_ARP_ICMP_DHCP_OK`):** Discovers Legacy VirtIO-net (`0x1AF4:0x1000`), initializes dual RX/TX virtqueues, and completes real ARP (`10.0.2.2`), ICMP Echo Ping/Reply, and 4-way DHCP lease (`10.0.2.15` from `10.0.2.2`) against QEMU `-netdev user`.
3. **Real Compiled `--target x86_64-none` Siqod ELF64 from Disk (`ELF64_DISK_EXEC_OK`):** Reads `os/user/hello_user.sq` (compiled with `--target x86_64-none --base 0x8000400000`) from VirtIO-blk Sectors 3..19, validates W^X via `kernel_core.elf_loader.parse_elf64`, maps its `PT_LOAD` segments into an isolated Ring 3 `CR3`, executes it in Ring 3 (`io.print` -> `SYS_WRITE`, `proc.exit(0)` -> `SYS_EXIT`).
4. **F-007 BDF-Bound Device CSpace, `SYS_DMA_ALLOC`/`SYS_IRQ_WAIT`, & Aligned I/O Window (`F007_BDF_IO_GUARD_OK`):** Enforces real per-process Kernel CSpaces via `cap.cspace.check_slot_nopanic` / `can_derive_nopanic`.
5. **SMP 4-Core Wakeup (`SMP_4CORE_ATOMIC_OK`), 4-QoS Tickless One-Shot Scheduler + Aging (`SCHED_QOS_AGING_OK`), Ring 3 Fault Isolation (`PROC1_FAULT_ISOLATED`), `Cap.None` Denial (`FS_UNAUTH_DENIED_OK`), and VirtIO-blk CoW FS Persistence (`FS_BOOT1_COMMIT_OK` / `qemu-exit: 49`, `FS_PERSIST_REMOUNT_OK` / `qemu-exit: 51`).**

## Building & Running in WSL Ubuntu QEMU+OVMF
```sh
siq build os/kernel --target uefi-x86_64 -o KERNELX64.EFI
SIQ_QEMU_EXIT_DEVICE=1 SIQ_QEMU_LOCK=/root/linux-slot.lock SIQ_QEMU_LOCK_WAIT=600 \
  SIQ_QEMU_ARGS="-smp 4 -drive file=disk.img,format=raw,if=none,id=d0 -device virtio-blk-pci,drive=d0,disable-modern=on" \
  bash compiler/tests/uefi/run_qemu.sh KERNELX64.EFI 45
```
