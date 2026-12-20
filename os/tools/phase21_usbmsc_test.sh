#!/usr/bin/env bash
# Single-command Phase 21 (H1: USB Mass Storage BOT read-only driver over xHCI) QEMU+OVMF harness.
# Verifies:
#   1. xHCI enumerates `-device usb-storage,drive=u` (0x08/0x06/0x50 BOT), configures Bulk-IN/OUT,
#      runs SCSI INQUIRY, TEST UNIT READY, READ CAPACITY(10), READ(10) LBA 0 + GPT + ESP FAT32 root listing.
#   2. Serial log contains exact `USB_MSC_OK capacity=8192 lba0=0x<crc32> gpt=1 parts=1 esp=1 fat=README.TXT,USBTEST.BIN,EFI`.
#   3. SHA-256 of the writable USB disk image BEFORE and AFTER QEMU is byte-for-byte IDENTICAL (strict read-only proof).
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
QEMU_TIMEOUT="${SIQ_QEMU_TIMEOUT:-180}"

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

for req in "$QEMU_BIN" "$OVMF_CODE" "$OVMF_VARS"; do
  if [ ! -e "$req" ]; then
    echo "ERR: missing prerequisite $req" >&2
    exit 10
  fi
done

to_compiler_path() {
  case "$SIQ_BIN" in
    *.exe) wslpath -w "$1" ;;
    *) printf '%s' "$1" ;;
  esac
}

TMP="$(mktemp -d)"
cleanup() {
  rm -rf "$TMP" 2>/dev/null || true
}
trap cleanup EXIT

echo "[1/4] Building Ring 3 ELFs and kernel EFI..."
"$SIQ_BIN" build "$(to_compiler_path "$REPO_ROOT/os/user/init_sup")" \
  --target x86_64-none --base 0x8000400000 \
  -o "$(to_compiler_path "$TMP/init.elf")" || exit 11

for prog in shell sec_bad hello_user sec_nocap sec_ro; do
  "$SIQ_BIN" build "$(to_compiler_path "$REPO_ROOT/os/user/${prog}.sq")" \
    --target x86_64-none --base 0x8000400000 \
    -o "$(to_compiler_path "$TMP/${prog}.elf")" || exit 11
done

"$SIQ_BIN" build "$(to_compiler_path "$REPO_ROOT/os/kernel")" \
  --target uefi-x86_64 \
  -o "$(to_compiler_path "$TMP/KERNELX64.EFI")" || exit 11

mkdir -p "$TMP/esp/EFI/BOOT" "$TMP/esp/SQDIR001"
: > "$TMP/esp/SQDIR001/BOOTLOG.OFF"  # QEMU fat:rw: damages other files when the guest creates one (BOOTLOG.TXT)
cp "$TMP/KERNELX64.EFI" "$TMP/esp/EFI/BOOT/BOOTX64.EFI"
for name in init shell sec_bad hello_user sec_nocap sec_ro; do
  dst_name="$name"
  [ "$name" = "hello_user" ] && dst_name="hello"
  cp "$TMP/${name}.elf" "$TMP/esp/SQDIR001/${dst_name}.elf"
done
cp "$OVMF_VARS" "$TMP/ovmf_vars.fd"

echo "[2/4] Building deterministic 4 MiB GPT + FAT32 ESP USB disk image..."
EXPECTED_META="$(python3 - "$TMP/usb_msc.img" <<'PYEOF'
import struct, sys, uuid, zlib

out = sys.argv[1]
S = 512
total = 8192  # 4 MiB = 8192 * 512 bytes
last_usable = total - 34
esp_first = 2048
esp_last = last_usable

ESP_GUID = uuid.UUID("C12A7328-F81F-11D2-BA4B-00A0C93EC93B").bytes_le
DISK_GUID = uuid.UUID("510d0500-0000-4000-8000-000000000021").bytes_le
PART_GUID = uuid.UUID("510d0500-0000-4000-8000-000000000022").bytes_le

entries = bytearray(128 * 128)
entries[0:16] = ESP_GUID
entries[16:32] = PART_GUID
struct.pack_into("<QQQ", entries, 32, esp_first, esp_last, 0)
ecrc = zlib.crc32(entries) & 0xFFFFFFFF

def make_gpt_header(my_lba, alt_lba, ent_lba):
    h = bytearray(S)
    struct.pack_into(
        "<8sIIIIQQQQ16sQIII", h, 0,
        b"EFI PART", 0x00010000, 92, 0, 0,
        my_lba, alt_lba, 34, last_usable,
        DISK_GUID, ent_lba, 128, 128, ecrc,
    )
    struct.pack_into("<I", h, 16, zlib.crc32(h[:92]) & 0xFFFFFFFF)
    return bytes(h)

img = bytearray(total * S)

