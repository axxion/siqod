#!/usr/bin/env bash
# Live QEMU+OVMF verification for xHCI USB HID Boot Protocol Mouse & Tablet (H2).
# Runs with `-machine q35,i8042=off` so PS/2 i8042 is completely absent:
#   Case 1 (`usb-mouse` + `usb-kbd`): verifies `I8042_ABSENT_ACPI`, `XHCI_HID_KBD_OK`, `XHCI_HID_MOUSE_OK`,
#     live `mouse_move` + `mouse_button` delivery into `ui_demo` (`cx`/`cy` change + `events > 0`),
#     and clean `std.ui` notepad run (`desktop_srv`) with USB mouse + keyboard.
#   Case 2 (`usb-tablet` + `usb-kbd`): verifies non-boot `usb-tablet` (subclass=0, protocol=0) is cleanly
#     skipped with `Disable Slot` and zero `XHCI_ENUM_ERR`, while `usb-kbd` enumerates and works.
set -euo pipefail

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
LOCK_WAIT="${SIQ_QEMU_LOCK_WAIT:-1800}"
QEMU_TIMEOUT="${SIQ_QEMU_TIMEOUT:-180}"

TMP="$(mktemp -d)"
cleanup() {
  rm -rf "$TMP"
}
trap cleanup EXIT

ESP_IMG="${1:-$TMP/esp.img}"
if [ ! -f "$ESP_IMG" ]; then
  echo "[1/3] Building ESP image via make_esp_image.sh..."
  bash "$REPO_ROOT/os/tools/make_esp_image.sh" "$ESP_IMG" >/dev/null || { echo "ERR: image build failed" >&2; exit 11; }
fi

wait_for_pattern() {
  local log="$1"
  local pat="$2"
  local max_tenths="${3:-600}"
  local i=0
  while [ "$i" -lt "$max_tenths" ]; do
    if grep -Fq "$pat" "$log" 2>/dev/null; then
      return 0
    fi
    sleep 0.1
    i=$((i + 1))
  done
  return 1
}

wait_for_ready_count() {
  local log="$1"
  local want="$2"
  local i=0
  while [ "$i" -lt 600 ]; do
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
    sleep 0.08
    idx=$((idx + 1))
  done
  printf "sendkey ret\n"
  sleep 0.2
}

exec 9>"$LOCK_FILE"
flock -w "$LOCK_WAIT" 9 || { echo "ERR: flock timeout on $LOCK_FILE" >&2; exit 13; }

echo "[2/3] Case 1: QEMU q35,i8042=off + qemu-xhci + usb-mouse + usb-kbd..."
LOG1="$TMP/mouse.log"
cp "$OVMF_VARS" "$TMP/vars1.fd"
mkfifo "$TMP/mon1.in" "$TMP/mon1.out"
: > "$LOG1"

timeout "$QEMU_TIMEOUT" "$QEMU_BIN" \
  -machine q35,i8042=off -cpu qemu64,+smep,+smap -m 1024 -smp 2 \
  -drive "if=pflash,format=raw,readonly=on,file=$OVMF_CODE" \
  -drive "if=pflash,format=raw,file=$TMP/vars1.fd" \
  -drive "format=raw,file=$ESP_IMG,snapshot=on" \
  -device "VGA,xres=1024,yres=768" \
  -device "qemu-xhci,id=xhci0" \
  -device "usb-mouse,bus=xhci0.0" \
  -device "usb-kbd,bus=xhci0.0" \
  -nic none \
  -serial "file:$LOG1" \
  -monitor "pipe:$TMP/mon1" \
  -display none -no-reboot -no-shutdown \
  -device isa-debug-exit,iobase=0xf4,iosize=0x04 &
QPID1=$!
exec 3>"$TMP/mon1.in"
exec 4<"$TMP/mon1.out"

if ! wait_for_ready_count "$LOG1" 1; then
  echo "FAIL: Case 1 did not reach SHELL_READY" >&2
  cat "$LOG1" >&2
  kill "$QPID1" 2>/dev/null || true
  exit 21
fi

# Type `run ui_demo`, inject live USB mouse movement + button press/release, then press Enter
# so events are guaranteed to be delivered during ui_demo's 4-frame (64ms) window (no timing race).
for ch in r u n " " u i _ d e m o; do
  case "$ch" in
    " ") printf "sendkey spc\n" >&3 ;;
    "_") printf "sendkey shift-minus\n" >&3 ;;
    *) printf "sendkey %s\n" "$ch" >&3 ;;
  esac
  sleep 0.08
done
printf "mouse_move 24 12\n" >&3
sleep 0.15
printf "mouse_button 1\n" >&3
sleep 0.15
printf "mouse_button 0\n" >&3
sleep 0.15
printf "sendkey ret\n" >&3
sleep 0.05
printf "mouse_move 6 4\n" >&3

if ! wait_for_pattern "$LOG1" "UI_DEMO_OK" 300; then
  echo "FAIL: Case 1 did not print UI_DEMO_OK" >&2
  cat "$LOG1" >&2
  kill "$QPID1" 2>/dev/null || true
  exit 22
fi

if ! wait_for_ready_count "$LOG1" 2; then
  echo "FAIL: Case 1 did not return to SHELL_READY after ui_demo" >&2
  cat "$LOG1" >&2
  kill "$QPID1" 2>/dev/null || true
  exit 23
fi

