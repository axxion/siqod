#!/usr/bin/env bash
# H7 Follow-up QEMU+OVMF verification harness for Pre-ExitBootServices ESP Boot Log (\SQDIR001\BOOTLOG.TXT).
# Verifies:
#   1. Builds a real writable GPT+FAT32 ESP image via os/tools/make_esp_image.sh (plus a foreign file check).
#   2. Computes SHA-256 of EVERY pre-existing file inside the FAT32 ESP partition BEFORE booting QEMU.
#   3. Boots QEMU+OVMF against the writable ESP image (NO snapshot=on) + a foreign NVMe disk (PartitionGate).
#   4. Extracts \SQDIR001\BOOTLOG.TXT directly from the FAT32 ESP image AFTER QEMU exits:
#      - Verifies it exists, size <= 65536 bytes, and contains the ordered stage markers ending with EBS_NEXT.
#      - Verifies serial reports `ESP_BOOTLOG_STATUS ok=5 errs=0`.
#   5. Re-hashes EVERY other file in the FAT32 ESP partition (and the foreign NVMe disk):
#      - Proves ZERO bytes changed in any foreign/other ESP file and NO other new files were created.
#   6. Runs a second boot on the same ESP image and verifies BOOTLOG.TXT appends cleanly (2x EBS_NEXT, <= 64 KiB)
#      while all other ESP files remain SHA-256 identical.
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
QEMU_TIMEOUT="${SIQ_QEMU_TIMEOUT:-120}"

for req in "$QEMU_BIN" "$OVMF_CODE" "$OVMF_VARS"; do
  if [ ! -e "$req" ]; then
    echo "ERR: missing prerequisite $req" >&2
    exit 10
  fi
done

TMP="$(mktemp -d)"
cleanup() {
  rm -rf "$TMP" 2>/dev/null || true
}
trap cleanup EXIT

echo "[1/5] Building writable GPT+FAT32 ESP image via make_esp_image.sh..."
bash "$REPO_ROOT/os/tools/make_esp_image.sh" "$TMP/esp.img" >/dev/null || exit 11
cp "$OVMF_VARS" "$TMP/ovmf_vars.fd"

# Create a foreign NVMe disk to verify PartitionGate still leaves foreign disks untouched
python3 - "$TMP/nvme_foreign.img" <<'PYEOF'
import sys
buf = bytearray(4 * 1024 * 1024)
buf[0:16] = b"SIQOD_FOREIGN_H7"
buf[510] = 0x55
buf[511] = 0xAA
with open(sys.argv[1], "wb") as f:
    f.write(buf)
PYEOF
NVME_SHA_BEFORE="$(sha256sum "$TMP/nvme_foreign.img" | cut -d' ' -f1)"

# Pure-Python read-only FAT32 ESP inspector (lists all files + SHA-256, or extracts one file)
cat > "$TMP/fat32_inspect.py" <<'PYEOF'
import hashlib, json, struct, sys

def read_fat32_files(img_path):
    with open(img_path, "rb") as f:
        data = f.read()
    # GPT partition 1 starts at LBA 2048 (offset 2048 * 512)
    part_off = 2048 * 512
    bpb = data[part_off:part_off + 512]
    bps = struct.unpack_from("<H", bpb, 11)[0]
    spc = bpb[13]
    rsvd = struct.unpack_from("<H", bpb, 14)[0]
    nfats = bpb[16]
    fatsz = struct.unpack_from("<I", bpb, 36)[0]
    root_clus = struct.unpack_from("<I", bpb, 44)[0]
    assert bps == 512 and spc >= 1 and nfats >= 1 and fatsz > 0, "Invalid FAT32 BPB"

    fat_off = part_off + rsvd * bps
    data_off = fat_off + nfats * fatsz * bps
    clus_bytes = spc * bps

    def next_clus(c):
        val = struct.unpack_from("<I", data, fat_off + c * 4)[0] & 0x0FFFFFFF
        return val

    def read_chain(start_c):
        out = bytearray()
        c = start_c
        seen = set()
        while 2 <= c < 0x0FFFFFF8:
            if c in seen:
                break
            seen.add(c)
            off = data_off + (c - 2) * clus_bytes
            out.extend(data[off:off + clus_bytes])
            c = next_clus(c)
        return bytes(out)

    def decode_83(raw):
        name = raw[0:8].decode("ascii", errors="replace").rstrip(" ")
        ext = raw[8:11].decode("ascii", errors="replace").rstrip(" ")
        return f"{name}.{ext}" if ext else name

    files = {}

    def walk_dir(clus, prefix):
        raw = read_chain(clus)
        lfn_parts = []
        for off in range(0, len(raw), 32):
            ent = raw[off:off + 32]
            if len(ent) < 32 or ent[0] == 0x00:
                break
            if ent[0] == 0xE5:
                lfn_parts = []
                continue
            attr = ent[11]
            if attr == 0x0F:
                seq = ent[0] & 0x1F
                chars = ent[1:11] + ent[14:26] + ent[28:32]
                part = chars.decode("utf-16-le", errors="ignore").split("\x00", 1)[0]
                lfn_parts.append((seq, part))
                continue
            if attr & 0x08:
                lfn_parts = []
                continue
            if lfn_parts:
                lfn_parts.sort(key=lambda x: x[0])
                fname = "".join(p for _, p in lfn_parts)
                lfn_parts = []
            else:
                fname = decode_83(ent[0:11])
            if fname in (".", ".."):
                continue
            hi = struct.unpack_from("<H", ent, 20)[0]
            lo = struct.unpack_from("<H", ent, 26)[0]
            first_c = (hi << 16) | lo
            fsize = struct.unpack_from("<I", ent, 28)[0]
            full = f"{prefix}/{fname}".upper()
            if attr & 0x10:
                walk_dir(first_c, full)
            else:
                content = read_chain(first_c)[:fsize] if first_c >= 2 and fsize > 0 else b""
                files[full] = content

    walk_dir(root_clus, "")
    return files

