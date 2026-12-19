#!/usr/bin/env bash
# Verify a SiqodOS FAT32 ESP .img file under QEMU+OVMF (WSL Ubuntu).
# Patterned after os/tools/phase13_test.sh and os/tools/phase15_test.sh (without modifying them).
#
# What it verifies:
#   1. Boots the FAT32 ESP .img file directly via OVMF (`-drive format=raw,file=...,snapshot=on`)
#      with NO virtio-blk data disk and NO NIC (`-nic none`), simulating first-contact real-PC boot.
#   2. Attaches a protected NVMe disk (protective MBR 0x55AA + sentinel) and confirms PartitionGate
#      refuses writes (`NVME_RO_PROBE_OK`, `gate=none`, `bm=restored`, no `NVME_CASFS_OK`, sentinel intact).
#   3. Verifies expected Phase 13 boot and ESP ELF-loading markers on COM1 serial output
#      (`[1 INFO] SiqodOS Phase 13 kernel up`, `ECAM_OK`, `MEM_SUMMARY`, `ESP_ELF_LOAD_OK`,
#       `NVME_RO_PROBE_OK` with `gate=none` & `bm=restored`, `LAPIC_CALIB_OK`, `RNG_ENTROPY_OK`,
#       `NET_NONE`, `SMP_NCORE_ATOMIC_OK`, `SMP_4CORE_ATOMIC_OK`, `SCHED_QOS_AGING_OK`, `SHELL_READY`).
#   4. Types `echo esp_ok`, runs `run desktop_srv` to verify ESP-preloaded `desktop_srv` starts
#      (`CLIENT_RED_OK`, `UI_DESK_FOCUS_NOTEPAD`), returns to `SHELL_READY`, then `exit 24`
#      (qemu-exit 49), and verifies the GOP top-right Stage Banner in a `screendump` PPM.
#      (Full Phase 15 interactive notepad typing/PPM test lives in `os/tools/phase15_test.sh`.)
#
# Usage:
#   bash os/tools/verify_esp_image.sh [PATH/TO/siqodos-esp.img]
#   (If omitted, builds a temporary ESP image via os/tools/make_esp_image.sh and verifies it.)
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
LOCK_WAIT="${SIQ_QEMU_LOCK_WAIT:-600}"
QEMU_TIMEOUT="${SIQ_QEMU_TIMEOUT:-180}"

for req in "$QEMU_BIN" "$OVMF_CODE" "$OVMF_VARS"; do
  if [ ! -e "$req" ]; then
    echo "ERR: missing prerequisite $req" >&2
    exit 10
  fi
done

if ! command -v python3 >/dev/null 2>&1; then
  echo "ERR: python3 is required" >&2
  exit 10
fi

if [ "$#" -gt 1 ]; then
  echo "Usage: bash os/tools/verify_esp_image.sh [ESP_IMAGE.img]" >&2
  exit 2
fi

