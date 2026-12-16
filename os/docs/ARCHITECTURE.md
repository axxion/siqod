# SiqodOS — Bare-Metal x86-64 Capability Microkernel Architecture

> **Target:** x86-64 Bare-Metal via UEFI PE32+ (`\EFI\BOOT\BOOTX64.EFI`), tested in QEMU/OVMF and bootable on real x86-64 UEFI PCs.
> **Implementation Language:** 100% Siqod (zero C/C++, zero LLVM, zero external linker).
> **Active Scope:** Phases 0–2 (Minimal Ring 0 Microkernel, PML4, APIC, Ring 3, CSpace Capabilities, Zero-Copy IPC, SMP). Phases 4–5 (local AI runtime and intent shell) are deferred architectural layers built on top of this core.

---

## 1. Layered System Architecture

```mermaid
flowchart TD
    subgraph User["Ring 3 — Isolated User & Agent Domains (Deferred AI Layer in Phases 4-5)"]
        Shell["Shell / Future AI Intent Shell (Deferred)"]
        Apps["Siqod-Native Applications & Sandboxed Agents"]
    end

    subgraph System["Ring 3 — Privileged System Services (Microkernel Servers)"]
        CapMgr["Capability & Policy Broker (Rule-of-Two Enforcement)"]
        Audit["Deterministic Audit & Replay Log"]
        Drv["Isolated Driver Servers (GOP, UART, VirtIO, NVMe, HID)"]
        FutureAI["Future AI Inference & Semantic FS Services (Deferred)"]
    end

    subgraph Kernel["Ring 0 — SiqKernel (Minimal TCB, Pure Siqod)"]
        Boot["UEFI Boot Handover (Memory Map, ACPI RSDP/MADT, GOP)"]
        MM["PMM (Buddy + Zero-on-Free) & VMM (4-Level PML4, W^X, NX/SMEP/SMAP)"]
        Sched["Tickless SMP Scheduler (APIC/x2APIC, 4 QoS Classes)"]
        IPC["Zero-Copy Typed IPC Channels & VMO Transfer"]
        CSpace["Hardware-Backed Capability Engine (Siqod Effect -> Kernel Cap)"]
        IRQ["IDT, @interrupt Dispatch & Exception Handling"]
    end

    subgraph HW["x86-64 Bare-Metal Hardware / QEMU+OVMF"]
        CPU["x86-64 SMP CPU + MMU + Local/IO APIC"]
        RAM["Physical RAM"]
        DEV["UEFI GOP / UART / PCIe / VirtIO / NVMe"]
    end

    Shell --> CapMgr
    Apps --> IPC
    Apps --> CapMgr
    CapMgr --> Audit
    Drv --> IPC
    FutureAI --> IPC
    IPC --> CSpace
    CSpace --> MM
    MM --> RAM
    Sched --> CPU
    IRQ --> DEV
```

---

## 2. Ring 0 Microkernel (`SiqKernel`)

`SiqKernel` follows the **Minimal Trusted Computing Base (TCB)** principle: filesystems, network stacks, device drivers, and future AI runtimes run in isolated Ring 3 address spaces.

### 2.1. UEFI x86-64 Boot Handover
1. Firmware loads `\EFI\BOOT\BOOTX64.EFI` (PE32+ Subsystem 10) into 64-bit Long Mode.
2. Boot stub gathers `BootInfo`:
   * UEFI Memory Map (`EFI_MEMORY_DESCRIPTOR` array),
   * GOP Linear Framebuffer (physical base, dimensions, stride, pixel format),
   * ACPI RSDP/XSDT pointer (for MADT CPU/APIC discovery).
3. Boot stub executes atomic retry loop around `GetMemoryMap()` + `ExitBootServices()`.
4. With interrupts disabled, kernel installs its own **GDT + TSS (with IST stacks)**, builds a fresh **4-level PML4** (Higher-Half kernel + Direct Physical Map), enables **NX, WP, SMEP, SMAP**, masks legacy 8259 PIC, installs **IDT**, initializes **Local APIC + I/O APIC**, and spawns the first Ring 3 service (`CapMgr`).

### 2.2. Memory Management (`mm`)
* **Physical Memory Manager (Buddy Allocator):** Manages 4 KiB base frames up to multi-megabyte contiguous blocks (2 MiB HugePages).
  * **Zero-on-Free:** Every physical frame returned by a user domain or secret allocation is zeroed before reuse.
