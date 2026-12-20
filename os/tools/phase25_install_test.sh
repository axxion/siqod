#!/usr/bin/env bash
# Phase 25: Non-destructive installer end-to-end verification under WSL + QEMU/OVMF (R67 step 7).
#
# Scenarios tested:
#   0. Raw device path refusal (/dev/sda, \\.\PhysicalDrive0) -> exit 3
#   1. Empty 512B disk (refused without --allow-empty-disk, succeeds with it, boots directly in QEMU)
#   2. Windows-like disk (ESP+MSR+NTFS+free: foreign bytes/ESP files SHA-256 identical, boots in QEMU)
#   3. Linux-like disk (ESP+ext4+swap+free: foreign bytes/ESP files SHA-256 identical, boots in QEMU)
#   4. Corrupt GPT (refused, 0 bytes modified)
#   5. Full disk (refused, 0 bytes modified)
#   6. Two-ESP disk (refused without --esp-part, succeeds with --esp-part 1, ESP2 SHA-256 identical, boots in QEMU)
#   7. 4Kn (4096-byte sector) disk (auto-detected 4096B, foreign SHA-256 identical, boots in QEMU as 4Kn scsi-hd)
#
# Usage:
#   SIQ=/path/to/siq[.exe] bash os/tools/phase25_install_test.sh
set -u

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"

if [ "${SIQ_SKIP_ROOT_CHECK:-0}" != "1" ] && [ ! -d /root/.siq ]; then
  echo "ERR: /root/.siq directory missing (set SIQ_SKIP_ROOT_CHECK=1 to override)" >&2
  exit 10
fi

QEMU_BIN="${QEMU_BIN:-/usr/bin/qemu-system-x86_64}"
OVMF_CODE="${OVMF_CODE:-/usr/share/OVMF/OVMF_CODE_4M.fd}"
OVMF_VARS="${OVMF_VARS:-/usr/share/OVMF/OVMF_VARS_4M.fd}"
LOCK_FILE="${SIQ_QEMU_LOCK:-/root/linux-slot.lock}"
LOCK_WAIT="${SIQ_QEMU_LOCK_WAIT:-900}"
QEMU_TIMEOUT="${SIQ_QEMU_TIMEOUT:-90}"

for req in "$QEMU_BIN" "$OVMF_CODE" "$OVMF_VARS"; do
  if [ ! -e "$req" ]; then
    echo "ERR: missing prerequisite $req" >&2
    exit 10
  fi
done
command -v python3 >/dev/null 2>&1 || { echo "ERR: python3 is required" >&2; exit 10; }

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

# QEMU workspace ALWAYS under native WSL /tmp; image workspace under Windows %TEMP% when SIQ_BIN is *.exe
QEMU_TMP="$(mktemp -d /tmp/siq_p25_qemu_XXXXXX)"
IMG_BASE="/tmp"
case "$SIQ_BIN" in
  *.exe)
    if command -v cmd.exe >/dev/null 2>&1 && command -v wslpath >/dev/null 2>&1; then
      WIN_TEMP_W="$(cmd.exe /c echo %TEMP% 2>/dev/null | tr -d '\r\n' || true)"
      if [ -n "$WIN_TEMP_W" ]; then
        WIN_TEMP_U="$(wslpath -u "$WIN_TEMP_W" 2>/dev/null || true)"
        [ -n "$WIN_TEMP_U" ] && [ -d "$WIN_TEMP_U" ] && IMG_BASE="$WIN_TEMP_U"
      fi
    fi
    ;;
esac
IMG_TMP="$(mktemp -d -p "$IMG_BASE" siq_p25_img_XXXXXX)"

cleanup() {
  if [ -n "$QEMU_TMP" ] && [ -d "$QEMU_TMP" ]; then
    rm -rf "$QEMU_TMP" 2>/dev/null || true
  fi
  if [ -n "$IMG_TMP" ] && [ -d "$IMG_TMP" ]; then
    rm -rf "$IMG_TMP" 2>/dev/null || true
  fi
}
trap cleanup EXIT

INSTALLER_SQ="$(to_compiler_path "$REPO_ROOT/os/tools/install.sq")"
ELF_DIR="$IMG_TMP/elfs"
mkdir -p "$ELF_DIR" "$QEMU_TMP/logs"

echo "[1/5] Running host unit + 2,000-case fuzz tests on os/tools/install.sq..."
UT_OUT="$("$SIQ_BIN" test "$INSTALLER_SQ" 2>&1)" || {
  printf '%s\n' "$UT_OUT" | tail -25 >&2
  echo "FAIL: install.sq unit/fuzz tests failed" >&2
  exit 11
}
printf '%s\n' "$UT_OUT" | tail -1
printf '%s\n' "$UT_OUT" | grep -q ' 0 failed' || {
  echo "FAIL: install.sq tests reported failures" >&2
  exit 11
}

echo "[2/5] Building SiqodOS UEFI kernel and Ring 3 ELFs..."
KERNEL_EFI="$IMG_TMP/BOOTX64.EFI"
"$SIQ_BIN" build "$(to_compiler_path "$REPO_ROOT/os/kernel")" \
  --target uefi-x86_64 \
  -o "$(to_compiler_path "$KERNEL_EFI")" >/dev/null || { echo "FAIL: kernel build" >&2; exit 12; }
# I1: the A/B launcher stub: every scenario installs the A/B layout with it (the installer refuses to install without `--stub` or `--single-image`)
STUB_EFI="$IMG_TMP/STUB.EFI"
"$SIQ_BIN" build "$(to_compiler_path "$REPO_ROOT/os/boot_stub")" \
  --target uefi-x86_64 \
  -o "$(to_compiler_path "$STUB_EFI")" >/dev/null || { echo "FAIL: boot stub build" >&2; exit 12; }

