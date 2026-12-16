# `proc_vm`

Pure, hardware-independent virtual memory manager, process/thread table, and integrated scheduler + IPC + capability simulation for SiqodOS:

- `vmm`: `AddressSpace` combining `arch_x86.pml4` and `mm.buddy` (mixed 4 KiB + 2 MiB HugePages, `W^X`/`NX`, SMEP/SMAP hardware access model, and `#PF` decision handler supporting lazy demand-zero allocation vs. Ring 3 termination vs. kernel panic).
- `proc`: Process/thread table (`ProcTable`) that builds an `AddressSpace` directly from `kernel_core.elf_loader`, binds a `cap.CSpace` with Rule-of-Two enforcement, and isolates Ring 3 faults (reclaiming all frames with Zero-on-Free without affecting sibling processes).
- `sim_os`: End-to-end two-process IPC + 4-QoS tickless scheduler simulation (including a 24-hour simulated-clock run under `siq test --sim`) and end-to-end Rule-of-Two rejection verification.

Zero `unsafe` code, zero capabilities required (`caps.allow = []`).
