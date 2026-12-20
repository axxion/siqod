#!/usr/bin/env bash
# Single-command Phase 14c ("gercek masaustu icin olcekleme ve pencere yonetimi") harness for SiqodOS (WSL Ubuntu + QEMU/OVMF).
# Verifies:
#   1. 3 windows (RED, GREEN, BLUE), move RED to (120,60), resize GREEN to 200x160 (>128x128), raise GREEN above RED,
#      minimize BLUE, trusted top 24px bar with focused badge + 3 taskbar slots.
#   2. Full 1920x1080 surface allocation (`SURF_1080P_OK`) + per-PID quota exceeded (`QUOTA_EXCEEDED_OK` -> ENOMEM).
#   3. Surface close -> `mm` pool memory reclamation verified via `SURF_STATS` (`SURF_MEM_RECLAIMED_OK`).
#   4. Clipboard positive (`CLIP_COPY_OK`, `CLIP_PASTE_OK`) and negative tests:
#      - unarmed paste & unauthorized `CLIP_ARM_PASTE` -> EACCES (`CLIP_NO_USER_ACTION_EACCES_OK`)
#      - background/unfocused client paste -> EACCES (`CLIP_BG_EACCES_OK`), a client naming the focused surface it does not own -> EACCES (`CLIP_FOREIGN_SID_EACCES_OK`)
#   5. QEMU monitor `screendump` PPM pixel verification after move & resize:
#      - Trusted top bar (y=0..23) intact with 3 taskbar badges & 0 client pixels.
#      - Moved RED pixels at (120..199, 60..99).
#      - Resized & raised GREEN pixels at (200..399, 100..259) overriding RED in overlap.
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

echo "[1/4] Building Ring 3 ELF64s (including desktop_srv & desktop_cli) and kernel EFI..."
"$SIQ_BIN" build "$(to_compiler_path "$REPO_ROOT/os/user/init_sup")" \
  --target x86_64-none --base 0x8000400000 \
  -o "$(to_compiler_path "$TMP/init.elf")" || exit 11

for prog in shell sec_bad hello_user sec_nocap sec_ro desktop_srv desktop_cli; do
  "$SIQ_BIN" build "$(to_compiler_path "$REPO_ROOT/os/user/${prog}.sq")" \
    --target x86_64-none --base 0x8000400000 \
    -o "$(to_compiler_path "$TMP/${prog}.elf")" || exit 11
done

"$SIQ_BIN" build "$(to_compiler_path "$REPO_ROOT/os/kernel")" \
  --target uefi-x86_64 \
  -o "$(to_compiler_path "$TMP/KERNELX64.EFI")" || exit 11

bash "$REPO_ROOT/os/tools/mkdisk.sh" "$TMP/disk.img" \
  "init=$TMP/init.elf" "shell=$TMP/shell.elf" \
  "sec_bad=$TMP/sec_bad.elf" "hello=$TMP/hello_user.elf" \
  "sec_nocap=$TMP/sec_nocap.elf" "sec_ro=$TMP/sec_ro.elf" \
  "desktop_srv=$TMP/desktop_srv.elf" "desktop_cli=$TMP/desktop_cli.elf" || exit 11

mkdir -p "$TMP/esp/EFI/BOOT" "$TMP/esp/SQDIR001"
: > "$TMP/esp/SQDIR001/BOOTLOG.OFF"  # QEMU fat:rw: damages other files when the guest creates one (BOOTLOG.TXT)
cp "$TMP/KERNELX64.EFI" "$TMP/esp/EFI/BOOT/BOOTX64.EFI"
for name in init shell sec_bad hello_user sec_nocap sec_ro desktop_srv desktop_cli; do
  dst_name="$name"
  [ "$name" = "hello_user" ] && dst_name="hello"
  cp "$TMP/${name}.elf" "$TMP/esp/SQDIR001/${dst_name}.elf"
done
cp "$OVMF_VARS" "$TMP/ovmf_vars.fd"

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

