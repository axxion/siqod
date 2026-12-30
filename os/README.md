# SiqodOS (`os/`)

SiqodOS is a bare-metal x86-64 UEFI capability microkernel written in 100% Siqod.

## Active Scope
Phases 0–10 (kernel core, Ring 3 ELF64 userland, VFS/`cas_fs`, hardened networking with SipHash-2-4 RNG/RFC 6528 ISN/RFC 6056 ports/RFC 5961/RFC 1122/VirtIO RX `pop_used`, pure `supervisor` state machine + kernel watchdog tick, `ulib`/`coreutils`, live 8×16 colored UEFI GOP framebuffer console, interactive launchers, and single GPT image builder) are implemented; the scripts under `tools/` are their harnesses:
- Pure, host-testable kernel and service libraries under `libs/` (`arch_x86`, `boot_parse`, `cap`, `console_shell`, `coreutils`, `fs`, `hw_model`, `ipc`, `kernel_core`, `klog`, `mm`, `net_stack`, `proc_vm`, `supervisor`, `ulib`, `user_bin`).
- Phase 1 bare-metal UEFI x86-64 boot image under `boot/` (`siqodos_boot`, `--target uefi-x86_64`).
- Phase 6–10 bare-metal Ring 3 microkernel under `kernel/` (`siqodos_kernel`, `--target uefi-x86_64`): `@naked` `IA32_LSTAR`, hardware `CR4.SMEP`/`CR4.SMAP`, SMP-4, 4-QoS tickless LAPIC scheduler, live 8×16 colored GOP framebuffer console (`klog.gop_fb`/`font8x16`), Ring 3 child `#PF` fault isolation/unwind (`PROC_FAULT_ISOLATED`), monotonic watchdog tick counter, VirtIO-blk + `cas_fs`/VFS persistence across reboot, VirtIO-net (`ARP`/`ICMP`/`DHCP`/`DNS`/`TCP` with SipHash-2-4 RNG + `virtqueue.pop_used` + reset-on-broken), and PS/2 keyboard input.
- Real compiled Ring 3 userland ELF64 programs (`--target x86_64-none --base 0x8000400000`) under `user/`: `init_sup/` (backed by `libs/supervisor`), `init.sq`, `shell.sq`, `ls.sq`, `cat.sq`, `ping.sq`, `dns.sq`, `tcp_cli.sq`, `sec_bad.sq`, `hello_user.sq`, and `user/coreutils/` (`cat.sq`, `ls.sq`, `echo.sq`, `wc.sq`, `grep.sq` backed by `libs/coreutils` + `libs/ulib`).
- Disk/GPT image builders, interactive QEMU launchers (WSLg GTK & Windows PowerShell WHPX/TCG), single-command Phase 6–10 QEMU harnesses, and pure-Siqod test tools under `tools/`: `phase10_test.sh`, `phase9_test.sh`, `phase8_test.sh`, `phase7_test.sh`, `phase6_test.sh`, `run_interactive.sh`, `run_interactive.ps1`, `mkimage.sh`, `mkdisk.sh`, `tcp_echo_srv.sq`, `run_qemu.sh`.
- Phases 11-16 (hardware readiness, capability-checked kernel, real-PC safety, display and input, windows and clipboard, `std.ui` client, AgentGate): see `tools/README.md` for the harness of each. Disk writes are decided by one gate only: `libs/hw_model/src/partition_gate.sq` approves a window only inside the dedicated CASFS GPT partition of a disk that carries nothing but that partition and the ESP (or the raw SiqodOS image the tools build); `fs_open_disk` formats only when the superblock is genuinely absent and the gate approves; no model string and no marker file on the ESP approves anything.
- The kernel has a first stage of a preemptive scheduler (`kernel/src/sched_live.sq`, item 9.776), checked by `tools/phase17_test.sh` in QEMU; `libs/sched` is its host-tested state machine (item 9.775, `tools/phase17_host_model_test.sh`).
- Built-in local LLM runtime and AI-first intent shell remain deferred until the language and kernel core mature.

## Network Driver Interface (`LiveNic`) and Adding Physical NICs
Live networking (`ARP`, `ICMP`, `DHCP`, `DNS`, `TCP`, and Ring 3 doorbell ops `6..9` used by `ping`, `dns`, `tcp`) runs behind the unified `LiveNic` interface in `kernel/src/net_live.sq`, currently backed by:
- **VirtIO-net** (`kernel/src/net_live.sq`, Legacy I/O + Modern 1.2 MMIO)
- **Intel 82574L (`e1000e`)** (`kernel/src/e1000e_live.sq`, PCI `0x8086:0x10D3`, BAR0 MMIO, 16-entry RX/TX polling rings in `< 4 GiB` aligned DMA memory, verified by `tools/phase22_e1000e_test.sh`). Without an active IOMMU driver, `e1000e_live` applies the same VT-d DMAR safety gate as `xhci_live`: if ACPI `DMAR` is present and any DRHD has `TES == 1` or cannot be cleanly read, bus mastering is not enabled and the driver skips initialization safely.

To add another physical NIC driver (for example, Realtek RTL8125 2.5 GbE, PCI `0x10EC:0x8125`):
1. Add register constants, descriptor validation, and a pure host-testable ring model implementing `NetDev` in `libs/hw_model/src/`.
2. Add a live Ring 0 driver module (e.g. `kernel/src/rtl8125_live.sq`) providing PCI discovery, DMAR gate + `< 4 GiB` DMA allocation, reset/MAC read, link status, and polling `tx`/`rx_poll`.
3. Add a `NIC_KIND_RTL8125` constant and `LiveNic.Rtl8125(...)` variant in `kernel/src/net_live.sq`, wire its `nic_mac`/`nic_link_up`/`nic_tx`/`nic_rx_poll`/`nic_close`/`open_live_nic` match arms, and add its discovery fallback in `discover_and_init_nic`. No changes are needed to the TCP/IP stack, doorbell ops, CSpace policy, or Ring 3 `ping`/`dns`/`tcp` programs.

## Documentation
- [docs/RESEARCH.md](docs/RESEARCH.md) — Literature synthesis and compiler audit
- [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) — System and security architecture
- [docs/ROADMAP.md](docs/ROADMAP.md) — Phased engineering roadmap and verification gates
- [kernel/README.md](kernel/README.md) — Phase 6 kernel verification, disk layout, and OVMF PXE workaround
- [tools/README.md](tools/README.md) — `mkdisk.sh`, `tcp_echo_srv.sq`, and QEMU runner notes
- [REQUESTS.md](REQUESTS.md) — Open compiler requests coordinated with the main Siqod compiler track
- [FRICTION.md](FRICTION.md) — Language and tooling friction notes from OS library and kernel development

## Running Host Tests
Each package under `libs/` is a standalone pure Siqod package with zero external dependencies; `unsafe` code is used only in `ui_backend`:

```sh
siq check
siq fmt --check
siq test
siq test --sim
```