BASE=0x8000400000
"$SIQ_BIN" build "$(to_compiler_path "$REPO_ROOT/os/user/init_sup")" \
  --target x86_64-none --base "$BASE" \
  -o "$(to_compiler_path "$ELF_DIR/init.elf")" >/dev/null || { echo "FAIL: init build" >&2; exit 12; }

for prog in shell sec_bad sec_nocap sec_ro win_client; do
  "$SIQ_BIN" build "$(to_compiler_path "$REPO_ROOT/os/user/${prog}.sq")" \
    --target x86_64-none --base "$BASE" \
    -o "$(to_compiler_path "$ELF_DIR/${prog}.elf")" >/dev/null || { echo "FAIL: ${prog} build" >&2; exit 12; }
done
"$SIQ_BIN" build "$(to_compiler_path "$REPO_ROOT/os/user/hello_user.sq")" \
  --target x86_64-none --base "$BASE" \
  -o "$(to_compiler_path "$ELF_DIR/hello.elf")" >/dev/null || { echo "FAIL: hello build" >&2; exit 12; }
"$SIQ_BIN" build "$(to_compiler_path "$REPO_ROOT/os/user/ui_desk.sq")" \
  --target x86_64-none --base "$BASE" \
  -o "$(to_compiler_path "$ELF_DIR/desktop_srv.elf")" >/dev/null || { echo "FAIL: desktop_srv build" >&2; exit 12; }
"$SIQ_BIN" build "$(to_compiler_path "$REPO_ROOT/os/user/ui_notepad")" \
  --target x86_64-none --base "$BASE" \
  -o "$(to_compiler_path "$ELF_DIR/desktop_cli.elf")" >/dev/null || { echo "FAIL: desktop_cli build" >&2; exit 12; }

# Build read-only VirtIO SQDIR001 ELF disk (used when booting existing-ESP dual-boot images
# where the installer strictly wrote ONLY under \EFI\Siqod\ and did not touch root \SQDIR001\)
VIRTIO_ELF_DISK="$QEMU_TMP/virtio_elfs.img"
bash "$REPO_ROOT/os/tools/mkdisk.sh" "$VIRTIO_ELF_DISK" \
  "init=$ELF_DIR/init.elf" "shell=$ELF_DIR/shell.elf" \
  "sec_bad=$ELF_DIR/sec_bad.elf" "hello=$ELF_DIR/hello.elf" \
  "sec_nocap=$ELF_DIR/sec_nocap.elf" "sec_ro=$ELF_DIR/sec_ro.elf" \
  "win_client=$ELF_DIR/win_client.elf" \
  "desktop_srv=$ELF_DIR/desktop_srv.elf" "desktop_cli=$ELF_DIR/desktop_cli.elf" >/dev/null || {
  echo "FAIL: mkdisk.sh failed" >&2
  exit 12
}

# Build tiny read-only MBR+FAT16 helper drive containing ONLY \startup.nsh to launch
# \EFI\Siqod\BOOTX64.EFI from the installed existing-ESP disk under OVMF UEFI Shell.
BOOT_HELPER_IMG="$QEMU_TMP/boot_helper.img"
python3 - "$BOOT_HELPER_IMG" <<'PYEOF'
import struct, sys
out = sys.argv[1]
S = 512
PART_START = 63
PART_SECS = 16384  # 8 MiB FAT16 (>4085 clusters)
TOTAL = PART_START + PART_SECS
img = bytearray(TOTAL * S)
# MBR with 1 FAT16 partition (type 0x06)
mbr = bytearray(S)
mbr[446 + 4] = 0x06
struct.pack_into("<II", mbr, 446 + 8, PART_START, PART_SECS)
mbr[510:512] = b"\x55\xAA"
img[0:S] = mbr

p_off = PART_START * S
rsvd = 1
nfats = 2
fat_sz = 64
root_ent = 512
root_secs = (root_ent * 32) // S
bpb = bytearray(S)
bpb[0:3] = b"\xEB\x3C\x90"
bpb[3:11] = b"MSDOS5.0"
struct.pack_into("<H", bpb, 11, S)
bpb[13] = 2  # 2 sectors/cluster -> ~8100 clusters (valid FAT16)
struct.pack_into("<H", bpb, 14, rsvd)
bpb[16] = nfats
struct.pack_into("<H", bpb, 17, root_ent)
struct.pack_into("<H", bpb, 19, PART_SECS)
bpb[21] = 0xF8
struct.pack_into("<H", bpb, 22, fat_sz)
struct.pack_into("<H", bpb, 24, 63)
struct.pack_into("<H", bpb, 26, 255)
struct.pack_into("<I", bpb, 28, PART_START)
bpb[38] = 0x29
struct.pack_into("<I", bpb, 39, 0x12345678)
bpb[43:54] = b"SIQHELPER  "
bpb[54:62] = b"FAT16   "
bpb[510:512] = b"\x55\xAA"
img[p_off:p_off + S] = bpb

fat = bytearray(fat_sz * S)
struct.pack_into("<HHH", fat, 0, 0xFFF8, 0xFFFF, 0xFFFF)
for fi in range(nfats):
    fo = p_off + (rsvd + fi * fat_sz) * S
    img[fo:fo + len(fat)] = fat

