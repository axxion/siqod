# `ulib`

SiqodOS userspace library (copied and adapted from `stage6_ulib`) providing:
- `Sys` trait, `Fault` error model, `Fake` in-memory test double, and pure userspace helpers (`resolve`, `parent`, `decimal`, `lines`, `utf8`, `parse`, `Line`/`edit`/`render`, `copy_fd`, `concat`).
- `ulib.kernel_sys`: `SyscallTransport` trait and `KernelSys` binding every `Sys` method to `kernel_core.syscall` (`SYS_EXIT`, `SYS_YIELD`, `SYS_IPC_SEND`, `SYS_IPC_RECV`, `SYS_WRITE`, `SYS_DMA_ALLOC`, `SYS_IRQ_WAIT`, `SYS_SLEEP_NS`) validated through `kernel_core.syscall.validate_raw_syscall` / `decode_syscall`, plus the Ring 3 FS/exec/kbd IPC protocol.
