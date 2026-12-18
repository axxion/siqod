# `arch_x86`

Pure, hardware-independent x86-64 architectural encoders and builders for SiqodOS:

- `gdt`: 64-bit GDT segment descriptors, 16-byte TSS descriptors, and little-endian byte serialization/decoding.
- `idt`: 64-bit IDT interrupt/trap gate descriptors (with IST and DPL validation) and 16-byte serialization/decoding.
- `pml4`: 4-level x86-64 page table builder (`4 KiB` and `2 MiB` HugePages), canonical address checks, strict `W^X` enforcement, virtual-to-physical translation oracle, and 4096-byte hardware table serialization.
- `user_frame`: Phase 2 Ring 3 `IretqFrame` builder/validator (`USER_CS=0x23`, `USER_SS=0x1B`, `IOPL=0`), 104-byte 64-bit TSS image encoder/decoder (`RSP0`, `IST1`, `IST2`, `IOPB`), and `IA32_STAR`/`IA32_FMASK` MSR encoders.

Zero `unsafe` code, zero capabilities required (`caps.allow = []`).