root_off = p_off + (rsvd + nfats * fat_sz) * S
data_off = root_off + root_secs * S
script = (
    "@echo -off\r\n"
    "for %i in 0 1 2 3 4 5\r\n"
    "  if exist fs%i:\\EFI\\Siqod\\BOOTX64.EFI then\r\n"
    "    echo LAUNCHING fs%i:\\EFI\\Siqod\\BOOTX64.EFI\r\n"
    "    fs%i:\\EFI\\Siqod\\BOOTX64.EFI\r\n"
    "  endif\r\n"
    "endfor\r\n"
).encode("ascii")
de = bytearray(32)
de[0:11] = b"STARTUP NSH"
de[11] = 0x20
struct.pack_into("<H", de, 26, 2)
struct.pack_into("<I", de, 28, len(script))
img[root_off:root_off + 32] = de
img[data_off:data_off + len(script)] = script
with open(out, "wb") as f:
    f.write(img)
PYEOF

echo "[3/5] Generating synthetic test disk images (empty, Windows-like, Linux-like, corrupt, full, two-ESP, 4Kn)..."
python3 - "$IMG_TMP" <<'PYEOF'
import hashlib, os, struct, sys, uuid, zlib

out_dir = sys.argv[1]

ESP_GUID = uuid.UUID("C12A7328-F81F-11D2-BA4B-00A0C93EC93B").bytes_le
MSR_GUID = uuid.UUID("E3C9E316-0B5C-4DB8-817D-F92DF00215AE").bytes_le
MS_DATA  = uuid.UUID("EBD0A0A2-B9E5-4433-87C0-68B6B72699C7").bytes_le
LIN_FS   = uuid.UUID("0FC63DAF-8483-4772-8E79-3D69D8477DE4").bytes_le
LIN_SWAP = uuid.UUID("0657FD6D-A4AB-43C4-84E5-0933C84B4F4F").bytes_le

def dirent(name11: bytes, attr: int, clus: int, size: int) -> bytes:
    e = bytearray(32)
    e[0:11] = name11
    e[11] = attr
    struct.pack_into("<H", e, 20, (clus >> 16) & 0xFFFF)
    struct.pack_into("<H", e, 26, clus & 0xFFFF)
    struct.pack_into("<I", e, 28, size)
    return bytes(e)

def make_short11(name: str) -> bytes:
    if "." in name:
        b, e = name.upper().split(".", 1)
    else:
        b, e = name.upper(), ""
    return b[:8].ljust(8, " ").encode("ascii") + e[:3].ljust(3, " ").encode("ascii")

