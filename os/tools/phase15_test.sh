#!/usr/bin/env bash
# Single-command Phase 15 ("a std.ui program is a client of the display server") harness for SiqodOS (WSL Ubuntu + QEMU/OVMF), item 9.750.
# The display server (`os/user/ui_desk.sq`, disk name `desktop_srv`) spawns a plain `win_client` window and the `std.ui` notepad (`os/user/ui_notepad`, disk name `desktop_cli`: the kernel
# derives the capabilities of a child from the name of the program, `desktop_cli` is the profile of a surface client). The notepad is a toolkit program (`Ui`, `input`, `primary`, the CPU renderer
# of `std.gfx`, `os/libs/ui_backend`) that makes a surface, draws into it, commits the damage and reads the keyboard through the focused-input call (op 27).
# Verifies:
#   1. the toolkit client holds no framebuffer, input queue or focus call (`UI_NOTEPAD_NOCAP_OK`), and without the focus its input call is refused (`UI_NOTEPAD_BG_EACCES_OK`)
#   2. the first frame is drawn and committed (`UI_NOTEPAD_READY`), keys typed through the QEMU monitor (Tab, h, i) reach the text field: the text is `hi` and the frame changed
#   3. the server maps the surfaces read-only (`UI_DESK_RO_ENFORCED_OK`), the band of the client's surface is untouched (`UI_BAND_INERT_OK`)
#   4. QEMU `screendump` PPM: trusted bar intact, the accent colour of the toolkit's primary button at a known place, the typed text in the field (dark pixels), the RED window beside it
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
LOCK_WAIT="${SIQ_QEMU_LOCK_WAIT:-1800}"
QEMU_TIMEOUT="${SIQ_QEMU_TIMEOUT:-300}"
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

echo "[1/4] Building Ring 3 ELF64s (win_client, the display server, the std.ui notepad) and the kernel EFI..."
BASE=0x8000400000
"$SIQ_BIN" build "$(to_compiler_path "$REPO_ROOT/os/user/init_sup")" --target x86_64-none --base $BASE \
  -o "$(to_compiler_path "$TMP/init.elf")" || exit 11
for prog in shell sec_bad hello_user sec_nocap sec_ro win_client; do
  "$SIQ_BIN" build "$(to_compiler_path "$REPO_ROOT/os/user/${prog}.sq")" --target x86_64-none --base $BASE \
    -o "$(to_compiler_path "$TMP/${prog}.elf")" || exit 11
done
# the display server and the toolkit client are named for the capability profile they run with
"$SIQ_BIN" build "$(to_compiler_path "$REPO_ROOT/os/user/ui_desk.sq")" --target x86_64-none --base $BASE \
  -o "$(to_compiler_path "$TMP/desktop_srv.elf")" || exit 11
"$SIQ_BIN" build "$(to_compiler_path "$REPO_ROOT/os/user/ui_notepad")" --target x86_64-none --base $BASE \
  -o "$(to_compiler_path "$TMP/desktop_cli.elf")" || exit 11
"$SIQ_BIN" build "$(to_compiler_path "$REPO_ROOT/os/kernel")" --target uefi-x86_64 \
  -o "$(to_compiler_path "$TMP/KERNELX64.EFI")" || exit 11

bash "$REPO_ROOT/os/tools/mkdisk.sh" "$TMP/disk.img" \
  "init=$TMP/init.elf" "shell=$TMP/shell.elf" \
  "sec_bad=$TMP/sec_bad.elf" "hello=$TMP/hello_user.elf" \
  "sec_nocap=$TMP/sec_nocap.elf" "sec_ro=$TMP/sec_ro.elf" \
  "win_client=$TMP/win_client.elf" \
  "desktop_srv=$TMP/desktop_srv.elf" "desktop_cli=$TMP/desktop_cli.elf" || exit 11

