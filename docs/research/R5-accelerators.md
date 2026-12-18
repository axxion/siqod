# R5 accelerators: audit of the research report and the plan that survives it

Track R5 of `docs/vision.md` (9.447): NPU, TPU, tensor cores and one kernel language. A deep-research report (about 70 KB in its export, kept outside the repository with the other reports) was checked claim by claim against primary sources on 2026-12-13 and the check was repeated the same day on the complete text. This file records what is established, what is wrong, and which recommendations survive. It is not the older "R4 and R5" label of the contracts section of `docs/tasks.md` (Phase 9, around 9.31), which names earlier decisions.

Capture note: complete text (export). The first pass read a partial capture (54,877 characters): page text without footnote numbers, and its "sources used" list cut after ten entries (the section 10 bibliography was complete). The maintainer then exported the whole report (70,705 characters). Against the capture the export differs in two ways only. (a) The body, sections 1 to 9, and the section 10 bibliography are word for word the same: nothing was edited or regenerated; what is new is that sentences end in footnote numbers fused to the last word (`20264`, `ethosu5567`), which have to be read by hand. (b) It adds the numbered works-cited list, 125 entries (title and address), that the footnote numbers index. These numbers are not the bracket numbers of section 10 (those run to 196 and belong to another numbering): footnote 8 is a GitHub issue of a hobby operating system, 13 is the MMA-Sim paper, 15 a Reddit thread, 23 an Android changelog.

Sources: 126 distinct addresses in the export. 110 answered (curl with a browser header, one at a time where refused, and the fetch tool for PDFs); 15 refuse a bot with 403 (Arm, Intel, ResearchGate, Medium, a Danish university page; the services are real); 1 (an OSTI file) refuses every connection from this network by both tools: unreachable from here, not shown dead. None is dead and none is invented; each of the 11 arXiv numbers resolves to a paper that exists. Six section 10 labels give a wrong title for a real address (the first pass counted four), listed in section 2. Several footnotes lead to weak pages (a hobby OS issue for a claim on the Intel NPU, an Android changelog for SPIR-V, a Reddit thread for Burn, a glossary site for MX formats); the claims they carry are mostly true and are judged on primary pages.

## 1. Audit of 44 claims, re-scored on the complete text

First pass: VERIFIED 23, WRONG 10, UNVERIFIABLE 11. On the complete text the same 44 claims score VERIFIED 33, WRONG OR OVERSTATED 8, UNVERIFIABLE 3, and four claims that the footnotes now bind to a page were added (two verified, two overstated): 48 in all, 35 verified, 10 wrong or overstated, 3 unverifiable. A verdict marked "changed by the full text" moved because the footnotes pointed to a source the first pass had not opened (MMA-Sim, the Phoronix and Debian pages, the full text of two papers). "Secondary" means a blog or vendor-neutral summary, not a standard.

### Verified