# LBA 0: Protective MBR
mbr = bytearray(S)
mbr[446 + 4] = 0xEE
struct.pack_into("<II", mbr, 446 + 8, 1, total - 1)
mbr[510] = 0x55
mbr[511] = 0xAA
img[0:S] = mbr

# Primary & Backup GPT
img[S:2 * S] = make_gpt_header(1, total - 1, 2)
img[2 * S:2 * S + len(entries)] = entries
img[(total - 33) * S:(total - 33) * S + len(entries)] = entries
img[(total - 1) * S:total * S] = make_gpt_header(total - 1, 1, total - 33)

# FAT32 BPB at ESP start (LBA 2048)
rsvd = 32
nfats = 2
spf32 = 48
spc = 1
bpb = bytearray(S)
bpb[0:3] = b"\xEB\x58\x90"
bpb[3:11] = b"SIQODOS "
struct.pack_into("<HBHBHHBHHHII", bpb, 11,
    512, spc, rsvd, nfats, 0, 0, 0xF8, 0, 63, 255, esp_first, esp_last - esp_first + 1)
struct.pack_into("<IHHIHH", bpb, 36, spf32, 0, 0, 2, 1, 6)
bpb[66] = 0x29
bpb[71:82] = b"SIQODUSB   "
bpb[82:90] = b"FAT32   "
bpb[510] = 0x55
bpb[511] = 0xAA
img[esp_first * S:(esp_first + 1) * S] = bpb

# FAT32 Root Directory at esp_first + rsvd + nfats * spf32 = 2048 + 32 + 96 = 2176
root_lba = esp_first + rsvd + nfats * spf32
root = bytearray(S)
def put_dirent(slot, name11, attr, size):
    off = slot * 32
    root[off:off + 11] = name11
    root[off + 11] = attr
    struct.pack_into("<I", root, off + 28, size)

put_dirent(0, b"README  TXT", 0x20, 16)
put_dirent(1, b"USBTEST BIN", 0x20, 512)
put_dirent(2, b"EFI        ", 0x10, 0)
img[root_lba * S:(root_lba + 1) * S] = root

with open(out, "wb") as f:
    f.write(img)

crc = zlib.crc32(img[:512]) & 0xFFFFFFFF
print(f"{total} {crc:x}")
PYEOF
)" || exit 11

EXP_CAP="$(printf '%s' "$EXPECTED_META" | awk '{print $1}')"
EXP_CRC="$(printf '%s' "$EXPECTED_META" | awk '{print $2}')"
SHA_BEFORE="$(sha256sum "$TMP/usb_msc.img" | awk '{print $1}')"
echo "    usb_msc.img capacity=$EXP_CAP lba0_crc32=0x$EXP_CRC sha256=$SHA_BEFORE"

# a `fat:rw:` directory a guest has written to does not boot a second time: Case 2 starts from this copy
rm -rf "$TMP/esp_pristine"
cp -a "$TMP/esp" "$TMP/esp_pristine"
echo "[3/4] Running QEMU+OVMF with qemu-xhci + usb-storage..."
exec 9>"$LOCK_FILE"
flock -w "$LOCK_WAIT" 9 || { echo "ERR: flock timeout on $LOCK_FILE" >&2; exit 13; }

mkfifo "$TMP/mon_in"
SERIAL_LOG="$TMP/serial.log"
: > "$SERIAL_LOG"

timeout "$QEMU_TIMEOUT" "$QEMU_BIN" \
  -machine q35,accel=tcg \
  -cpu qemu64,+smep,+smap \
  -m 1024M -smp 2 \
  -drive if=pflash,format=raw,readonly=on,file="$OVMF_CODE" \
  -drive if=pflash,format=raw,file="$TMP/ovmf_vars.fd" \
  -drive format=raw,file="fat:rw:$TMP/esp" \
  -device qemu-xhci \
  -drive if=none,id=u,format=raw,file="$TMP/usb_msc.img" \
  -device usb-storage,drive=u \
  -nic none \
  -display none \
  -serial "file:$SERIAL_LOG" \
  -monitor stdio < "$TMP/mon_in" > "$TMP/mon_out.log" 2>&1 &
QEMU_PID=$!

exec 8>"$TMP/mon_in"

# Wait for SHELL_READY (up to 90s)
READY=0
i=0
while [ "$i" -lt 900 ]; do
  if grep -q "SHELL_READY" "$SERIAL_LOG" 2>/dev/null; then
    READY=1
    break
  fi
  if ! kill -0 "$QEMU_PID" 2>/dev/null; then
    break
  fi
  sleep 0.1
  i=$((i + 1))
done

printf "quit\n" >&8 || true
exec 8>&- || true
wait "$QEMU_PID" 2>/dev/null || true

SHA_AFTER="$(sha256sum "$TMP/usb_msc.img" | awk '{print $1}')"

echo "[4/4] Verifying serial markers and byte-for-byte image immutability..."
FAIL=0

if [ "$READY" -ne 1 ]; then
  echo "FAIL: kernel did not reach SHELL_READY" >&2
  FAIL=1
