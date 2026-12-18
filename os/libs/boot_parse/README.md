# `boot_parse`

Pure, hardware-independent boot table parsers for SiqodOS:

- `uefi_mem`: Parses raw UEFI `EFI_MEMORY_DESCRIPTOR` byte slices, validates alignment and bounds, strips physical page 0, and coalesces usable `EfiConventionalMemory` regions.
- `acpi`: Parses and checksum-verifies ACPI RSDP (v1 and v2) and MADT (`"APIC"`) tables from raw byte slices, extracting Local APICs, x2APICs, I/O APICs, and Interrupt Source Overrides.

Zero `unsafe` code, zero capabilities required (`caps.allow = []`).
