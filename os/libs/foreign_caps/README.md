# foreign_caps

Pure Siqod library (`caps.allow = []`) for deriving least-privilege Siqod capability manifests from foreign binaries (Linux ELF64 and Windows PE32+) and building validated `PeLoadPlan` structures for PE32+ images.

## Modules

- `elf_imports`: ELF64 (`ET_EXEC` / `ET_DYN`) dynamic section parser (`DT_NEEDED`, `DT_SYMTAB`, `DT_STRTAB`, `DT_HASH`, `DT_GNU_HASH`, `DT_RELA`, `DT_JMPREL`, `DT_VERSYM`, `DT_VERNEED`), `.interp` reader, and static x86-64 `syscall` pattern scanner.
- `pe_imports`: PE32+ parser for Import Directory Table (IDT), delay-load imports, bound imports, export table, TLS directory, base relocations, `.pdata` x64 unwind entries, section permissions, and `PeLoadPlan` builder with strict overlap/bounds validation (`!nopanic`).
- `effect_map`: Data-driven symbol-to-Siqod-effect mapper backed by `data/symbol_effects.tsv` (embedded via `comptime embed`), producing fail-closed `Manifest` reports with unknown symbols, ambiguous symbols, and dynamic-loading detection.