ESP_IMG="${1:-}"
if [ -n "$ESP_IMG" ]; then
  case "$ESP_IMG" in
    /dev/*|/proc/*|/sys/*|\\\\.\\*|//./*)
      echo "ERR: refusing to open device/system path: $ESP_IMG" >&2
      exit 3
      ;;
  esac
  if [ -b "$ESP_IMG" ] || [ -c "$ESP_IMG" ]; then
    echo "ERR: refusing to open block/character device: $ESP_IMG" >&2
    exit 3
  fi
  if [ ! -f "$ESP_IMG" ]; then
    echo "ERR: ESP image file not found: $ESP_IMG" >&2
    exit 2
  fi
fi

TMP="$(mktemp -d)"
cleanup() {
  rm -rf "$TMP" 2>/dev/null || true
}
trap cleanup EXIT

if [ -z "$ESP_IMG" ]; then
  echo "[1/4] No image path supplied; building temporary ESP image via make_esp_image.sh..."
  ESP_IMG="$TMP/siqodos-esp.img"
  bash "$REPO_ROOT/os/tools/make_esp_image.sh" "$ESP_IMG" || exit 11
else
  echo "[1/4] Using existing ESP image: $ESP_IMG"
  if command -v sha256sum >/dev/null 2>&1; then
    sha256sum "$ESP_IMG"
  fi
fi

cp "$OVMF_VARS" "$TMP/ovmf_vars.fd"

# Create a protected NVMe image (0x55AA protective MBR + sentinel) to verify read-only safety.
python3 - "$TMP/nvme_prot.img" <<'PYEOF'
import sys
buf = bytearray(4 * 1024 * 1024)
buf[0:17] = b"SIQOD_PROTECT_ESP"
buf[510] = 0x55
buf[511] = 0xAA
with open(sys.argv[1], "wb") as f:
    f.write(buf)
PYEOF

exec 9>"$LOCK_FILE"
flock -w "$LOCK_WAIT" 9 || { echo "ERR: flock timeout on $LOCK_FILE" >&2; exit 13; }

wait_for_ready_count() {
  local log="$1"
  local want="$2"
  local i=0
  while [ "$i" -lt 900 ]; do
    local c
    c=$(grep -c "SHELL_READY" "$log" 2>/dev/null || true)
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
    sleep 0.06
    idx=$((idx + 1))
  done
  printf "sendkey ret\n"
  sleep 0.15
}

check_line() {
  local log="$1"
  local pat="$2"
  local code="$3"
  if ! grep -Fq "$pat" "$log"; then
    echo "FAIL (exit $code): missing expected pattern '$pat' in $log" >&2
    cat "$log" >&2
    exit "$code"
  fi
}

wait_for_pattern() {
  local log="$1"
  local pat="$2"
  local max_ticks="$3"
  local i=0
  while [ "$i" -lt "$max_ticks" ]; do
    if grep -Fq "$pat" "$log" 2>/dev/null; then
      return 0
    fi
    sleep 0.1
    i=$((i + 1))
  done
  return 1
}

echo "[2/4] Booting ESP image in QEMU+OVMF (q35, 512M, 4 CPUs, -nic none, protected NVMe, snapshot=on)..."
LOG="$TMP/verify_esp.log"
PPM="$TMP/verify_esp.ppm"
: > "$LOG"

(
  if wait_for_ready_count "$LOG" 1; then
    sleep 0.2
    printf "screendump %s\n" "$PPM"
    sleep 0.3
    send_cmd_line "echo esp_ok"
    if wait_for_ready_count "$LOG" 2; then
      sleep 0.2
      send_cmd_line "run desktop_srv"
      if wait_for_ready_count "$LOG" 3; then
        sleep 0.2
        send_cmd_line "exit 24"
      fi
    fi
  fi
  sleep 30
) | timeout "$QEMU_TIMEOUT" "$QEMU_BIN" \
  -machine q35 -cpu "qemu64,+smep,+smap" -smp 4 -m 512 \
  -boot menu=off -vga std -display none -no-reboot \
  -drive "if=pflash,format=raw,readonly=on,file=$OVMF_CODE" \
  -drive "if=pflash,format=raw,file=$TMP/ovmf_vars.fd" \
  -drive "format=raw,file=$ESP_IMG,snapshot=on" \
  -drive "file=$TMP/nvme_prot.img,format=raw,if=none,id=nvp" \
  -device "nvme,serial=espprot0,drive=nvp" \
  -nic none \
  -device isa-debug-exit,iobase=0xf4,iosize=0x04 \
  -serial "file:$LOG" \
  -monitor stdio >/dev/null 2>&1
RC=$?

echo "=== ESP Image QEMU+OVMF Verification (qemu-exit: $RC) ==="
cat "$LOG"

if [ "$RC" -ne 49 ]; then
  echo "FAIL (exit 20): expected qemu-exit 49, got $RC" >&2
  exit 20
fi

echo "[3/4] Verifying Phase 13/15 serial markers and PartitionGate read-only disk safety..."
check_line "$LOG" "[1 INFO] SiqodOS Phase 13 kernel up" 21
check_line "$LOG" "ECAM_OK" 22
check_line "$LOG" "MEM_SUMMARY" 23
check_line "$LOG" "ESP_ELF_LOAD_OK" 24
check_line "$LOG" "NVME_RO_PROBE_OK" 25
if ! grep -F "NVME_RO_PROBE_OK" "$LOG" | grep -Fq "gate=none"; then
  echo "FAIL (exit 25): NVME_RO_PROBE_OK missing gate=none (PartitionGate did not refuse protected disk)" >&2
  exit 25
fi
if ! grep -F "NVME_RO_PROBE_OK" "$LOG" | grep -Fq "bm=restored"; then
  echo "FAIL (exit 25): NVME_RO_PROBE_OK missing bm=restored (bus mastering not restored)" >&2
  exit 25
fi
check_line "$LOG" "AHCI_RO_PROBE_OK" 25
if ! grep -F "AHCI_RO_PROBE_OK" "$LOG" | grep -Fq "gate=none"; then
  echo "FAIL (exit 25): AHCI_RO_PROBE_OK missing gate=none (PartitionGate did not refuse AHCI disk)" >&2
  exit 25
fi
if ! grep -F "AHCI_RO_PROBE_OK" "$LOG" | grep -Fq "bm=restored"; then
  echo "FAIL (exit 25): AHCI_RO_PROBE_OK missing bm=restored (bus mastering not restored)" >&2
  exit 25
fi
check_line "$LOG" "KBD_PS2_FALLBACK_OK" 25
check_line "$LOG" "LAPIC_CALIB_OK" 26
check_line "$LOG" "RNG_ENTROPY_OK" 27
check_line "$LOG" "NET_NONE" 28
check_line "$LOG" "SMP_NCORE_ATOMIC_OK cpus=4" 29
check_line "$LOG" "SMP_4CORE_ATOMIC_OK" 29
check_line "$LOG" "SCHED_QOS_AGING_OK" 30
check_line "$LOG" "SHELL_READY" 31
check_line "$LOG" "esp_ok" 32
check_line "$LOG" "CLIENT_RED_OK" 37
check_line "$LOG" "UI_DESK_FOCUS_NOTEPAD" 38
check_line "$LOG" "SHELL_BOOT1_PASS" 39
check_line "$LOG" "PHASE6_BOOT1_PASS" 40

if grep -Fq "NVME_CASFS_OK" "$LOG"; then
  echo "FAIL (exit 33): P0 safety violation! PartitionGate allowed write on protected NVMe!" >&2
  exit 33
fi

python3 - "$TMP/nvme_prot.img" <<'PYEOF' || exit 34
import sys
data = open(sys.argv[1], "rb").read(512)
assert data[0:17] == b"SIQOD_PROTECT_ESP", "P0 violation: NVMe sentinel overwritten!"
assert data[510] == 0x55 and data[511] == 0xAA, "P0 violation: NVMe MBR signature overwritten!"
print("NVME_SENTINEL_INTACT_OK")
PYEOF

echo "[4/4] Verifying GOP top-right Stage Banner in QEMU screendump PPM..."
if [ ! -s "$PPM" ]; then
  echo "FAIL (exit 35): screendump PPM missing or empty" >&2
  exit 35
fi

python3 - "$PPM" <<'PYEOF' || exit 36
import sys
raw = open(sys.argv[1], "rb").read()
lines, pos = [], 0
while len(lines) < 3:
    nl = raw.index(b"\n", pos)
    line = raw[pos:nl].strip()
    pos = nl + 1
    if not line.startswith(b"#"):
        lines.append(line)
w, h = map(int, lines[1].split())
px = raw[pos:]
banner_hits = 0
for y in range(8, 24):
    for x in range(w - 312, w - 8):
        o = (y * w + x) * 3
        r, g, b = px[o], px[o + 1], px[o + 2]
        if (r, g, b) == (30, 41, 59) or (r, g, b) == (124, 196, 255):
            banner_hits += 1
assert banner_hits > 1000, f"stage banner missing (hits={banner_hits})"
print(f"STAGE_BANNER_PPM_OK ({w}x{h}, banner_px={banner_hits})")
PYEOF

echo "PASS: SiqodOS ESP image verified cleanly under QEMU+OVMF!"
exit 0
