#!/bin/bash
# Build a 4 MiB VirtIO-blk disk image for SiqodOS with a Sector 32 "SQDIR001"
# named ELF64 directory table and packed Ring 3 ELF64 binaries starting at Sector 33.
#
# Disk layout (512-byte sectors):
#   Sectors 0..1  : cas_fs Dual-Slot A/B Atomic Superblocks ("SQCASFS1")
#   Sectors 2..31 : cas_fs / VFS user file data & root index blocks
#   Sector  32    : ELF64 Program Directory ("SQDIR001", up to 15 x 32-byte entries)
#   Sectors 33..N : Compiled `--target x86_64-none` ELF64 binaries
#
# Usage:
#   os/tools/mkdisk.sh OUTPUT.img name1=path1.elf name2=path2.elf ...
set -eu

if [ "$#" -lt 2 ]; then
  echo "usage: mkdisk.sh OUTPUT.img name=file.elf [name=file.elf ...]" >&2
  exit 2
fi

out="$1"
shift

dd if=/dev/zero of="$out" bs=512 count=8192 status=none

write_u32_le() {
  local v="$1"
  printf "\\$(printf '%03o' $((v & 255)))\\$(printf '%03o' $(((v >> 8) & 255)))\\$(printf '%03o' $(((v >> 16) & 255)))\\$(printf '%03o' $(((v >> 24) & 255)))"
}

dir_tmp="$(mktemp)"
trap 'rm -f "$dir_tmp"' EXIT

# Header (32 bytes): "SQDIR001" + entry_count (u32 LE) + 20 zero bytes
printf 'SQDIR001' > "$dir_tmp"
write_u32_le "$#" >> "$dir_tmp"
dd if=/dev/zero bs=1 count=20 status=none >> "$dir_tmp"

next_sec=33
for pair in "$@"; do
  name="${pair%%=*}"
  file="${pair#*=}"
  [ -f "$file" ] || { echo "missing ELF file: $file" >&2; exit 2; }
  sz="$(stat -c%s "$file")"
  nsecs=$(( (sz + 511) / 512 ))
  if [ $((next_sec + nsecs)) -gt 8192 ]; then
    echo "disk image full (> 8192 sectors)" >&2
    exit 1
  fi
  # Write 32-byte directory entry: 16B zero-padded name + u32 start_sec + u32 byte_len + 8B zero
  printf '%-16.16s' "$name" | tr ' ' '\0' >> "$dir_tmp"
  write_u32_le "$next_sec" >> "$dir_tmp"
  write_u32_le "$sz" >> "$dir_tmp"
  dd if=/dev/zero bs=1 count=8 status=none >> "$dir_tmp"
  dd if="$file" of="$out" bs=512 seek="$next_sec" conv=notrunc status=none
  next_sec=$((next_sec + nsecs))
done

dd if="$dir_tmp" of="$out" bs=512 seek=32 conv=notrunc status=none
echo "wrote $out ($# ELF programs, next free sector $next_sec)"
