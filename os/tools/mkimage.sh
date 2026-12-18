#!/usr/bin/env bash
# Build a single reproducible GPT disk image (`40 MiB`) for SiqodOS:
#   - Partition 1 (LBA 2048..69631,  33 MiB, FAT32 ESP) : \EFI\BOOT\BOOTX64.EFI
#   - Partition 2 (LBA 69632..77823,  4 MiB, Data)      : cas_fs (0..31) + SQDIR001 (32) + Ring 3 ELF64s (33..N)
#
# Never writes to physical disks (/dev/* paths are rejected).
# Prints `qemu-img convert` commands for qcow2 and vhdx without executing them.
#
# Usage:
#   bash os/tools/mkimage.sh OUTPUT.img [KERNELX64.EFI DATA_DISK.img]
set -eu

if [ "$#" -lt 1 ] || [ "$#" -gt 3 ] || [ "$#" -eq 2 ]; then
  echo "usage: mkimage.sh OUTPUT.img [KERNELX64.EFI DATA_DISK.img]" >&2
  exit 2
fi

OUT_IMG="$1"
case "$OUT_IMG" in
  /dev/*|/proc/*|/sys/*)
    echo "ERR: refusing to write to device/system path: $OUT_IMG" >&2
    exit 3
    ;;
esac

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"

TMP=""
cleanup() {
  if [ -n "$TMP" ] && [ -d "$TMP" ]; then
    rm -rf "$TMP" 2>/dev/null || true
  fi
}
trap cleanup EXIT

if [ "$#" -eq 3 ]; then
  KERNEL_EFI="$2"
  DATA_DISK="$3"
else
  if [ -n "${SIQ:-}" ]; then
    SIQ_BIN="$SIQ"
  elif [ -x "$REPO_ROOT/bin/siq" ]; then
    SIQ_BIN="$REPO_ROOT/bin/siq"
  elif [ -x "$REPO_ROOT/bin/siq.exe" ]; then
    SIQ_BIN="$REPO_ROOT/bin/siq.exe"
  else
    echo "ERR: siq compiler not found (set SIQ=/path/to/siq)" >&2
    exit 10
  fi

  to_compiler_path() {
    case "$SIQ_BIN" in
      *.exe) wslpath -w "$1" ;;
      *) printf '%s' "$1" ;;
    esac
  }

  TMP="$(mktemp -d)"
  for prog in init shell ping dns tcp_cli sec_bad hello_user; do
    "$SIQ_BIN" build "$(to_compiler_path "$REPO_ROOT/os/user/${prog}.sq")" \
      --target x86_64-none --base 0x8000400000 \
      -o "$(to_compiler_path "$TMP/${prog}.elf")"
  done
  for tool in cat ls echo wc grep; do
    "$SIQ_BIN" build "$(to_compiler_path "$REPO_ROOT/os/user/coreutils/src/${tool}.sq")" \
      --target x86_64-none --base 0x8000400000 \
      -o "$(to_compiler_path "$TMP/${tool}.elf")"
  done
  KERNEL_EFI="$TMP/KERNELX64.EFI"
  "$SIQ_BIN" build "$(to_compiler_path "$REPO_ROOT/os/kernel")" \
    --target uefi-x86_64 \
    -o "$(to_compiler_path "$KERNEL_EFI")"

  DATA_DISK="$TMP/disk.img"
  bash "$REPO_ROOT/os/tools/mkdisk.sh" "$DATA_DISK" \
    "init=$TMP/init.elf" "shell=$TMP/shell.elf" \
    "ls=$TMP/ls.elf" "cat=$TMP/cat.elf" "echo=$TMP/echo.elf" "wc=$TMP/wc.elf" "grep=$TMP/grep.elf" \
    "ping=$TMP/ping.elf" "dns=$TMP/dns.elf" "tcp=$TMP/tcp_cli.elf" \
    "sec_bad=$TMP/sec_bad.elf" "hello=$TMP/hello_user.elf"
fi

[ -f "$KERNEL_EFI" ] || { echo "ERR: missing kernel EFI: $KERNEL_EFI" >&2; exit 2; }
[ -f "$DATA_DISK" ] || { echo "ERR: missing data disk: $DATA_DISK" >&2; exit 2; }

python3 - "$OUT_IMG" "$KERNEL_EFI" "$DATA_DISK" <<'PYEOF'
import os, struct, sys, uuid, zlib

out_path, efi_path, data_path = sys.argv[1], sys.argv[2], sys.argv[3]

SECTOR = 512
TOTAL_SECTORS = 81920       # 40 MiB
ESP_START = 2048
ESP_SECTORS = 67584         # 33 MiB (FAT32, >65525 clusters at 1 sector/cluster)
ESP_END = ESP_START + ESP_SECTORS - 1
DATA_START = 69632
DATA_SECTORS = 8192         # 4 MiB (cas_fs + SQDIR001 + ELF64s)
DATA_END = DATA_START + DATA_SECTORS - 1

with open(efi_path, "rb") as f:
    efi_bytes = f.read()
with open(data_path, "rb") as f:
    data_bytes = f.read()

if len(data_bytes) > DATA_SECTORS * SECTOR:
    raise SystemExit("ERR: data disk exceeds 4 MiB partition size")

def extract_sqdir_elfs(data: bytes):
    out = []
    dir_off = 32 * SECTOR
    if len(data) < dir_off + SECTOR or data[dir_off:dir_off + 8] != b"SQDIR001":
        return out
    cnt = struct.unpack_from("<I", data, dir_off + 8)[0]
    for i in range(min(cnt, 15)):
        eo = dir_off + 32 + i * 32
        raw_name = data[eo:eo + 16].split(b"\x00", 1)[0].decode("ascii", errors="ignore")
        start_sec, byte_len = struct.unpack_from("<II", data, eo + 16)
        if raw_name and byte_len > 0 and start_sec * SECTOR + byte_len <= len(data):
            out.append((raw_name.upper()[:8], data[start_sec * SECTOR:start_sec * SECTOR + byte_len]))
    return out

def build_fat32_esp(efi: bytes, sqdir_elfs) -> bytearray:
    img = bytearray(ESP_SECTORS * SECTOR)
    reserved = 32
    num_fats = 2
    fat_sz = 520  # covers > 66,560 clusters (4 bytes/entry)
    data_sec0 = reserved + num_fats * fat_sz
    total_clusters = ESP_SECTORS - data_sec0
    assert total_clusters >= 65525, "must be FAT32"

    # Boot Sector (BPB)
    bpb = bytearray(SECTOR)
    bpb[0:3] = b"\xEB\x58\x90"
    bpb[3:11] = b"SIQODOS "
    struct.pack_into("<H", bpb, 11, SECTOR)          # BytsPerSec
    bpb[13] = 1                                      # SecPerClus
    struct.pack_into("<H", bpb, 14, reserved)        # RsvdSecCnt
    bpb[16] = num_fats                               # NumFATs
    struct.pack_into("<H", bpb, 17, 0)               # RootEntCnt (0 for FAT32)
    struct.pack_into("<H", bpb, 19, 0)               # TotSec16
    bpb[21] = 0xF8                                   # Media
    struct.pack_into("<H", bpb, 22, 0)               # FATSz16
    struct.pack_into("<H", bpb, 24, 63)              # SecPerTrk
    struct.pack_into("<H", bpb, 26, 255)             # NumHeads
    struct.pack_into("<I", bpb, 28, ESP_START)       # HiddSec
    struct.pack_into("<I", bpb, 32, ESP_SECTORS)     # TotSec32
    struct.pack_into("<I", bpb, 36, fat_sz)          # FATSz32
    struct.pack_into("<H", bpb, 40, 0)               # ExtFlags
    struct.pack_into("<H", bpb, 42, 0)               # FSVe
    struct.pack_into("<I", bpb, 44, 2)               # RootClus
    struct.pack_into("<H", bpb, 48, 1)               # FSInfo
    struct.pack_into("<H", bpb, 50, 6)               # BkBootSec
    bpb[64] = 0x80                                   # DrvNum
    bpb[66] = 0x29                                   # BootSig
    struct.pack_into("<I", bpb, 67, 0x51C0D009)      # VolID
    bpb[71:82] = b"SIQODOS ESP"
    bpb[82:90] = b"FAT32   "
    bpb[510:512] = b"\x55\xAA"
    img[0:SECTOR] = bpb
    img[6 * SECTOR:7 * SECTOR] = bpb

    # FSInfo sector (sector 1)
    fsi = bytearray(SECTOR)
    struct.pack_into("<I", fsi, 0, 0x41615252)
    struct.pack_into("<I", fsi, 484, 0x61417272)
    struct.pack_into("<I", fsi, 488, 0xFFFFFFFF)
    struct.pack_into("<I", fsi, 492, 0xFFFFFFFF)
    fsi[510:512] = b"\x55\xAA"
    img[SECTOR:2 * SECTOR] = fsi

    # Allocate clusters: 2 = /, 3 = /EFI, 4 = /EFI/BOOT, 5 = /SQDIR001, 6.. = files
    fat = bytearray(fat_sz * SECTOR)
    def set_fat(c: int, v: int):
        struct.pack_into("<I", fat, c * 4, v)
    set_fat(0, 0x0FFFFFF8)
    set_fat(1, 0x0FFFFFFF)
    set_fat(2, 0x0FFFFFFF)  # root dir
    set_fat(3, 0x0FFFFFFF)  # /EFI
    set_fat(4, 0x0FFFFFFF)  # /EFI/BOOT
    set_fat(5, 0x0FFFFFFF)  # /SQDIR001

    next_c = 6
    def alloc_file(payload: bytes) -> int:
        nonlocal next_c
        start = next_c
        nclus = max(1, (len(payload) + SECTOR - 1) // SECTOR)
        for idx in range(nclus):
            c = start + idx
            set_fat(c, 0x0FFFFFFF if idx + 1 == nclus else c + 1)
        off = (data_sec0 + (start - 2)) * SECTOR
        img[off:off + len(payload)] = payload
        next_c += nclus
        return start

    efi_start = alloc_file(efi)

    def clus_off(c: int) -> int:
        return (data_sec0 + (c - 2)) * SECTOR

    def dirent(name11: bytes, attr: int, clus: int, size: int) -> bytes:
        e = bytearray(32)
        e[0:11] = name11
        e[11] = attr
        struct.pack_into("<H", e, 20, (clus >> 16) & 0xFFFF)
        struct.pack_into("<H", e, 26, clus & 0xFFFF)
        struct.pack_into("<I", e, 28, size)
        return bytes(e)

    # Cluster 2: Root directory -> EFI, SQDIR001
    root_dir = dirent(b"EFI        ", 0x10, 3, 0) + dirent(b"SQDIR001   ", 0x10, 5, 0)
    img[clus_off(2):clus_off(2) + len(root_dir)] = root_dir

    # Cluster 3: /EFI -> ., .., BOOT
    efi_dir = (
        dirent(b".          ", 0x10, 3, 0)
        + dirent(b"..         ", 0x10, 0, 0)
        + dirent(b"BOOT       ", 0x10, 4, 0)
    )
    img[clus_off(3):clus_off(3) + len(efi_dir)] = efi_dir

    # Cluster 4: /EFI/BOOT -> ., .., BOOTX64.EFI
    boot_dir = (
        dirent(b".          ", 0x10, 4, 0)
        + dirent(b"..         ", 0x10, 3, 0)
        + dirent(b"BOOTX64 EFI", 0x20, efi_start, len(efi))
    )
    img[clus_off(4):clus_off(4) + len(boot_dir)] = boot_dir

    # Cluster 5: /SQDIR001 -> ., .., <NAME>.ELF
    sq_dir = bytearray(
        dirent(b".          ", 0x10, 5, 0)
        + dirent(b"..         ", 0x10, 0, 0)
    )
    for uname, payload in sqdir_elfs[:14]:
        st = alloc_file(payload)
        n11 = uname.ljust(8, " ").encode("ascii")[:8] + b"ELF"
        sq_dir += dirent(n11, 0x20, st, len(payload))
    img[clus_off(5):clus_off(5) + len(sq_dir)] = sq_dir

    for fi in range(num_fats):
        off = (reserved + fi * fat_sz) * SECTOR
        img[off:off + len(fat)] = fat

    return img

def guid_bytes(s: str) -> bytes:
    return uuid.UUID(s).bytes_le

# Fixed deterministic UUIDs for reproducible builds
DISK_GUID = guid_bytes("510d0500-0000-4000-8000-000000000001")
ESP_TYPE  = guid_bytes("C12A7328-F81F-11D2-BA4B-00A0C93EC93B")
ESP_GUID  = guid_bytes("510d0500-0000-4000-8000-000000000002")
DATA_TYPE = b"SIQODOSCASFSPART"   # the dedicated SiqodOS CASFS type GUID (os/libs/hw_model partition_gate): 16 raw ASCII bytes, never a Linux/Windows type
DATA_GUID = guid_bytes("510d0500-0000-4000-8000-000000000003")

def make_part_entry(type_g: bytes, part_g: bytes, first_lba: int, last_lba: int, name: str) -> bytes:
    e = bytearray(128)
    e[0:16] = type_g
    e[16:32] = part_g
    struct.pack_into("<QQQ", e, 32, first_lba, last_lba, 0)
    name_u16 = name.encode("utf-16le")[:72]
    e[56:56 + len(name_u16)] = name_u16
    return bytes(e)

entries = bytearray(128 * 128)
entries[0:128]   = make_part_entry(ESP_TYPE, ESP_GUID, ESP_START, ESP_END, "SiqodOS ESP")
entries[128:256] = make_part_entry(DATA_TYPE, DATA_GUID, DATA_START, DATA_END, "SiqodOS Data")
entries_crc = zlib.crc32(entries) & 0xFFFFFFFF

def make_gpt_header(my_lba: int, alt_lba: int, entry_lba: int) -> bytes:
    hdr = bytearray(SECTOR)
    struct.pack_into(
        "<8sIIIIQQQQ16sQIII",
        hdr, 0,
        b"EFI PART", 0x00010000, 92, 0, 0,
        my_lba, alt_lba, 2048, TOTAL_SECTORS - 34,
        DISK_GUID, entry_lba, 128, 128, entries_crc,
    )
    hcrc = zlib.crc32(hdr[:92]) & 0xFFFFFFFF
    struct.pack_into("<I", hdr, 16, hcrc)
    return bytes(hdr)

# Protective MBR (LBA 0)
mbr = bytearray(SECTOR)
mbr[446 + 4] = 0xEE
struct.pack_into("<II", mbr, 446 + 8, 1, TOTAL_SECTORS - 1)
mbr[510:512] = b"\x55\xAA"

sqdir_elfs = extract_sqdir_elfs(data_bytes)
esp_img = build_fat32_esp(efi_bytes, sqdir_elfs)

with open(out_path, "wb") as f:
    f.truncate(TOTAL_SECTORS * SECTOR)
    f.seek(0)
    f.write(mbr)
    f.seek(1 * SECTOR)
    f.write(make_gpt_header(1, TOTAL_SECTORS - 1, 2))
    f.seek(2 * SECTOR)
    f.write(entries)
    f.seek(ESP_START * SECTOR)
    f.write(esp_img)
    f.seek(DATA_START * SECTOR)
    f.write(data_bytes)
    f.seek((TOTAL_SECTORS - 33) * SECTOR)
    f.write(entries)
    f.seek((TOTAL_SECTORS - 1) * SECTOR)
    f.write(make_gpt_header(TOTAL_SECTORS - 1, 1, TOTAL_SECTORS - 33))

print(f"wrote GPT disk image: {out_path} ({TOTAL_SECTORS * SECTOR} bytes)")
print(f"  Partition 1 (FAT32 ESP) : LBA {ESP_START}..{ESP_END} (\\EFI\\BOOT\\BOOTX64.EFI = {len(efi_bytes)} bytes)")
print(f"  Partition 2 (Data/ELF)  : LBA {DATA_START}..{DATA_END} (cas_fs + SQDIR001 = {len(data_bytes)} bytes)")
PYEOF

echo ""
echo "Convert to qcow2 / vhdx (not executed automatically):"
echo "  qemu-img convert -f raw -O qcow2 \"$OUT_IMG\" \"${OUT_IMG%.img}.qcow2\""
echo "  qemu-img convert -f raw -O vhdx  \"$OUT_IMG\" \"${OUT_IMG%.img}.vhdx\""