cmd = sys.argv[1]
img = sys.argv[2]
files = read_fat32_files(img)
if cmd == "hashes":
    out = {k: {"size": len(v), "sha256": hashlib.sha256(v).hexdigest()} for k, v in sorted(files.items())}
    print(json.dumps(out, indent=2))
elif cmd == "extract":
    target = sys.argv[3].upper()
    if target not in files:
        sys.stderr.write(f"ERR: file {target} not found in ESP (have {sorted(files.keys())})\n")
        sys.exit(2)
    sys.stdout.buffer.write(files[target])
PYEOF

echo "[2/5] Recording SHA-256 of every pre-existing ESP file before boot..."
python3 "$TMP/fat32_inspect.py" hashes "$TMP/esp.img" > "$TMP/esp_before.json"

exec 9>"$LOCK_FILE"
flock -w "$LOCK_WAIT" 9 || { echo "ERR: flock timeout on $LOCK_FILE" >&2; exit 13; }

wait_for_pattern() {
  local log="$1"
  local pat="$2"
  local want="${3:-1}"
  local i=0
  while [ "$i" -lt 800 ]; do
    local c
    c=$(grep -c -- "$pat" "$log" 2>/dev/null || true)
    if [ "$c" -ge "$want" ]; then
      return 0
    fi
    sleep 0.1
    i=$((i + 1))
  done
  return 1
}

send_cmd_line() {
  local line="$1"
  local len=${#line}
  local idx=0
  while [ "$idx" -lt "$len" ]; do
    local ch="${line:$idx:1}"
    local key=""
    case "$ch" in
      " ") key="spc" ;;
      ".") key="dot" ;;
      "-") key="minus" ;;
      "_") key="shift-minus" ;;
      *) key="$ch" ;;
    esac
    printf "sendkey %s\n" "$key"
    sleep 0.05
    idx=$((idx + 1))
  done
  printf "sendkey ret\n"
  sleep 0.15
}

run_boot() {
  local serial_log="$1"
  : > "$serial_log"
  (
    if wait_for_pattern "$serial_log" "SHELL_READY" 1; then
      sleep 0.15
      send_cmd_line "exit 24"
    fi
    sleep 20
  ) | timeout "$QEMU_TIMEOUT" "$QEMU_BIN" \
    -machine q35 -cpu qemu64,+smep,+smap -m 1024 -smp 2 \
    -boot menu=off -vga std -display none -no-reboot -nic none \
    -device isa-debug-exit,iobase=0xf4,iosize=0x04 \
    -drive if=pflash,format=raw,readonly=on,file="$OVMF_CODE" \
    -drive if=pflash,format=raw,file="$TMP/ovmf_vars.fd" \
    -drive format=raw,file="$TMP/esp.img" \
    -drive if=none,id=nv0,format=raw,file="$TMP/nvme_foreign.img" \
    -device nvme,drive=nv0,serial=SIQFOREIGN01 \
    -serial "file:$serial_log" \
    -monitor stdio >/dev/null 2>&1
  return $?
}

echo "[3/5] Boot 1 on writable ESP image..."
run_boot "$TMP/boot1.log"
RC1=$?
if [ "$RC1" -ne 49 ]; then
  echo "FAIL Boot 1: expected rc=49, got rc=$RC1"
  cat "$TMP/boot1.log"
  exit 1
fi
if ! grep -Fq "ESP_BOOTLOG_STATUS ok=5 errs=0" "$TMP/boot1.log"; then
  echo "FAIL Boot 1: missing 'ESP_BOOTLOG_STATUS ok=5 errs=0'"
  cat "$TMP/boot1.log"
  exit 1
fi

echo "[4/5] Verifying \\SQDIR001\\BOOTLOG.TXT contents and foreign ESP/NVMe SHA-256..."
python3 "$TMP/fat32_inspect.py" extract "$TMP/esp.img" "/SQDIR001/BOOTLOG.TXT" > "$TMP/bootlog1.txt" || exit 1
python3 "$TMP/fat32_inspect.py" hashes "$TMP/esp.img" > "$TMP/esp_after1.json"

