# `ipc`

Pure, hardware-independent IPC message codec and bounded channel model for SiqodOS:

- `msg`: Canonical little-endian binary codec for fast-path IPC messages (`<= 256` byte inline payload, up to `4` transferred capability handles, strict length/magic/reserved validation with zero trailing garbage allowed).
- `channel`: Bounded FIFO IPC channel with explicit backpressure and close semantics.

Zero `unsafe` code, zero capabilities required (`caps.allow = []`).
