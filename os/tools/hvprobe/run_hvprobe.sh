#!/usr/bin/env bash
# Standalone FAT32 GPT ESP builder and QEMU runner for os/tools/hvprobe (runs inside WSL Ubuntu).
# Does not touch os/kernel or its ESP image. Runs one QEMU instance at a time under flock and timeout.
#
# Usage (inside WSL Ubuntu):
#   SIQ_QEMU_LOCK=/root/linux-slot-9.lock bash os/tools/hvprobe/run_hvprobe.sh [mode]
# Modes: all (default), kvm-host, kvm-host-svm, tcg-max, tcg-max-svm
set -euo pipefail

if ! test -d /root/.siq; then
    echo "ERR: expected WSL Ubuntu environment (/root/.siq not found)" >&2
    exit 1
fi

MODE="${1:-all}"
TIMEOUT_SECS="${HVPROBE_TIMEOUT:-20}"
LOCK_FILE="${SIQ_QEMU_LOCK:-/root/linux-slot-9.lock}"

QEMU_BIN="/usr/bin/qemu-system-x86_64"
OVMF_CODE="/usr/share/OVMF/OVMF_CODE_4M.fd"
OVMF_VARS="/usr/share/OVMF/OVMF_VARS_4M.fd"

if [ ! -x "$QEMU_BIN" ]; then
    echo "ERR: qemu-system-x86_64 not found at $QEMU_BIN" >&2
    exit 1
fi
if [ ! -f "$OVMF_CODE" ] || [ ! -f "$OVMF_VARS" ]; then
    echo "ERR: OVMF firmware not found under /usr/share/OVMF" >&2
    exit 1
fi
if ! command -v python3 >/dev/null 2>&1; then
    echo "ERR: python3 is required to pack the standalone FAT32 ESP image" >&2
    exit 1
fi

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/../../.." && pwd)"

if [ -n "${SIQ:-}" ]; then
    SIQ_BIN="$SIQ"
elif [ -x "$REPO_ROOT/bin/siq" ]; then
    SIQ_BIN="$REPO_ROOT/bin/siq"
elif [ -x "$REPO_ROOT/bin/siq.exe" ]; then
    SIQ_BIN="$REPO_ROOT/bin/siq.exe"
else
    echo "ERR: siq compiler not found" >&2
    exit 1
fi

to_compiler_path() {
    case "$SIQ_BIN" in
        *.exe) wslpath -w "$1" ;;
        *) printf '%s' "$1" ;;
    esac
}

WORK_DIR="$(mktemp -d)"

# Safe cleanup: remove only explicitly named files and directories (no rm -rf).
cleanup() {
    rm -f "$WORK_DIR/BOOTX64.EFI"
    rm -f "$WORK_DIR/hvprobe-esp.img"
    rm -f "$WORK_DIR/OVMF_VARS.fd"
    rmdir "$WORK_DIR" 2>/dev/null || true
}
trap cleanup EXIT

# Build BOOTX64.EFI. When using Windows bin/siq.exe, write to a temporary file inside
# the repo's .work directory only if WSL /tmp is not accessible to Windows; actually
# wslpath -w maps /tmp/... to \\wsl.localhost\Ubuntu\tmp\... which Windows siq.exe can write.
echo "[1/3] Building os/tools/hvprobe (--target uefi-x86_64)..."
"$SIQ_BIN" build "$(to_compiler_path "$SCRIPT_DIR")" \
    --target uefi-x86_64 \
    -o "$(to_compiler_path "$WORK_DIR/BOOTX64.EFI")"

echo "[2/3] Packing standalone FAT32 GPT ESP image (EFI/BOOT/BOOTX64.EFI only)..."
python3 -I - "$WORK_DIR/hvprobe-esp.img" "$WORK_DIR/BOOTX64.EFI" <<'PYEOF'
import hashlib
import os
import struct
import sys
import uuid
import zlib

out_path, efi_path = sys.argv[1:3]
with open(efi_path, "rb") as f:
    efi_bytes = f.read()

SECTOR = 512
TOTAL_SECTORS = 73728   # 36 MiB GPT disk
ESP_START = 2048
ESP_SECTORS = 67584     # 33 MiB FAT32 (>65525 clusters at 1 sector/cluster)
ESP_END = ESP_START + ESP_SECTORS - 1

