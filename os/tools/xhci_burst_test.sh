#!/usr/bin/env bash
# Regression test for xHCI HID keyboard burst input (no dropped keys or stuck Shift).
# Exercises fast back-to-back QEMU `sendkey` bursts (no pause between keys) across q35/pc single and
# dual xHCI topologies (the matrix rows M06, M11 and M40) where a PS/2 i8042 is also present.
# Two faults made the first keys of a line vanish: the keyboard endpoint had one transfer queued
# (the controller stops polling it when the kernel is late), and the shell read fell into a 1.5 million
# step PS/2 spin while the xHCI event ring was not read. A tree with either one back fails here.
#
# The ESP is a file image booted with snapshot=on (never a `fat:rw:` directory), so the boot log and the
# A/B boot state the kernel writes are thrown away with the run.
#
# Usage:
#   bash os/tools/xhci_burst_test.sh [--esp-img PATH] [--rounds N] [--hold MS] [--tail-hold MS] [--rows M06,M11,M40]
# One QEMU at a time under the flock slot of SIQ_QEMU_LOCK (as the other QEMU scripts).
set -u

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"

ESP_IMG=""
ROUNDS=5
HOLD_MS=5
TAIL_HOLD_MS=8
ROWS="M06,M11,M40"

while [ "$#" -gt 0 ]; do
  case "$1" in
    --esp-img)
      ESP_IMG="$2"; shift 2 ;;
    --rounds)
      ROUNDS="$2"; shift 2 ;;
    --hold)
      HOLD_MS="$2"; shift 2 ;;
    --tail-hold)
      TAIL_HOLD_MS="$2"; shift 2 ;;
    --rows)
      ROWS="$2"; shift 2 ;;
    -h|--help)
      sed -n '1,16p' "$0"
      exit 0 ;;
    *)
      echo "ERR: unknown argument: $1" >&2
      exit 2 ;;
  esac
done

if [ "${SIQ_SKIP_ROOT_CHECK:-0}" != "1" ] && [ ! -d /root/.siq ]; then
  echo "ERR: /root/.siq directory missing (set SIQ_SKIP_ROOT_CHECK=1 to override)" >&2
  exit 10
fi

QEMU_BIN="${QEMU_BIN:-/usr/bin/qemu-system-x86_64}"
OVMF_CODE="${OVMF_CODE:-/usr/share/OVMF/OVMF_CODE_4M.fd}"
OVMF_VARS="${OVMF_VARS:-/usr/share/OVMF/OVMF_VARS_4M.fd}"
LOCK_FILE="${SIQ_QEMU_LOCK:-/root/linux-slot.lock}"
LOCK_WAIT="${SIQ_QEMU_LOCK_WAIT:-600}"
QEMU_TIMEOUT="${SIQ_QEMU_TIMEOUT:-90}"

for req in "$QEMU_BIN" "$OVMF_CODE" "$OVMF_VARS"; do
  if [ ! -e "$req" ]; then
    echo "ERR: missing prerequisite $req" >&2
    exit 10
  fi
done

TMP="$(mktemp -d /tmp/siq_xhci_burst_XXXXXX)"
cleanup() {
  python3 -I -c 'import shutil, sys; shutil.rmtree(sys.argv[1], ignore_errors=True)' "$TMP" 2>/dev/null || true
}
trap cleanup EXIT

if [ -z "$ESP_IMG" ]; then
  ESP_IMG="$TMP/siqodos-esp.img"
  echo "[xhci_burst] Building ESP image..."
  bash "$REPO_ROOT/os/tools/make_esp_image.sh" "$ESP_IMG" >/dev/null || exit 11
fi

if [ ! -f "$ESP_IMG" ]; then
  echo "ERR: ESP image not found: $ESP_IMG" >&2
  exit 2
fi