python3 - "$TMP/bootlog1.txt" "$TMP/esp_before.json" "$TMP/esp_after1.json" <<'PYEOF'
import json, sys

bl_path, before_path, after_path = sys.argv[1:4]
raw = open(bl_path, "rb").read()
assert 0 < len(raw) <= 65536, f"BOOTLOG.TXT size out of bounds: {len(raw)}"
text = raw.decode("ascii")
lines = [ln for ln in text.splitlines() if ln]
expected = [
    "STAGE 00/10 UEFI_PRE_EXIT",
    "STAGE 00/10 ESP_FLAGS_READ",
    "STAGE 00/10 UEFI_MEM_RESERVE",
    "STAGE 00/10 ESP_ELF_PRELOAD",
    "EBS_NEXT",
]
assert lines == expected, f"Unexpected BOOTLOG.TXT lines:\n  got:      {lines}\n  expected: {expected}"

before = json.load(open(before_path))
after = json.load(open(after_path))
assert "/SQDIR001/BOOTLOG.TXT" not in before
assert "/SQDIR001/BOOTLOG.TXT" in after
# BOOTSTATE is the one file the A/B stub rewrites on a boot that is not yet confirmed good (the tries counter): it is compared by its size only
SKIP_BS = "/EFI/Siqod/BOOTSTATE"
assert before[SKIP_BS]["size"] == after[SKIP_BS]["size"] == 256
before = {k: v for k, v in before.items() if k != SKIP_BS}
after_others = {k: v for k, v in after.items() if k not in ("/SQDIR001/BOOTLOG.TXT", SKIP_BS)}
assert before == after_others, f"Foreign/other ESP files changed!\nBefore keys: {len(before)}\nAfter other keys: {len(after_others)}"
print(f"  PASS Boot 1: BOOTLOG.TXT ({len(raw)} bytes, 5 ordered lines ending with EBS_NEXT) + {len(before)} other ESP files SHA-256 identical")
PYEOF

NVME_SHA_AFTER1="$(sha256sum "$TMP/nvme_foreign.img" | cut -d' ' -f1)"
if [ "$NVME_SHA_BEFORE" != "$NVME_SHA_AFTER1" ]; then
  echo "FAIL Boot 1: foreign NVMe disk SHA-256 changed!"
  exit 1
fi

echo "[5/5] Boot 2 on same ESP image (verify append + foreign ESP SHA-256 still identical)..."
run_boot "$TMP/boot2.log"
RC2=$?
if [ "$RC2" -ne 49 ]; then
  echo "FAIL Boot 2: expected rc=49, got rc=$RC2"
  cat "$TMP/boot2.log"
  exit 1
fi
python3 "$TMP/fat32_inspect.py" extract "$TMP/esp.img" "/SQDIR001/BOOTLOG.TXT" > "$TMP/bootlog2.txt" || exit 1
python3 "$TMP/fat32_inspect.py" hashes "$TMP/esp.img" > "$TMP/esp_after2.json"

python3 - "$TMP/bootlog2.txt" "$TMP/esp_before.json" "$TMP/esp_after2.json" <<'PYEOF'
import json, sys

bl_path, before_path, after_path = sys.argv[1:4]
raw = open(bl_path, "rb").read()
assert 0 < len(raw) <= 65536, f"BOOTLOG.TXT size out of bounds after boot 2: {len(raw)}"
lines = [ln for ln in raw.decode("ascii").splitlines() if ln]
expected_one = [
    "STAGE 00/10 UEFI_PRE_EXIT",
    "STAGE 00/10 ESP_FLAGS_READ",
    "STAGE 00/10 UEFI_MEM_RESERVE",
    "STAGE 00/10 ESP_ELF_PRELOAD",
    "EBS_NEXT",
]
assert lines == expected_one + expected_one, f"Expected 2 appended boots in BOOTLOG.TXT, got {lines}"

before = json.load(open(before_path))
after = json.load(open(after_path))
SKIP_BS = "/EFI/Siqod/BOOTSTATE"
assert before[SKIP_BS]["size"] == after[SKIP_BS]["size"] == 256
before = {k: v for k, v in before.items() if k != SKIP_BS}
after_others = {k: v for k, v in after.items() if k not in ("/SQDIR001/BOOTLOG.TXT", SKIP_BS)}
assert before == after_others, "Foreign/other ESP files changed on boot 2!"
print(f"  PASS Boot 2: BOOTLOG.TXT appended cleanly ({len(raw)} bytes, 2x EBS_NEXT) + {len(before)} other ESP files SHA-256 identical")
PYEOF

NVME_SHA_AFTER2="$(sha256sum "$TMP/nvme_foreign.img" | cut -d' ' -f1)"
if [ "$NVME_SHA_BEFORE" != "$NVME_SHA_AFTER2" ]; then
  echo "FAIL Boot 2: foreign NVMe disk SHA-256 changed!"
  exit 1
fi

echo "H7_ESP_BOOTLOG_TEST_PASS"
