#!/usr/bin/env bash
set -euo pipefail
# Extract .text binary and objdump disassembly from a Linux x86-64 binary (read-only).
# Usage: bash extract_wsl.sh <target_elf> <out_prefix>
TARGET="$1"
OUT_PREFIX="$2"
objcopy -O binary --only-section=.text "$TARGET" "${OUT_PREFIX}.text.bin"
objdump -h -j .text "$TARGET" > "${OUT_PREFIX}.text.hdr"
objdump -d -M intel --no-show-raw-insn -j .text "$TARGET" > "${OUT_PREFIX}.objdump.txt"
