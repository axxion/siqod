# `fs`

Pure Siqod content-addressed, copy-on-write filesystem (`caps.allow = []`, zero `unsafe`) over an abstract 512-byte `BlockDevice` trait:

- `block_dev`: `BlockDevice` trait and `FaultMemBlockDev` in-memory block device with deterministic power-cut and torn-sector fault injection.
- `cas_fs`: SHA-256 content-addressed blob storage with automatic deduplication, dual-slot A/B atomic superblocks (monotonic generation + CRC-32), copy-on-write root index commits, bit-rot detection on every read, and exhaustive crash-consistency tests across every possible power-cut point.
- `cas_fs2`: the v2 store (R53-B): a ring of uberblock slots in four labels, ditto root index, two-phase commit with three flush barriers, mount with typed fallback, feature flags, a reserve, and an in-place `upgrade` of a v1 image. `cas_fs` stays v1 (the kernel uses it) and refuses a v2 image with `compat:`.
- `sim_dev`: `SimBlockDevice`, a seeded disk with a volatile write cache: a power cut keeps any subset of the unflushed writes in any order, whole or torn (sector prefix, half sector), plus EIO, flying writes, bit-rot, a journal and an exhaustive mode.
- `crash_test2`: the same bed for `cas_fs2`: a damage ledger so that tier 2 (flying writes, bit-rot) keeps P2 within its stated bound, a protocol monitor over the device journal, upgrade cut at every point, mutants; `os/tools/crash_nightly.sh` takes `STORE=v1|v2|up`.
- `crash_test`: crash-injection tests of `cas_fs` (power cut at every event of seeded workloads, properties P1 to P4, 11 mutants that must die); `os/tools/crash_nightly.sh` runs 100,000+ seeds natively. See `docs/design.md` "Persistent store testing".
- After a failed commit a handle is `dead` (`dead:` errors): mount again with `mount_rw`. Error texts start with a tag; `block_dev.err_kind` classes it.
