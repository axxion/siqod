# `os/libs/dxil`

Pure, zero-capability (`[caps] allow = []`) DXBC container and LLVM bitcode / DXIL reader library written in Siqod.

## Modules

- `types.sq`: Error enum, DXBC container types, LLVM bitstream AST, and DXIL semantic structures.
- `container.sq`: DXBC container header and part parser (`DXIL`, `SFI0`, `PSV0`, `RDAT`, `ISG1/OSG1/PSG1`, `ISGN/OSGN/PCSG`, `SHEX/SHDR`, `STAT`, `HASH`) with strict bounds and non-overlap checks.
- `bitstream.sq`: LSB-first LLVM bitcode reader (Fixed, VBR, Signed VBR, Char6, Array, Blob, `DEFINE_ABBREV`, `BLOCKINFO`, nested blocks, bitcode wrapper, depth and size limits).
- `opcodes.sq`: Complete DXIL CoreOps opcode table (`0..344` from `DXIL.rst`) with operation names and semantic classes.
- `semantics.sq`: LLVM 3.7 (+ LLVM 18 tolerant) semantic decoder for types, constants, globals, functions, instructions, `dx.op.*` calls, `!dx.version`, `!dx.shaderModel`, `!dx.entryPoints`, and `!dx.resources`.
- `dump.sq`: Human-readable LLVM-IR-like `dxil_dump` and structured `dxil_summary_json`.
- `writer.sq`: Minimal LLVM bitcode and DXBC container writer used for round-trip byte-equality oracle testing.
- `tests.sq`: Unit tests, round-trip oracle tests, and `fuzz` blocks.

## Verification

```
bin\siq.exe fmt --check os\libs\dxil\src\*.sq
bin\siq.exe check os\libs\dxil
bin\siq.exe test os\libs\dxil
bin\siq.exe fuzz os\libs\dxil --runs 2500 --no-save
```
