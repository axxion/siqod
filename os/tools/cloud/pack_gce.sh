#!/usr/bin/env bash
# Package a SiqodOS UEFI GPT/ESP disk image into GCE format:
#   - disk.raw: GPT disk image padded to an exact multiple of 1 GiB with relocated backup GPT
#   - os-uefi.tar.gz: GNU oldgnu sparse tar archive (`tar --format=oldgnu -Sczf`)
#
# Optionally injects `\SQDIR001\NOSTOR.ON` into the FAT32 ESP so the kernel skips
# NVMe, AHCI, and virtio-blk controller probing on rented/cloud VMs.
#
# Usage:
#   bash os/tools/cloud/pack_gce.sh [OPTIONS]
#
# Options:
#   -o, --output PATH      Output tar.gz path (default: ./os-uefi.tar.gz)
#   --input-img PATH       Use an existing .img from os/tools/make_esp_image.sh
#                          instead of building a fresh one
#   --keep-raw PATH        Also copy the unpacked disk.raw to PATH (e.g. for AWS or QEMU)
#   --size-gib N           Raw disk size in GiB, integer >= 1 (default: 1)
#   --nostor               Add \SQDIR001\NOSTOR.ON to the ESP (or set SIQ_NOSTOR=1)
#   -h, --help             Show this help message
set -euo pipefail

OUT_TAR="./os-uefi.tar.gz"
INPUT_IMG=""
KEEP_RAW=""
SIZE_GIB="${SIQ_GCE_SIZE_GIB:-1}"
NOSTOR="${SIQ_NOSTOR:-0}"

usage() {
  sed -n '2,20p' "$0" | sed 's/^# \{0,1\}//'
}

while [ "$#" -gt 0 ]; do
  case "$1" in
    -h|--help)
      usage
      exit 0
      ;;
    -o|--output)
      [ "$#" -ge 2 ] || { echo "ERR: $1 requires a path argument" >&2; exit 2; }
      OUT_TAR="$2"
      shift 2
      ;;
    --input-img)
      [ "$#" -ge 2 ] || { echo "ERR: --input-img requires a path argument" >&2; exit 2; }
      INPUT_IMG="$2"
      shift 2
      ;;
    --keep-raw)
      [ "$#" -ge 2 ] || { echo "ERR: --keep-raw requires a path argument" >&2; exit 2; }
      KEEP_RAW="$2"
      shift 2
      ;;
    --size-gib)
      [ "$#" -ge 2 ] || { echo "ERR: --size-gib requires an integer argument" >&2; exit 2; }
      SIZE_GIB="$2"
      shift 2
      ;;
    --nostor)
      NOSTOR=1
      shift
      ;;
    *)
      echo "ERR: unknown argument: $1" >&2
      usage >&2
      exit 2
      ;;
  esac
done

case "$SIZE_GIB" in
  ''|*[!0-9]*)
    echo "ERR: --size-gib must be a positive integer (got: $SIZE_GIB)" >&2
    exit 2
    ;;
esac
if [ "$SIZE_GIB" -lt 1 ]; then
  echo "ERR: --size-gib must be >= 1 (got: $SIZE_GIB)" >&2
  exit 2
fi