def dirent(name11: bytes, attr: int, clus: int, size: int) -> bytes:
    e = bytearray(32)
    e[0:11] = name11
    e[11] = attr
    struct.pack_into("<H", e, 20, (clus >> 16) & 0xFFFF)
    struct.pack_into("<H", e, 26, clus & 0xFFFF)
    struct.pack_into("<I", e, 28, size)
    return bytes(e)

img = bytearray(ESP_SECTORS * SECTOR)
reserved = 32
num_fats = 2
fat_sz = 520
data_sec0 = reserved + num_fats * fat_sz
total_clusters = ESP_SECTORS - data_sec0
assert total_clusters >= 65525

bpb = bytearray(SECTOR)
bpb[0:3] = b"\xEB\x58\x90"
bpb[3:11] = b"HVPROBE "
struct.pack_into("<H", bpb, 11, SECTOR)
bpb[13] = 1
struct.pack_into("<H", bpb, 14, reserved)
bpb[16] = num_fats
bpb[21] = 0xF8
struct.pack_into("<H", bpb, 24, 63)
struct.pack_into("<H", bpb, 26, 255)
struct.pack_into("<I", bpb, 28, ESP_START)
struct.pack_into("<I", bpb, 32, ESP_SECTORS)
struct.pack_into("<I", bpb, 36, fat_sz)
struct.pack_into("<I", bpb, 44, 2)
struct.pack_into("<H", bpb, 48, 1)
struct.pack_into("<H", bpb, 50, 6)
bpb[64] = 0x80
bpb[66] = 0x29
struct.pack_into("<I", bpb, 67, 0x51C04701)
bpb[71:82] = b"HVPROBE ESP"
bpb[82:90] = b"FAT32   "
bpb[510:512] = b"\x55\xAA"
img[0:SECTOR] = bpb
img[6 * SECTOR : 7 * SECTOR] = bpb

fsi = bytearray(SECTOR)
struct.pack_into("<I", fsi, 0, 0x41615252)
struct.pack_into("<I", fsi, 484, 0x61417272)
struct.pack_into("<I", fsi, 488, 0xFFFFFFFF)
struct.pack_into("<I", fsi, 492, 0xFFFFFFFF)
fsi[510:512] = b"\x55\xAA"
img[SECTOR : 2 * SECTOR] = fsi

fat = bytearray(fat_sz * SECTOR)

def set_fat(c: int, v: int):
    struct.pack_into("<I", fat, c * 4, v)

def clus_off(c: int) -> int:
    return (data_sec0 + (c - 2)) * SECTOR

set_fat(0, 0x0FFFFFF8)
set_fat(1, 0x0FFFFFFF)
set_fat(2, 0x0FFFFFFF)  # /
set_fat(3, 0x0FFFFFFF)  # /EFI
set_fat(4, 0x0FFFFFFF)  # /EFI/BOOT

