# R4: every device (microcontrollers, mobile, browser)

Status: audit and plan of 2026-12-13. Source: a deep-research report (a language model's literature run with about 70 cited pages) answering the R4 question of `docs/vision.md`. The report itself is not tracked (it is kept outside the repository); this document is what survives a check against primary sources. Tasks: items 9.453 to 9.462 of `docs/tasks.md`.

## 1. How the report was checked

Forty claims that decide a recommendation (chip and core specifications, store policies, WebAssembly and WASI status, tool capabilities, citations) were checked against vendor pages, standards and project documents. Result: 25 verified, 8 wrong, 7 not verifiable. Every price and many specifications in the report's chip table are marked "not verified" by the report itself; that table (25 parts, distributor prices) has no value for decisions and is ignored here. The report labels its inferences and its evidence gaps honestly; those labels were respected: an "[Inference]" is treated as a hypothesis, not as a finding.

## 2. What is established

Core architecture (Arm documentation, Espressif and Raspberry Pi pages):
- Cortex-M0 has a 3-stage pipeline and no MPU; M0+ has 2 stages and an optional MPU of up to 8 regions; both run Armv6-M (Thumb-1 plus a handful of 32-bit instructions: BL, DMB, DSB, ISB, MRS, MSR), with no hardware divide and no BASEPRI.
- Cortex-M3/M4/M7 (Armv7-M, Armv7E-M) have full Thumb-2; M4 adds DSP and an optional single-precision FPU; M7 has an optional MPU of 8 or 16 regions and 5.01 CoreMark/MHz in Arm's datasheet.
- RP2040: two M0+ cores, 133 MHz, 264 KB SRAM, 30 GPIO (4 analog), 8 PIO state machines, USB 1.1. STM32F407: up to 1 MB flash, 192 KB plus 4 KB SRAM, 168 MHz. ESP32-C3: RISC-V, 160 MHz, 400 KB SRAM, 384 KB ROM. ESP32-S3: Xtensa LX7, dual core.
- RISC-V psABI: aggregates larger than two XLEN are passed by reference, the stack pointer stays 16-byte aligned, s0 to s11 are preserved.

Stores and platforms:
- Google Play: apps targeting Android 15 (API 35) or higher must support 16 KB pages on 64-bit devices; updates that do not are refused from 1 February 2027 (Android developer documentation). Alignment of ELF load segments is 2**14; Android Gradle Plugin 8.5.1 or higher with uncompressed libraries; NDK r28 aligns by default.
- Apple guideline 2.5.2 forbids downloading or executing code that adds or changes features; 2.5.19 forbids hidden, dormant or undocumented features (so a debug or simulator endpoint left in a release is a risk). In March 2026 Apple blocked updates of AI app builders (Replit, Vibecode) under 2.5.2.
- Cloudflare Workers: 128 MB per isolate, 10 ms CPU on the free plan and 5 minutes on the paid plan (30 s default), 64 MiB uncompressed bundle, 1 s startup, 6 simultaneous outgoing connections.

WebAssembly: version 3.0 (announced 17 September 2025) contains 64-bit memories, multiple memories, GC, typed references, tail calls, exception handling (exnref), relaxed SIMD, JS string builtins and a deterministic profile. Safari supports exnref exceptions from 18.4 and string builtins from 26.2. JSPI is at phase 4 and in Chrome from 137; Safari supports it from version 27. WASI 0.3 (native async) was ratified and released on 11 June 2026; Wasmtime has it on by default from version 46.

## 3. What is wrong in the report

1. The spec status: "W3C TR wasm-core-2 dated 2026-12-03, Release 3.0" is not right. The W3C pages are Candidate Recommendation Drafts (dated February and May 2026 in the sources found); no W3C Recommendation of 3.0 was found. Treat 3.0 as a living standard.
2. WASI 0.3 "shipped in preview" is wrong: 0.3.0 was ratified and is stable (11 June 2026). The "0.3.1 on 11 August" date could not be found.
3. JSPI "in Firefox 139" is contradicted: Mozilla's intent to ship says default on from Firefox 153; Safari has it from 27, not "pending".
4. "Wasmtime v50 with a 2-year LTS" is wrong: only releases that are multiples of 12 are LTS (24 months of support); v50 is a normal release.
5. "Only two TI Cortex-M boards in upstream QEMU" is wrong: QEMU has some fifty Arm machines, among them `mps2-an385` (M3), `mps2-an505` and `mps2-an547` families, `stm32vldiscovery`, `netduinoplus2` and `microbit`; `lm3s6965evb` is the TI one used by Siqod's own plan.
6. The core table gives TrustZone-M as "Yes" for Cortex-M33 and M55: it is an optional feature of both (and the M33 DSP and FPU are options too). Do not assume it on a part.
7. Citation errors: the "Where the SRAM Goes" preprint is cited with a ResearchGate figure page about RTIC (the paper is arXiv 2610.21064); the MDPI paper cited as "Rust for Embedded Systems Survey" is "Overview of Embedded Rust Operating Systems and Frameworks" (real, and it covers Tock, Hubris, RTIC and Embassy); the probe-rs issue 3633 is titled for an STM32F429 and the RP2040 details are in a later comment (real, and fixed upstream by a later change, so the 64-byte guard is a workaround for old versions, not a design requirement).
8. The report treats an RV32 backend as "adapts the existing RV64 backend, low-medium effort". For Siqod this is wrong: `Int` is 64 bits, so every integer value on a 32-bit machine is a register pair and division and wide products need library routines, exactly the problem that item 5.4b1 records for Thumb. RV32 is therefore not much cheaper than Thumb-2 in this compiler; it is cheaper only in encoding (no 16/32 mix beyond the C extension, no condition-code flags).

Not verifiable (kept out of decisions): the IET August 2026 comparison of FreeRTOS, RTIC and Embassy (no trace outside the cited ResearchGate id); the 101-cycle FreeRTOS interrupt latency (the 223 and 524/468 cycle context-switch figures are in the UL post); the Software Mansion figures for Kotlin Multiplatform versus Skia memory (blog numbers); the "0.4 microsecond" JNI call cost (a 2012 forum answer); the Safari 26 in-place interpreter; the Wasmer 3 to 4 times figure (a secondary article); WasmEdge (no data in the report).

## 4. Reliability by section

| Section | Verdict |
|---|---|
| 1 Executive summary | Medium: repeats the errors of sections 6 and 7 |
| 2.1 Core architectures | High, except the TrustZone column |
| 2.2 Chip table (25 parts) | Low: most fields unverified, prices from retailers; ignore |
| 3 Compiler and runtime requirements | High: ABI and startup facts check out |
| 4 Debug, flash, CI emulation | Medium: tool descriptions right, the QEMU board claim wrong |
| 5 Concurrency (RTIC, Embassy, effects) | Medium: the mapping of effects to ceilings is a sound idea but an inference; the central paper is not verifiable |
| 6 Mobile | High on store policy, low on interop and memory numbers (blogs) |
| 7 Browser and edge | Medium: the features are right, the status, dates and versions are partly wrong |
| 8 Size budgets | Low: self-declared inference, no measurement; use as hypotheses |
| 9 Recommendations | Medium: the order is reasonable, the costs ignore what Siqod already has (see below) and the 64-bit `Int` |

What Siqod already has and the report did not know (its prompt did not list them): Android and iOS arm64 targets (items 5.2 and 5.3), a browser host for wasm (5.5), freestanding RISC-V 64 with interrupts, an unfinished Thumb plan (5.4b, 5.4b1) and RV32IMC (5.4c). The new items extend these; they do not restate them.

## 5. Recommendations that survive the audit

Costs are our estimates in engineering weeks (the report's are inferences and were not adopted as such); risk is the main thing that goes wrong; "mistake" is what would make the work wasted. Order: measure first, then the cheapest reach, then the hard backends.

1. Measure the size of what exists and gate it (item 9.453). What: hello-world and a small TLS/CBOR program on `freestanding-riscv64`, `freestanding` AArch64, and `wasm`, flash and RAM. Why: every budget in the report is a guess; nothing can be called "fits a 64 KB part" without it. Cost 1 to 2. Risk: the numbers show the runtime is far above the guesses (then the plan changes, which is the point). Test: a script that prints the numbers and fails above a recorded limit. Mistake: setting limits from the report's table instead of from measurement.
2. Mobile library target, no UI (item 9.459). What: a shared library (`.so` for Android, a framework or static library for iOS) with a C ABI, 16 KB-aligned load segments, no `--sim` or MCP endpoint in release. Why: the largest reach for the least work, the policy that matters (16 KB, 1 February 2027) is documented and checkable, and it avoids the store risks of a code-loading runtime. Cost 3 to 5 (the AArch64 backend and bundling exist). Risk: Apple review of an AI-written native library is untested; an Android 16 KB emulator image is needed. Test: check every load segment alignment with a script, load the library in a test app on a 16 KB emulator image, call two exported functions. Mistake: building a mobile UI renderer first; per-call crossing costs that nobody measured.
3. WebAssembly 3.0 features, only the ones that help (item 9.460): tail calls, exception handling (exnref), multiple memories (keys apart from buffers), optional memory64. Relaxed SIMD is never emitted (it is non-deterministic across engines; 3.0's deterministic profile defines the rest). Cost 3 to 5. Risk: each engine's support differs; engines must be provided. Test: spec-style tests on two engines, identical output bytes. Mistake: emitting relaxed SIMD or GC for a language with no tracing collector.
4. WASI 0.3 and the component model (item 9.461), after a design note. What: map effects (`!fs`, `!net`, `!clock`) to WIT worlds so a module cannot import more than its effects; generate WIT. Why: the one place where Siqod's effect system is a standard capability boundary. Cost 5 to 8. Risk: the WASI 0.3 ecosystem is young; Cloudflare Workers is a JS host, not a WASI one. Test: the same program as a component on a runtime and as a plain module gives the same output. Mistake: mirroring every WASI interface instead of the few the effects need.
5. Decision on `Int` on 32-bit targets (item 9.456, a short experiment before the backends). What: measure code size and speed of 64-bit pair lowering on an existing benchmark set, against a hypothetical 32-bit profile. Why: both RV32 and Thumb pay for 64-bit `Int` in every operation; whether a small-target profile (a narrower default integer, or a restricted subset) is needed is the largest design question of the whole track. Cost 1 to 2. Risk: a second integer width splits the language ("same semantics everywhere"). Mistake: building two backends before knowing the factor.
6. RV32IMC freestanding (item 9.454, extends 5.4c) and Thumb-2 (item 9.455, extends 5.4b and 5.4b1). Cost: RV32 6 to 9, Thumb-2 12 to 18, after 9.456. Why: these are the missing targets; RISC-V first because the encoder and the freestanding runtime exist and `qemu-system-riscv32` is a faithful functional test. Risk: the pair lowering above; compressed-instruction and relaxation bugs; the linker must place `.data` and `.bss` and a vector table. Test: programs run under QEMU, print and exit through semihosting, with the same output bytes as the 64-bit hosts. Mistake: tuning for a timing that an emulator cannot show; assuming the A (atomics) or F extension, TrustZone or an FPU exists.
7. Register bindings from SVD files (item 9.457). What: a tool that turns a vendor SVD file into a typed Siqod module of memory-mapped registers, deterministic. Why: models write drivers; a table-derived module removes the commonest hallucination (a wrong address or bit). Cost 3 to 4. Risk: SVD files vary in quality. Test: generate for two public files, compile, compare a handful of addresses to the reference manual. Mistake: hand-writing registers for popular parts.
8. Machine loop for devices (item 9.458). What: a compact log format (a table of strings in the image, ids on the wire) decoded on the host, a test exit by semihosting, and a wrapper for an existing flasher/debug probe; hardware stage later. Cost 3 to 4 without hardware. Risk: needs a board and a probe for the second stage. Test: under QEMU the log decodes to the same text as the host build; on a board a test exits with a code. Mistake: trusting an emulator for timing, DMA or sleep behaviour.
9. Browser GPU (item 9.462): SPIR-V (or the GPU IR) to WGSL and WebGPU bindings, JSPI optional with a worker path because Safari support is new. Cost 5 to 8. Risk: WebGPU validation rules, zero-initialisation costs. Test: the GPU compute tests in a headless browser, bit-equal to the software device. Mistake: relying on JSPI alone.

Deferred, with the reason: native Xtensa (ESP32 classic and S3; a proprietary ISA, Espressif's new lines are RISC-V; revisit when a user needs it); Cortex-M0 and M0+ as a later stage of 9.455 (Thumb-1 has no wide immediates, no divide, no BASEPRI; it follows the M4 work); a standalone mobile UI framework (5.6h already plans native windows); the report's chip table and prices.

## 6. Needs from the maintainer

- Downloads: an Arm and a RISC-V 32 emulator build (`qemu-system-arm`, `qemu-system-riscv32`), a WebAssembly engine with 3.0 and WASI 0.3 support, a headless Chromium with WebGPU, an Android 16 KB emulator image, two public SVD files. Nothing was downloaded for this audit.
- Hardware, for the second stage of 9.458 only: one Cortex-M4 board with an on-board debug probe and one ESP32-C3 board.
- Decisions: whether a 32-bit-friendly profile of `Int` is acceptable (9.456 gives the numbers); whether Xtensa stays deferred.
