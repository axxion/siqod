#!/usr/bin/env bash
# Single-command Phase 14b ("cok pencereli ekran + halka 3 goruntu sunucusu") harness for SiqodOS (WSL Ubuntu + QEMU/OVMF).
# Verifies:
#   1. Shared-memory surfaces: two Ring 3 clients (`win_client red` and `win_client blue`) create capability-checked
#      surfaces, draw distinct colors, grant RO to `display_srv`, and commit damage.
#   2. Ring 3 display server (`display_srv`): sole owner of `KIND_FB`, composites surfaces in Ring 3 with z-order,
#      clips Window 0 against the top 24px trusted bar (`trusted_clips=1`), draws gold cursor & trusted bar badge.
#   3. Focus switching (`FOCUS_ROUTE_RED_OK`, `FOCUS_ROUTE_BLUE_OK`) via server-only `FOCUS_SET (op 22)`.
#   4. Negative tests:
#      - Unauthorized client (`win_client unauth`) gets EACCES on read/write SURF_MAP, FOCUS_SET, FB_MAP (`SURF_UNAUTH_EACCES_OK`).
#      - Display server gets EACCES if attempting writable map of client surface (`SRV_RO_ENFORCED_OK`).
#      - Dead/crashing client (`win_client crash`) triggers #PF (`PROC_FAULT_ISOLATED`), kernel cleans up its surface,
#        and display server survives cleanly (`DEAD_CLIENT_CLEANUP_OK`).
#   5. QEMU monitor `screendump` PPM pixel verification:
#      - Zero client red pixels in trusted top 24px bar (`y=0..23`), dark navy bar + green focus badge intact.
#      - Clipped RED_APP pixels at `y >= 24`, BLUE_APP z-ordered on top in overlap region, and gold cursor intact.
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

echo "[1/4] Building Ring 3 ELF64s (including display_srv & win_client) and kernel EFI..."
"$SIQ_BIN" build "$(to_compiler_path "$REPO_ROOT/os/user/init_sup")" \
  --target x86_64-none --base 0x8000400000 \
  -o "$(to_compiler_path "$TMP/init.elf")" || exit 11

for prog in shell sec_bad hello_user sec_nocap sec_ro display_srv win_client; do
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
  "display_srv=$TMP/display_srv.elf" "win_client=$TMP/win_client.elf" || exit 11

mkdir -p "$TMP/esp/EFI/BOOT" "$TMP/esp/SQDIR001"
: > "$TMP/esp/SQDIR001/BOOTLOG.OFF"  # QEMU fat:rw: damages other files when the guest creates one (BOOTLOG.TXT)
cp "$TMP/KERNELX64.EFI" "$TMP/esp/EFI/BOOT/BOOTX64.EFI"
for name in init shell sec_bad hello_user sec_nocap sec_ro display_srv win_client; do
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

echo "[2/4] Running QEMU+OVMF Phase 14b boot (display_srv + 2 clients + unauth + crash + screendump)..."
LOG="$TMP/phase14b.log"
PPM="$TMP/phase14b_screen.ppm"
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
  send_cmd_line "run display_srv"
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

echo "=== Phase 14b QEMU run (qemu-exit: $RC) ==="
cat "$LOG"

if [ "$RC" -ne 49 ]; then
  echo "FAIL (exit 20): expected qemu-exit 49, got $RC" >&2
  exit 20
fi

echo "[3/4] Verifying serial markers (clients, RO enforcement, unauth EACCES, dead-client cleanup, focus)..."
check_line "$LOG" "CLIENT_RED_OK" 21
check_line "$LOG" "CLIENT_BLUE_OK" 22
check_line "$LOG" "SURF_UNAUTH_EACCES_OK" 23
check_line "$LOG" "DEAD_CLIENT_CLEANUP_OK" 24
check_line "$LOG" "SRV_RO_ENFORCED_OK" 25
check_line "$LOG" "FOCUS_ROUTE_RED_OK" 26
check_line "$LOG" "FOCUS_ROUTE_BLUE_OK" 27
check_line "$LOG" "DISPLAY_SRV_OK windows=2 trusted_clips=1 focus=BLUE_APP" 28
check_line "$LOG" "PHASE6_BOOT1_PASS" 29

echo "[4/4] Verifying QEMU screendump PPM pixels (trusted bar, z-order RED+BLUE, cursor)..."
if [ ! -s "$PPM" ]; then
  echo "FAIL (exit 30): screendump PPM missing or empty" >&2
  exit 30
fi

python3 - "$PPM" <<'PYEOF' || exit 31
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

# 1. Trusted top bar (y=0..23): ZERO client red pixels (0xE0, 0x30, 0x30) allowed!
red_in_bar = 0
for y in range(0, 24):
    for x in range(100, 228):
        if get_px(x, y) == (0xE0, 0x30, 0x30):
            red_in_bar += 1
assert red_in_bar == 0, f"FAIL: client leaked {red_in_bar} red pixels into trusted top 24px bar!"
assert get_px(120, 12) == (0x10, 0x20, 0x40), f"FAIL: trusted bar bg mismatch at (120,12): {get_px(120,12)}"
assert get_px(56, 10) == (0x38, 0xD9, 0x6C), f"FAIL: trusted bar BLUE_APP badge mismatch at (56,10): {get_px(56,10)}"

# 2. RED_APP visible clipped region (100..159, 24..79)
red_hits = 0
for y in range(24, 80):
    for x in range(100, 160):
        if get_px(x, y) == (0xE0, 0x30, 0x30):
            red_hits += 1

# 3. BLUE_APP z-ordered on top in overlap region (160..227, 80..137) — excluding cursor (180..195, 100..115)
blue_overlap = 0
for y in range(80, 138):
    for x in range(160, 228):
        if 180 <= x < 196 and 100 <= y < 116:
            continue
        if get_px(x, y) == (0x20, 0x60, 0xE0):
            blue_overlap += 1

# 4. Gold cursor (181..194, 101..114)
cursor_hits = 0
for y in range(101, 115):
    for x in range(181, 195):
        if get_px(x, y) == (0xFF, 0xD7, 0x00):
            cursor_hits += 1

print(f"PHASE14B_PPM_OK ({w}x{h}, red_in_bar={red_in_bar}, red_px={red_hits}, blue_overlap_px={blue_overlap}, cursor_px={cursor_hits})")
assert red_hits >= 3000, f"FAIL: too few red pixels ({red_hits})"
assert blue_overlap >= 3000, f"FAIL: too few blue z-order overlap pixels ({blue_overlap})"
assert cursor_hits == 196, f"FAIL: expected 196 cursor gold pixels, got {cursor_hits}"
PYEOF

echo "PASS: SiqodOS Phase 14b Multi-Window Display Server harness succeeded!"
