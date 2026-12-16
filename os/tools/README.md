# `os/tools/`

Host/WSL test runner scripts for SiqodOS.

## `run_qemu.sh` (Draft — Awaits `--target uefi-x86_64` `.efi` Output)
Boots a compiled `BOOTX64.EFI` inside WSL Ubuntu using:
- `/usr/bin/qemu-system-x86_64`
- `/usr/share/OVMF/OVMF_CODE_4M.fd` and `/usr/share/OVMF/OVMF_VARS_4M.fd`

Safety invariants built into the script:
- Checks `test -d /root/.siq` before running.
- Serializes runs with `flock /root/linux-slot.lock`.
- Enforces `timeout` on every QEMU invocation (default 15 seconds).
- Stages the FAT ESP and writable OVMF vars in `mktemp -d` and cleans up explicitly without `rm -rf`.