mkdir -p "$TMP/esp/EFI/BOOT" "$TMP/esp/SQDIR001"
: > "$TMP/esp/SQDIR001/BOOTLOG.OFF"  # QEMU fat:rw: damages other files when the guest creates one (BOOTLOG.TXT)
cp "$TMP/KERNELX64.EFI" "$TMP/esp/EFI/BOOT/BOOTX64.EFI"
for name in init shell sec_bad hello_user sec_nocap sec_ro win_client desktop_srv desktop_cli; do
  dst_name="$name"
  [ "$name" = "hello_user" ] && dst_name="hello"
  cp "$TMP/${name}.elf" "$TMP/esp/SQDIR001/${dst_name}.elf"
done
cp "$OVMF_VARS" "$TMP/ovmf_vars.fd"

exec 9>"$LOCK_FILE"
flock -w "$LOCK_WAIT" 9 || { echo "ERR: flock timeout on $LOCK_FILE" >&2; exit 13; }

wait_for_pattern() {
  local log="$1"
  local pat="$2"
  local secs="$3"
  local i=0
  while [ "$i" -lt $((secs * 10)) ]; do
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

echo "[2/4] Running QEMU+OVMF Phase 15 boot (display server + win_client + std.ui notepad, typed keys, screendump)..."
LOG="$TMP/phase15.log"
PPM="$TMP/phase15_screen.ppm"
rm -f "$TMP/mon.in" "$TMP/mon.out" "$LOG" "$PPM"
mkfifo "$TMP/mon.in" "$TMP/mon.out"
: > "$LOG"

timeout "$QEMU_TIMEOUT" "$QEMU_BIN" \
  -machine q35 -m 512 -smp 4 \
  -drive "if=pflash,format=raw,readonly=on,file=$OVMF_CODE" \
  -drive "if=pflash,format=raw,file=$TMP/ovmf_vars.fd" \
  -drive "format=raw,file=fat:rw:$TMP/esp" \
  -drive "if=none,id=d0,format=raw,file=$TMP/disk.img" \
  -device virtio-blk-pci,drive=d0 \
  -nic none \
  -device isa-debug-exit,iobase=0xf4,iosize=0x04 \
  -vga std -display none \
  -monitor "pipe:$TMP/mon" \
  -serial "file:$LOG" -no-reboot > /dev/null 2>&1 &
QPID=$!

exec 8<"$TMP/mon.out"
{
  wait_for_ready_count "$LOG" 1 || { echo "WARN: timeout waiting for SHELL_READY #1" >&2; }
  send_cmd_line "run desktop_srv"
  # the notepad draws its first frame, then takes the keyboard: Tab (focus the field), h, i, then Escape closes the window
  wait_for_pattern "$LOG" "UI_NOTEPAD_READY" 150 || { echo "WARN: timeout waiting for UI_NOTEPAD_READY" >&2; }
  sleep 1
  printf "sendkey tab\n"; sleep 1.5
  printf "sendkey h\n"; sleep 1.5
  printf "sendkey i\n"; sleep 1.5
  printf "sendkey esc\n"
  wait_for_ready_count "$LOG" 2 || true
  sleep 0.5
  printf "screendump %s\n" "$PPM"
  sleep 0.6
  send_cmd_line "exit 24"
  sleep 1
} > "$TMP/mon.in" &
WPID=$!

wait "$QPID"
RC=$?
kill "$WPID" 2>/dev/null || true
wait "$WPID" 2>/dev/null || true
exec 8<&-

echo "=== Phase 15 QEMU run (qemu-exit: $RC) ==="
cat "$LOG"
if [ "$RC" -ne 49 ]; then
  echo "FAIL (exit 20): expected qemu-exit 49, got $RC" >&2
  exit 20
fi

echo "[3/4] Verifying serial markers (no capability, no focus, typed text, frame changed, read-only server, inert band)..."
check_line "$LOG" "UI_NOTEPAD_NOCAP_OK" 21
check_line "$LOG" "UI_NOTEPAD_BG_EACCES_OK" 22
check_line "$LOG" "UI_DESK_FOCUS_NOTEPAD" 23
check_line "$LOG" "UI_NOTEPAD_READY" 24
check_line "$LOG" "UI_NOTEPAD_TEXT=hi" 25
check_line "$LOG" "changed=true" 26
check_line "$LOG" "UI_DESK_RO_ENFORCED_OK" 27
check_line "$LOG" "UI_BAND_INERT_OK" 28
check_line "$LOG" "UI_DESK_OK windows=2" 29
check_line "$LOG" "PHASE6_BOOT1_PASS" 30

echo "[4/4] Verifying QEMU screendump PPM pixels (trusted bar, toolkit button, typed text, RED window)..."
if [ ! -s "$PPM" ]; then
  echo "FAIL (exit 31): screendump PPM missing or empty" >&2
  exit 31
fi
python3 - "$PPM" <<'PYEOF' || exit 32
import sys

data = open(sys.argv[1], "rb").read()
idx = 0
toks = []
while len(toks) < 4:
    while idx < len(data) and data[idx] in b" \t\r\n":
        idx += 1
    if data[idx:idx+1] == b"#":
        while idx < len(data) and data[idx] != 10:
            idx += 1
        continue
    start = idx
    while idx < len(data) and data[idx] not in b" \t\r\n":
        idx += 1
    toks.append(data[start:idx].decode())
idx += 1
magic, w, h, maxv = toks[0], int(toks[1]), int(toks[2]), int(toks[3])
assert magic == "P6" and w >= 640 and h >= 480
pix = data[idx:]

def px(x, y):
    o = (y * w + x) * 3
    return (pix[o], pix[o+1], pix[o+2])

# the notepad's surface is composited at (24, 40); the interface starts below its 24 inert rows: screen = (24 + x, 64 + y)
OX, OY = 24, 64
# 1. trusted bar (y < 24): the server's colours only, no client pixel
assert px(24, 10) == (0x7C, 0xC4, 0xFF), f"FAIL: open badge {px(24,10)}"
assert px(56, 10) == (0x38, 0xD9, 0x6C), f"FAIL: focused badge {px(56,10)}"
for x in range(0, 700, 7):
    assert px(x, 2) == (0x10, 0x20, 0x40), f"FAIL: trusted bar touched at x={x}: {px(x,2)}"
# 2. the inert band of the window (surface rows 0..23 at screen y 40..63)
assert px(30, 45) == (0x20, 0x30, 0x40), f"FAIL: band {px(30,45)}"
# 3. the toolkit's page colour and the accent of the primary button, at the places the layout puts them (host reference: page (245,246,248), accent (35,79,214); button at 12,124)
assert px(OX + 4, OY + 4) == (245, 246, 248), f"FAIL: page colour {px(OX+4, OY+4)}"
assert px(OX + 18, OY + 144) == (35, 79, 214), f"FAIL: primary button colour {px(OX+18, OY+144)}"
# 4. the typed text: dark pixels in the field (the empty field has 68 of them: its label; with `hi`, the focus ring and the caret about 800)
dark = 0
for y in range(54, 114):
    for x in range(14, 242):
        r, g, b = px(OX + x, OY + y)
        if r < 100:
            dark += 1
assert dark > 500, f"FAIL: expected the typed text in the field (dark pixels), got {dark}"
# 5. the RED window beside it (360, 60, 128x128; the bar clips nothing here)
red = 0
for y in range(60, 188):
    for x in range(360, 488):
        if px(x, y) == (0xE0, 0x30, 0x30):
            red += 1
assert red == 128 * 128, f"FAIL: expected {128*128} red pixels, got {red}"
print(f"PHASE15_PPM_OK ({w}x{h}, field_dark_px={dark}, red_px={red})")
PYEOF

echo "PASS: SiqodOS Phase 15 std.ui client harness succeeded!"
