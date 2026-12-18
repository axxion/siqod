# `coreutils`

SiqodOS core utilities library (copied and adapted from `stage7_coreutils`):
- Implements all 16 utilities (`cat`, `ls`, `echo`, `wc`, `grep`, `head`, `tail`, `sort`, `uniq`, `cut`, `tr`, `sed`, `cp`, `mv`, `rm`, `mkdir`) with linear-time NFA regex matching in `grep`/`sed`.
- `run_sys[S: ulib.Sys](name, args, mut sys)` executes utilities over any `ulib.Sys` implementation — including `ulib.kernel_sys.KernelSys` (bound to `kernel_core.syscall`) and the Ring 3 bare-metal ELF64 binaries under `os/user/coreutils/`.