* **Virtual Memory Manager (PML4):**
  * Strict `W^X` invariant: no page may be mapped both writable and executable.
  * Separate `CR3` root per Ring 3 domain; Higher-Half kernel mappings are supervisor-only (`USER = 0`).
  * Pinned HugePage VMOs (`Virtual Memory Objects`) for zero-copy IPC and future large model weights / KV-cache pools.
* **Real-Time Safety:** Interrupt handlers and scheduler hot paths are checked with `!noalloc !nopanic`.

### 2.3. Tickless SMP Scheduler
* Uses APIC one-shot timer (no periodic tick storms); idle cores enter `hlt`.
* Four QoS classes: `Realtime` (IRQ/input), `Interactive` (shell/UI), `Compute` (batch/future inference), `Background` (bounded budget).
* Kernel schedules coarse-grained SMP threads; inside each domain, Siqod's stackless `std.task` multiplexes lightweight concurrent tasks without Ring 0 transitions.

### 2.4. Zero-Copy Typed IPC
* **Small Messages (<= 256 bytes):** Fixed-size canonical binary header + payload + up to 4 transferred capability handles; zero heap allocation on the fast path.
* **Large Payloads:** Transferred via **VMO capability handoff** (remapped in page tables without copying payload bytes).

---

## 3. Unified Security Model: Siqod Effects + Hardware Capabilities

SiqodOS eliminates ambient authority by lowering Siqod's static effect system directly into kernel-enforced capabilities:

| Siqod Effect | Kernel Capability (`CSpace`) | Enforcement |
|---|---|---|
| *(pure)* | `CapKind.None` | Compute + parent IPC channel only; all I/O syscalls rejected. |
| `!fs` (scoped) | `CapKind.FsRead(scope)` / `CapKind.FsWrite(scope)` | Path-scoped read/write VMO grants only. |
| `!net` (scoped) | `CapKind.Net(allowlist)` | Destination-filtered sockets via `netd`. |
| `!secret` | `CapKind.Secret(key_id)` | Broker-mediated use only; raw key bytes never enter untrusted domains. |
| `!mmio` / `!irq` | `CapKind.Device(pci_bdf)` | Device-scoped MMIO pages + IRQ notification handle. |

### Agents Rule of Two (Session Invariant)
Enforced by `CapMgr` (and verified in `os/libs/cap`): no autonomous domain may simultaneously hold all three of:
1. **Private Data Read** (`FsRead(Private)` or `Secret`),
2. **Untrusted External Input** (`UntrustedInput` / external `Net`),
3. **External Egress / State Mutation** (`NetEgress` or destructive `Proc`/`FsWrite`)

without an explicit out-of-band human escalation grant.

---

## 4. Hardware-Independent Pure Siqod Kernel Libraries (`os/libs/`)

To make kernel logic fast to develop, deterministic, and thoroughly verified on the host before hardware bring-up, all hardware-independent kernel logic lives in pure Siqod packages under `os/libs/` (zero `unsafe`, zero OS dependencies, tested with `siq check`, `siq fmt --check`, `siq test`, and `siq test --sim`):

```text
os/
├── README.md
├── REQUESTS.md          # Open compiler requests for the main Siqod compiler team
├── docs/
│   ├── RESEARCH.md      # Pre-design research & compiler audit
│   ├── ARCHITECTURE.md  # This document
│   └── ROADMAP.md       # Phased roadmap & verification gates
├── libs/
│   ├── arch_x86/        # GDT, TSS, IDT entry encoders & 4-level PML4 page table builder
│   ├── boot_parse/      # UEFI Memory Map & ACPI RSDP/MADT byte parsers
│   ├── mm/              # Buddy physical frame allocator (4 KiB + 2 MiB HugePages, Zero-on-Free)
│   ├── cap/             # CSpace capability table, effect->cap mapping, Rule of Two checker
│   ├── ipc/             # Canonical <=256B IPC message codec, channel & VMO transfer model
│   ├── hw_model/        # Mockable device drivers (16550 UART, 8259 PIC/APIC, PCI, VirtIO virtqueue)
│   ├── kernel_core/     # 4-QoS tickless scheduler, syscall validator, #PF decoder, ELF64 Ring 3 loader
│   ├── klog/            # Fixed ring log, Buf[U8] GOP bitmap font console, dual UART+GOP sink
│   └── proc_vm/         # AddressSpace VMM (SMEP/SMAP, #PF demand-zero), ProcTable, 24h tickless IPC sim
└── tools/
    ├── README.md        # QEMU/OVMF WSL Ubuntu runner instructions
    └── run_qemu.sh      # Safe WSL Ubuntu QEMU+OVMF runner draft (awaits .efi output)
```