| # | Claim | Source checked |
|---|---|---|
| 1 | SPV_EXT_float8 adds E4M3 and E5M2, works with cooperative matrices, approved 2025 | Khronos SPIR-V registry text |
| 2 | VK_KHR_cooperative_matrix: matrix types and shapes are queried at run time; the KHR form is of 2023; the text says nothing on accumulation precision | Vulkan reference page |
| 3 | MI325X peaks: 163.4 TF FP64 matrix, 1307.4 TF FP16, 2614.9 TF FP8 | AMD ROCm matrix-core article |
| 4 | CDNA3 FP8 is the FNUZ pair with biases 8 and 16 | same |
| 5 | gfx950 (CDNA4, ROCm 7) has block-scaled MFMA for E8M0 scales | same |
| 6 | MI455X (CDNA5): 432 GB HBM4, 23.3 TB/s | AMD product page and whitepaper (via search) |
| 7 | CDNA5 has Tensor Data Movers (named only) | AMD ROCm CDNA5 article |
| 8 | Ironwood: 9,216 chips per pod, 42.5 exaflops, 192 GB, 7.37 TB/s, 1.2 TBps ICI, 2x perf per watt over Trillium | Google blog of April 2025 |
| 9 | TPU v5p: 8,960 chips, 95 GiB allocatable, four MXUs per TensorCore | Google Cloud documentation |
| 10 | Volta tensor cores: exact products, alignment to the largest exponent, truncation, subnormals kept | Fasi, Higham, Mikaitis, Pranesh, PeerJ CS 2021 |
| 11 | A100 FP16 and BF16: 8 terms, TF32 4 terms, one extra alignment bit; H100 FP8 on the wgmma path: 21-bit accumulator, truncation, 32 terms | Khattak and Mikaitis, arXiv 2512.07004 |
| 12 | CDNA1: FP16 4 terms, BF16 2, full-precision block sum | Khattak and Mikaitis, arXiv 2609.14845 |
| 13 | CDNA2 does not support FP16 subnormals and flushes BF16 subnormal results; CDNA1 and CDNA3 support them | same |
| 14 | PTX ISA 9.5 exists and is public | NVIDIA documentation |
| 15 | Triton is Tillet, Kung, Cox, MAPL 2019, tiles as the unit, competitive with vendor libraries | paper record |
| 16 | The Futhark blog post of 2025-09-26 exists and is about size parameters and existential sizes | blog |
| 17 | Burn 0.22 dropped the backend generic from models and tensors; rebuilds got faster | release coverage (secondary) |
| 18 | One developer measured 1.82 ms to 0.07 ms for a Metal/MLX to Core ML handoff through IOSurface-backed buffers | Apple Developer Forums thread |
| 19 | amdxdna is in the kernel tree from 6.14 on | kernel documentation of 6.14 to 7.x |
| 20 | No RISC-V AI matrix extension is ratified (late 2026); four groups chartered February 2026 incl. VME; the AME group got a one-year extension in June 2026 | RISC-V TSC pages (primary) and one tools-vendor news item (weak) |
| 21 | AMX-FP8 is in Intel's instruction set extensions reference | Intel reference and LLVM news |
| 22 | Blackhole p150: 32 GB GDDR6, 16 big RISC-V cores, open stack named TT-Metalium, TT-Forge, TT-Lang | secondary guide |
| 23 | Timeline semaphores are core in Vulkan 1.2, a 64-bit strictly increasing counter | Vulkan reference page |
| 24 | Generated PTX against autotuned Triton: 0.83x to 2.23x on the twelve-kernel suite (0.83x to 3.34x with ten kernels of recent papers); on B200 BitDelta 3.34x, FlashAttention 1.37x, Mamba-2 1.10x (changed by the full text: W1 of the first pass was too strict; the numbers are the paper's. The use of an LLM-written-PTX paper as evidence on tile DSLs is still the report's overreach) | arXiv 2609.36800 "AI as a Compiler", introduction and sections 4.2, 4.4 |
| 25 | Blackwell raised the FP8 matrix accumulation: Ada and Hopper FP8 use 13 fractional bits, Blackwell and RTX Blackwell 25, the same as TF32, FP16 and BF16 (changed by the full text: W5. Footnote 13 is this paper, which the first pass had not opened. It states Hopper's width differently from arXiv 2512.07004 (a 21-bit accumulator): the studies are not reconciled here) | MMA-Sim, Xie et al., arXiv 2511.10909 |
| 26 | CDNA3 TF32, FP16 and BF16 MFMA round down (asymmetric, biased negative); the CDNA3 FP8 instructions carry a patch that rounds a small addend to zero and avoids the cases; CDNA2 flushes subnormals (changed by the full text: W6) | MMA-Sim, same |
| 27 | PTX: for `mma`-family floating-point operations "the accumulation order, rounding and handling of subnormal inputs is unspecified" (was U1) | PTX ISA 9.5 page |
| 28 | MLIR-AIE 1.5 of 8 December 2026 adds AIE4 (NPU3) support (was U6) | Phoronix, 2026-12-08 |
| 29 | AMX needs XCR0 bits 17 (tile configuration) and 18 (tile data), set together by the kernel, and the process asks for tile data permission (was U7) | Linux x86 xstate documentation, Intel SDM |
| 30 | Hexagon V81 HMX manual: Rev AA of March 2026, "may contain U.S. and international export controlled information", a 2 KB FP16 crouton in VTCM; support goes through the QTI case portal; the HVX page: 1024-bit vectors, 32 vector registers, 4 predicate registers, published October 2026 (was U8) | Qualcomm manuals |
| 31 | SME2 belongs to Armv9.3-A (was U9); the 67.9 GFLOPS int16 GEMM figure is in the project's RESULTS.md, with "not a controlled benchmark" beside it (was U10; the stack is stated to need no proprietary AMD software; the file does not say that the firmware is the only blob) | Arm material; Hugging Face RESULTS.md |
| 32 | SYCL-Bench 2020: USM beats accessors by 1.4x on NVIDIA and 3.1x on Intel, AMD shows a slowdown (was U11) | Crisci et al., IWOCL 2024 |

### Wrong or overstated, with the correct fact

Seven of the first pass's ten remain (W1, W5, W6 left this table, see verified 24 to 26) and one moved in from the unverifiable list (W11). Numbers keep the first pass's labels.

| # | Claim in the report | Correct fact | Source |
|---|---|---|---|
| W2 | Mojo "within 10 to 20% of hand-tuned C++/CUDA" on the studied financial kernels (Han 2026) | Overstated (was wrong; changed by the full text). The sentence is in the paper, twice, but as "published benchmarks generally place Mojo within 10 to 20 percent": figures calibrated from other people's benchmarks and normalised to hand-tuned C++ = 1; the paper's own measurements are 20x to 180x over pure Python on Apple Silicon and its GPU results are projections. Footnote 16 binds the sentence to a Modular forum thread, not to the paper (footnote 102) | arXiv 2606.16059 full text |
| W3 | Citation "Controlling Transformations Today in MLIR" for arXiv 2409.03864 | That number is "The MLIR Transform Dialect" (Lucke, Zinenko, Moses, Steuwer, Cohen). Only the section 10 label is wrong; the works-cited list has it right | arXiv |
| W4 | Citation "Generalized Numerical Feature Testing of Tensor Cores" for arXiv 2512.07004 | The paper is "Accurate Models of NVIDIA Tensor Cores" (Khattak and Mikaitis; V100, A100, H100, B200); four versions between December 2025 and June 2026, no title change listed; the works-cited list has it right | arXiv |
| W7 | Arm SME: outside streaming mode the SVE length is fixed at 128 bits | The streaming and non-streaming vector lengths have no required relation; some cores (Apple M4) have no non-streaming SVE at all. "Most SME instructions are streaming-only" is right | Linux arm64 SME document, Arm blog, M4 analyses |
| W8 | The ANE is reachable only through Core ML and its compiler and driver are private | Apple documents only Core ML, but the monograph the report cites (arXiv 2606.22283, Bryngelson; v2 of 15 October 2026) decompiles the private runtime, compiler, kernel driver and firmware on M1 and M5, noting the route is unsupported | arXiv abstract |
| W9 | Futhark size parameters introduce "soundness" problems | The post says part of the size system has been formalised and shown sound but not its interaction with modules, and that sizes are by far the part of the language with the most interpreter bugs; "soundness problems" is the report's word | Futhark blog |
| W10 | Burn 0.22 shows const-generic shapes are a mistake | Burn 0.22 removed the backend type parameter from models and tensors (release notes; a secondary write-up gives a CNN rebuild of 28.42 s to 4.57 s), not shape generics. The Reddit thread bound to it (footnote 15; section 10 calls it a Burn 0.22.0 thread) is a July 2025 thread on Burn and CubeCL in finite element methods: it cannot carry a 0.22 claim | release notes, Reddit title |
| W11 | amdxdna "regressions on kernels 6.17 to 6.18.7" (Debian XDNA wiki) | The page names 6.18 to 6.18.7 only; nothing on 6.17 (was U5) | Debian wiki |

Smaller points: the Ironwood chip figures are in the Google blog, not in the Jouppi paper the report ties them to (the paper's abstract has generational multipliers only, and its authors are Jouppi, Lakshmanamurthy, Young and Patterson); the report gives the AMX list without saying that AMX-TF32 and AMX-TRANSPOSE were dropped before shipping (the current Intel reference is 319433-063); the numerics table is headed "CDNA 1-4" while the AMD study covers CDNA1 to CDNA3 and MMA-Sim CDNA2 and CDNA3 (overstated); the Luminus news item of 1 October 2026 says that no RISC-V matrix extension is ratified and names a VME task group chartered in February 2026, not task groups for IME, VME and AME each (overstated).

Added from the footnotes and verified: NVIDIA's tensor-core page says Rubin has fifth-generation tensor cores with NVFP4 and "up to 50 PFLOPS" of NVFP4 inference, with preliminary specifications; the Hexagon HVX numbers (verified 30).

### Unverifiable here

U2 the OCP MX v1.0 numbers (block of 32, E8M0 bias 127, 4.25 and 6.25 and 8.25 bits per value): the AMD matrix-core article confirms the E8M0 type with bias 127, the MX formats and the element ranges (E2M3 7.5, E3M2 28, E2M1 6, FP16 65,504, BF16 3.3895e38, FNUZ biases 8 and 16), and the bit counts follow from a block of 32 with an 8-bit scale (8 over 32 is 0.25), but the specification PDF has no extractable text here. U3 CDNA5 L2 multicast and split barriers: the AMD CDNA5 blog names Tensor Data Movers and "larger L2 caches" only; 432 GB HBM4 is on the AMD product page. U4 MI350 CU counts (256 CUs, 1,024 matrix cores, 288 GB, 8 TB/s) and TF32 emulated in software on CDNA4: the ROCm article the footnote names has neither (TF32 is not mentioned in it).

Gaps the report left open and that have an answer: WGSL has `subgroups` (Chrome 134) and an experimental, Chromium-only `chromium_experimental_subgroup_matrix`; no standard WGSL matrix feature exists. Metal has `simdgroup_matrix` types (8x8 half and float), which Dawn maps to SPIR-V cooperative matrices at subgroup scope.

## 2. Reliability by section

| Section | Verdict | Why |
|---|---|---|
| 1 Executive summary | Medium-high | follows the body; W1 and W5 left the wrong list (changed by the full text) |
| 2 Landscape | Medium-high for GPUs and TPUs, medium for NPUs, low for RISC-V sourcing | vendor numbers check out (Rubin, HVX, HMX, MLIR-AIE 1.5 now too); the RISC-V item leans on a tools vendor's news page that is narrower than the report says; W7, W8, W11; MI350 counts and CDNA5 details unconfirmed |
| 3 Kernel languages | Medium | the Triton numbers are the paper's (changed by the full text), W2 overstated, W3 a label only, W9; the design lessons are the report's inference; the evidence for it is agent-written PTX, not tile DSL limits |
| 4 Numerics | High | three papers behind the table are real (the report's footnotes 10, 12, 13 are Khattak and Mikaitis for NVIDIA, the same authors for AMD, and MMA-Sim); the Blackwell FP8 and CDNA3 rounding statements are MMA-Sim's (changed by the full text); the AMD study covers CDNA1 to CDNA3, not 4; PTX does say accumulation order is unspecified; the conclusion (no cross-vendor bit-exactness) is sound |
| 5 Memory and concurrency | Medium | facts fine; the mapping of scopes to timeline epochs is an opinion not tested |
| 6 Tensor semantics | Low-medium | W10, W9; the two-tier design is an opinion |
| 7 and 8 Roadmap, costs | Opinions | weeks are the report's guesses; none is measured |
| 9 and 10 | Good | open questions are honest; every address exists or only refuses a bot; six section 10 titles wrong; footnotes sometimes lead to a weaker page than the claim needs |

The report's [Inference] and [Opinion] labels were respected: only Fact lines were scored.

Section 10 labels against the real titles (six wrong; the works-cited list is right for the first five): arXiv 2609.36800 is labelled "Generated PTX vs Triton on Ada, Hopper, and Blackwell"; it is "AI as a Compiler: Compiling Triton kernels without the Triton compiler". arXiv 2610.34907, "TMA vs cp.async Producer/Consumer Pipelines on Hopper", is "When and Why to Use TMA: A Workload-Grounded Characterization of Tensor Memory Acceleration on NVIDIA Hopper GPUs". arXiv 2512.07004 and arXiv 2409.03864 as in W4 and W3. arXiv 2202.03293, "MLIR Codegen Paper, Dialects Relevant to Code Generation", is "Composable and Modular Code Generation in MLIR". The Reddit thread labelled "Burn 0.22.0 / CubeCL threads" is a 2025 finite-element thread (W10). The other arXiv numbers resolve to the titles the list gives (2505.04080 MojoFrame, 2606.15870 the TPU paper, 2606.16059 Han, 2606.22283 the ANE monograph, 2609.14845 AMD matrix cores, 2512.22168 TileLoom).

## 3. What is established

1. Hardware matrix units do not agree with each other or with IEEE order. Documented behaviour (Fasi 2021; Khattak and Mikaitis 2025 and 2026; MMA-Sim, Microsoft Research, arXiv 2511.10909, bit-accurate models of eight NVIDIA generations from Volta to RTX Blackwell and of CDNA2 and CDNA3): block sums of 2 to 32 terms, alignment to the largest exponent with a finite window, truncation or round-down inside the block, subnormal handling that differs by generation (CDNA2 flushes), and the position of the addend c that differs by generation. Vulkan's cooperative matrix text says nothing on accumulation precision, so no portable promise exists at the API level.
2. A public ISA exists for AMD (CDNA and RDNA), Intel AMX, Arm SME, RISC-V RVV 1.0 and the Tenstorrent stack. NVIDIA publishes PTX, not SASS. Apple, Qualcomm GPU, Mali, Intel NPU and TPU ISAs are private; Apple's ANE and Mali have independent reverse-engineering.
3. The only open client NPU stack with a mainline kernel driver is AMD XDNA (amdxdna, XRT, MLIR-AIE, Peano); firmware stays binary. The measured numbers of independent bring-ups are self-reported.
4. RISC-V has RVV 1.0 and no ratified matrix extension.
5. Vulkan gives a portable way to reach tensor cores today (cooperative matrix with run-time shape query, float8 cooperative matrix since 2025) and 64-bit timeline semaphores since 1.2.

## 4. What Siqod has, and the mapping of the report's names

- `std.gpu` with a deterministic software device (`gpu.soft`), `std.vulkan` (compute, workgroup memory, indirect dispatch, `Pending` async transfers), `@shader(compute)` subset compiled to SPIR-V by `siq` itself, `!gpu` already an effect. Decision G4 of `docs/gpu-design.md`: hardware is checked against the software device within a tolerance, never byte for byte. The report's "0 ULP parity on vendor drivers" is therefore not adopted; a driver may fuse, flush or round differently unless capabilities force it.
- `std.fp`: golden models of FP16, BF16, OFP8, MX and NVFP4 formats with `dot` defined as exact products summed in `F32` in index order. 9.125 (reduction order), 9.126 (accumulator model with a window and a promotion interval), 9.127 and 9.128 (packed and block-scaled matrices), 9.129 (strided views and tiles), 9.130 (integer-grid accumulation), 8.3, 8.8, 7.15, 7.16 already plan most of the numerics and tensor surface.
- Report name to Siqod name: `@fp_mode(.ieee_exact)` is the default that 8.3 already states (fixed in-tree algorithms, no fused multiply-add, compiler never reorders); `.mma_contract(...)` is the parametric model of 9.126 plus a device probe, not a new attribute until a program needs to say it; `Tensor[T, Rank]` is `std.tensor` `View[T]` of 9.129; `Tile[T, M, N, Layout]` has no counterpart and is the one new surface; `!npu` is not needed: `!gpu` is the capability of device work and a second effect name needs a stated future.
- Not in the repository: a probe of device float behaviour, any cooperative-matrix or float8 SPIR-V, any timeline semaphore (`std.vulkan` uses its own completion tracking), any CPU matrix ISA.

## 5. Numerics per device (the exact-reproducibility promise)

| Device class | What Siqod can promise | Basis |
|---|---|---|
| Scalar and 128-bit SIMD CPU code, `gpu.soft` | bit-exact: the same bytes on every host | in-tree algorithms, no fused multiply-add, fixed order |
| Vulkan shader doing `+ - * /` on `F32` | exact to `gpu.soft` only if the device reports and the emitter requests no-contraction, denorm preserve, signed zero/inf/NaN preserve and round-to-nearest-even through VK_KHR_shader_float_controls; otherwise a tolerance (decision G4) | float controls are queryable, defaults are not stated on the reference page |
| Cooperative matrix, tensor and matrix cores | never bit-exact across vendors or generations; per-device envelope from a profile (window width, truncation, subnormals, addend position) | the three accumulator studies |
| Integer matrix products (int8 or int16 into int32) | exact on every device and any order, as long as the accumulator cannot overflow | integer addition is associative |
| RVV 1.0 | exact order available: the ordered reduction instruction preserves index order | RVV specification (not re-fetched; read in R5.9) |
| Arm SME and Intel AMX | parked: rounding of the outer-product accumulators is per implementation and no hardware is at hand | W7, verified 29 and 31 |

Consequence: the promise stays "same bytes on every host" for default code, and an accelerated kernel is a different, named contract, stated in the signature of the function that opts in, checked against a probe, never silently chosen. Integer accumulation is the one accelerator path that keeps the full promise, which also makes it the natural first NPU workload.

## 6. Recommendations that survive

Costs are engineering weeks of one person and are guesses until the first item of each chain is measured. Each recommendation has an item in `docs/tasks.md` (item numbers in section 8).

R5.1 Probe the device before promising anything. What: a test tool that prints, for each Vulkan device, the float-controls properties, the cooperative-matrix property list, subgroup size and FP16 or FP8 features, and a test that runs subnormal, ties-to-even, contraction and ordering vectors on the device and on `gpu.soft`; check what capabilities and decorations the SPIR-V emitter writes. Why: section 5 depends on facts nobody in the repository has measured. Cost 1.5. Risk: low; one machine only sees one device. Measure: the table of section 5 filled for the maintainer's device. Mistake if: the emitter already decorates everything and the table adds nothing (then it closes in a day).

R5.2 Read the numerics sources before building a model. What: the three accumulator studies (the two of Khattak and Mikaitis, and MMA-Sim, arXiv 2511.10909, which the report's footnote 13 names), Fasi 2021, the Vulkan floating-point chapter, the OCP MX text and Intel and Arm references into the maintainer's source folder. Why: the audit could read abstracts for some, not tables. Cost 0.3 plus reading. Risk: none. Measure: files present. Mistake if: never, it is a prerequisite.

R5.3 Baseline tiled matrix product written in plain Siqod. What: an F32 GEMM as `@shader(compute)` with workgroup memory (the subset has both), fixed k order, no new syntax; run on `gpu.soft` and the device. Why: one cannot judge a tile DSL before knowing what the subset costs. Cost 2. Risk: the subset forbids something a tile needs. Measure: GFLOP/s against a hand-written reference of the same shape, tokens of the kernel, bit-equality with `gpu.soft` or the documented gap. Mistake if: it shows the subset is fine and a Tile type is unnecessary (a good outcome).

R5.4 Hardware numerics profiles for the accumulator model. What: named profiles on the model of 9.126 (NVIDIA mma path V100 to B200, AMD CDNA1 to CDNA3), validated against the test vectors the papers publish (where two studies state a width differently, as for Hopper's FP8 accumulator, both stay as separate named variants), nothing else built in. Why: lets the simulator and CI show drift between vendors without a GPU. Cost 3 to 4. Risk: the papers' models were fitted to hardware; reading the tables takes longer than guessed. Measure: every published vector reproduced bit for bit. Mistake if: profiles are tuned to quirks beyond what a paper states.

R5.5 Cooperative matrix, opt-in. What: emit the cooperative-matrix SPIR-V for FP16 or BF16 inputs with F32 accumulate and a shape the probe reports, only in a function that names the contract; a fallback loop of identical meaning on `gpu.soft` and on devices without the extension. Why: the one portable route to tensor cores. Cost 4 to 6 (the report said 6 to 8 with FP8; FP8 is split off). Risk: drivers may not reach peak; shapes vary. Measure: against R5.3 on the same device, with the result inside the profile envelope of R5.4. Mistake if: the driver path is far slower than the plain kernel; then stop and record.

R5.6 FP8 cooperative matrix. What: SPV_EXT_float8 after R5.5, only on a device whose probe lists it. Cost 2. Risk: no device at hand. Measure: against the `std.fp` golden FP8 conversions. Mistake if: attempted without a device.

R5.7 Tile functions before a Tile type. What: tile load, store and multiply-add as ordinary shader functions in `std.gpu` (loops, fixed order), later lowered to cooperative matrices when R5.5 exists; decide `Tile` as a type or `@tensor_kernel` as a marking only after R5.3 and R5.5 are measured. Why: avoids a new surface with no measured need; the report's evidence against tile DSLs (W1) does not hold, but neither does it show one is needed. Cost 4 to 6. Risk: library functions cannot express the swizzle. Measure: tokens and speed of GEMM and an attention block against R5.3. Mistake if: the functions grow into a second language.

R5.8 Exact integer matrix product as the reference of accelerator work. What: int8 or int16 operands into int32 accumulate, with a stated overflow rule, in `std` as the semantic any integer accelerator must match; ties to 9.130. Why: the only matrix path that keeps the promise on every device. Cost 1 to 2. Risk: low. Measure: an independent oracle over random and extreme draws; interpreter, native and wasm agree. Mistake if: quantised inference needs scales the integer path hides.

R5.9 RVV 1.0 as the first CPU matrix-capable ISA. What: a slice of 7.15: RVV 1.0 code for the F32 and integer kernels of R5.8 and the simd types, using the ordered reduction in exact mode, run under an emulator already used for the RISC-V target. Why: ratified, public, a target Siqod already has, and the only one with an ordered sum. Cost 4 to 6. Risk: vector length agnostic code is a new style for the backend. Measure: bit equality with the scalar path at vector lengths 128 to 1024. Mistake if: the emulator hides performance (then only correctness is claimed).

R5.10 First open NPU experiment, measure only, hardware needed. What: on a Ryzen AI machine under Linux, run the open stack's own passthrough and int16 GEMM, compare bits with R5.8, record the kernel version, firmware, stability and the cost of a Siqod-side emitter against an external Peano bridge. Why: the report picks XDNA, the audit agrees it is the only open client NPU, but its 12 to 18 weeks assume a stable stack and a bridge that conflicts with the rule of no foreign compiler in the shipped pipeline. Cost 2 plus hardware. Risk: no hardware at hand; regressions on some kernels. Measure: bit-equal integer GEMM, reproducible across ten boots. Mistake if: an emitter is written before the experiment ends.

R5.11 Timeline semaphores inside `std.vulkan`, no language feature. What: measure how `std.vulkan` waits for work today; replace with one timeline semaphore per queue if submit and wait cost is visible. Why: core since Vulkan 1.2 and the right primitive for `Pending`; tying structured scopes to epochs is the report's idea and unproven. Cost 1 to 2. Risk: swapchain presentation still needs binary semaphores. Measure: frames and submits per second before and after in the game benchmarks. Mistake if: no gain; keep the old path.

R5.12 Parked, with a condition to revive each. Arm SME2 and Intel AMX (hardware plus a stated contract), RISC-V IME, VME and AME (ratification), Arm Ethos-U85 through TOSA and Vela (after Cortex-M, 9.455), Tenstorrent (a card), Apple ANE and Mali, Adreno, Intel NPU and TPU (closed ISAs), WGSL subgroup matrix (experimental), unified-memory zero-copy for ANE (a forum measurement). Cost 0.5 (writing the decision). Mistake if: a parked target is started without its condition.

## 7. What not to attempt

- Embed LLVM or MLIR, or ship a foreign compiler for a target: it breaks the self-hosting and byte-for-byte rule; an external bridge only as a measured experiment (R5.10).
- Reverse-engineer a closed ISA (SASS, ANE, Mali, Adreno, TPU) for a product path.
- Claim cross-vendor bit-exactness for any tensor core path, or use one in default mode.
- Write matrix code for unratified RISC-V drafts.
- Add a second effect name for each device class, or a new attribute before a program needs it.
- Copy the report's weeks as a budget; none was measured.

## 8. Items

The items are 9.500 to 9.511 in `docs/tasks.md`, each starting with its R5 label. The chain: R5.1 and R5.2 first; R5.3 and R5.8 next; R5.4 then R5.5; R5.6, R5.7 after measurements; R5.9 beside 7.15; R5.10 when hardware exists; R5.11 independent; R5.12 as a record.

## 9. Needs from the maintainer

Downloads (sources into the source folder): the accumulator studies (arXiv 2512.07004, 2609.14845, and MMA-Sim 2511.10909), Fasi et al. 2021, the OCP MX v1.0 PDF, the Vulkan specification (floating-point chapter), Intel's instruction set extensions reference, the Arm A-profile reference. Hardware: any Vulkan device (cooperative matrix needs a recent NVIDIA, AMD or Intel driver), for R5.10 a Ryzen AI machine under Linux. Decisions: whether an accelerated contract may exist at all beside the exact default (R5.5), and whether an external bridge to a foreign compiler is ever acceptable (R5.10).
