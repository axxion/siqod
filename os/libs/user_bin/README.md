# `user_bin`

Pure Siqod builders and byte-level verifiers for SiqodOS Phase 2 + Phase 3 Ring 3 flat user binaries and the Ring 0 `IA32_LSTAR` `syscall`/`sysretq` trampoline:

- `trampoline`: Encodes the Ring 0 `IA32_LSTAR` trampoline (`swapgs`, stack switch via GS per-CPU block, argument save, `int 0x80` dispatch into pure Siqod `@interrupt(128)`, restore, `swapgs`, `sysretq`).
- `programs`: Encodes four flat Ring 3 x86-64 user binaries embedded into `os/kernel`:
  - `proc1_fault`: Intentional Ring 3 → Ring 0 Higher-Half write (`0xFFFF880000000000`) to prove MMU fault isolation.
  - `proc2_spinner`: Infinite Ring 3 spin loop (`pause; jmp -4`) to prove hardware LAPIC timer preemption.
  - `proc3_ping`: Blocking/waking IPC ping-pong, illegal capability escalation rejection, and monotone capability delegation (`CAP_DEV_VIRTIO_BLK`).
  - `proc4_driver`: IPC pong, attenuated capability denial check, and full Ring 3 user-mode Legacy VirtIO-blk PCI driver reading Sector 0 via DMA.

Zero `unsafe` code, zero capabilities required (`caps.allow = []`).
