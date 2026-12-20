#!/usr/bin/env bash
# Build a safe, reproducible FAT32 UEFI ESP FILE image for SiqodOS real-PC bring-up (WSL / Linux).
#
# Layout (36 MiB GPT disk image, single FAT32 ESP partition):
#   - Protective MBR (LBA 0) + Primary/Backup GPT
#   - Partition 1 (LBA 2048..69631, 33 MiB, FAT32 ESP, label "SIQODOS ESP"):
#       \EFI\BOOT\BOOTX64.EFI      (SiqodOS UEFI x86-64 kernel)
#       \SQDIR001\<name>.elf       (Ring 3 ELF64 userland programs)
#
# Safety guarantees:
#   - NEVER writes to physical devices (/dev/*, /proc/*, /sys/*, block/char nodes are rejected).
#   - NEVER places \SQDIR001\XHCI.ON or \SQDIR001\STRICT.ON (nor legacy \SQDIR001\WRITE.OK) in the image
#     (disk writes are governed by PartitionGate; xHCI remains READ-ONLY and network/SMP/sched soft-fail).
#   - Outputs:
#       <OUTPUT.img>               FAT32 ESP image file
#       <OUTPUT.img>.files.txt     Complete ESP file list with byte sizes and SHA-256 digests
#       <OUTPUT.img>.sha256        SHA-256 digest of <OUTPUT.img>
#
# Usage:
#   bash os/tools/make_esp_image.sh [OUTPUT.img] [--stage-dir DIR]
set -euo pipefail

OUT_IMG=""
STAGE_DIR=""

