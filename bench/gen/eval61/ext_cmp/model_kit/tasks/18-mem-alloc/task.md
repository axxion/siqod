# Task 18: First-Fit Contiguous Memory Allocator (Multi-Module)

Structure your solution into two modules in separate files according to the language's convention:
- `arena`: manages contiguous memory blocks, first-fit allocation, splitting, and coalescing.
- `main`: reads commands from standard input, calls `arena`, and prints output.

Input format:
- Line 1: `SIZE <bytes>` (positive integer total arena size, offsets `0..bytes-1`).
- Subsequent non-empty lines:
  - `ALLOC <tag> <bytes>`: allocate a contiguous block of `<bytes>` (positive integer) using first-fit (lowest offset free block of size `>= bytes`). If the chosen free block is larger than `<bytes>`, split it so the allocated block occupies `[offset, offset+bytes)` and the remainder stays free. If `<tag>` is already allocated print `ERR:DUP`; else if no free block fits print `OOM`; else print `OK <offset>`.
  - `FREE <tag>`: free the block with `<tag>` and immediately coalesce any adjacent free blocks. If `<tag>` is not currently allocated print `ERR:UNKNOWN`, else print `OK`.
  - `MAP`: print the current block layout in ascending offset order as space-separated entries `<tag>:<offset>:<size>` for allocated blocks and `FREE:<offset>:<size>` for free blocks.
  - `STATS`: print `used=<used_bytes> free=<free_bytes> largest_free=<max_free_block_size>`.

`largest_free` is `0` when there is no free block.
