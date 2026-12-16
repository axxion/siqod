# `kernel_core`

Pure, hardware-independent core kernel data structures and validators for SiqodOS:

- `sched`: 4-QoS run queue (`Realtime`, `Interactive`, `Inference`, `Background`) with tickless next-wakeup deadline calculation.
- `syscall`: Typed syscall dispatch decoder, canonical user-address and `W^X` argument validator, and capability-right mapping.
- `pf`: x86-64 Page Fault (`#PF`) error code bit decoder, fault classifier (`NX`, `NullDereference`, `UserKernelAccess`, `ShadowStack`, etc.), and deterministic diagnostic formatter.
- `elf_loader`: ELF64 x86-64 Ring 3 binary parser enforcing `W^X`, user-half address bounds, non-overlapping `PT_LOAD` segments, and executable entry point verification.

Zero `unsafe` code, zero capabilities required (`caps.allow = []`).