def write_fat32_esp(f, part_lba: int, part_sectors: int, ss: int, files):
    """Write a valid FAT32 ESP with `files` = [(subdir_under_EFI, filename, payload_bytes)]."""
    part_off = part_lba * ss
    reserved = 32
    num_fats = 2
    eps = ss // 4
    fat_sz = (part_sectors + eps - 1) // eps + 2
    data_sec0 = reserved + num_fats * fat_sz
    total_clus = part_sectors - data_sec0
    assert total_clus >= 65525, f"FAT32 needs >=65525 clusters, got {total_clus}"

    bpb = bytearray(ss)
    bpb[0:3] = b"\xEB\x58\x90"
    bpb[3:11] = b"MSDOS5.0"
    struct.pack_into("<H", bpb, 11, ss)
    bpb[13] = 1
    struct.pack_into("<H", bpb, 14, reserved)
    bpb[16] = num_fats
    bpb[21] = 0xF8
    struct.pack_into("<H", bpb, 24, 63)
    struct.pack_into("<H", bpb, 26, 255)
    struct.pack_into("<I", bpb, 28, part_lba)
    struct.pack_into("<I", bpb, 32, part_sectors)
    struct.pack_into("<I", bpb, 36, fat_sz)
    struct.pack_into("<I", bpb, 44, 2)
    struct.pack_into("<H", bpb, 48, 1)
    struct.pack_into("<H", bpb, 50, 6)
    bpb[64] = 0x80
    bpb[66] = 0x29
    struct.pack_into("<I", bpb, 67, 0xCAFEBEEF)
    bpb[71:82] = b"FOREIGN ESP"
    bpb[82:90] = b"FAT32   "
    bpb[510:512] = b"\x55\xAA"

    fsi = bytearray(ss)
    struct.pack_into("<I", fsi, 0, 0x41615252)
    struct.pack_into("<I", fsi, 484, 0x61417272)
    struct.pack_into("<I", fsi, 488, 0xFFFFFFFF)
    struct.pack_into("<I", fsi, 492, 0xFFFFFFFF)
    fsi[510:512] = b"\x55\xAA"

    fat = bytearray(fat_sz * ss)
    def set_fat(c, v):
        struct.pack_into("<I", fat, c * 4, v)
    def clus_off(c):
        return part_off + (data_sec0 + (c - 2)) * ss

    set_fat(0, 0x0FFFFFF8)
    set_fat(1, 0x0FFFFFFF)
    set_fat(2, 0x0FFFFFFF)  # /
    set_fat(3, 0x0FFFFFFF)  # /EFI
    next_c = 4

    def write_clus(c, data: bytes):
        buf = bytearray(ss)
        buf[:len(data)] = data
        f.seek(clus_off(c))
        f.write(buf)

    write_clus(2, dirent(b"EFI        ", 0x10, 3, 0))
    efi_entries = bytearray(dirent(b".          ", 0x10, 3, 0) + dirent(b"..         ", 0x10, 0, 0))

    subdirs = {}
    for sub, fname, payload in files:
        subdirs.setdefault(sub.upper(), []).append((fname, payload))

    for sub, flist in subdirs.items():
        sc = next_c
        next_c += 1
        set_fat(sc, 0x0FFFFFFF)
        efi_entries += dirent(make_short11(sub), 0x10, sc, 0)
        sub_dir = bytearray(dirent(b".          ", 0x10, sc, 0) + dirent(b"..         ", 0x10, 3, 0))
        for fname, payload in flist:
            nclus = max(1, (len(payload) + ss - 1) // ss)
            fc0 = next_c
            for idx in range(nclus):
                c = fc0 + idx
                set_fat(c, 0x0FFFFFFF if idx + 1 == nclus else c + 1)
                chunk = payload[idx * ss : (idx + 1) * ss]
                write_clus(c, chunk)
            next_c += nclus
            sub_dir += dirent(make_short11(fname), 0x20, fc0, len(payload))
        write_clus(sc, bytes(sub_dir))

    write_clus(3, bytes(efi_entries))
    f.seek(part_off)
    f.write(bpb)
    f.seek(part_off + ss)
    f.write(fsi)
    f.seek(part_off + 6 * ss)
    f.write(bpb)
    for fi in range(num_fats):
        f.seek(part_off + (reserved + fi * fat_sz) * ss)
        f.write(fat)

def write_gpt(f, total_sectors: int, ss: int, disk_id_num: int, parts):
    entry_sectors = (128 * 128 + ss - 1) // ss
    first_usable = 2 + entry_sectors
    last_usable = total_sectors - 2 - entry_sectors
    dguid = uuid.UUID(f"510d0525-0000-4000-8000-{disk_id_num:012x}").bytes_le
    entries = bytearray(128 * 128)
    for idx, (tguid, fl, ll, name) in enumerate(parts):
        e = bytearray(128)
        e[0:16] = tguid
        e[16:32] = uuid.UUID(f"510d0525-1111-4000-8000-{disk_id_num * 100 + idx + 1:012x}").bytes_le
        struct.pack_into("<QQQ", e, 32, fl, ll, 0)
        u16 = name.encode("utf-16le")[:72]
        e[56:56 + len(u16)] = u16
        entries[idx * 128 : (idx + 1) * 128] = e
    ecrc = zlib.crc32(entries) & 0xFFFFFFFF

    def hdr(my, alt, elba):
        h = bytearray(ss)
        struct.pack_into("<8sIIIIQQQQ16sQIII", h, 0, b"EFI PART", 0x00010000, 92, 0, 0,
                         my, alt, first_usable, last_usable, dguid, elba, 128, 128, ecrc)
        struct.pack_into("<I", h, 16, zlib.crc32(h[:92]) & 0xFFFFFFFF)
        return bytes(h)

    mbr = bytearray(ss)
    mbr[446 + 4] = 0xEE
    struct.pack_into("<II", mbr, 446 + 8, 1, min(total_sectors - 1, 0xFFFFFFFF))
    mbr[510:512] = b"\x55\xAA"

    bentries = total_sectors - 1 - entry_sectors
    f.seek(0); f.write(mbr)
    f.seek(ss); f.write(hdr(1, total_sectors - 1, 2))
    f.seek(2 * ss); f.write(entries)
    f.seek(bentries * ss); f.write(entries)
    f.seek((total_sectors - 1) * ss); f.write(hdr(total_sectors - 1, 1, bentries))

def write_pattern(f, byte_off: int, byte_len: int, seed: int):
    blk = bytes(((seed + i * 131 + 17) & 0xFF) for i in range(4096))
    f.seek(byte_off)
    rem = byte_len
    while rem > 0:
        step = min(rem, len(blk))
        f.write(blk[:step])
        rem -= step

# S1: Empty 512B disk (42 MiB)
with open(os.path.join(out_dir, "empty_512.img"), "wb") as f:
    f.truncate(42 * 1024 * 1024)

# S2: Windows-like disk (48 MiB): ESP (33 MiB), MSR (1 MiB), NTFS (4 MiB), Free (8+ MiB)
win_path = os.path.join(out_dir, "win_like.img")
with open(win_path, "wb") as f:
    tot = (48 * 1024 * 1024) // 512
    f.truncate(tot * 512)
    write_gpt(f, tot, 512, 2, [
        (ESP_GUID, 2048, 69631, "EFI system partition"),
        (MSR_GUID, 69632, 71679, "Microsoft reserved"),
        (MS_DATA,  71680, 79871, "Basic data partition"),
    ])
    write_fat32_esp(f, 2048, 67584, 512, [
        ("BOOT", "BOOTX64.EFI", b"FAKE_WIN_FALLBACK_NOT_PE_123456"),
        ("MSBOOT", "BOOTMGFW.EFI", b"FAKE_WINDOWS_BOOTMGFW_PAYLOAD_ABCDEF"),
    ])
    write_pattern(f, 69632 * 512, 2048 * 512, 11)
    write_pattern(f, 71680 * 512, 8192 * 512, 22)

# S3: Linux-like disk (48 MiB): ESP (33 MiB), ext4 (4 MiB), swap (1 MiB), Free (8+ MiB)
lin_path = os.path.join(out_dir, "linux_like.img")
with open(lin_path, "wb") as f:
    tot = (48 * 1024 * 1024) // 512
    f.truncate(tot * 512)
    write_gpt(f, tot, 512, 3, [
        (ESP_GUID, 2048, 69631, "EFI"),
        (LIN_FS,   69632, 77823, "linux-root"),
        (LIN_SWAP, 77824, 79871, "linux-swap"),
    ])
    write_fat32_esp(f, 2048, 67584, 512, [
        ("UBUNTU", "GRUBX64.EFI", b"FAKE_LINUX_GRUBX64_EFI_PAYLOAD_999"),
    ])
    write_pattern(f, 69632 * 512, 8192 * 512, 33)
    write_pattern(f, 77824 * 512, 2048 * 512, 44)

# S4: Corrupt GPT (44 MiB)
cor_path = os.path.join(out_dir, "corrupt_gpt.img")
with open(cor_path, "wb") as f:
    tot = (44 * 1024 * 1024) // 512
    f.truncate(tot * 512)
    write_gpt(f, tot, 512, 4, [(ESP_GUID, 2048, 69631, "EFI")])
    write_fat32_esp(f, 2048, 67584, 512, [("BOOT", "BOOTX64.EFI", b"ORIG")])
    f.seek(512 + 16)
    f.write(b"\xDE\xAD\xBE\xEF")

# S5: Full disk (40 MiB): ESP (33 MiB) + NTFS (5.9 MiB) -> < 4 MiB free
full_path = os.path.join(out_dir, "full_disk.img")
with open(full_path, "wb") as f:
    tot = (40 * 1024 * 1024) // 512
    f.truncate(tot * 512)
    write_gpt(f, tot, 512, 5, [
        (ESP_GUID, 2048, 69631, "EFI"),
        (MS_DATA,  69632, tot - 100, "FullData"),
    ])
    write_fat32_esp(f, 2048, 67584, 512, [("BOOT", "BOOTX64.EFI", b"ORIG")])

# S6: Two-ESP disk (76 MiB): ESP1 (33 MiB) + ESP2 (33 MiB) + Free (8+ MiB)
two_path = os.path.join(out_dir, "two_esp.img")
with open(two_path, "wb") as f:
    tot = (76 * 1024 * 1024) // 512
    f.truncate(tot * 512)
    write_gpt(f, tot, 512, 6, [
        (ESP_GUID, 2048, 69631, "ESP1"),
        (ESP_GUID, 69632, 137215, "ESP2"),
    ])
    write_fat32_esp(f, 2048, 67584, 512, [("BOOT", "BOOTX64.EFI", b"ESP1_ORIG")])
    write_fat32_esp(f, 69632, 67584, 512, [("BOOT", "BOOTX64.EFI", b"ESP2_ORIG")])

# S7: 4Kn (4096-byte sector) disk (280 MiB sparse):
#   ESP: LBA 256..66815 (66560 sectors of 4096B = 260 MiB FAT32)
#   MS_DATA: LBA 66816..67839 (1024 sectors of 4096B = 4 MiB foreign data)
#   Free: LBA 67840..71673 (~15 MiB free)
fkn_path = os.path.join(out_dir, "disk_4kn.img")
with open(fkn_path, "wb") as f:
    tot = (280 * 1024 * 1024) // 4096
    f.truncate(tot * 4096)
    write_gpt(f, tot, 4096, 7, [
        (ESP_GUID, 256, 66815, "ESP4Kn"),
        (MS_DATA,  66816, 67839, "Foreign4Kn"),
    ])
    write_fat32_esp(f, 256, 66560, 4096, [
        ("BOOT", "BOOTX64.EFI", b"FAKE_4KN_BOOT_NOT_PE"),
        ("VENDOR", "DATA.BIN", b"FOREIGN_4KN_ESP_FILE_CONTENT"),
    ])
    write_pattern(f, 66816 * 4096, 1024 * 4096, 77)
PYEOF

run_installer() {
  "$SIQ_BIN" run "$INSTALLER_SQ" -- "$@"
}

extract_disk_id() {
  printf '%s\n' "$1" | awk -F': ' '/^disk_id[[:space:]]*:/ {print $2; exit}' | tr -d '\r'
}

sha_range() {
  python3 - "$1" "$2" "$3" <<'PYEOF'
import hashlib, sys
p, off, n = sys.argv[1], int(sys.argv[2]), int(sys.argv[3])
h = hashlib.sha256()
with open(p, "rb") as f:
    f.seek(off)
    rem = n
    while rem > 0:
        b = f.read(min(rem, 1048576))
        if not b:
            break
        h.update(b)
        rem -= len(b)
print(h.hexdigest())
PYEOF
}

boot_qemu_check() {
  local label="$1"
  local img="$2"
  local mode="$3" # direct-512 | existing-esp-512 | existing-esp-4kn
  local log="$QEMU_TMP/logs/${label}.log"
  local vars="$QEMU_TMP/ovmf_vars_${label}.fd"
  cp "$OVMF_VARS" "$vars"
  : > "$log"

  local qargs=(
    -machine q35
    -cpu qemu64,+smep,+smap
    -smp 2
    -m 512M
    -boot menu=off
    -device VGA,edid=on,xres=1024,yres=768,vgamem_mb=32
    -display none
    -no-reboot
    -drive "if=pflash,format=raw,readonly=on,file=$OVMF_CODE"
    -drive "if=pflash,format=raw,file=$vars"
    -nic none
    -device isa-debug-exit,iobase=0xf4,iosize=0x04
    -serial "file:$log"
    -monitor none
  )

  case "$mode" in
    direct-512)
      qargs+=( -drive "format=raw,file=$img,snapshot=on" )
      ;;
    existing-esp-512)
      qargs+=(
        -drive "format=raw,file=$img,snapshot=on"
        -drive "format=raw,file=$BOOT_HELPER_IMG,snapshot=on"
        -drive "if=none,id=velf,format=raw,file=$VIRTIO_ELF_DISK,snapshot=on"
        -device "virtio-blk-pci,drive=velf"
      )
      ;;
    existing-esp-512-noelf)
      # No extra virtio-blk ELF disk: the kernel must find the programs under \EFI\Siqod\SQDIR001\ on the shared ESP.
      qargs+=(
        -drive "format=raw,file=$img,snapshot=on"
        -drive "format=raw,file=$BOOT_HELPER_IMG,snapshot=on"
      )
      ;;
    existing-esp-4kn)
      qargs+=(
        -device "virtio-scsi-pci,id=scsi0"
        -drive "if=none,id=d4kn,format=raw,file=$img,snapshot=on"
        -device "scsi-hd,drive=d4kn,bus=scsi0.0,logical_block_size=4096,physical_block_size=4096"
        -drive "format=raw,file=$BOOT_HELPER_IMG,snapshot=on"
        -drive "if=none,id=velf,format=raw,file=$VIRTIO_ELF_DISK,snapshot=on"
        -device "virtio-blk-pci,drive=velf"
      )
      ;;
    *)
      echo "ERR: unknown boot mode $mode" >&2
      return 2
      ;;
  esac

  echo "      QEMU boot ($label, $mode)..."
  "$QEMU_BIN" "${qargs[@]}" >/dev/null 2>&1 &
  local qpid=$!
  local ticks=0
  local max_ticks=$((QEMU_TIMEOUT * 10))
  local ok=0
  while [ "$ticks" -lt "$max_ticks" ]; do
    if grep -Fq "SHELL_READY" "$log" 2>/dev/null; then
      ok=1
      break
    fi
    if ! kill -0 "$qpid" 2>/dev/null; then
      break
    fi
    sleep 0.1
    ticks=$((ticks + 1))
  done
  kill "$qpid" 2>/dev/null || true
  wait "$qpid" 2>/dev/null || true
  if [ "$ok" -ne 1 ]; then
    echo "FAIL: QEMU boot did not reach SHELL_READY for $label" >&2
    tail -25 "$log" >&2 || true
    return 1
  fi
  echo "      QEMU $label -> SHELL_READY OK"
}