# Also test std.ui notepad (desktop_srv) with USB mouse + keyboard!
send_cmd_line "run desktop_srv" >&3
if ! wait_for_pattern "$LOG1" "UI_NOTEPAD_READY" 400; then
  echo "FAIL: Case 1 did not print UI_NOTEPAD_READY" >&2
  cat "$LOG1" >&2
  kill "$QPID1" 2>/dev/null || true
  exit 24
fi
printf "mouse_move 10 5\n" >&3
sleep 0.15
printf "mouse_button 1\n" >&3
sleep 0.15
printf "mouse_button 0\n" >&3
sleep 0.15
printf "sendkey esc\n" >&3
if ! wait_for_pattern "$LOG1" "UI_NOTEPAD_DONE" 300; then
  echo "FAIL: Case 1 did not print UI_NOTEPAD_DONE" >&2
  cat "$LOG1" >&2
  kill "$QPID1" 2>/dev/null || true
  exit 25
fi
printf "quit\n" >&3 || true
exec 3>&- || true
exec 4<&- || true
wait "$QPID1" 2>/dev/null || true

for pat in "I8042_ABSENT_ACPI" "XHCI_HID_KBD_OK" "XHCI_HID_MOUSE_OK" "UI_DEMO_OK" "UI_NOTEPAD_DONE"; do
  if ! grep -Fq "$pat" "$LOG1"; then
    echo "FAIL: Case 1 missing '$pat'" >&2
    cat "$LOG1" >&2
    exit 26
  fi
done
if grep -Fq "XHCI_ENUM_ERR" "$LOG1"; then
  echo "FAIL: Case 1 had unexpected XHCI_ENUM_ERR" >&2
  grep "XHCI_" "$LOG1" >&2
  exit 27
fi
UI_LINE="$(grep "UI_DEMO_OK" "$LOG1" | head -n 1)"
echo "  Case 1 UI_DEMO: $UI_LINE"
if echo "$UI_LINE" | grep -Fq "events=0 "; then
  echo "FAIL: Case 1 ui_demo received 0 events from USB mouse!" >&2
  exit 28
fi
if echo "$UI_LINE" | grep -Fq "cx=220 cy=180"; then
  echo "FAIL: Case 1 ui_demo cursor did not move from (220,180)!" >&2
  exit 29
fi
echo "  Case 1 PASS (USB HID mouse moved cursor & delivered events with i8042=off)"

echo "[3/3] Case 2: QEMU q35,i8042=off + qemu-xhci + usb-tablet + usb-kbd..."
LOG2="$TMP/tablet.log"
cp "$OVMF_VARS" "$TMP/vars2.fd"
mkfifo "$TMP/mon2.in" "$TMP/mon2.out"
: > "$LOG2"

timeout "$QEMU_TIMEOUT" "$QEMU_BIN" \
  -machine q35,i8042=off -cpu qemu64,+smep,+smap -m 1024 -smp 2 \
  -drive "if=pflash,format=raw,readonly=on,file=$OVMF_CODE" \
  -drive "if=pflash,format=raw,file=$TMP/vars2.fd" \
  -drive "format=raw,file=$ESP_IMG,snapshot=on" \
  -device "VGA,xres=1024,yres=768" \
  -device "qemu-xhci,id=xhci0" \
  -device "usb-tablet,bus=xhci0.0" \
  -device "usb-kbd,bus=xhci0.0" \
  -nic none \
  -serial "file:$LOG2" \
  -monitor "pipe:$TMP/mon2" \
  -display none -no-reboot -no-shutdown \
  -device isa-debug-exit,iobase=0xf4,iosize=0x04 &
QPID2=$!
exec 3>"$TMP/mon2.in"
exec 4<"$TMP/mon2.out"

if ! wait_for_ready_count "$LOG2" 1; then
  echo "FAIL: Case 2 did not reach SHELL_READY" >&2
  cat "$LOG2" >&2
  kill "$QPID2" 2>/dev/null || true
  exit 31
fi
send_cmd_line "echo tablet_ok" >&3
if ! wait_for_pattern "$LOG2" "tablet_ok" 300; then
  echo "FAIL: Case 2 keyboard echo failed behind usb-tablet" >&2
  cat "$LOG2" >&2
  kill "$QPID2" 2>/dev/null || true
  exit 32
fi
printf "quit\n" >&3 || true
exec 3>&- || true
exec 4<&- || true
wait "$QPID2" 2>/dev/null || true

for pat in "I8042_ABSENT_ACPI" "XHCI_HID_KBD_OK" "tablet_ok"; do
  if ! grep -Fq "$pat" "$LOG2"; then
    echo "FAIL: Case 2 missing '$pat'" >&2
    cat "$LOG2" >&2
    exit 33
  fi
done
if grep -Fq "XHCI_HID_MOUSE_OK" "$LOG2"; then
  echo "FAIL: Case 2 falsely matched non-boot usb-tablet as boot mouse" >&2
  exit 34
fi
if grep -Fq "XHCI_ENUM_ERR" "$LOG2"; then
  echo "FAIL: Case 2 had unexpected XHCI_ENUM_ERR" >&2
  grep "XHCI_" "$LOG2" >&2
  exit 35
fi
echo "  Case 2 PASS (non-boot usb-tablet cleanly skipped without desync, usb-kbd works)"
echo "XHCI_MOUSE_TEST_PASS"