fi

WANT_PREFIX="USB_MSC_OK capacity=${EXP_CAP} lba0=0x${EXP_CRC}"
if ! grep -qi "$WANT_PREFIX" "$SERIAL_LOG"; then
  echo "FAIL: missing expected marker '$WANT_PREFIX'" >&2
  FAIL=1
fi

if ! grep -q "gpt=1 parts=1 esp=1" "$SERIAL_LOG"; then
  echo "FAIL: missing expected GPT/ESP marker 'gpt=1 parts=1 esp=1'" >&2
  FAIL=1
fi

if ! grep -q "fat=README.TXT,USBTEST.BIN,EFI" "$SERIAL_LOG"; then
  echo "FAIL: missing expected FAT root listing 'fat=README.TXT,USBTEST.BIN,EFI'" >&2
  FAIL=1
fi

if grep -q "XHCI_ENUM_ERR step=.*usb_msc" "$SERIAL_LOG"; then
  echo "FAIL: usb_msc reported enumeration error" >&2
  FAIL=1
fi

if [ "$SHA_BEFORE" != "$SHA_AFTER" ]; then
  echo "FAIL: USB disk image SHA-256 CHANGED! before=$SHA_BEFORE after=$SHA_AFTER" >&2
  FAIL=1
fi

if [ "$FAIL" -ne 0 ]; then
  echo "--- serial.log ---" >&2
  cat "$SERIAL_LOG" >&2
  exit 1
fi

# ---- Case 2: a keyboard, a mouse and the storage device behind the same controller (the usual real-PC picture) ----
echo "[5/5] Case 2: usb-kbd + usb-mouse + usb-storage on one controller (keyboard stays live, the disk is still read)..."
cp "$OVMF_VARS" "$TMP/ovmf_vars2.fd"
rm -rf "$TMP/esp2"
cp -a "$TMP/esp_pristine" "$TMP/esp2"
SERIAL2="$TMP/serial2.log"
: > "$SERIAL2"
SHA2_BEFORE="$(sha256sum "$TMP/usb_msc.img" | awk '{print $1}')"
mkfifo "$TMP/mon_in2"
timeout "$QEMU_TIMEOUT" "$QEMU_BIN" \
  -machine q35,accel=tcg \
  -cpu qemu64,+smep,+smap \
  -m 1024M -smp 2 \
  -drive if=pflash,format=raw,readonly=on,file="$OVMF_CODE" \
  -drive if=pflash,format=raw,file="$TMP/ovmf_vars2.fd" \
  -drive format=raw,file="fat:rw:$TMP/esp2" \
  -device qemu-xhci \
  -device usb-kbd -device usb-mouse \
  -drive if=none,id=u,format=raw,file="$TMP/usb_msc.img" \
  -device usb-storage,drive=u \
  -nic none \
  -display none \
  -serial "file:$SERIAL2" \
  -monitor stdio < "$TMP/mon_in2" > "$TMP/mon_out2.log" 2>&1 &
QEMU2_PID=$!
exec 7>"$TMP/mon_in2"
i=0
while [ "$i" -lt 900 ]; do
  if grep -q "SHELL_READY" "$SERIAL2" 2>/dev/null; then break; fi
  if ! kill -0 "$QEMU2_PID" 2>/dev/null; then break; fi
  sleep 0.1
  i=$((i + 1))
done
printf "quit\n" >&7 || true
exec 7>&- || true
wait "$QEMU2_PID" 2>/dev/null || true
SHA2_AFTER="$(sha256sum "$TMP/usb_msc.img" | awk '{print $1}')"
FAIL2=0
for pat in "SHELL_READY" "XHCI_HID_KBD_OK" "XHCI_HID_MOUSE_OK" "USB_MSC_OK capacity=${EXP_CAP} lba0=0x${EXP_CRC}" "bm=live_kbd"; do
  if ! grep -q "$pat" "$SERIAL2"; then
    echo "FAIL: Case 2 is missing '$pat'" >&2
    FAIL2=1
  fi
done
if [ "$SHA2_BEFORE" != "$SHA2_AFTER" ]; then
  echo "FAIL: Case 2 changed the USB disk image" >&2
  FAIL2=1
fi
if [ "$FAIL2" -ne 0 ]; then
  echo "--- serial2.log ---" >&2
  cat "$SERIAL2" >&2
  exit 1
fi
echo "  Case 2 PASS (keyboard, mouse and disk behind one controller)"

echo "PASS: phase21_usbmsc_test.sh"
echo "  marker: $(grep -o 'USB_MSC_OK[^ ]* capacity=[^ ]* lba0=[^ ]* gpt=[^ ]* parts=[^ ]* esp=[^ ]* fat=[^ ]*' "$SERIAL_LOG" | head -n 1)"
echo "  sha256: $SHA_BEFORE (identical before & after QEMU)"
exit 0