echo "[4/5] Running installer scenarios (plan, install, SHA-256 identity, verify)..."

# S0: Raw device refusal
OUT_DEV="$(run_installer plan /dev/sda 2>&1)"
RC_DEV=$?
if [ "$RC_DEV" -ne 3 ] || ! printf '%s\n' "$OUT_DEV" | grep -Fq "only image files are supported in this version"; then
  echo "FAIL: S0 /dev/sda was not refused with exit 3 (rc=$RC_DEV)" >&2
  printf '%s\n' "$OUT_DEV" >&2
  exit 20
fi
OUT_WINDEV="$(run_installer plan '\\.\PhysicalDrive0' 2>&1)"
RC_WINDEV=$?
if [ "$RC_WINDEV" -ne 3 ]; then
  echo "FAIL: S0 \\\\.\\PhysicalDrive0 was not refused with exit 3 (rc=$RC_WINDEV)" >&2
  exit 20
fi
echo "  [PASS] S0 raw device paths refused (exit 3)"

# S0b: a link to a device (or an empty/non-regular file) must not pass the raw-device string check
LINK_DEV="$IMG_TMP/devlink.img"
ln -s /dev/null "$LINK_DEV" 2>/dev/null || true
if [ -L "$LINK_DEV" ]; then
  OUT_LINK="$(run_installer plan "$(to_compiler_path "$LINK_DEV")" --allow-empty-disk 2>&1)"
  RC_LINK=$?
  if [ "$RC_LINK" -eq 0 ] || printf '%s\n' "$OUT_LINK" | grep -Fq "PLAN_READY"; then
    echo "FAIL: S0b link to /dev/null was not refused (rc=$RC_LINK)" >&2
    printf '%s\n' "$OUT_LINK" >&2
    exit 20
  fi
  echo "  [PASS] S0b link to a device refused (rc=$RC_LINK)"
