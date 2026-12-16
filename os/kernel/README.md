# `os/kernel` (`siqodos_kernel`)

Phase 4 Prep bare-metal x86-64 SMP + 4-QoS Tickless + Ring 3 Microkernel image (`--target uefi-x86_64`) for SiqodOS.

## What It Verifies Live in QEMU+OVMF (`-smp 4` + VirtIO-blk `-drive`)
1. **SMP 4-Core Wakeup & Atomics (`SMP_4CORE_ATOMIC_OK`):** Wakes AP cores 1–3 via LAPIC INIT-SIPI-SIPI (`0x8000`, `user_bin.ap_trampoline`), sets a unique per-CPU `GS_BASE` via `swapgs` on every core, and runs 1000 parallel iterations per core across all 4 CPUs using `x86.fetch_add` and an `x86.cas` spinlock (`4000 == 4000`).
2. **4-QoS Tickless One-Shot Scheduler + Aging (`SCHED_QOS_AGING_OK`):** Uses real LAPIC one-shot timer (`LVT = 0x00020`, re-armed only while work remains) to verify strict `Realtime -> Interactive -> Inference -> Background` dispatch order and starvation-preventing aging (`AGE_THRESHOLD = 2`).
3. **Ring 3 Fault Isolation & Unauthorized Client Denial (`PROC1_FAULT_ISOLATED`, `FS_UNAUTH_DENIED_OK`):** Process 1 faults on Higher-Half write (`#PF` isolated on `TSS.RSP0`); Process 5 (`Cap.None = 0`) is denied on both `SYS_IPC_SEND` and `SYS_DMA_INFO` (`-13` `EACCES`).
4. **Ring 3 `cas_fs` Filesystem Service over Real VirtIO-blk + Power-Cut Persistence:**
   - Monotone capability delegation (`CAP_DELEGATE_AND_ATTENUATE_OK`): Process 3 delegates only `CAP_DEV_VIRTIO_BLK` (`0x04`) via IPC; Process 4's un-delegated `SYS_VMO_MAP` is denied.
   - **Boot 1 (fresh disk):** Process 3 sends two file payloads over IPC; Process 4 writes Sector 2 (`SQIDX001` + files) and Sector 0 (`SQCASFS1` atomic CoW Superblock A) via real VirtIO-blk DMA `WRITE`, reads back and verifies (`FS_BOOT1_COMMIT_OK` → `PHASE4_PREP_BOOT1_PASS`, `qemu-exit: 49`).
   - **Boot 2 (same disk after QEMU restart):** Process 4 detects the persisted `SQCASFS1` superblock on Sector 0, remounts Sector 2 via VirtIO-blk DMA `READ`, and serves both persisted files back over IPC (`FS_PERSIST_REMOUNT_OK` → `PHASE4_PREP_BOOT2_PASS`, `qemu-exit: 51`).

## Building & Running in WSL Ubuntu QEMU+OVMF
```sh
siq build os/kernel --target uefi-x86_64 -o KERNELX64.EFI
SIQ_QEMU_EXIT_DEVICE=1 SIQ_QEMU_LOCK=/root/linux-slot.lock SIQ_QEMU_LOCK_WAIT=600 \
  SIQ_QEMU_ARGS="-smp 4 -drive file=disk.img,format=raw,if=none,id=d0 -device virtio-blk-pci,drive=d0,disable-modern=on" \
  bash compiler/tests/uefi/run_qemu.sh KERNELX64.EFI 45
```
