# `posix_model`

Pure, host-testable model of Linux/POSIX threads, futexes, signals, file descriptor tables, pipes, and `epoll`/`eventfd`/`timerfd` for SiqodOS (user-space Linux compatibility server specification and oracle).

## Modules

- `errno`: POSIX error codes, open/descriptor flags, `fcntl` commands, and `poll` bitmasks.
- `fdtable`: `FdTable` (lowest-available fd, `RLIMIT_NOFILE`, `dup`/`dup2`/`dup3`, `fcntl`, `FD_CLOEXEC`, `fork_clone`), reference-counted shared Open File Descriptions (`OfdPool`), and the abstract `FileObj` trait (`Regular`, `PipeRead`, `PipeWrite`, `Socket`, `EventFd`, `Epoll`, `TimerFd`) with `MemFile` and `StubSocket` implementations.
- `pipe`: Bounded 64 KiB ring-buffer pipe with `PIPE_BUF` (4096 B) write atomicity, EOF/EPIPE/SIGPIPE semantics, FIFO waiter queues, and `poll_read`/`poll_write`.
- `futex`: Address-keyed FIFO wait queues (`Private` vs `Shared` keys), `FUTEX_WAIT`, `FUTEX_WAKE`, `FUTEX_REQUEUE`, `FUTEX_CMP_REQUEUE`, `FUTEX_WAIT_BITSET`, `FUTEX_WAKE_BITSET`, `FUTEX_WAKE_OP`, and virtual-clock timeouts.
- `signal`: Standard and real-time signal queueing, masks, `sigaction` (`SA_RESTART`, `SA_SIGINFO`, `SA_NODEFER`, `SA_ONSTACK`, `SA_RESETHAND`), `sigaltstack`, uncatchable `SIGKILL`/`SIGSTOP`, default dispositions, and byte-exact x86-64 `rt_sigframe` / `rt_sigreturn` (syscall 15, `__restore_rt`, red zone, 16-byte stack / 64-byte `_fpstate` alignment).
- `thread`: Thread and thread-group table (`clone` flags subset, `tid`/`tgid`, `fs_base` TLS, `set_tid_address` exit futex wake, `exit_thread` vs `exit_group`, `wait4`/`waitid` zombie lifecycle, `kill`/`tgkill`).
- `epoll`: `Epoll` (level-triggered, `EPOLLET`, `EPOLLONESHOT`, no `EPOLLEXCLUSIVE`), `EventFd` (normal and `EFD_SEMAPHORE`), and `TimerFd` (virtual clock), all built over `FileObj.poll()`.
- `tests` & `sim_tests`: Unit tests, property tests, and a 100-seed deterministic single-threaded scheduler simulation (`siq test --sim`).

Zero `unsafe` code, zero capabilities required (`caps.allow = []`).