fi
: > "$IMG_TMP/empty_file.img"
if run_installer plan "$(to_compiler_path "$IMG_TMP/empty_file.img")" --allow-empty-disk >/dev/null 2>&1; then
  echo "FAIL: S0b empty (size 0) target was not refused" >&2
  exit 20
fi
echo "  [PASS] S0b empty target refused"

# S1: Empty 512B disk
E512="$IMG_TMP/empty_512.img"
E512_W="$(to_compiler_path "$E512")"
K_W="$(to_compiler_path "$KERNEL_EFI")"
STUB_W="$(to_compiler_path "$STUB_EFI")"
ELFS_W="$(to_compiler_path "$ELF_DIR")"
if run_installer plan "$E512_W" >/dev/null 2>&1; then
  echo "FAIL: S1 empty disk should refuse without --allow-empty-disk" >&2
  exit 21
fi
P_E512="$(run_installer plan "$E512_W" --allow-empty-disk 2>&1)" || { echo "FAIL: S1 plan failed" >&2; printf '%s\n' "$P_E512" >&2; exit 21; }
ID_E512="$(extract_disk_id "$P_E512")"
E512_BEFORE="$(sha256sum "$E512" | awk '{print $1}')"
if run_installer install "$E512_W" --yes --confirm-id wrong-id --allow-empty-disk --kernel "$K_W" --stub "$STUB_W" >/dev/null 2>&1; then
  echo "FAIL: S1 wrong confirm-id must refuse" >&2
  exit 21
fi
[ "$(sha256sum "$E512" | awk '{print $1}')" = "$E512_BEFORE" ] || { echo "FAIL: S1 modified bytes on wrong confirm-id" >&2; exit 21; }
# an install without `--stub` and without `--single-image` is refused before a byte is written
if run_installer install "$E512_W" --yes --confirm-id "$ID_E512" --allow-empty-disk --kernel "$K_W" >/dev/null 2>&1; then
  echo "FAIL: S1 install without --stub or --single-image must be refused" >&2
  exit 21
fi
[ "$(sha256sum "$E512" | awk '{print $1}')" = "$E512_BEFORE" ] || { echo "FAIL: S1 modified bytes on an install that was refused for its layout" >&2; exit 21; }
# the old layout stays available on request: a copy of the empty disk gets BOOTX64.EFI as the kernel itself
cp "$E512" "$IMG_TMP/empty_512_single.img"
SINGLE_W="$(to_compiler_path "$IMG_TMP/empty_512_single.img")"
OUT_SINGLE="$(run_installer install "$SINGLE_W" --yes --confirm-id "$ID_E512" --allow-empty-disk --kernel "$K_W" --single-image --elf-dir "$ELFS_W" 2>&1)" || {
  echo "FAIL: S1 --single-image install failed" >&2; printf '%s\n' "$OUT_SINGLE" >&2; exit 21
}
VOUT_SINGLE="$(run_installer verify "$SINGLE_W" 2>&1)" || { echo "FAIL: S1 --single-image verify failed" >&2; exit 21; }
if printf '%s\n' "$VOUT_SINGLE" | grep -Fq "ab_layout"; then
  echo "FAIL: S1 --single-image install reported the A/B layout" >&2; exit 21
