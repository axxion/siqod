# bench/targets: the measurable targets of design.md section 14

Memory against Rust, compile time, binary size and startup, measured the same way every time (item 5.7). Nothing is downloaded.

- Windows: `powershell -File bench\targets\run.ps1 -Work E:\scratch\targets -Siq PATH_TO_SIQ [-UiApp DIR_OF_A_STD_UI_PACKAGE] [-Cargo] [-Sections memory,compilermem,compile,size,startup] [-Runs 7] [-Div 1] [-Only nbody,fasta] [-Out results.md]`
- Linux (also in WSL): `bash bench/targets/run.sh --work DIR --siq PATH_TO_LINUX_SIQ [--sections ...] [--runs 7] [--div 1] [--only a,b]` (needs gcc; uses `go` when present; set `SELFTREE` to a copy of `selfhost/` on a local disk for the self-build rows)

Rules: every number is the minimum of at least 7 runs of cases that run interleaved; `var` is the difference of the minimum of the odd and of the even rounds in percent of the minimum, above 10 the table is repeated with twice the rounds and marked `~` if it still varies. Each table is headed by the processor load (the machine is shared). Windows peak memory is `PeakWorkingSetSize` of the process (the process only, not children such as a linker); Linux is `ru_maxrss` from `wait4` (`probe.c`). `rustc` is resolved with `rustup which rustc` because the proxy would be measured otherwise. `-UiApp` is copied before it is built (never written in place). The dated results and the verdict per claim are in `docs/performance.md`.
