# SiqodOS (`os/`)

SiqodOS is a bare-metal x86-64 UEFI capability microkernel written in 100% Siqod.

## Active Scope
Phases 0–3 are active:
- Pure, host-testable kernel core libraries under `libs/` (`arch_x86`, `boot_parse`, `cap`, `console_shell`, `fs`, `hw_model`, `ipc`, `kernel_core`, `klog`, `mm`, `net_stack`, `proc_vm`, `user_bin`).
- Phase 1 bare-metal UEFI x86-64 kernel under `boot/` (`siqodos_boot`, `--target uefi-x86_64`, verified live in QEMU+OVMF).
- Phase 2 + Phase 3 bare-metal Ring 3 microkernel under `kernel/` (`siqodos_kernel`, `--target uefi-x86_64`: `TSS.RSP0`, `x86.enter_user`, `syscall`/`sysretq`, fault isolation, LAPIC timer preemption, blocking/waking Ring 3 IPC ping-pong, monotone capability delegation, and user-mode VirtIO-blk driver reading Sector 0 from QEMU `-drive`).
- Built-in local LLM runtime and AI-first intent shell (Phases 4–5) are deferred until the language and kernel core mature.

## Documentation
- [docs/RESEARCH.md](docs/RESEARCH.md) — Literature synthesis and compiler audit
- [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) — System and security architecture
- [docs/ROADMAP.md](docs/ROADMAP.md) — Phased engineering roadmap and verification gates
- [REQUESTS.md](REQUESTS.md) — Open compiler requests coordinated with the main Siqod compiler track
- [FRICTION.md](FRICTION.md) — Language and tooling friction notes from OS library development

## Running Host Tests
Each package under `libs/` is a standalone pure Siqod package with zero `unsafe` code and zero external dependencies:

```sh
siq check
siq fmt --check
siq test
siq test --sim
```