fi
rm -f "$IMG_TMP/empty_512_single.img"
OUT_E512="$(run_installer install "$E512_W" --yes --confirm-id "$ID_E512" --allow-empty-disk --kernel "$K_W" --stub "$STUB_W" --elf-dir "$ELFS_W" 2>&1)" || {
  echo "FAIL: S1 install failed" >&2; printf '%s\n' "$OUT_E512" >&2; exit 21
}
printf '%s\n' "$OUT_E512" | grep -Fq "INSTALL_OK" || { echo "FAIL: S1 missing INSTALL_OK" >&2; exit 21; }
VOUT_E512="$(run_installer verify "$E512_W" 2>&1)" || { echo "FAIL: S1 verify failed" >&2; exit 21; }
printf '%s\n' "$VOUT_E512" | grep -Fq "ab_layout" || { echo "FAIL: S1 verify did not report the A/B layout" >&2; exit 21; }
echo "  [PASS] S1 empty 512B disk installed with the A/B layout (stub, slots, BOOTSTATE) & verified"

# S2: Windows-like disk
WIN="$IMG_TMP/win_like.img"
WIN_W="$(to_compiler_path "$WIN")"
MSR_SHA0="$(sha_range "$WIN" $((69632 * 512)) $((2048 * 512)))"
NTFS_SHA0="$(sha_range "$WIN" $((71680 * 512)) $((8192 * 512)))"
P_WIN="$(run_installer plan "$WIN_W" 2>&1)" || { echo "FAIL: S2 plan failed" >&2; printf '%s\n' "$P_WIN" >&2; exit 22; }
ID_WIN="$(extract_disk_id "$P_WIN")"
OUT_WIN="$(run_installer install "$WIN_W" --yes --confirm-id "$ID_WIN" --kernel "$K_W" --stub "$STUB_W" --elf-dir "$ELFS_W" 2>&1)" || {
  echo "FAIL: S2 install failed" >&2; printf '%s\n' "$OUT_WIN" >&2; exit 22
}
printf '%s\n' "$OUT_WIN" | grep -Fq "INSTALL_OK" || { echo "FAIL: S2 missing INSTALL_OK" >&2; exit 22; }
[ "$(sha_range "$WIN" $((69632 * 512)) $((2048 * 512)))" = "$MSR_SHA0" ] || { echo "FAIL: S2 MSR bytes changed!" >&2; exit 22; }
[ "$(sha_range "$WIN" $((71680 * 512)) $((8192 * 512)))" = "$NTFS_SHA0" ] || { echo "FAIL: S2 NTFS bytes changed!" >&2; exit 22; }
run_installer verify "$WIN_W" >/dev/null || { echo "FAIL: S2 verify failed" >&2; exit 22; }
echo "  [PASS] S2 Windows-like disk installed, MSR+NTFS+ESP foreign SHA-256 identical"

# S3: Linux-like disk
LIN="$IMG_TMP/linux_like.img"
LIN_W="$(to_compiler_path "$LIN")"
EXT4_SHA0="$(sha_range "$LIN" $((69632 * 512)) $((8192 * 512)))"
SWAP_SHA0="$(sha_range "$LIN" $((77824 * 512)) $((2048 * 512)))"
P_LIN="$(run_installer plan "$LIN_W" 2>&1)" || { echo "FAIL: S3 plan failed" >&2; printf '%s\n' "$P_LIN" >&2; exit 23; }
ID_LIN="$(extract_disk_id "$P_LIN")"
OUT_LIN="$(run_installer install "$LIN_W" --yes --confirm-id "$ID_LIN" --kernel "$K_W" --stub "$STUB_W" --elf-dir "$ELFS_W" 2>&1)" || {
  echo "FAIL: S3 install failed" >&2; printf '%s\n' "$OUT_LIN" >&2; exit 23
}
printf '%s\n' "$OUT_LIN" | grep -Fq "INSTALL_OK" || { echo "FAIL: S3 missing INSTALL_OK" >&2; exit 23; }
[ "$(sha_range "$LIN" $((69632 * 512)) $((8192 * 512)))" = "$EXT4_SHA0" ] || { echo "FAIL: S3 ext4 bytes changed!" >&2; exit 23; }
[ "$(sha_range "$LIN" $((77824 * 512)) $((2048 * 512)))" = "$SWAP_SHA0" ] || { echo "FAIL: S3 swap bytes changed!" >&2; exit 23; }
run_installer verify "$LIN_W" >/dev/null || { echo "FAIL: S3 verify failed" >&2; exit 23; }
echo "  [PASS] S3 Linux-like disk installed, ext4+swap+ESP foreign SHA-256 identical"

# S4: Corrupt GPT
COR="$IMG_TMP/corrupt_gpt.img"
COR_W="$(to_compiler_path "$COR")"
COR_SHA0="$(sha256sum "$COR" | awk '{print $1}')"
if run_installer plan "$COR_W" >/dev/null 2>&1; then
  echo "FAIL: S4 corrupt GPT must be refused" >&2; exit 24
fi
if run_installer install "$COR_W" --yes --confirm-id any --kernel "$K_W" --stub "$STUB_W" >/dev/null 2>&1; then
  echo "FAIL: S4 install on corrupt GPT must be refused" >&2; exit 24