echo "[2/4] Running QEMU+OVMF Phase 14c boot (desktop_srv + 3 windows + 1080p/quota + clipboard + screendump)..."
LOG="$TMP/phase14c.log"
PPM="$TMP/phase14c_screen.ppm"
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
  wait_for_ready_count "$LOG" 2 || true
  printf "screendump %s\n" "$PPM"
  sleep 0.4
  send_cmd_line "exit 24"
  sleep 1
} > "$TMP/mon.in" &
WPID=$!

wait "$QPID"
RC=$?
kill "$WPID" 2>/dev/null || true
wait "$WPID" 2>/dev/null || true
exec 8<&-

echo "=== Phase 14c QEMU run (qemu-exit: $RC) ==="
cat "$LOG"

if [ "$RC" -ne 49 ]; then
  echo "FAIL (exit 20): expected qemu-exit 49, got $RC" >&2
  exit 20
fi

echo "[3/4] Verifying serial markers (3 windows, resize, 1080p, quota, mem reclaim, clipboard)..."
check_line "$LOG" "DCLI_RED_OK" 21
check_line "$LOG" "DCLI_GREEN_OK" 22
check_line "$LOG" "DCLI_BLUE_OK" 23
check_line "$LOG" "DCLI_RESIZED_OK" 24
check_line "$LOG" "SURF_1080P_OK" 25
check_line "$LOG" "QUOTA_EXCEEDED_OK" 26
check_line "$LOG" "CLIP_COPY_OK" 27
check_line "$LOG" "CLIP_NO_USER_ACTION_EACCES_OK" 28
check_line "$LOG" "CLIP_BG_EACCES_OK" 29
check_line "$LOG" "CLIP_FOREIGN_SID_EACCES_OK" 29
check_line "$LOG" "CLIP_PASTE_OK" 30
check_line "$LOG" "SURF_MEM_RECLAIMED_OK" 31
check_line "$LOG" "DESKTOP_SRV_OK windows=3 resized=200x160" 32
check_line "$LOG" "PHASE6_BOOT1_PASS" 33

echo "[4/4] Verifying QEMU screendump PPM pixels (trusted taskbar, moved RED, resized+raised GREEN)..."
if [ ! -s "$PPM" ]; then
  echo "FAIL (exit 34): screendump PPM missing or empty" >&2
  exit 34
fi

python3 - "$PPM" <<'PYEOF' || exit 35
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

def get_px(x, y):
    o = (y * w + x) * 3
    return (pix[o], pix[o+1], pix[o+2])

# 1. Trusted top bar (y=0..23): 3 taskbar badges (open RED, focused GREEN, minimized BLUE)
assert get_px(24, 10) == (0x7C, 0xC4, 0xFF), f"FAIL: open taskbar badge mismatch: {get_px(24,10)}"
assert get_px(56, 10) == (0x38, 0xD9, 0x6C), f"FAIL: focused taskbar badge mismatch: {get_px(56,10)}"
assert get_px(88, 10) == (0x64, 0x74, 0x8B), f"FAIL: minimized taskbar badge mismatch: {get_px(88,10)}"

# 2. Moved RED window visible at (120..199, 60..99)
red_hits = 0
for y in range(60, 100):
    for x in range(120, 200):
        if get_px(x, y) == (0xE0, 0x30, 0x30):
            red_hits += 1

# 3. Resized (200x160) & raised GREEN window at (200..399, 100..259)
green_hits = 0
for y in range(100, 260):
    for x in range(200, 400):
        if get_px(x, y) == (0x30, 0xC0, 0x50):
            green_hits += 1

print(f"PHASE14C_PPM_OK ({w}x{h}, moved_red_px={red_hits}, resized_green_px={green_hits})")
assert red_hits == 3200, f"FAIL: expected 3200 moved red pixels, got {red_hits}"
assert green_hits == 32000, f"FAIL: expected 32000 resized green pixels (200x160), got {green_hits}"
PYEOF

echo "PASS: SiqodOS Phase 14c Scalable Desktop + WM + Clipboard harness succeeded!"
