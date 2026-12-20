# `wasm_rt`

Pure-Siqod, kernel-independent WebAssembly 1.0 + extensions interpreter with capability-gated host imports and a WASI `preview1` subset.

- `leb`: `!nopanic` LEB128, fixed-width little-endian readers, and UTF-8 validation.
- `types`: WebAssembly value types, module AST, instruction set, limits, errors, and traps.
- `decode`: Binary module decoder (all standard sections, custom section skipping, structured control-flow jump patching).
- `validate`: WebAssembly Core Spec Appendix A type checker and module validator.
- `num`: `!nopanic` bit-exact `i32`/`i64`/`f32`/`f64` operations, sign-extension, saturating truncations, and IEEE-754 / Wasm NaN rules.
- `host`: Capability model (`Cap`, `CapSet`) and `Host` trait for capability-checked import binding.
- `wasi`: WASI `wasi_snapshot_preview1` host with in-memory stdio, args, env, fake clock, injected RNG, and read-only preopened in-memory VFS.
- `exec`: Fuel-metered interpreter returning `Trap` values instead of panicking.

Zero `unsafe` code, zero package capabilities required (`caps.allow = []`).
