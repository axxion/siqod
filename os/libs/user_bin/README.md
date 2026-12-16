# `user_bin`

Pure Siqod builders and byte-level verifiers for SiqodOS Phase 2 Ring 3 flat user binaries and the Ring 0 `IA32_LSTAR` `syscall`/`sysretq` trampoline:

- `trampoline`: Encodes the Ring 0 `IA32_LSTAR` trampoline (`swapgs`, stack switch via GS per-CPU block, argument save, `int 0x80` dispatch into pure Siqod `@interrupt(0x80)`, restore, `swapgs`, `sysretq`).
- `programs`: Encodes two flat Ring 3 x86-64 user binaries embedded into `os/kernel`:
  - `proc1_fault`: Intentional Ring 3 -> Ring 0 kernel-half write (`0xFFFF880000000000`) to prove MMU fault isolation.
  - `proc2_good`: Executes `SYS_WRITE`, `SYS_YIELD`, an unauthorized `SYS_VMO_MAP` (asserting kernel `CSpace` returns `-13` `EACCES`), and `SYS_EXIT(0)`.

Zero `unsafe` code, zero capabilities required (`caps.allow = []`).
