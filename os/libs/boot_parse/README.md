# `boot_parse`

Pure, hardware-independent boot table parsers for SiqodOS:

- `uefi_mem`: Parses raw UEFI `EFI_MEMORY_DESCRIPTOR` byte slices, validates alignment and bounds, strips physical page 0, and coalesces usable `EfiConventionalMemory` regions.
- `acpi`: Parses and checksum-verifies ACPI RSDP (v1 and v2) and MADT (`"APIC"`) tables from raw byte slices, extracting Local APICs, x2APICs, I/O APICs, and Interrupt Source Overrides.

- `gop`: Chooses the framebuffer of the boot console from every Graphics Output Protocol handle (a linear store, not Blt-only, base not 0, size and stride that fit; the console-out handle first, else the largest current mode) and reads where red, green and blue sit in a pixel (`RGBX`, `BGRX`, whole-byte bit masks; ten-bit or 5-6-5 masks are refused with a reason). Never sets a mode.
- `ap_page`: Checks of the page the application processors start from: a page the start-up vector can name, a loader-data page of the final memory map (so a fixed page such as `0x8000` that the firmware keeps for itself is refused), and the fold of a page-table walk (present, writable, executable, identity) that the kernel reads.
- `cache_type`: The memory types of the processor as functions: the MTRR type of an address, the PAT entry a page-table entry selects, their combination. The kernel logs one `FB_CACHE` line from them (is video memory write-combined or uncached); no register is written.

Zero `unsafe` code, zero capabilities required (`caps.allow = []`).
