# Siqod: the vision

This is the main vision document. The README summarises it, `docs/design.md` is the specification built from it, `docs/tasks.md` is the plan that carries it out.

## 1. The founding vision

Siqod began as one request, and every later decision is measured against it:

> A programming language in which artificial intelligence writes code far more easily, with higher quality and with fewer mistakes. Solve the problems of all existing languages and design the best programming language. It must run on every platform, in every environment, under every condition. A human does not have to understand it: the AI only has to be able to write it, so the AI designs what is best for itself. It must be the fastest, professional, effective, with few tokens, easy for a model to understand, making few errors, safe and scalable: everything that a programming language needs, all in one new language.
>
> With this language the maintainer will build operating systems, web projects, mobile applications and games. All existing libraries will be written again in it, with their faults and failures fixed, and made far better. It will have every capability and will be a complete AI coding tool. Research, scan, think, audit and plan: a phased development plan, with the first large package at full capacity, then the following packages, until it is the full-capacity language.

Three things in that request are the spine of the project:

1. **Machines write it; people do not have to read it.** Syntax, semantics, diagnostics and tooling are shaped for what is best for a code generator and the machine, not for a human reader.
2. **Everything at once.** Fast, safe, small in tokens, stable, scalable, easy to understand for a model, making few mistakes: none of these is traded for another.
3. **Everywhere, and for everything.** Every platform, environment and condition; operating systems, web, mobile, games; and a complete library that replaces the existing ones with better ones.

## 2. The mission, as it has been stated since

- **2026-12-11.** AI already writes the code that runs every machine, and code is how devices are controlled; so the language AI writes is the means of controlling all devices. Siqod is that language for every machine: full speed, safe, effective, error-free and token-optimised, complete. Discoveries are made for Siqod: new techniques in language design, compilation, verification and safety that we find, invent or adopt, and with which Siqod achieves superior results. Speed is a requirement and not a lower priority; "no hurry" is about the pace of the work, not the runtime of the programs.
- **2026-12-13.** Not a language of the old days: a current and innovative language for the age of AI and for the future, in every field, with the widest capability. It must learn from the mistakes of the older languages without repeating them, and must provide for the needs of the future on all platforms: a perfect service on every device, for every job. Cryptography is central: classical primitives may carry backdoors and the world is moving to post-quantum cryptography, so Siqod is post-quantum first, with transparent parameters.

## 3. The pillars: what no other language does and Siqod is built to do

1. **Authority in the type system.** Effects (`!fs`, `!net`, `!proc`...) are part of every signature and a program runs under an effect ceiling that the host sets. A tool call, a package or a plugin cannot do more than it was granted, and the compiler proves it before the program runs.
2. **A compiler that is a tool for the generator.** Diagnostics are data with a certain, machine-applicable fix (`siq fix`), the compiler speaks MCP, `check` cuts at whole findings. The language is shaped so that the first attempt of a model is right, measured against Python and Rust in `eval/`.
3. **Determinism as a feature.** The same seed gives the same result on every host. `--sim` runs a whole program, with its network, clock, faults and schedule, under a seed and replays any failure.
4. **Proof next to tests.** Contracts (`requires`, `ensures`, `invariant`, `decreases`) are proved by a decision procedure when they can be and tested when they cannot, and the result says which.
5. **Resource bounds that the compiler checks.** `!noalloc`, `!nopanic`, bounded loops and bounded time for real-time and safety-critical code.
6. **One source for every device.** CPU on x86-64, AArch64 and RISC-V, WebAssembly, GPU through SPIR-V with a bit-exact software device, freestanding images, and chips. The same semantics on all of them.
7. **Cryptography that is safe by construction.** Transparent parameters only, post-quantum first (ML-KEM, then ML-DSA and SLH-DSA, always hybrid in protocols), and a taint check on the optimised IR that finds secret-dependent branches and indexes.
8. **Self-hosting and reproducible builds.** The compiler builds itself, stage 2 equals stage 3, and the same source gives byte-identical output on every host.
9. **Tokens as a design budget.** Every construct is measured in the tokens a model needs to write and to repair it (`docs/token-economy.md`); a feature that costs tokens without buying correctness is refused.
10. **A supply chain that is part of the language.** Package hashes, signed releases, an effect-aware semver (a new effect is a breaking change), an SBOM from the lock file, hermetic builds.
11. **The library of a real program, rewritten better.** Every library a program needs is written in Siqod, with the faults of the original removed (hash flooding, regex blow-up, parser ambiguity, weak defaults), each with its own proof, fuzzing and benchmark.