reject_device_path() {
  local p="$1"
  local label="$2"
  case "$p" in
    /dev/*|/proc/*|/sys/*|\\\\.\\*|//./*|\\\\?\\*|//?/*)
      echo "ERR: refusing to touch device/system path for $label: $p" >&2
      exit 3
      ;;
  esac
  if [ -b "$p" ] || [ -c "$p" ]; then
    echo "ERR: refusing to touch block/character device for $label: $p" >&2
    exit 3
  fi
}

reject_device_path "$OUT_TAR" "output archive"
[ -n "$INPUT_IMG" ] && reject_device_path "$INPUT_IMG" "input image"
[ -n "$KEEP_RAW" ] && reject_device_path "$KEEP_RAW" "keep-raw"

if ! command -v python3 >/dev/null 2>&1; then
  echo "ERR: python3 is required" >&2
  exit 10
fi
if ! command -v tar >/dev/null 2>&1; then
  echo "ERR: tar (GNU tar) is required" >&2
  exit 10
fi

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/../../.." && pwd)"

WORK_DIR="$(mktemp -d)"
cleanup() {
  rm -f "$WORK_DIR/source.img" "$WORK_DIR/source.img.files.txt" "$WORK_DIR/source.img.sha256"
  rm -f "$WORK_DIR/disk.raw"
  rmdir "$WORK_DIR" 2>/dev/null || true
}
trap cleanup EXIT

SRC_IMG=""
if [ -n "$INPUT_IMG" ]; then
  if [ ! -f "$INPUT_IMG" ]; then
    echo "ERR: input image not found: $INPUT_IMG" >&2
    exit 2
  fi
  SRC_IMG="$INPUT_IMG"
  echo "[1/3] Using existing ESP image: $SRC_IMG"
else
  echo "[1/3] Building ESP image via os/tools/make_esp_image.sh..."
  SRC_IMG="$WORK_DIR/source.img"
  bash "$REPO_ROOT/os/tools/make_esp_image.sh" "$SRC_IMG"
fi

RAW_PATH="$WORK_DIR/disk.raw"
echo "[2/3] Preparing ${SIZE_GIB} GiB GPT disk.raw (NOSTOR.ON=${NOSTOR})..."

python3 - "$SRC_IMG" "$RAW_PATH" "$SIZE_GIB" "$NOSTOR" <<'PYEOF'
import hashlib
import os
import shutil
import struct
import sys
import zlib

src_path, dst_path, size_gib_s, nostor_s = sys.argv[1:5]
size_gib = int(size_gib_s)
add_nostor = (nostor_s == "1")
SECTOR = 512
GIB = 1024 * 1024 * 1024
target_bytes = size_gib * GIB
target_sectors = target_bytes // SECTOR

src_size = os.path.getsize(src_path)
if src_size < 68 * SECTOR:
    raise SystemExit(f"ERR: source image too small to be a GPT disk: {src_size} bytes")
if src_size > target_bytes:
    raise SystemExit(f"ERR: source image ({src_size} bytes) exceeds target size ({target_bytes} bytes)")

shutil.copyfile(src_path, dst_path)

with open(dst_path, "r+b") as f:
    # Read and validate primary GPT header at LBA 1.
    f.seek(SECTOR)
    pri_hdr = bytearray(f.read(SECTOR))
    if pri_hdr[0:8] != b"EFI PART":
        raise SystemExit("ERR: source image does not have a valid primary GPT header")

    hdr_size = struct.unpack_from("<I", pri_hdr, 12)[0]
    old_alt_lba = struct.unpack_from("<Q", pri_hdr, 32)[0]
    first_usable = struct.unpack_from("<Q", pri_hdr, 40)[0]
    part_entry_lba = struct.unpack_from("<Q", pri_hdr, 72)[0]
    num_entries = struct.unpack_from("<I", pri_hdr, 80)[0]
    entry_size = struct.unpack_from("<I", pri_hdr, 84)[0]

    entries_bytes_len = num_entries * entry_size
    entries_sectors = (entries_bytes_len + SECTOR - 1) // SECTOR
    f.seek(part_entry_lba * SECTOR)
    entries = bytearray(f.read(entries_bytes_len))

    # Locate Partition 1 (ESP) start/end LBAs from entry 0.
    esp_first_lba, esp_last_lba = struct.unpack_from("<QQ", entries, 32)
    if esp_first_lba == 0 or esp_last_lba <= esp_first_lba:
        raise SystemExit("ERR: Partition 1 (ESP) not found in GPT")

    if add_nostor:
        # Inject \SQDIR001\NOSTOR.ON (empty 8.3 file) into the FAT32 ESP.
        # Reading BPB directly keeps this independent of internal make_esp_image.sh constants.
        esp_off = esp_first_lba * SECTOR
        f.seek(esp_off)
        bpb = f.read(SECTOR)
        byts_per_sec = struct.unpack_from("<H", bpb, 11)[0]
        sec_per_clus = bpb[13]
        rsvd_secs = struct.unpack_from("<H", bpb, 14)[0]
        num_fats = bpb[16]
        fat_sz32 = struct.unpack_from("<I", bpb, 36)[0]
        root_clus = struct.unpack_from("<I", bpb, 44)[0]
        if byts_per_sec != SECTOR or bpb[82:90] != b"FAT32   ":
            raise SystemExit("ERR: Partition 1 is not a 512-byte-sector FAT32 filesystem")

        clus_bytes = sec_per_clus * SECTOR
        data_sec0 = rsvd_secs + num_fats * fat_sz32

        f.seek(esp_off + rsvd_secs * SECTOR)
        fat = bytearray(f.read(fat_sz32 * SECTOR))

        def get_fat(c: int) -> int:
            return struct.unpack_from("<I", fat, c * 4)[0] & 0x0FFFFFFF

        def set_fat(c: int, val: int) -> None:
            struct.pack_into("<I", fat, c * 4, val)

        def clus_off(c: int) -> int:
            return esp_off + (data_sec0 + (c - 2) * sec_per_clus) * SECTOR

        def read_chain(start_c: int):
            chain = []
            c = start_c
            while 2 <= c < 0x0FFFFFF8:
                chain.append(c)
                c = get_fat(c)
            return chain

        # Find SQDIR001 in root directory.
        sq_clus = 0
        for c in read_chain(root_clus):
            f.seek(clus_off(c))
            buf = f.read(clus_bytes)
            for off in range(0, clus_bytes, 32):
                if buf[off : off + 11] == b"SQDIR001   " and (buf[off + 11] & 0x10):
                    hi = struct.unpack_from("<H", buf, off + 20)[0]
                    lo = struct.unpack_from("<H", buf, off + 26)[0]
                    sq_clus = (hi << 16) | lo
                    break
            if sq_clus:
                break
        if sq_clus < 2:
            raise SystemExit("ERR: \\SQDIR001 directory not found in FAT32 ESP")

        # Check if NOSTOR.ON already exists; otherwise write a 0-byte 8.3 entry.
        target_name11 = b"NOSTOR  ON "
        sq_chain = read_chain(sq_clus)
        already = False
        free_slot = None
        for c in sq_chain:
            f.seek(clus_off(c))
            buf = f.read(clus_bytes)
            for off in range(0, clus_bytes, 32):
                first_b = buf[off]
                if buf[off : off + 11] == target_name11:
                    already = True
                    break
                if free_slot is None and first_b in (0x00, 0xE5):
                    free_slot = (c, off)
            if already:
                break

        if not already:
            if free_slot is None:
                # Extend SQDIR001 by one free cluster.
                total_fat_entries = len(fat) // 4
                new_c = 0
                for cand in range(2, total_fat_entries):
                    if get_fat(cand) == 0:
                        new_c = cand
                        break
                if new_c == 0:
                    raise SystemExit("ERR: no free cluster in FAT32 ESP to extend SQDIR001")
                set_fat(sq_chain[-1], new_c)
                set_fat(new_c, 0x0FFFFFFF)
                f.seek(clus_off(new_c))
                f.write(bytes(clus_bytes))
                for fi in range(num_fats):
                    f.seek(esp_off + (rsvd_secs + fi * fat_sz32) * SECTOR)
                    f.write(fat)
                free_slot = (new_c, 0)

            entry = bytearray(32)
            entry[0:11] = target_name11
            entry[11] = 0x20  # ARCHIVE attribute; 0-byte file has cluster 0, size 0
            c, off = free_slot
            f.seek(clus_off(c) + off)
            f.write(entry)

    # Clear old backup GPT region (if inside the old disk and beyond ESP).
    old_bak_entries_lba = old_alt_lba - entries_sectors
    if old_bak_entries_lba > esp_last_lba:
        f.seek(old_bak_entries_lba * SECTOR)
        f.write(bytes((entries_sectors + 1) * SECTOR))

    # Extend image to exact GiB multiple (sparse-friendly truncate).
    f.truncate(target_bytes)

    new_alt_lba = target_sectors - 1
    new_last_usable = target_sectors - 1 - entries_sectors - 1
    new_bak_entries_lba = target_sectors - 1 - entries_sectors
    entries_crc = zlib.crc32(entries) & 0xFFFFFFFF

    # Update Protective MBR (LBA 0) size field.
    f.seek(0)
    mbr = bytearray(f.read(SECTOR))
    mbr_size = min(0xFFFFFFFF, target_sectors - 1)
    struct.pack_into("<II", mbr, 446 + 8, 1, mbr_size)
    f.seek(0)
    f.write(mbr)

    def build_hdr(my_lba: int, alt_lba: int, entry_lba: int) -> bytes:
        h = bytearray(pri_hdr)
        struct.pack_into("<I", h, 16, 0)
        struct.pack_into("<Q", h, 24, my_lba)
        struct.pack_into("<Q", h, 32, alt_lba)
        struct.pack_into("<Q", h, 40, first_usable)
        struct.pack_into("<Q", h, 48, new_last_usable)
        struct.pack_into("<Q", h, 72, entry_lba)
        struct.pack_into("<I", h, 88, entries_crc)
        hcrc = zlib.crc32(h[:hdr_size]) & 0xFFFFFFFF
        struct.pack_into("<I", h, 16, hcrc)
        return bytes(h)

    # Write updated Primary GPT header (LBA 1) and Backup GPT entries + header at disk end.
    f.seek(1 * SECTOR)
    f.write(build_hdr(1, new_alt_lba, part_entry_lba))
    f.seek(new_bak_entries_lba * SECTOR)
    f.write(entries)
    f.seek(new_alt_lba * SECTOR)
    f.write(build_hdr(new_alt_lba, 1, new_bak_entries_lba))

# Compute SHA-256 of disk.raw for summary output.
h = hashlib.sha256()
with open(dst_path, "rb") as f:
    for chunk in iter(lambda: f.read(4 * 1024 * 1024), b""):
        h.update(chunk)
print(f"disk.raw ready: {target_bytes} bytes ({size_gib} GiB), sha256={h.hexdigest()}")
PYEOF

if [ -n "$KEEP_RAW" ]; then
  mkdir -p "$(dirname "$KEEP_RAW")"
  cp --sparse=always "$RAW_PATH" "$KEEP_RAW"
  echo "      saved raw disk: $KEEP_RAW"
fi

OUT_DIR="$(dirname "$OUT_TAR")"
mkdir -p "$OUT_DIR"

echo "[3/3] Archiving disk.raw with GCE oldgnu sparse tar: $OUT_TAR ..."
tar --format=oldgnu -Sczf "$OUT_TAR" -C "$WORK_DIR" disk.raw

TAR_BYTES="$(wc -c < "$OUT_TAR" | tr -d '[:space:]')"
RAW_BYTES="$(wc -c < "$RAW_PATH" | tr -d '[:space:]')"
TAR_SHA="$(sha256sum "$OUT_TAR" | awk '{print $1}')"

echo ""
echo "GCE package summary:"
echo "  archive       : $OUT_TAR"
echo "  archive_bytes : $TAR_BYTES"
echo "  archive_sha256: $TAR_SHA"
echo "  disk_raw_bytes: $RAW_BYTES (${SIZE_GIB} GiB)"
echo "  nostor_flag   : $([ "$NOSTOR" = "1" ] && echo "ENABLED (\\SQDIR001\\NOSTOR.ON)" || echo "disabled")"
if [ -n "$KEEP_RAW" ]; then
  echo "  kept_raw_path : $KEEP_RAW"
fi