wait_for_ready_count() {
  local log="$1" want="$2" max_ticks="${3:-500}"
  local i=0
  while [ "$i" -lt "$max_ticks" ]; do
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

# The first line is typed at the pace of HOLD_MS (the key is held that long, in QEMU's time): the
# faster the keys come the more of them reach the controller while the kernel is busy elsewhere. The
# later lines use TAIL_HOLD_MS, a pace a healthy tree keeps up with (the USB keyboard model drops
# events when more than 16 wait for the controller's next poll, with or without the fix).
send_burst_line() {
  local line="$1" hold="${2:-$TAIL_HOLD_MS}"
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
    printf "sendkey %s %s\n" "$key" "$hold"
    idx=$((idx + 1))
  done
  printf "sendkey ret %s\n" "$hold"
  sleep 0.15
}

PASS=0
FAIL=0
TOTAL=0

run_case() {
  local label="$1" machine="$2" ram="$3" cpus="$4" input="$5" round="$6"
  local tag="${label}_r${round}"
  local log="$TMP/${tag}.log"
  local vars="$TMP/ovmf_${tag}.fd"
  cp "$OVMF_VARS" "$vars"
  : > "$log"

  local args=(
    -machine "$machine"
    -cpu "qemu64,+smep,+smap"
    -smp "$cpus"
    -m "$ram"
    -boot menu=off
    -device "VGA,edid=on,xres=1024,yres=768,vgamem_mb=32"
    -display none
    -no-reboot
    -drive "if=pflash,format=raw,readonly=on,file=$OVMF_CODE"
    -drive "if=pflash,format=raw,file=$vars"
    -drive "format=raw,file=$ESP_IMG,snapshot=on"
    -nic none
    -device isa-debug-exit,iobase=0xf4,iosize=0x04
    -serial "file:$log"
  )
  case "$input" in
    xhci)
      args+=( -device "qemu-xhci,id=xhci0" -device "usb-kbd,bus=xhci0.0" )
      ;;
    xhci2-kbd2)
      args+=( -device "qemu-xhci,id=x1" -device "usb-mouse,bus=x1.0" -device "qemu-xhci,id=x2" -device "usb-kbd,bus=x2.0" )
      ;;
  esac

  (
    exec 9>"$LOCK_FILE"
    flock -w "$LOCK_WAIT" 9 || exit 13
    local mon_in="$TMP/mon_${tag}.in"
    local mon_out="$TMP/mon_${tag}.out"
    mkfifo "$mon_in" "$mon_out"
    timeout "$QEMU_TIMEOUT" "$QEMU_BIN" "${args[@]}" -monitor "pipe:$TMP/mon_${tag}" >/dev/null 2>&1 &
    local qpid=$!
    exec 8<"$mon_out"
    {
      if wait_for_ready_count "$log" 1 500; then
        sleep 0.3
        send_burst_line "echo mat_ok" "$HOLD_MS"
        if wait_for_ready_count "$log" 2 120; then
          sleep 0.2
          send_burst_line "echo burst_0123456789_ok"
          if wait_for_ready_count "$log" 3 120; then
            sleep 0.2
            send_burst_line "exit 24"
            sleep 0.5
          else
            send_burst_line "exit 24"
            sleep 0.5
          fi
        else
          send_burst_line "exit 24"
          sleep 0.5
        fi
      fi
      sleep 0.5
      printf "quit\n"
    } > "$mon_in" &
    local wpid=$!
    wait "$qpid"
    local qrc=$?
    kill "$wpid" 2>/dev/null || true
    wait "$wpid" 2>/dev/null || true
    exec 8<&-
    rm -f "$mon_in" "$mon_out"
    exit "$qrc"
  )
  local rc=$?
  TOTAL=$((TOTAL + 1))

  if [ "$rc" -eq 49 ] && grep -Fxq "mat_ok" "$log" && grep -Fxq "burst_0123456789_ok" "$log"; then
    PASS=$((PASS + 1))
    echo "  PASS $tag (rc=$rc)"
  else
    FAIL=$((FAIL + 1))
    local snippet
    snippet="$(grep -A 6 "SHELL_READY" "$log" | tr '\n' '|' | sed 's/|$//')"
    echo "  FAIL $tag (rc=$rc) [$snippet]"
  fi
}

echo "[xhci_burst] ESP=$ESP_IMG ROUNDS=$ROUNDS"
for row in "M06:q35:1024:2:xhci" "M11:pc:2048:2:xhci" "M40:pc:1024:2:xhci2-kbd2"; do
  IFS=: read -r label machine ram cpus input <<< "$row"
  case ",$ROWS," in *",$label,"*) ;; *) continue ;; esac
  for r in $(seq 1 "$ROUNDS"); do
    run_case "$label" "$machine" "$ram" "$cpus" "$input" "$r"
  done
done

echo "=== xHCI Burst Regression Summary: $PASS/$TOTAL PASS, $FAIL FAIL ==="
if [ "$FAIL" -gt 0 ]; then
  exit 1
fi
exit 0