## 4. The mistakes of other languages we do not repeat

| Mistake | Where it hurt | Siqod's rule |
|---|---|---|
| Undefined behaviour | C, C++ | Every operation is defined; a failed check is a trap with a position, never a guess. |
| Null and implicit conversions | C, Java, JavaScript | `Opt`/`Res`, no implicit conversions between numbers, no truthiness. |
| Invisible failure paths | exceptions in Java, C++, Python | Failure is a value in the signature (`Res`) or a trap that ends the unit of failure; nothing unwinds silently. |
| Split worlds in async code | function colouring in JavaScript, Rust, Python | Waiting is an effect inferred and checked, with structured scopes, deadlines and cancellation. |
| Hidden allocation and pauses | Java, Go, C# | Allocation is visible to the checker (`!noalloc`), and reference counting has bounded pauses. |
| Unstable meaning of floats | `-ffast-math`, x87, FMA surprises | Floating point is exact IEEE by default; reordering is opt-in and named. |
| Hash flooding, ReDoS | Python, Java, PHP, regex engines | Tables switch to a tree under attack, matching has no backtracking blow-up. |
| Supply-chain attacks | npm, PyPI, crates | Lookalike names refused, signatures and provenance, effect ceilings on build and test, no install scripts. |
| Slow builds and unstable editions | C++, Rust | The compiler is measured for speed (`beat-rust`, compile-time counters); editions migrate with `siq migrate`. |
| Many ways to do one thing | Perl, C++, Scala | One obvious spelling, so a model does not waste tokens choosing and a repair is a patch, not a rewrite. |
| Serialization that runs code | Java, Python pickle, YAML | Decoders produce plain data of a known type, never code. |
| Time and text traps | zones, leap seconds, Unicode | One Unicode version from data files, zones from tzdata, a clock that is a fixed seam. |
| ABI and platform lock-in | C++, Swift | Stable, written interfaces (`extern`, `ffi`) and a registered list of primitives. |
| Standard library that is thin or bloated | Rust, Python | Batteries that a real program needs, each maintained and measured, and nothing that cannot be maintained. |

## 5. The research agenda

These are the places where we expect to find or invent what no language has yet. Each becomes an item in `docs/tasks.md` before work starts, with a question, a measure and an acceptance.

- **R1 Energy as a measured resource.** Can a program state a budget of joules or milliwatts and can the compiler and scheduler keep to it (RAPL, PMU, mobile power models)?
- **R2 Confidential computing.** Enclave and attestation targets (SGX, SEV-SNP, TDX, TrustZone, secure enclaves): what does a language need so that code in an enclave can prove what it is and cannot leak through its own runtime?
- **R3 Hardware memory safety.** CHERI capabilities and Arm MTE as targets: Siqod's checks as hardware checks, and FFI across the boundary.
- **R4 Every device.** Microcontrollers (Cortex-M Thumb-2, RV32, small RAM, no OS), mobile (iOS and Android runtimes), the browser (component model, WebGPU): which targets are missing and what is the smallest runtime for each?
- **R5 Accelerators.** NPU, TPU, tensor cores, unified memory: one kernel language beyond `@shader` (lessons from MLIR, StableHLO, WGSL, Triton), exact numerics selectable by the program.
- **R6 Certification.** DO-178C, ISO 26262, IEC 61508, IEC 62304: what a language and its compiler must provide (a subset, traceability, qualified tools) to be used in aircraft, cars and medical devices.
- **R7 AI-native representation.** Canonical forms, token-minimal syntax, grammar- and type-constrained decoding, edits as patches: which spellings do models get right first time (the evaluation data answer this)?
- **R8 Distributed determinism.** Replay across machines, hybrid logical clocks, CRDT types in the library, deterministic scheduling across nodes.
- **R9 Verified cryptography.** How much of `std.crypto` can be extracted from or checked against verified code (Fiat-Crypto, HACL*, libcrux), and what machine-checked constant-time evidence is possible beyond the IR taint check.
- **R10 Information flow.** Secret and untrusted data as types so that a secret cannot reach a log, a socket or a file without a named declassification, and untrusted input cannot reach a command or a path without validation.

Rules for the agenda: a track starts with a written question and a measure, produces either a decision or a closed experiment in the item's Log, and never adds public surface without a stated future (see the decision on `net.Group` in 9.344).
