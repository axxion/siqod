#!/usr/bin/env bash
# Build a small RAW GPT test disk image (never a device: /dev, /proc and /sys paths are refused).
#   bash os/tools/mkgpt.sh OUT.img SIZE_MIB LAYOUT
# LAYOUT:
#   casfs    ESP (LBA 2048..4095) + one blank dedicated SiqodOS CASFS partition (LBA 4096..last usable)
#   foreign  the same, plus a Windows basic-data partition (another OS' data) before the CASFS partition
# The CASFS type GUID is the 16 ASCII bytes "SIQODOSCASFSPART" (os/libs/hw_model/src/partition_gate.sq).
set -eu
if [ "$#" -ne 3 ]; then
  echo "usage: mkgpt.sh OUT.img SIZE_MIB casfs|foreign" >&2
  exit 2
fi
OUT="$1"
case "$OUT" in
  /dev/*|/proc/*|/sys/*) echo "ERR: refusing to write to device/system path: $OUT" >&2; exit 3 ;;
esac
python3 - "$OUT" "$2" "$3" <<'PYEOF'
import struct, sys, uuid, zlib
out, mib, layout = sys.argv[1], int(sys.argv[2]), sys.argv[3]
S = 512
total = mib * 1024 * 1024 // S
assert total >= 8192 and layout in ("casfs", "foreign")
ESP = uuid.UUID("C12A7328-F81F-11D2-BA4B-00A0C93EC93B").bytes_le
WIN = uuid.UUID("EBD0A0A2-B9E5-4433-87C0-68B6B72699C7").bytes_le
CAS = b"SIQODOSCASFSPART"
last_usable = total - 34
def entry(t, n, first, last):
    e = bytearray(128)
    e[0:16] = t
    e[16:32] = uuid.UUID("510d0500-0000-4000-8000-%012x" % n).bytes_le
    struct.pack_into("<QQQ", e, 32, first, last, 0)
    return bytes(e)
parts = [entry(ESP, 2, 2048, 4095)]
if layout == "foreign":
    parts.append(entry(WIN, 3, 4096, 6143))
    parts.append(entry(CAS, 4, 6144, last_usable))
else:
    parts.append(entry(CAS, 4, 4096, last_usable))
entries = bytearray(128 * 128)
for i, p in enumerate(parts):
    entries[i * 128:(i + 1) * 128] = p
ecrc = zlib.crc32(entries) & 0xFFFFFFFF
disk_guid = uuid.UUID("510d0500-0000-4000-8000-0000000000aa").bytes_le
def header(my, alt, elba):
    h = bytearray(S)
    struct.pack_into("<8sIIIIQQQQ16sQIII", h, 0, b"EFI PART", 0x00010000, 92, 0, 0, my, alt, 34, last_usable, disk_guid, elba, 128, 128, ecrc)
    struct.pack_into("<I", h, 16, zlib.crc32(h[:92]) & 0xFFFFFFFF)
    return bytes(h)
img = bytearray(total * S)
mbr = bytearray(S)
mbr[446 + 4] = 0xEE
struct.pack_into("<II", mbr, 446 + 8, 1, min(total - 1, 0xFFFFFFFF))
mbr[510] = 0x55
mbr[511] = 0xAA
img[0:S] = mbr
img[S:2 * S] = header(1, total - 1, 2)
img[2 * S:2 * S + len(entries)] = entries
img[(total - 33) * S:(total - 33) * S + len(entries)] = entries
img[(total - 1) * S:total * S] = header(total - 1, 1, total - 33)
with open(out, "wb") as f:
    f.write(img)
PYEOF
