# `x86_decode`

Pure, memory-safe, `!nopanic` x86-64 instruction decoder written in Siqod (`caps.allow = []`).

## Modules

- `types`: `Insn`, `Prefixes`, `OpcodeMap`, `Operand`, `Reg`, `RegClass`, `MemOp`, `DecodeErr`.
- `mnemonic`: canonical integer mnemonic IDs (`MN_*`) and `mnemonic_name(id: Int) -> Str !nopanic`.
- `modrm`: `!nopanic` little-endian readers and ModRM/SIB/displacement decoder with 15-byte length enforcement.
- `decode_1b`, `decode_0f`, `decode_0f38`, `decode_0f3a`: primary, 2-byte `0F`, 3-byte `0F 38`, and 3-byte `0F 3A` opcode maps (including VEX2/VEX3 maps 1-3).
- `decoder`: prefix scanner (legacy prefixes, REX, VEX2, VEX3, EVEX/XOP rejection) and top-level `decode(code: Bytes, offset: Int) -> Res[Insn, DecodeErr] !nopanic`.
- `tests`: 340 hand-crafted encoding vectors, property tests, and a coverage-guided `fuzz` block.

## Differential Testing & Benchmarking (`tools/`)

- `tools/driver/`: native Siqod CLI (`diff` and `bench` modes) depending on `x86_decode`.
- `tools/extract_wsl.sh`: extracts `.text` bytes and `objdump -d -M intel --no-show-raw-insn` output from Linux binaries.
- `tools/diff_objdump.py`: compares `(offset, length, mnemonic, operand_kinds)` against GNU `objdump` using Python stdlib (`python -I`).
- `tools/golden_vectors.txt`: compact golden reference vectors across instruction families.
