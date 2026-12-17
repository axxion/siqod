# SiqodOS (`os/`)

SiqodOS is a bare-metal x86-64 UEFI capability microkernel written in 100% Siqod.

## Active Scope
Phases 0–9 (kernel core, Ring 3 ELF64 userland, VFS/`cas_fs`, networking, security hardening, `ulib`/`coreutils`, fault-injection/fuzzing, Ring 3 `init` supervisor restart, live 8×16 colored UEFI GOP framebuffer console, interactive launchers, and single GPT image builder) are implemented and verified:
- Pure, host-testable kernel and service libraries under `libs/` (`arch_x86`, `boot_parse`, `cap`, `console_shell`, `coreutils`, `fs`, `hw_model`, `ipc`, `kernel_core`, `klog`, `mm`, `net_stack`, `proc_vm`, `ulib`, `user_bin`).
- Phase 1 bare-metal UEFI x86-64 boot image under `boot/` (`siqodos_boot`, `--target uefi-x86_64`).
- Phase 6–9 bare-metal Ring 3 microkernel under `kernel/` (`siqodos_kernel`, `--target uefi-x86_64`): `@naked` `IA32_LSTAR`, hardware `CR4.SMEP`/`CR4.SMAP`, SMP-4, 4-QoS tickless LAPIC scheduler, live 8×16 colored GOP framebuffer console (`klog.gop_fb`/`font8x16`), Ring 3 child `#PF` fault isolation/unwind (`PROC_FAULT_ISOLATED`), VirtIO-blk + `cas_fs`/VFS persistence across reboot, VirtIO-net (`ARP`/`ICMP`/`DHCP`/`DNS`/`TCP`), and PS/2 keyboard input.
- Real compiled Ring 3 userland ELF64 programs (`--target x86_64-none --base 0x8000400000`) under `user/`: `init.sq` (supervisor), `shell.sq`, `ls.sq`, `cat.sq`, `ping.sq`, `dns.sq`, `tcp_cli.sq`, `sec_bad.sq`, `hello_user.sq`, and `user/coreutils/` (`cat.sq`, `ls.sq`, `echo.sq`, `wc.sq`, `grep.sq` backed by `libs/coreutils` + `libs/ulib`).
- Disk/GPT image builders, interactive QEMU launchers (WSLg GTK & Windows PowerShell WHPX/TCG), single-command Phase 6/7/8/9 QEMU harnesses, and pure-Siqod test tools under `tools/`: `phase9_test.sh`, `phase8_test.sh`, `phase7_test.sh`, `phase6_test.sh`, `run_interactive.sh`, `run_interactive.ps1`, `mkimage.sh`, `mkdisk.sh`, `tcp_echo_srv.sq`, `run_qemu.sh`.
- Built-in local LLM runtime and AI-first intent shell remain deferred until the language and kernel core mature.

## Documentation
- [docs/RESEARCH.md](docs/RESEARCH.md) — Literature synthesis and compiler audit
- [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) — System and security architecture
- [docs/ROADMAP.md](docs/ROADMAP.md) — Phased engineering roadmap and verification gates
- [kernel/README.md](kernel/README.md) — Phase 6 kernel verification, disk layout, and OVMF PXE workaround
- [tools/README.md](tools/README.md) — `mkdisk.sh`, `tcp_echo_srv.sq`, and QEMU runner notes
- [REQUESTS.md](REQUESTS.md) — Open compiler requests coordinated with the main Siqod compiler track
- [FRICTION.md](FRICTION.md) — Language and tooling friction notes from OS library and kernel development

## Running Host Tests
Each package under `libs/` is a standalone pure Siqod package with zero `unsafe` code and zero external dependencies:

```sh
siq check
siq fmt --check
siq test
siq test --sim
```
