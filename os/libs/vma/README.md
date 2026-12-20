# `vma`

Pure, host-testable virtual memory area (VMA) and demand-paging model library for SiqodOS (`os/libs/vma`):

- `types`: Page-aligned `[start, end)` `Vma`, `Perm` (R/W/X), `VmaKind` (`Anon`, `File`, `Stack`, `Heap`), `MmapFlags` (`shared`, `fixed`, `populate`, `guard`), `Advice`, `Access`, `FaultResult`, `VmLimits`, `VmError`, and overflow-checked `!nopanic` address arithmetic.
- `frames`: `FrameAlloc` trait (`BuddyFrameAlloc` wrapping `mm.buddy.BuddyPmm` and `FakeFrameAlloc` for fault-injected tests), `PageSource` trait (mock file-backed page provider), and reference-counted `PhysMem` enforcing Zero-on-Free scrubbing and per-frame COW reference tracking.
- `space`: `AddressSpace` with sorted VMA table (binary search, non-overlap and adjacent-merge invariants), top-down free range search with injectable ASLR entropy, `mmap`, `munmap` (split/shrink/delete), `mprotect` (split/merge + COW preservation), `brk`, `mremap` (in-place grow/shrink and move), `madvise(DONTNEED)`, demand-paging `fault` (anon zero, file-backed, COW copy/promote, stack growth with guard-page rule, `SegFault`), `clone_cow` (`fork`), and leak-free `release_all`.

Zero `unsafe` code, zero capabilities required (`caps.allow = []`), and `!nopanic` on all core VMA/PTE/arithmetic paths.
