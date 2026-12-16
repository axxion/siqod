# Siqod Language & Tooling Friction Log (`os/`)

Observations collected while writing hardware-independent OS packages (`arch_x86`, `boot_parse`, `mm`, `cap`, `ipc`, `hw_model`, `kernel_core`).
Classes: `gap` (missing language/stdlib capability), `sheet` (missing/unclear spec sheet info), `diag` (poor diagnostic), `slip` (minor inconsistency), `note` (ergonomic observation).

---

## F-001 (`gap`): Hex formatting on `U64` above `Int.max`
- **Where:** `os/libs/kernel_core/src/pf.sq` (`format_diagnostic`)
- **Observation:** Higher-half x86-64 virtual addresses (`0xFFFFFFFF80000000`) exceed `Int.max` (`2^63 - 1`), so `cr2.to[Int]().hex()` traps. Printing `cr2` in decimal works (`"{cr2}"`), but hex formatting directly on `U64` (`cr2.hex()`) would make kernel `#PF`, GDT/IDT, and PCI diagnostics much clearer.
- **Minimal example:**
```siqod
fn fmt_addr(cr2: U64) -> Str {
// Cannot use cr2.to[Int]().hex() when cr2 >= 0x8000000000000000
"cr2={cr2}"
}
```

## F-002 (`sheet`): `prop` parameter type support for sized unsigned integers
- **Where:** `os/libs/*/src/*.sq` property tests (`gdt.sq`, `idt.sq`, `pci.sq`, `pf.sq`)
- **Observation:** `spec/topics/testing.md` shows `Int`, `Bool`, `Str`, and `Bytes` for `prop` parameters, so OS tests currently take `Int` parameters and mask/cast (`(raw & 0xFFFF).to[U16]()`). Clarifying in `spec/topics/testing.md` whether `U8`/`U16`/`U32`/`U64` are supported directly in `prop` headers (or adding generator support if not) would remove masking boilerplate.
- **Minimal example:**
```siqod
// Current workaround in OS property tests:
prop "example"(raw: Int) {
let v = (raw & 0xFFFF).to[U16]()
assert v <= 0xFFFF
}
```

## F-003 (`note`): Repeated little-endian `U16`/`U32`/`U64` slice helpers across binary parsers
- **Where:** `arch_x86/src/gdt.sq`, `boot_parse/src/uefi_mem.sq`, `ipc/src/msg.sq`, `hw_model/src/virtqueue.sq`, `kernel_core/src/elf_loader.sq`
- **Observation:** Every binary parser/encoder package had to write small `read_u16_le`/`read_u32_le`/`read_u64_le` and `write_u*_le` helpers over `List[U8]`. Everything compiled and ran cleanly (including `trait` with `mut self` and generic bounds `[P: bus.PortIo]`), with zero compiler errors across `hw_model` and `kernel_core`.
