#!/usr/bin/env bash
# Single QEMU+OVMF UEFI boot smoke test for CI and local verification.
#
# - Uses KVM (`-enable-kvm -cpu host`) when `/dev/kvm` is accessible, otherwise
#   falls back to software emulation (`-accel tcg -cpu qemu64,+smep,+smap`).
# - Waits for the pure-ASCII serial boot completion marker (`SHELL_READY`, matching
#   `os/tools/bootpath_test.sh` and `os/tools/verify_esp_image.sh`).
# - Saves the sanitized pure-ASCII COM1 serial log to `--log` (default: ./ci-smoke-serial.log).
# - Exits 0 if the marker is seen before timeout, 1 otherwise.
#
# Usage:
#   bash os/tools/cloud/ci_smoke.sh [OPTIONS]
#
# Options:
#   --image PATH        Boot an existing GPT/ESP raw disk image (default: build via make_esp_image.sh)
#   --log PATH          Destination path for pure-ASCII serial log (default: ./ci-smoke-serial.log)
#   --accel MODE        Acceleration mode: auto | kvm | tcg (default: auto, or SIQ_ACCEL)
#   --marker STRING     Boot completion marker to wait for (default: SHELL_READY)
#   --timeout SECS      Timeout in seconds (default: 60 for KVM, 180 for TCG)
#   -h, --help          Show this help message
set -euo pipefail

IMG_PATH=""
OUT_LOG="${SIQ_SMOKE_LOG:-./ci-smoke-serial.log}"
ACCEL_MODE="${SIQ_ACCEL:-auto}"
MARKER="${SIQ_BOOT_MARKER:-SHELL_READY}"
USER_TIMEOUT="${SIQ_SMOKE_TIMEOUT:-}"

usage() {
  sed -n '2,20p' "$0" | sed 's/^# \{0,1\}//'
}

while [ "$#" -gt 0 ]; do
  case "$1" in
    -h|--help)
      usage
      exit 0
      ;;
    --image)
      [ "$#" -ge 2 ] || { echo "ERR: --image requires a path" >&2; exit 2; }
      IMG_PATH="$2"
      shift 2
      ;;
    --log)
      [ "$#" -ge 2 ] || { echo "ERR: --log requires a path" >&2; exit 2; }
      OUT_LOG="$2"
      shift 2
      ;;
    --accel)
      [ "$#" -ge 2 ] || { echo "ERR: --accel requires auto|kvm|tcg" >&2; exit 2; }
      ACCEL_MODE="$2"
      shift 2
      ;;
    --marker)
      [ "$#" -ge 2 ] || { echo "ERR: --marker requires a string" >&2; exit 2; }
      MARKER="$2"
      shift 2
      ;;
    --timeout)
      [ "$#" -ge 2 ] || { echo "ERR: --timeout requires seconds" >&2; exit 2; }
      USER_TIMEOUT="$2"
      shift 2
      ;;
    *)
      echo "ERR: unknown argument: $1" >&2
      usage >&2
      exit 2
      ;;
  esac
done

case "$ACCEL_MODE" in
  auto|kvm|tcg) ;;
  *)
    echo "ERR: --accel must be auto, kvm, or tcg (got: $ACCEL_MODE)" >&2
    exit 2
    ;;
esac

QEMU_BIN="${QEMU_BIN:-$(command -v qemu-system-x86_64 || true)}"
if [ -z "$QEMU_BIN" ] || [ ! -x "$QEMU_BIN" ]; then
  echo "ERR: qemu-system-x86_64 not found (set QEMU_BIN or install qemu-system-x86)" >&2
  exit 10
fi

# Locate OVMF code and vars firmware images (Ubuntu 24.04 uses *_4M.fd).
OVMF_CODE="${OVMF_CODE:-}"
OVMF_VARS="${OVMF_VARS:-}"
if [ -z "$OVMF_CODE" ]; then
  for p in /usr/share/OVMF/OVMF_CODE_4M.fd /usr/share/OVMF/OVMF_CODE.fd; do
    if [ -f "$p" ]; then OVMF_CODE="$p"; break; fi
  done
fi
if [ -z "$OVMF_VARS" ]; then
  for p in /usr/share/OVMF/OVMF_VARS_4M.fd /usr/share/OVMF/OVMF_VARS.fd; do
    if [ -f "$p" ]; then OVMF_VARS="$p"; break; fi
  done
fi
if [ -z "$OVMF_CODE" ] || [ ! -f "$OVMF_CODE" ] || [ -z "$OVMF_VARS" ] || [ ! -f "$OVMF_VARS" ]; then
  echo "ERR: OVMF firmware files not found (install ovmf or set OVMF_CODE and OVMF_VARS)" >&2
  exit 10
fi

# Resolve acceleration mode and default timeout (longer for TCG).
USE_KVM=0
if [ "$ACCEL_MODE" = "kvm" ]; then
  if [ ! -r /dev/kvm ] || [ ! -w /dev/kvm ]; then
    echo "ERR: --accel kvm requested, but /dev/kvm is not readable/writable" >&2
    exit 10
  fi
  USE_KVM=1
elif [ "$ACCEL_MODE" = "auto" ]; then
  if [ -r /dev/kvm ] && [ -w /dev/kvm ]; then
    USE_KVM=1
  fi
fi

