# `fs`

Pure Siqod content-addressed, copy-on-write filesystem (`caps.allow = []`, zero `unsafe`) over an abstract 512-byte `BlockDevice` trait:

- `block_dev`: `BlockDevice` trait and `FaultMemBlockDev` in-memory block device with deterministic power-cut and torn-sector fault injection.
- `cas_fs`: SHA-256 content-addressed blob storage with automatic deduplication, dual-slot A/B atomic superblocks (monotonic generation + CRC-32), copy-on-write root index commits, bit-rot detection on every read, and exhaustive crash-consistency tests across every possible power-cut point.
