# Siqod: Vision

Siqod is a systems programming language designed for software that is written by AI models and verified by a compiler. This document states what the language is for, the principles that guide it, and the research questions that remain open. The specification is in [design.md](design.md).

This document describes direction. For what works today, see the status section of the [README](../README.md).

## 1. Why Siqod

AI models now write a growing share of the world's software, in languages designed for people to write by hand. Those languages leave much of a program's behaviour outside its signatures, offer several ways to express the same idea, and rely on careful review to catch what the compiler does not.

When a model writes the code, the constraints change. Code becomes cheap to produce, and confidence in it becomes the scarce resource. A language for this setting should make correct programs easy to generate, incorrect programs hard to accept, and the evidence for either available without reading every line.

Siqod is designed from that premise.

## 2. Mission

To provide one language in which AI models can build dependable software for any device, from microcontrollers and operating systems to servers, mobile applications and games.

Three commitments follow:

1. **Designed for generation and verification.** Syntax, semantics, diagnostics and tools are chosen for how reliably a model can use them and how much a compiler can check.
2. **Performance, safety and economy together.** Siqod aims for native speed, memory safety and a small token footprint. A gain in one does not justify an unexamined loss in another.
3. **One language across platforms.** The same source should have the same meaning wherever it runs.

## 3. Principles

### Correctness

- **Explicit authority.** Effects such as file, network and process access are part of a function's public signature. A package or tool should not be able to do more than it has been granted.
- **Failures are visible.** An expected failure is a value in the signature. A violated assumption stops the program at a known position.
- **Contracts beside tests.** Preconditions, postconditions and invariants are proved where possible and checked at run time otherwise, and the tools report which of the two applies.
- **Checked resource bounds.** Real-time and embedded code can require that a function neither allocates nor panics, and the compiler checks it (the allocation check holds for optimized native builds only; see [limits.md](limits.md)).

### Working with models

- **The compiler as a tool.** Diagnostics are structured data with stable codes and precise locations, and carry a fix that can be applied automatically where one is certain.
- **One clear way.** Each task has one preferred form, which reduces variation in generated code and simplifies repair.
- **Tokens as a design cost.** The tokens needed to write, read and repair a construct are weighed against the correctness it provides.

### Trust

- **Determinism.** Builds are reproducible, and a simulated run can be replayed from its seed, including its network, clock and faults.
- **Self-hosting.** The compiler is written in Siqod and must reproduce itself byte for byte.
- **Conservative cryptography.** The library favours transparent parameters, combines post-quantum with classical algorithms in protocols, and checks for secret-dependent behaviour.
- **An accountable supply chain.** Package integrity, provenance and declared effects belong to the toolchain. A new effect in a package is a breaking change.

### Reach

- **One source, many targets.** Processors, WebAssembly, graphics hardware and systems without an operating system share one set of semantics.
- **A dependable library.** Common needs are met by a maintained standard library, with known weaknesses of earlier designs addressed and each module supported by tests and measurements.

## 4. Lessons from existing languages

Siqod builds on decades of work in other languages. The table lists recurring problems and the design response to each.

| Problem | Design response |
|---|---|
| Undefined behaviour | Safe code has defined behaviour; a failed check stops with a position. |
| Null references and implicit conversions | Optional values are explicit, and numeric types are not converted silently. |
| Hidden failure paths | Expected failures appear in the signature. |
| Separate synchronous and asynchronous worlds | Waiting is an effect, with structured scopes, deadlines and cancellation. |
| Unpredictable allocation and pauses | Memory is managed without a tracing garbage collector, and allocation can be ruled out where it matters. |
| Floating-point results that vary by platform | Arithmetic is reproducible by default, and reordering is explicit. |
| Input that triggers worst-case behaviour | Hash tables and pattern matching are designed to resist it. |
| Supply-chain attacks | Packages are pinned by hash, declare their effects and run no install scripts. This lowers the risk and does not remove it. |
| Deserialisation that executes code | Decoders produce plain data of a known type. |
| Costly language upgrades | Changes are grouped into editions with automated migration. |

## 5. Research agenda

These questions have no settled answer, in Siqod or elsewhere. Each track begins with a written question and a measure, and ends in a recorded decision or a closed experiment.

| Track | Question |
|---|---|
| **R1 Energy** | Can a program state an energy budget that the compiler and scheduler help it keep? |
| **R2 Confidential computing** | What does a language need so that code in an enclave can prove its identity and avoid leaking through its own runtime? |
| **R3 Hardware memory safety** | How can software checks map onto CHERI capabilities and Arm MTE, including across foreign interfaces? |
| **R4 Every device** | What is the smallest practical runtime for microcontrollers, mobile systems and browsers? |
| **R5 Accelerators** | Can one kernel language serve GPUs, NPUs and tensor hardware with well-defined numerics? |
| **R6 Certification** | What must a language and its compiler provide for use under DO-178C, ISO 26262, IEC 61508 and IEC 62304? |
| **R7 Representation for models** | Which syntax, constraints and edit formats do models use correctly at the first attempt? |
| **R8 Distributed determinism** | How far can reproducible execution and replay extend across machines? |
| **R9 Verified cryptography** | How much of the cryptographic library can be derived from, or checked against, verified implementations? |
| **R10 Information flow** | Can types keep secrets out of logs and untrusted input away from commands, with every exception explicit? |

## 6. How we decide

- **Evidence before preference.** Design choices are tested with programs, measurements and model evaluations where these are practical.
- **Claims match results.** Goals are described as goals, and known limitations are documented.
- **Restraint in the public surface.** A feature is added when its benefit is demonstrated and its long-term maintenance is understood.
- **Quality before schedule.** A stable release follows from the state of the language, not from a date.