if [ "$USE_KVM" -eq 1 ]; then
  ACCEL_LABEL="kvm"
  ACCEL_ARGS=(-enable-kvm -cpu host)
  TIMEOUT_SECS="${USER_TIMEOUT:-60}"
else
  ACCEL_LABEL="tcg"
  ACCEL_ARGS=(-accel tcg -cpu "qemu64,+smep,+smap")
  TIMEOUT_SECS="${USER_TIMEOUT:-180}"
fi

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/../../.." && pwd)"

WORK_DIR="$(mktemp -d)"
cleanup() {
  rm -f "$WORK_DIR/esp.img" "$WORK_DIR/esp.img.files.txt" "$WORK_DIR/esp.img.sha256"
  rm -f "$WORK_DIR/OVMF_VARS.fd" "$WORK_DIR/serial.raw"
  rm -f "$WORK_DIR/mon.in" "$WORK_DIR/mon.out"
  rmdir "$WORK_DIR" 2>/dev/null || true
}
trap cleanup EXIT

if [ -z "$IMG_PATH" ]; then
  echo "[1/2] Building UEFI ESP image via os/tools/make_esp_image.sh..."
  IMG_PATH="$WORK_DIR/esp.img"
  bash "$REPO_ROOT/os/tools/make_esp_image.sh" "$IMG_PATH" >/dev/null
else
  if [ ! -f "$IMG_PATH" ]; then
    echo "ERR: image file not found: $IMG_PATH" >&2
    exit 2
  fi
fi

cp "$OVMF_VARS" "$WORK_DIR/OVMF_VARS.fd"
RAW_LOG="$WORK_DIR/serial.raw"
: > "$RAW_LOG"
mkfifo "$WORK_DIR/mon.in" "$WORK_DIR/mon.out"

# Acquire shared QEMU slot lock when requested (or in WSL environments with /root/.siq).
LOCK_FILE="${SIQ_QEMU_LOCK:-}"
if [ -z "$LOCK_FILE" ] && [ -d /root/.siq ]; then
  LOCK_FILE="/root/linux-slot.lock"
fi
LOCK_WAIT="${SIQ_QEMU_LOCK_WAIT:-600}"
if [ -n "$LOCK_FILE" ] && [ "${SIQ_QEMU_LOCK_HELD:-0}" != "1" ]; then
  exec 9>"$LOCK_FILE"
  flock -w "$LOCK_WAIT" 9 || { echo "ERR: flock timeout on $LOCK_FILE" >&2; exit 13; }
fi

echo "[2/2] Booting QEMU+OVMF (accel=${ACCEL_LABEL}, timeout=${TIMEOUT_SECS}s, marker='${MARKER}')..."
START_TS="$(date +%s)"

(
  timeout "$TIMEOUT_SECS" "$QEMU_BIN" \
    -machine q35 \
    "${ACCEL_ARGS[@]}" \
    -m 1024 \
    -smp 2 \
    -boot menu=off \
    -device "VGA,edid=on,xres=800,yres=600,vgamem_mb=32" \
    -display none \
    -nic none \
    -no-reboot \
    -drive "if=pflash,format=raw,readonly=on,file=$OVMF_CODE" \
    -drive "if=pflash,format=raw,file=$WORK_DIR/OVMF_VARS.fd" \
    -drive "format=raw,file=$IMG_PATH,snapshot=on" \
    -serial "file:$RAW_LOG" \
    -monitor "pipe:$WORK_DIR/mon" >/dev/null 2>&1 &
  qpid=$!
  exec 8<"$WORK_DIR/mon.out"
  {
    ticks=$((TIMEOUT_SECS * 10))
    i=0
    while [ "$i" -lt "$ticks" ]; do
      if grep -aFq -- "$MARKER" "$RAW_LOG" 2>/dev/null; then
        sleep 0.3
        break
      fi
      if ! kill -0 "$qpid" 2>/dev/null; then
        break
      fi
      sleep 0.1
      i=$((i + 1))
    done
    printf "quit\n"
    sleep 1
  } > "$WORK_DIR/mon.in" &
  wpid=$!
  wait "$qpid" || true
  kill "$wpid" 2>/dev/null || true
  wait "$wpid" 2>/dev/null || true
  exec 8<&-
)

END_TS="$(date +%s)"
ELAPSED=$((END_TS - START_TS))

# Sanitize serial log to pure ASCII (printable 0x20-0x7E, tab, newline; strip CR and NUL/ANSI).
mkdir -p "$(dirname "$OUT_LOG")"
tr -d '\r' < "$RAW_LOG" | LC_ALL=C tr -cd '\11\12\40-\176' > "$OUT_LOG"

if grep -Fq -- "$MARKER" "$OUT_LOG"; then
  LINES="$(wc -l < "$OUT_LOG" | tr -d '[:space:]')"
  echo "CI_SMOKE_OK: accel=${ACCEL_LABEL} elapsed=${ELAPSED}s marker='${MARKER}' lines=${LINES} log=${OUT_LOG}"
  exit 0
else
  echo "CI_SMOKE_FAIL: accel=${ACCEL_LABEL} elapsed=${ELAPSED}s marker='${MARKER}' not found; log=${OUT_LOG}" >&2
  echo "--- last 40 lines of serial log ---" >&2
  tail -n 40 "$OUT_LOG" >&2 || true
  exit 1
fi