fi
[ "$(sha256sum "$COR" | awk '{print $1}')" = "$COR_SHA0" ] || { echo "FAIL: S4 corrupt GPT modified!" >&2; exit 24; }
echo "  [PASS] S4 corrupt GPT refused with 0 bytes modified"

# S5: Full disk
FULL="$IMG_TMP/full_disk.img"
FULL_W="$(to_compiler_path "$FULL")"
FULL_SHA0="$(sha256sum "$FULL" | awk '{print $1}')"
if run_installer plan "$FULL_W" >/dev/null 2>&1; then
  echo "FAIL: S5 full disk must be refused" >&2; exit 25
fi
if run_installer install "$FULL_W" --yes --confirm-id any --kernel "$K_W" --stub "$STUB_W" >/dev/null 2>&1; then
  echo "FAIL: S5 install on full disk must be refused" >&2; exit 25
fi
[ "$(sha256sum "$FULL" | awk '{print $1}')" = "$FULL_SHA0" ] || { echo "FAIL: S5 full disk modified!" >&2; exit 25; }
echo "  [PASS] S5 full disk refused with 0 bytes modified"

# S6: Two-ESP disk
TWO="$IMG_TMP/two_esp.img"
TWO_W="$(to_compiler_path "$TWO")"
ESP2_SHA0="$(sha_range "$TWO" $((69632 * 512)) $((67584 * 512)))"
if run_installer plan "$TWO_W" >/dev/null 2>&1; then
  echo "FAIL: S6 two-ESP disk must refuse without --esp-part" >&2; exit 26
fi
P_TWO="$(run_installer plan "$TWO_W" --esp-part 1 2>&1)" || { echo "FAIL: S6 plan --esp-part 1 failed" >&2; printf '%s\n' "$P_TWO" >&2; exit 26; }
ID_TWO="$(extract_disk_id "$P_TWO")"
OUT_TWO="$(run_installer install "$TWO_W" --esp-part 1 --yes --confirm-id "$ID_TWO" --kernel "$K_W" --stub "$STUB_W" --elf-dir "$ELFS_W" 2>&1)" || {
  echo "FAIL: S6 install failed" >&2; printf '%s\n' "$OUT_TWO" >&2; exit 26
}
printf '%s\n' "$OUT_TWO" | grep -Fq "INSTALL_OK" || { echo "FAIL: S6 missing INSTALL_OK" >&2; exit 26; }
[ "$(sha_range "$TWO" $((69632 * 512)) $((67584 * 512)))" = "$ESP2_SHA0" ] || { echo "FAIL: S6 ESP2 bytes changed!" >&2; exit 26; }
run_installer verify "$TWO_W" --esp-part 1 >/dev/null || { echo "FAIL: S6 verify failed" >&2; exit 26; }
echo "  [PASS] S6 two-ESP disk installed on ESP1, ESP2 SHA-256 identical"

# S7: 4Kn (4096-byte sector) disk
FKN="$IMG_TMP/disk_4kn.img"
FKN_W="$(to_compiler_path "$FKN")"
FKN_FOR_SHA0="$(sha_range "$FKN" $((66816 * 4096)) $((1024 * 4096)))"
P_FKN="$(run_installer plan "$FKN_W" 2>&1)" || { echo "FAIL: S7 4Kn plan failed" >&2; printf '%s\n' "$P_FKN" >&2; exit 27; }
printf '%s\n' "$P_FKN" | grep -Fq "sector_size   : 4096 bytes" || { echo "FAIL: S7 did not auto-detect 4096B sector size" >&2; printf '%s\n' "$P_FKN" >&2; exit 27; }
ID_FKN="$(extract_disk_id "$P_FKN")"
OUT_FKN="$(run_installer install "$FKN_W" --yes --confirm-id "$ID_FKN" --kernel "$K_W" --stub "$STUB_W" --elf-dir "$ELFS_W" 2>&1)" || {
  echo "FAIL: S7 4Kn install failed" >&2; printf '%s\n' "$OUT_FKN" >&2; exit 27
}
printf '%s\n' "$OUT_FKN" | grep -Fq "INSTALL_OK" || { echo "FAIL: S7 missing INSTALL_OK" >&2; exit 27; }
[ "$(sha_range "$FKN" $((66816 * 4096)) $((1024 * 4096)))" = "$FKN_FOR_SHA0" ] || { echo "FAIL: S7 4Kn foreign partition changed!" >&2; exit 27; }
run_installer verify "$FKN_W" >/dev/null || { echo "FAIL: S7 verify failed" >&2; exit 27; }
echo "  [PASS] S7 4Kn disk installed, auto-detected 4096B, foreign SHA-256 identical"

echo "[5/5] Booting installed images under QEMU/OVMF (acquiring $LOCK_FILE)..."
(
  flock -w "$LOCK_WAIT" 9 || { echo "FAIL: could not acquire $LOCK_FILE within ${LOCK_WAIT}s" >&2; exit 30; }
  boot_qemu_check "S1_empty_512" "$E512" "direct-512" || exit 31
  boot_qemu_check "S2_win_like" "$WIN" "existing-esp-512" || exit 32
  boot_qemu_check "S2b_win_like_esp_fallback" "$WIN" "existing-esp-512-noelf" || exit 35
  boot_qemu_check "S3_linux_like" "$LIN" "existing-esp-512" || exit 33
  boot_qemu_check "S6_two_esp" "$TWO" "existing-esp-512" || exit 36
  boot_qemu_check "S7_4kn" "$FKN" "existing-esp-4kn" || exit 37
) 9>"$LOCK_FILE"
BOOT_RC=$?
[ "$BOOT_RC" -eq 0 ] || exit "$BOOT_RC"

echo "PHASE25_INSTALL_OK"