efi_start = 5
nclus = max(1, (len(efi_bytes) + SECTOR - 1) // SECTOR)
for idx in range(nclus):
    c = efi_start + idx
    set_fat(c, 0x0FFFFFFF if idx + 1 == nclus else c + 1)
off = clus_off(efi_start)
img[off : off + len(efi_bytes)] = efi_bytes

root_dir = dirent(b"EFI        ", 0x10, 3, 0)
img[clus_off(2) : clus_off(2) + len(root_dir)] = root_dir

efi_dir = (
    dirent(b".          ", 0x10, 3, 0)
    + dirent(b"..         ", 0x10, 0, 0)
    + dirent(b"BOOT       ", 0x10, 4, 0)
)
img[clus_off(3) : clus_off(3) + len(efi_dir)] = efi_dir

boot_dir = (
    dirent(b".          ", 0x10, 4, 0)
    + dirent(b"..         ", 0x10, 3, 0)
    + dirent(b"BOOTX64 EFI", 0x20, efi_start, len(efi_bytes))
)
img[clus_off(4) : clus_off(4) + len(boot_dir)] = boot_dir

for fi in range(num_fats):
    foff = (reserved + fi * fat_sz) * SECTOR
    img[foff : foff + len(fat)] = fat

DISK_GUID = uuid.UUID("510d4701-0000-4000-8000-000000000001").bytes_le
ESP_TYPE = uuid.UUID("C12A7328-F81F-11D2-BA4B-00A0C93EC93B").bytes_le
ESP_GUID = uuid.UUID("510d4701-0000-4000-8000-000000000002").bytes_le

entries = bytearray(128 * 128)
e0 = bytearray(128)
e0[0:16] = ESP_TYPE
e0[16:32] = ESP_GUID
struct.pack_into("<QQQ", e0, 32, ESP_START, ESP_END, 0)
name_u16 = "HVPROBE ESP".encode("utf-16le")
e0[56 : 56 + len(name_u16)] = name_u16
entries[0:128] = e0
entries_crc = zlib.crc32(entries) & 0xFFFFFFFF

def make_gpt_header(my_lba: int, alt_lba: int, entry_lba: int) -> bytes:
    hdr = bytearray(SECTOR)
    struct.pack_into(
        "<8sIIIIQQQQ16sQIII",
        hdr,
        0,
        b"EFI PART",
        0x00010000,
        92,
        0,
        0,
        my_lba,
        alt_lba,
        2048,
        TOTAL_SECTORS - 34,
        DISK_GUID,
        entry_lba,
        128,
        128,
        entries_crc,
    )
    hcrc = zlib.crc32(hdr[:92]) & 0xFFFFFFFF
    struct.pack_into("<I", hdr, 16, hcrc)
    return bytes(hdr)

mbr = bytearray(SECTOR)
mbr[446 + 4] = 0xEE
struct.pack_into("<II", mbr, 446 + 8, 1, TOTAL_SECTORS - 1)
mbr[510:512] = b"\x55\xAA"

with open(out_path, "wb") as f:
    f.truncate(TOTAL_SECTORS * SECTOR)
    f.seek(0)
    f.write(mbr)
    f.seek(1 * SECTOR)
    f.write(make_gpt_header(1, TOTAL_SECTORS - 1, 2))
    f.seek(2 * SECTOR)
    f.write(entries)
    f.seek(ESP_START * SECTOR)
    f.write(img)
    f.seek((TOTAL_SECTORS - 33) * SECTOR)
    f.write(entries)
    f.seek((TOTAL_SECTORS - 1) * SECTOR)
    f.write(make_gpt_header(TOTAL_SECTORS - 1, 1, TOTAL_SECTORS - 33))

sha = hashlib.sha256(efi_bytes).hexdigest()
print(f"Packed {out_path} (BOOTX64.EFI: {len(efi_bytes)} bytes, sha256={sha})")
PYEOF

run_case() {
    local label="$1"
    shift
    echo ""
    echo "================================================================"
    echo "CASE: $label"
    echo "ARGS: $*"
    echo "================================================================"
    cp "$OVMF_VARS" "$WORK_DIR/OVMF_VARS.fd"

    set +e
    timeout "${TIMEOUT_SECS}s" "$QEMU_BIN" \
        -machine q35 \
        "$@" \
        -m 256M \
        -smp 1 \
        -display none \
        -serial stdio \
        -monitor none \
        -no-reboot \
        -device isa-debug-exit,iobase=0xf4,iosize=0x04 \
        -drive "if=pflash,format=raw,readonly=on,file=$OVMF_CODE" \
        -drive "if=pflash,format=raw,file=$WORK_DIR/OVMF_VARS.fd" \
        -drive "format=raw,file=$WORK_DIR/hvprobe-esp.img"
    local rc=$?
    set -e
    echo "[QEMU exit code: $rc (33 = clean hvprobe isa-debug-exit, 124 = timeout)]"
}

echo "[3/3] Running QEMU matrix under lock $LOCK_FILE (timeout=${TIMEOUT_SECS}s)..."
exec 9>"$LOCK_FILE"
flock 9

case "$MODE" in
    all)
        run_case "kvm-host" -accel kvm -cpu host
        run_case "kvm-host-svm" -accel kvm -cpu host,+svm
        run_case "tcg-max" -accel tcg -cpu max
        run_case "tcg-max-svm" -accel tcg -cpu max,+svm
        ;;
    kvm-host)
        run_case "kvm-host" -accel kvm -cpu host
        ;;
    kvm-host-svm)
        run_case "kvm-host-svm" -accel kvm -cpu host,+svm
        ;;
    tcg-max)
        run_case "tcg-max" -accel tcg -cpu max
        ;;
    tcg-max-svm)
        run_case "tcg-max-svm" -accel tcg -cpu max,+svm
        ;;
    *)
        echo "ERR: unknown mode '$MODE' (expected: all, kvm-host, kvm-host-svm, tcg-max, tcg-max-svm)" >&2
        exit 2
        ;;
esac
