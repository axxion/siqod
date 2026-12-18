# `user_bin`

Pure Siqod builders and byte-level verifiers for SiqodOS Ring 0 trampolines and Ring 3 flat user binaries:

- `trampoline`: Ring 0 `IA32_LSTAR` `syscall`/`sysretq` trampoline (`swapgs`, per-CPU GS stack switch, `int 0x80` dispatch, `swapgs`, `sysretq`).
- `ap_trampoline`: 512-byte 16-bit Real Mode → 32-bit PAE → 64-bit Long Mode SMP AP startup trampoline at `0x8000` (SIPI vector `0x08`) with per-CPU `swapgs`, `lock xadd`, and `lock cmpxchg` spinlock.
- `programs`: Flat Ring 3 x86-64 user binaries embedded into `os/kernel`:
  - `proc1_fault`: Intentional Higher-Half write (`#PF` fault isolation).
  - `proc2_spinner`: Infinite Ring 3 spin loop (`pause; jmp -4`).
  - `proc5_unauth`: Unauthorized `Cap.None` client verifying `-13` (`EACCES`) on IPC and DMA syscalls.
  - `proc3_fs_client`: Capability delegator + authorized IPC filesystem client.
  - `proc4_fs_svc`: Ring 3 user-mode VirtIO-blk + CoW `cas_fs` filesystem service supporting real DMA reads/writes and reboot persistence.

Zero `unsafe` code, zero capabilities required (`caps.allow = []`).
