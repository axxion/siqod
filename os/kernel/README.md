# `os/kernel` (`siqodos_kernel`)

Phase 2 + Phase 3 bare-metal x86-64 Ring 3 microkernel image (`--target uefi-x86_64`) for SiqodOS.

## What It Verifies Live in One QEMU+OVMF Run
1. **Four Isolated Ring 3 Address Spaces (`CR3`):** Builds 4 separate 4-level PML4 page tables from `os/libs/mm` buddy frames under `PML4[1]` (`0x0000_0080_0040_1000+`, leaving firmware `PML4[0]` untouched), enforcing `W^X` (`USER|RX` code, `USER|RW|NX` data/stack/DMA).
2. **Fault Isolation (`PROC1_FAULT_ISOLATED`):** Process 1 writes to Ring 0 Higher-Half (`0xFFFF880000000000`) → hardware `#PF` switches onto `TSS.RSP0`; kernel isolates Process 1 and switches `CR3` to Process 2.
3. **LAPIC Timer Preemption (`PREEMPT_LAPIC_OK`):** Process 2 runs an infinite Ring 3 spin loop (`pause; jmp -4`) with zero syscalls; hardware LAPIC periodic timer (`@interrupt(32)`) preempts Process 2 and switches `CR3` to Process 3.
4. **Blocking/Waking Ring 3 IPC Ping-Pong (`IPC_PINGPONG_OK`):** Process 3 and Process 4 exchange numbered messages across two IPC channels (`SYS_IPC_SEND` / `SYS_IPC_RECV`) with real blocking, waking, and `CR3` context switches.
5. **Monotone Capability Delegation (`CAP_DELEGATE_AND_ATTENUATE_OK`):** Process 3's attempt to grant an unowned right (`0xFF`) is rejected (`-13` `EACCES`); Process 3 delegates only `CAP_DEV_VIRTIO_BLK` (`0x04`) to Process 4 via IPC; Process 4's attempt to call un-delegated `SYS_VMO_MAP` is rejected (`-13` `EACCES`), and its pre-delegation `SYS_DMA_INFO` is also rejected.
6. **User-Mode VirtIO-blk Driver (`SIQODOS_VIRTIO_BLK_SECTOR0_OK` -> `PHASE3_FULL_PASS`):** Using its delegated device capability, Process 4 scans PCI Bus 0 (`SYS_PCI_READ`), initializes Legacy VirtIO-blk via capability-confined BAR0 I/O (`SYS_DEV_IO`), submits a 3-descriptor virtqueue read for Sector 0 into its mapped DMA buffer (`USER_DMA_VA`), verifies `status == 0` and `"SIQO"`, prints the Sector 0 payload from QEMU `-drive`, and signals Process 3 to exit with `qemu-exit: 47` (`EXIT_PASS_PHASE3 = 23`).

## Building & Running in WSL Ubuntu QEMU+OVMF
```sh
siq build os/kernel --target uefi-x86_64 -o KERNELX64.EFI
SIQ_QEMU_EXIT_DEVICE=1 SIQ_QEMU_LOCK=/root/linux-slot.lock SIQ_QEMU_LOCK_WAIT=600 \
  SIQ_QEMU_ARGS="-drive file=disk.img,format=raw,if=none,id=d0 -device virtio-blk-pci,drive=d0,disable-modern=on" \
  bash compiler/tests/uefi/run_qemu.sh KERNELX64.EFI 45
```
