# SiqodOS — Pre-Design Research & Compiler Audit

> **Scope:** Foundation research and compiler audit for **SiqodOS**, a bare-metal x86-64 UEFI capability microkernel written in 100% Siqod under `os/`.
> **Active Delivery Scope:** Phases 0–2 (compiler bring-up, UEFI boot, PML4 memory management, APIC interrupts, Ring 3, CSpace capabilities, zero-copy IPC, SMP). Phases 4–5 (built-in local LLM runtime and AI-first intent shell) are architectural north-star goals deferred until the language and kernel core mature.
> **Principles:** Grounded in [docs/vision.md](../../docs/vision.md) — verifiable security, determinism, zero external toolchain, and measured phase gates.

---

## 1. Synthesis of Existing Siqod Research

Direct lessons carried from the repository's existing research tracks into the SiqodOS design:

| Source | Verified Finding | SiqodOS Design Decision |
|---|---|---|
| [R27: Effect Ceilings](../../docs/deepsearch/R27%20Effect%20Ceilings%20for%20Agentic%20Code.md) | Language-only sandboxes fail against compiler/runtime escapes; static effect ceilings require an OS kernel backstop. Meta's **Agents Rule of Two** is a key session invariant. | Siqod's static effect lattice maps 1-to-1 onto the kernel's hardware-enforced Capability Table (`CSpace`). `CapMgr` enforces Rule of Two at the capability/IPC boundary. |
| [R2: Confidential & Hardware Safety](../../docs/research/R2-confidential-and-hardware-safety.md) | Siqod `std.task` uses stackless state machines, naturally compatible with x86-64 CET shadow stacks. Async hardware memory tagging is bypassable; language checks must never be traded away. | Kernel enables **PML4 + NX + SMEP + SMAP** (and CET when present) while keeping all Siqod memory and bounds checks intact. |
| [R10: Information Flow](../../docs/research/R10-information-flow.md) | `Secret[T]` enforces explicit secrecy against logs/formatters/encoders; physical memory scrubbing requires explicit zeroing on release. | Kernel PMM enforces **zero-on-free** for all released user and secret physical frames. |
| [R1: Energy](../../docs/research/R1-energy.md) | Idle wakeups dominate energy waste; hardware energy counters (RAPL) are a side channel (PLATYPUS). | Kernel uses a **tickless one-shot APIC timer** and halts idle cores (`hlt`); performance/energy counters require explicit capability. |
| [R5: Accelerators](../../docs/research/R5-accelerators.md) | Hardware matrix units are not bit-identical across vendors; integer accumulation and fixed-order CPU SIMD preserve bit identity. | Default kernel and service logic stays bit-exact and deterministic; future accelerated paths are explicitly opt-in. |
| [Verification](../../docs/verification.md) | Keep the trusted checker small (`proofcheck.sq`), and back every critical invariant with independent oracles, property tests, and mutation checks. | Keep Ring 0 TCB minimal; test every hardware-independent kernel module on the host with reference oracles, `prop` tests, and `siq test --sim`. |

---

## 2. Systems Literature Synthesis

| Reference System | Key Strength Adopted | Pitfall Avoided |
|---|---|---|
| **seL4** | Unforgeable **CSpace** capabilities, untyped physical memory, zero-copy frame-grant IPC. | Heavy manual C verification maintenance — replaced with Siqod memory safety, contracts, and small testable pure modules. |
| **Fuchsia / Zircon** | Handle-based capability transfer over bidirectional **Channels** + VMO memory objects + SMP driver hosts. | Large C++ kernel footprint. |
| **Theseus OS** | Language-enforced modularity and zero-cost internal interfaces. | Relying solely on language isolation for untrusted code — SiqodOS enforces **defense-in-depth** with Ring 3 PML4 MMU isolation. |
| **Redox OS** | Memory-safe microkernel with isolated user-space services. | Legacy POSIX byte-stream compatibility tax — SiqodOS uses typed, schema-checked IPC messages instead of POSIX. |

---

## 3. Compiler Audit (`selfhost/src/`)

Audit of the existing Siqod compiler for bare-metal x86-64 UEFI support:

### Already Present
* **PE32+ linker** ([pe.sq](../../selfhost/src/pe.sq)): Emits 64-bit PE32+ executables with RIP-relative (`REL32`) code generation.
* **Microsoft x64 ABI** ([cabi.sq](../../selfhost/src/cabi.sq), [codegen.sq](../../selfhost/src/codegen.sq)): Matches the UEFI x86-64 calling convention (`RCX, RDX, R8, R9` + 32-byte shadow space).
* **Freestanding runtime** ([runtime.sq](../../selfhost/src/runtime.sq)): Static `@arena` allocator, stackless `std.task`, trap handling, and `Ptr.from_addr` MMIO.
* **Static checkers**: `--verify-regs`, `--verify-proofs`, `!noalloc`, `!nopanic`, `siq selfcheck-ct`.

### Compiler Work Tracked by the Main Siqod Compiler Team (`docs/tasks.md` 9.566+)
Tracked and coordinated via [../REQUESTS.md](../REQUESTS.md):
1. `--target uefi-x86_64` PE32+ output (`Subsystem = 10`, no `.idata`/`.rsrc`, valid `.reloc`, MS x64 `efi_main`).
2. Privileged x86-64 operations designed as typed `std.x86` primitives (port I/O, `CR0/2/3/4`, `GDT/IDT/TSS`, `MSR`, `invlpg`, `cpuid`, `swapgs`, `syscall/sysretq`, `iretq`, atomics).
3. x86-64 `@interrupt(N)` ISR framing (`!noalloc !nopanic`, register save/restore, `iretq`).

---

## 4. Explicit Non-Goals (Scope Discipline)

* **No POSIX / Linux ABI emulation layer:** SiqodOS is Siqod-native from boot to userspace.
* **No proprietary GPU ISA reverse-engineering:** Display uses UEFI GOP framebuffer and VirtIO-GPU.
* **No premature AI/UI scope creep:** Built-in local LLM inference and intent shell (Phases 4–5) remain deferred until Phases 0–2 pass all verification gates and the language/SIMD layer matures.
