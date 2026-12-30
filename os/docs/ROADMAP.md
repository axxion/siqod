# SiqodOS — Phased Engineering Roadmap & Verification Gates

> **Status:** **This is the original plan, with its own phase numbering; what is built today is described in [../README.md](../README.md).** Phases 4–5 (built-in local LLM engine, AI-first intent shell) are explicitly **deferred** until Phases 0–2 pass all gates and the Siqod language/SIMD stack matures.
> **Boundary Rule:** All OS work stays strictly under `os/`. Compiler changes (`selfhost/`, `compiler/`, `spec/`; items 9.566+) are owned by the main Siqod compiler track and coordinated via [../REQUESTS.md](../REQUESTS.md).

---

## Phase Overview

```mermaid
flowchart LR
    P0["Phase 0\nPure Core Libs & UEFI Bring-up\n(ACTIVE)"] --> P1["Phase 1\nBoot, PML4, PMM & APIC\n(ACTIVE)"]
    P1 --> P2["Phase 2\nRing 3, CSpace, IPC & SMP\n(ACTIVE)"]
    P2 --> P3["Phase 3\nIsolated Drivers & Storage\n(NEXT)"]
    P3 -.-> P4["Phase 4\nLocal AI Engine\n(DEFERRED)"]
    P4 -.-> P5["Phase 5\nAI Intent Shell\n(DEFERRED)"]
```

---

## Phase 0: Pure Kernel Libraries & UEFI Compiler Bring-Up (Active)

### Track A — OS Side (`os/`, no compiler wait)
| # | Work Package | Location | Acceptance |
|---|---|---|---|
| 0.A1 | English public-repo docs & `REQUESTS.md` | `os/docs/`, `os/REQUESTS.md` | Zero machine paths, zero personal/host names, relative links only. |
| 0.A2 | x86-64 descriptors & PML4 builder | `os/libs/arch_x86` | Reference-byte oracle tests, `W^X` enforcement, `prop` tests, `siq test --sim` green. |
| 0.A3 | UEFI Memory Map & ACPI RSDP/MADT parsers | `os/libs/boot_parse` | Checksum validation, malformed-input rejection, known-vector oracle tests. |
| 0.A4 | Buddy PMM + Zero-on-Free | `os/libs/mm` | Split/coalesce invariants, double-free rejection, zero-on-free proof on backing buffer. |
| 0.A5 | CSpace, Effect->Cap & Rule of Two | `os/libs/cap` | Attenuation, revocation, negative security tests blocking Rule of Two violations. |
| 0.A6 | Canonical IPC codec & channel model | `os/libs/ipc` | Round-trip properties, <=256B fast path, cap/VMO handle transfer validation. |
| 0.A7 | Safe QEMU+OVMF WSL Ubuntu runner draft | `os/tools/run_qemu.sh` | Guarded with `/root/.siq` check, `flock`, `timeout`, `mktemp -d`, no `rm -rf` on vars/globs. |

### Track B — Compiler Side (Owned by Main Siqod Track, items 9.566+)
* `--target uefi-x86_64` PE32+ output (`Subsystem = 10`, MS x64 `efi_main`).
* Typed privileged x86-64 operations (`std.x86`).
* x86-64 `@interrupt(N)` ISR framing (`!noalloc !nopanic`).

### Phase 0 Gate
- [ ] Every package under `os/libs/` passes `siq check`, `siq fmt --check`, `siq test`, and `siq test --sim`.
- [ ] Once Track B lands: minimal `BOOTX64.EFI` boots in WSL Ubuntu QEMU+OVMF and prints a clean marker to COM1 serial.

---

## Phase 1: Kernel Sovereignty — Boot, PML4 Memory & APIC Interrupts (Active)

* **1.1 UEFI Handover (`os/boot/`):** Gather GOP framebuffer, UEFI Memory Map, ACPI RSDP; run atomic `ExitBootServices()` retry loop.
* **1.2 GDT, TSS & IDT (`os/kernel/`):** Wire `arch_x86` encoders to `std.x86` (`lgdt`, `lidt`, `ltr`), IST stacks for `#DF`/`NMI`, exception diagnostics.
* **1.3 PML4 & Higher-Half (`os/kernel/`):** Wire `mm` buddy allocator and `arch_x86` PML4 builder to `CR3`; enable `NX`, `WP`, `SMEP`, `SMAP`.
* **1.4 APIC & Tickless Timer:** Mask legacy 8259 PIC; parse MADT via `boot_parse`; enable Local APIC + one-shot timer under `!noalloc !nopanic`.

### Phase 1 Gate
- [ ] Boots in QEMU+OVMF past `ExitBootServices()`, switches to Higher-Half PML4, renders boot log to GOP framebuffer, handles APIC timer interrupts with zero allocations.
- [ ] `W^X` violation triggers `#PF`; zero-on-free verified on released frames.
- [ ] Same `BOOTX64.EFI` boots on a real x86-64 UEFI PC from USB and displays CPU/RAM/GOP summary.

---

## Phase 2: Microkernel Core — Ring 3, CSpace, Zero-Copy IPC & SMP (Active)

* **2.1 SMP & Tickless Scheduler:** Wake AP cores, per-CPU state, 4 QoS classes, `hlt` idle.
* **2.2 Ring 3 & Syscall ABI:** Per-domain `CR3`, `syscall`/`sysretq`, fault isolation (a trapping Ring 3 domain cannot crash Ring 0 or sibling domains).
* **2.3 Live CSpace Enforcement:** Wire `os/libs/cap` into Ring 0 syscall dispatch; lower Siqod effect manifest into initial CSpace.
* **2.4 Zero-Copy IPC & VMO Transfer:** Wire `os/libs/ipc` fast path and page-table VMO handoff.
* **2.5 `CapMgr` & `Auditd`:** First Ring 3 system services enforcing Rule of Two and deterministic audit logs.

### Phase 2 Gate
- [ ] Multiple Ring 3 domains run concurrently across SMP cores; a deliberate fault in one domain leaves the kernel and sibling domains intact.
- [ ] Negative security suite confirms unauthorized domains cannot invoke I/O or read sibling VMOs.
- [ ] Ring 3 <-> Ring 3 IPC round-trip latency and zero-copy 16 MiB VMO transfer are measured and recorded.

---

## Phase 3: Isolated Drivers & Content-Addressed Storage (Next, Post-Phase 2)
* Ring 3 PCIe discovery, `virtio-blk`, `virtio-net`, `virtio-input`, `virtio-vsock`, real-PC NVMe and HID drivers, and snapshot-capable `SemFS`.

## Phases 4–5: Local AI Runtime & AI-First Intent Shell (Deferred)
* Deferred until Phases 0–2 are verified and Siqod's wide SIMD (AVX2 / 7.15 / R5) and UI/runtime layers mature.
* Includes pure-Siqod GGUF loader, `!noalloc` fused dequant-SIMD inference engine, Pinned HugePage KV-cache, OS-level schema registry, Intent Shell, and out-of-band human approval UI.