usage() {
  cat >&2 <<'EOF'
Usage: bash os/tools/make_esp_image.sh [OUTPUT.img] [--stage-dir DIR]

Options:
  OUTPUT.img         Output .img file path (default: ./siqodos-esp.img).
                     Must end in .img and must NOT point to a physical device.
  --stage-dir DIR    Optional local directory to also write the plain file tree
                     (EFI/BOOT/BOOTX64.EFI + SQDIR001/*.elf) for manual FAT32 copy.
  -h, --help         Show this help message.
EOF
}

while [ "$#" -gt 0 ]; do
  case "$1" in
    -h|--help)
      usage
      exit 0
      ;;
    --stage-dir)
      if [ "$#" -lt 2 ]; then
        echo "ERR: --stage-dir requires a directory argument" >&2
        exit 2
      fi
      STAGE_DIR="$2"
      shift 2
      ;;
    -*)
      echo "ERR: unknown option: $1" >&2
      usage
      exit 2
      ;;
    *)
      if [ -n "$OUT_IMG" ]; then
        echo "ERR: unexpected extra positional argument: $1" >&2
        usage
        exit 2
      fi
      OUT_IMG="$1"
      shift
      ;;
  esac
done

if [ -z "$OUT_IMG" ]; then
  OUT_IMG="./siqodos-esp.img"
fi

# Strict safety guard: never write to physical devices or special filesystems.
reject_device_path() {
  local p="$1"
  local label="$2"
  case "$p" in
    /dev/*|/proc/*|/sys/*|\\\\.\\*|//./*|\\\\?\\*|//?/*)
      echo "ERR: refusing to write $label to device/system path: $p" >&2
      exit 3
      ;;
  esac
  if [ -b "$p" ] || [ -c "$p" ]; then
    echo "ERR: refusing to write $label to block/character device: $p" >&2
    exit 3
  fi
  if command -v realpath >/dev/null 2>&1; then
    local rp
    rp="$(realpath -m "$p" 2>/dev/null || printf '%s' "$p")"
    case "$rp" in
      /dev/*|/proc/*|/sys/*)
        echo "ERR: refusing to write $label to resolved device/system path: $rp" >&2
        exit 3
        ;;
    esac
  fi
}

reject_device_path "$OUT_IMG" "image"
case "$OUT_IMG" in
  *.img) ;;
  *)
    echo "ERR: OUTPUT.img must end with .img (got: $OUT_IMG)" >&2
    exit 2
    ;;
esac

if [ -n "$STAGE_DIR" ]; then
  reject_device_path "$STAGE_DIR" "stage directory"
fi

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"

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

if ! command -v python3 >/dev/null 2>&1; then
  echo "ERR: python3 is required to pack the FAT32 ESP image" >&2
  exit 10
fi

to_compiler_path() {
  case "$SIQ_BIN" in
    *.exe) wslpath -w "$1" ;;
    *) printf '%s' "$1" ;;
  esac
}

case "$SIQ_BIN" in
  *.exe)
    WIN_TEMP_U=""
    if command -v cmd.exe >/dev/null 2>&1 && command -v wslpath >/dev/null 2>&1; then
      WIN_TEMP_W="$(cmd.exe /c echo %TEMP% 2>/dev/null | tr -d '\r\n' || true)"
      if [ -n "$WIN_TEMP_W" ]; then
        WIN_TEMP_U="$(wslpath -u "$WIN_TEMP_W" 2>/dev/null || true)"
      fi
    fi
    if [ -n "$WIN_TEMP_U" ] && [ -d "$WIN_TEMP_U" ]; then
      TMP="$(mktemp -d -p "$WIN_TEMP_U" siqodos_esp_XXXXXX)"
    else
      TMP="$(mktemp -d)"
    fi
    ;;
  *)
    TMP="$(mktemp -d)"
    ;;
esac
cleanup() {
  if [ -n "$TMP" ] && [ -d "$TMP" ]; then
    rm -rf "$TMP" 2>/dev/null || true
  fi
}
trap cleanup EXIT

BASE=0x8000400000
ELF_DIR="$TMP/elfs"
mkdir -p "$ELF_DIR"

echo "[1/3] Building SiqodOS UEFI A/B boot stub, kernel slots, and Ring 3 ELF64 programs..."
"$SIQ_BIN" build "$(to_compiler_path "$REPO_ROOT/os/boot_stub")" \
  --target uefi-x86_64 \
  -o "$(to_compiler_path "$TMP/BOOTX64.EFI")"

"$SIQ_BIN" build "$(to_compiler_path "$REPO_ROOT/os/kernel")" \
  --target uefi-x86_64 \
  -o "$(to_compiler_path "$TMP/SLOT_A.EFI")"

# Both the A/B boot stub (BOOTX64.EFI) and the kernel slot image (SLOT_A.EFI) are checked by the PE/UEFI compliance checker (os/tools/pe_check.sq) before packing.
# Default: a violation is printed as PE_CHECK_WARN and the build goes on (a compiler older than the producer fix still builds images);
# SIQ_PE_CHECK=strict makes it fatal (exit 12); SIQ_SKIP_PE_CHECK=1 skips the check.
if [ "${SIQ_SKIP_PE_CHECK:-0}" != "1" ]; then
  for efi_label in BOOTX64.EFI SLOT_A.EFI; do
    if PE_OUT="$("$SIQ_BIN" run "$(to_compiler_path "$REPO_ROOT/os/tools/pe_check.sq")" -- "$(to_compiler_path "$TMP/$efi_label")" 2>&1)"; then
      printf '      pe_check (%s): %s\n' "$efi_label" "$(printf '%s\n' "$PE_OUT" | grep '^result' | sed 's/^result [^:]*: //')"
    else
      printf '%s\n' "$PE_OUT" | grep -E '^  FAIL|^result|error' | sed "s/^/PE_CHECK_WARN ($efi_label) /" >&2
      if [ "${SIQ_PE_CHECK:-}" = "strict" ]; then
        echo "ERR: $efi_label violates the PE/UEFI compliance rules (SIQ_PE_CHECK=strict)" >&2
        exit 12
      fi
      echo "PE_CHECK_WARN: $efi_label violates the PE/UEFI compliance rules; continuing (SIQ_PE_CHECK=strict makes this fatal)" >&2
    fi
  done
fi

# Ring 3 userland programs matching preload_esp_elfs() in os/kernel/src/main.sq
"$SIQ_BIN" build "$(to_compiler_path "$REPO_ROOT/os/user/init_sup")" \
  --target x86_64-none --base "$BASE" \
  -o "$(to_compiler_path "$ELF_DIR/init.elf")"

for prog in shell ping dns sec_bad sec_nocap sec_ro ui_demo display_srv win_client; do
  "$SIQ_BIN" build "$(to_compiler_path "$REPO_ROOT/os/user/${prog}.sq")" \
    --target x86_64-none --base "$BASE" \
    -o "$(to_compiler_path "$ELF_DIR/${prog}.elf")"
done

"$SIQ_BIN" build "$(to_compiler_path "$REPO_ROOT/os/user/tcp_cli.sq")" \
  --target x86_64-none --base "$BASE" \
  -o "$(to_compiler_path "$ELF_DIR/tcp.elf")"

"$SIQ_BIN" build "$(to_compiler_path "$REPO_ROOT/os/user/hello_user.sq")" \
  --target x86_64-none --base "$BASE" \
  -o "$(to_compiler_path "$ELF_DIR/hello.elf")"

"$SIQ_BIN" build "$(to_compiler_path "$REPO_ROOT/os/user/ui_desk.sq")" \
  --target x86_64-none --base "$BASE" \
  -o "$(to_compiler_path "$ELF_DIR/desktop_srv.elf")"

"$SIQ_BIN" build "$(to_compiler_path "$REPO_ROOT/os/user/ui_notepad")" \
  --target x86_64-none --base "$BASE" \
  -o "$(to_compiler_path "$ELF_DIR/desktop_cli.elf")"

# I3: the recovery shell (ESP slot 37), started by the kernel in recovery mode
"$SIQ_BIN" build "$(to_compiler_path "$REPO_ROOT/os/user/recovery_shell.sq")" \
  --target x86_64-none --base "$BASE" \
  -o "$(to_compiler_path "$ELF_DIR/recovery.elf")"

for tool in ls cat echo wc grep; do
  "$SIQ_BIN" build "$(to_compiler_path "$REPO_ROOT/os/user/coreutils/src/${tool}.sq")" \
    --target x86_64-none --base "$BASE" \
    -o "$(to_compiler_path "$ELF_DIR/${tool}.elf")"
done

OUT_DIR="$(dirname "$OUT_IMG")"
mkdir -p "$OUT_DIR"

FILES_LIST="${OUT_IMG}.files.txt"
SHA_FILE="${OUT_IMG}.sha256"

echo "[2/3] Packing deterministic FAT32 ESP file image: $OUT_IMG ..."
python3 - "$OUT_IMG" "$TMP/BOOTX64.EFI" "$TMP/SLOT_A.EFI" "$TMP/BOOTSTATE" "$ELF_DIR" "$FILES_LIST" "$SHA_FILE" <<'PYEOF'
import hashlib
import os
import struct
import sys
import uuid
import zlib

out_path, efi_path, slot_a_path, bootstate_path, elf_dir, files_list_path, sha_file_path = sys.argv[1:8]

ELF_ORDER = [
    "init.elf",
    "shell.elf",
    "ls.elf",
    "cat.elf",
    "echo.elf",
    "wc.elf",
    "grep.elf",
    "ping.elf",
    "dns.elf",
    "tcp.elf",
    "sec_bad.elf",
    "hello.elf",
    "sec_nocap.elf",
    "sec_ro.elf",
    "ui_demo.elf",
    "display_srv.elf",
    "win_client.elf",
    "desktop_srv.elf",
    "desktop_cli.elf",
    "recovery.elf",
]

FORBIDDEN_FLAGS = {"WRITE.OK", "XHCI.ON", "STRICT.ON"}

with open(efi_path, "rb") as f:
    efi_bytes = f.read()

with open(slot_a_path, "rb") as f:
    slot_a_bytes = f.read()
slot_b_bytes = slot_a_bytes
# I3: the recovery image is the kernel image again; the A/B stub starts it with the load option RECOVERY when both slots are bad
recovery_bytes = slot_a_bytes

# Deterministic 256-byte dual-copy BOOTSTATE matching os/libs/boot_slot/src/lib.sq (v2, 128 bytes/copy)
def build_default_bootstate() -> bytes:
    rec = bytearray(128)
    struct.pack_into(
        "<QIIQQIIIIIIIIIIQQQ",
        rec,
        0,
        0x545342514F444953,  # RECORD_MAGIC
        2,                   # FORMAT_VERSION
        0,                   # flags
        1,                   # seq
        1,                   # min_seq
        0,                   # active_slot = SLOT_A
        3,                   # slot_a_tries (+03)
        0,                   # slot_a_failed (-00)
        0,                   # slot_a_good
        3,                   # slot_b_tries (+03)
        0,                   # slot_b_failed (-00)
        0,                   # slot_b_good
        2,                   # last_booted = SLOT_NONE
        0,                   # fallback_count
        0,                   # reserved0
        1,                   # slot_a_version
        1,                   # slot_b_version
        1,                   # min_version (reserved for future TPM NV counter)
    )
    crc = zlib.crc32(rec[:124]) & 0xFFFFFFFF
    struct.pack_into("<I", rec, 124, crc)
    return bytes(rec) + bytes(rec)

bootstate_bytes = build_default_bootstate()
with open(bootstate_path, "wb") as f:
    f.write(bootstate_bytes)

elf_entries = []
for fname in ELF_ORDER:
    if fname.upper() in FORBIDDEN_FLAGS:
        raise SystemExit(f"ERR: forbidden opt-in flag in ESP list: {fname}")
    fpath = os.path.join(elf_dir, fname)
    with open(fpath, "rb") as f:
        data = f.read()
    elf_entries.append((fname, data))

SECTOR = 512
TOTAL_SECTORS = 73728   # 36 MiB GPT disk (ESP only, no data partition)
ESP_START = 2048
ESP_SECTORS = 67584     # 33 MiB FAT32 (>65525 clusters at 1 sector/cluster)
ESP_END = ESP_START + ESP_SECTORS - 1


def is_83_name(name: str) -> bool:
    if "." in name:
        parts = name.split(".")
        if len(parts) != 2:
            return False
        base, ext = parts
    else:
        base, ext = name, ""
    if not (1 <= len(base) <= 8) or len(ext) > 3:
        return False
    allowed = set("ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789_$~!#%&-{}()@'^`")
    return all(c in allowed for c in base.upper()) and all(c in allowed for c in ext.upper())


def make_short_name(name: str, used_shorts: set) -> bytes:
    if is_83_name(name):
        if "." in name:
            base, ext = name.upper().split(".", 1)
        else:
            base, ext = name.upper(), ""
        cand = base.ljust(8, " ").encode("ascii") + ext.ljust(3, " ").encode("ascii")
        if cand not in used_shorts:
            used_shorts.add(cand)
            return cand
    if "." in name:
        base, ext = name.upper().rsplit(".", 1)
    else:
        base, ext = name.upper(), ""
    clean_base = "".join(c for c in base if c.isalnum() or c == "_")
    clean_ext = "".join(c for c in ext if c.isalnum())[:3]
    for n in range(1, 100):
        suffix = f"~{n}"
        b8 = (clean_base[: 8 - len(suffix)] + suffix).ljust(8, " ")
        e3 = clean_ext.ljust(3, " ")
        cand = (b8 + e3).encode("ascii")
        if cand not in used_shorts:
            used_shorts.add(cand)
            return cand
    raise RuntimeError(f"cannot generate 8.3 short name for {name}")


def lfn_checksum(short11: bytes) -> int:
    chk = 0
    for b in short11:
        chk = (((chk & 1) << 7) + (chk >> 1) + b) & 0xFF
    return chk


def make_lfn_entries(long_name: str, short11: bytes) -> bytes:
    chk = lfn_checksum(short11)
    units = [ord(ch) for ch in long_name]
    if len(units) % 13 != 0:
        units.append(0x0000)
        while len(units) % 13 != 0:
            units.append(0xFFFF)
    chunks = [units[i : i + 13] for i in range(0, len(units), 13)]
    out = bytearray()
    total = len(chunks)
    for idx in range(total - 1, -1, -1):
        seq = (idx + 1) | (0x40 if idx == total - 1 else 0)
        ch = chunks[idx]
        e = bytearray(32)
        e[0] = seq
        struct.pack_into("<5H", e, 1, *ch[0:5])
        e[11] = 0x0F
        e[12] = 0x00
        e[13] = chk
        struct.pack_into("<6H", e, 14, *ch[5:11])
        struct.pack_into("<H", e, 26, 0)
        struct.pack_into("<2H", e, 28, *ch[11:13])
        out += e
    return bytes(out)


def dirent(name11: bytes, attr: int, clus: int, size: int) -> bytes:
    e = bytearray(32)
    e[0:11] = name11
    e[11] = attr
    struct.pack_into("<H", e, 20, (clus >> 16) & 0xFFFF)
    struct.pack_into("<H", e, 26, clus & 0xFFFF)
    struct.pack_into("<I", e, 28, size)
    return bytes(e)


def build_fat32_esp(efi: bytes, slot_a: bytes, slot_b: bytes, bootstate: bytes, recovery: bytes, elfs) -> bytearray:
    img = bytearray(ESP_SECTORS * SECTOR)
    reserved = 32
    num_fats = 2
    fat_sz = 520  # covers > 66,560 clusters (4 bytes/entry)
    data_sec0 = reserved + num_fats * fat_sz
    total_clusters = ESP_SECTORS - data_sec0
    assert total_clusters >= 65525, "must be FAT32"

    bpb = bytearray(SECTOR)
    bpb[0:3] = b"\xEB\x58\x90"
    bpb[3:11] = b"SIQODOS "
    struct.pack_into("<H", bpb, 11, SECTOR)      # BytsPerSec
    bpb[13] = 1                                  # SecPerClus
    struct.pack_into("<H", bpb, 14, reserved)    # RsvdSecCnt
    bpb[16] = num_fats                           # NumFATs
    struct.pack_into("<H", bpb, 17, 0)           # RootEntCnt
    struct.pack_into("<H", bpb, 19, 0)           # TotSec16
    bpb[21] = 0xF8                               # Media
    struct.pack_into("<H", bpb, 22, 0)           # FATSz16
    struct.pack_into("<H", bpb, 24, 63)          # SecPerTrk
    struct.pack_into("<H", bpb, 26, 255)         # NumHeads
    struct.pack_into("<I", bpb, 28, ESP_START)   # HiddSec
    struct.pack_into("<I", bpb, 32, ESP_SECTORS) # TotSec32
    struct.pack_into("<I", bpb, 36, fat_sz)      # FATSz32
    struct.pack_into("<H", bpb, 40, 0)           # ExtFlags
    struct.pack_into("<H", bpb, 42, 0)           # FSVer
    struct.pack_into("<I", bpb, 44, 2)           # RootClus
    struct.pack_into("<H", bpb, 48, 1)           # FSInfo
    struct.pack_into("<H", bpb, 50, 6)           # BkBootSec
    bpb[64] = 0x80                               # DrvNum
    bpb[66] = 0x29                               # BootSig
    struct.pack_into("<I", bpb, 67, 0x51C0D013)  # VolID
    bpb[71:82] = b"SIQODOS ESP"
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
    set_fat(5, 0x0FFFFFFF)  # /EFI/Siqod

    # Pre-compute /SQDIR001 directory entries so we know how many clusters it needs.
    used_shorts = set()
    sq_plan = []
    sq_dir_bytes_len = 64  # "." and ".."
    for fname, payload in elfs:
        short11 = make_short_name(fname, used_shorts)
        lfn = b"" if is_83_name(fname) else make_lfn_entries(fname, short11)
        sq_plan.append((fname, payload, short11, lfn))
        sq_dir_bytes_len += len(lfn) + 32

    sq_dir_clus_count = max(1, (sq_dir_bytes_len + SECTOR - 1) // SECTOR)
    for i in range(sq_dir_clus_count):
        c = 6 + i
        set_fat(c, 0x0FFFFFFF if i + 1 == sq_dir_clus_count else c + 1)

    next_c = 6 + sq_dir_clus_count

    def alloc_blob(payload: bytes) -> int:
        nonlocal next_c
        start = next_c
        nclus = max(1, (len(payload) + SECTOR - 1) // SECTOR)
        if start + nclus >= total_clusters + 2:
            raise SystemExit("ERR: FAT32 ESP image out of space")
        for idx in range(nclus):
            c = start + idx
            set_fat(c, 0x0FFFFFFF if idx + 1 == nclus else c + 1)
        off = clus_off(start)
        img[off : off + len(payload)] = payload
        next_c += nclus
        return start

    efi_start = alloc_blob(efi)
    slot_a_start = alloc_blob(slot_a)
    slot_b_start = alloc_blob(slot_b)
    bootstate_start = alloc_blob(bootstate)
    recovery_start = alloc_blob(recovery)

    # Cluster 2: Root directory -> EFI, SQDIR001
    root_dir = dirent(b"EFI        ", 0x10, 3, 0) + dirent(b"SQDIR001   ", 0x10, 6, 0)
    img[clus_off(2) : clus_off(2) + len(root_dir)] = root_dir

    # Cluster 3: /EFI -> ., .., BOOT, Siqod
    efi_dir = (
        dirent(b".          ", 0x10, 3, 0)
        + dirent(b"..         ", 0x10, 0, 0)
        + dirent(b"BOOT       ", 0x10, 4, 0)
        + dirent(b"SIQOD      ", 0x10, 5, 0)
    )
    img[clus_off(3) : clus_off(3) + len(efi_dir)] = efi_dir

    # Cluster 4: /EFI/BOOT -> ., .., BOOTX64.EFI
    boot_dir = (
        dirent(b".          ", 0x10, 4, 0)
        + dirent(b"..         ", 0x10, 3, 0)
        + dirent(b"BOOTX64 EFI", 0x20, efi_start, len(efi))
    )
    img[clus_off(4) : clus_off(4) + len(boot_dir)] = boot_dir

    # Cluster 5: /EFI/Siqod -> ., .., SLOT_A.EFI, SLOT_B.EFI, BOOTSTATE, RECOVERY.EFI
    siqod_used = set()
    siqod_dir = bytearray(
        dirent(b".          ", 0x10, 5, 0)
        + dirent(b"..         ", 0x10, 3, 0)
    )
    for sname, sstart, sbytes in [
        ("SLOT_A.EFI", slot_a_start, slot_a),
        ("SLOT_B.EFI", slot_b_start, slot_b),
        ("BOOTSTATE", bootstate_start, bootstate),
        ("RECOVERY.EFI", recovery_start, recovery),
    ]:
        short11 = make_short_name(sname, siqod_used)
        if not is_83_name(sname):
            siqod_dir += make_lfn_entries(sname, short11)
        siqod_dir += dirent(short11, 0x20, sstart, len(sbytes))
    img[clus_off(5) : clus_off(5) + len(siqod_dir)] = siqod_dir

    # Clusters 6..(6+sq_dir_clus_count-1): /SQDIR001
    sq_dir = bytearray(
        dirent(b".          ", 0x10, 6, 0)
        + dirent(b"..         ", 0x10, 0, 0)
    )
    for fname, payload, short11, lfn in sq_plan:
        st = alloc_blob(payload)
        sq_dir += lfn
        sq_dir += dirent(short11, 0x20, st, len(payload))
    img[clus_off(6) : clus_off(6) + len(sq_dir)] = sq_dir

    for fi in range(num_fats):
        off = (reserved + fi * fat_sz) * SECTOR
        img[off : off + len(fat)] = fat

    return img


def guid_bytes(s: str) -> bytes:
    return uuid.UUID(s).bytes_le


DISK_GUID = guid_bytes("510d0513-0000-4000-8000-000000000001")
ESP_TYPE = guid_bytes("C12A7328-F81F-11D2-BA4B-00A0C93EC93B")
ESP_GUID = guid_bytes("510d0513-0000-4000-8000-000000000002")


def make_part_entry(type_g: bytes, part_g: bytes, first_lba: int, last_lba: int, name: str) -> bytes:
    e = bytearray(128)
    e[0:16] = type_g
    e[16:32] = part_g
    struct.pack_into("<QQQ", e, 32, first_lba, last_lba, 0)
    name_u16 = name.encode("utf-16le")[:72]
    e[56 : 56 + len(name_u16)] = name_u16
    return bytes(e)


entries = bytearray(128 * 128)
entries[0:128] = make_part_entry(ESP_TYPE, ESP_GUID, ESP_START, ESP_END, "SiqodOS ESP")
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

esp_img = build_fat32_esp(efi_bytes, slot_a_bytes, slot_b_bytes, bootstate_bytes, recovery_bytes, elf_entries)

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
    f.seek((TOTAL_SECTORS - 33) * SECTOR)
    f.write(entries)
    f.seek((TOTAL_SECTORS - 1) * SECTOR)
    f.write(make_gpt_header(TOTAL_SECTORS - 1, 1, TOTAL_SECTORS - 33))

h_img = hashlib.sha256()
with open(out_path, "rb") as f:
    for chunk in iter(lambda: f.read(1024 * 1024), b""):
        h_img.update(chunk)
img_sha = h_img.hexdigest()
img_size = os.path.getsize(out_path)

with open(sha_file_path, "w", encoding="utf-8", newline="\n") as f:
    f.write(f"{img_sha}  {os.path.basename(out_path)}\n")

manifest_lines = [
    f"# SiqodOS FAT32 ESP image manifest",
    f"# Image: {os.path.basename(out_path)} ({img_size} bytes)",
    f"# Image SHA-256: {img_sha}",
    f"# Safety: READ-ONLY default (PartitionGate; no XHCI.ON, no STRICT.ON, no legacy WRITE.OK)",
    f"# Columns: <sha256>  <bytes>  <esp_path>",
]
all_items = [
    ("\\EFI\\BOOT\\BOOTX64.EFI", efi_bytes),
    ("\\EFI\\Siqod\\SLOT_A.EFI", slot_a_bytes),
    ("\\EFI\\Siqod\\SLOT_B.EFI", slot_b_bytes),
    ("\\EFI\\Siqod\\BOOTSTATE", bootstate_bytes),
    ("\\EFI\\Siqod\\RECOVERY.EFI", recovery_bytes),
] + [
    (f"\\SQDIR001\\{fname}", data) for fname, data in elf_entries
]
for esp_rel, data in all_items:
    digest = hashlib.sha256(data).hexdigest()
    manifest_lines.append(f"{digest}  {len(data):>8d}  {esp_rel}")

with open(files_list_path, "w", encoding="utf-8", newline="\n") as f:
    f.write("\n".join(manifest_lines) + "\n")

print(f"Wrote FAT32 ESP image: {out_path} ({img_size} bytes)")
print(f"Image SHA-256        : {img_sha}")
print(f"SHA-256 file         : {sha_file_path}")
print(f"File manifest        : {files_list_path}")
print("")
print("ESP Contents:")
for line in manifest_lines[4:]:
    print("  " + line)
PYEOF

if [ -n "$STAGE_DIR" ]; then
  echo ""
  echo "[3/3] Staging plain ESP file tree to: $STAGE_DIR ..."
  mkdir -p "$STAGE_DIR/EFI/BOOT" "$STAGE_DIR/EFI/Siqod" "$STAGE_DIR/SQDIR001"
  cp "$TMP/BOOTX64.EFI" "$STAGE_DIR/EFI/BOOT/BOOTX64.EFI"
  cp "$TMP/SLOT_A.EFI" "$STAGE_DIR/EFI/Siqod/SLOT_A.EFI"
  cp "$TMP/SLOT_A.EFI" "$STAGE_DIR/EFI/Siqod/SLOT_B.EFI"
  cp "$TMP/BOOTSTATE" "$STAGE_DIR/EFI/Siqod/BOOTSTATE"
  cp "$TMP/SLOT_A.EFI" "$STAGE_DIR/EFI/Siqod/RECOVERY.EFI"
  cp "$ELF_DIR/"*.elf "$STAGE_DIR/SQDIR001/"
  echo "Staged files ready for manual copy to a FAT32-formatted USB drive:"
  echo "  $STAGE_DIR/EFI/BOOT/BOOTX64.EFI"
  echo "  $STAGE_DIR/EFI/Siqod/{SLOT_A.EFI,SLOT_B.EFI,BOOTSTATE,RECOVERY.EFI}"
  echo "  $STAGE_DIR/SQDIR001/*.elf (20 files; no XHCI.ON / STRICT.ON / legacy WRITE.OK)"
else
  echo ""
  echo "[3/3] Done. To also export a plain folder for USB file-copy, re-run with --stage-dir <dir>."
fi
