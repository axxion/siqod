#!/usr/bin/env bash
# Single-command Phase 14a ("cekirdekte ekran ve girdi kullanici arayuzu") harness for SiqodOS (WSL Ubuntu + QEMU/OVMF).
# Verifies:
#   1. Negative capability test: `sec_nocap` receives EACCES on FB_INFO (11), FB_MAP (12), FB_DAMAGE (13), INPUT_POLL (14).
#   2. Negative hardware isolation test: `sec_nocap fb_fault` direct write to USER_FB_VA triggers #PF (`PROC_FAULT_ISOLATED`).
#   3. Positive UI/Input/Frame test: `ui_demo` maps write-only FB capability, draws teal canvas + gold cursor,
#      submits FB_DAMAGE, polls PS/2+xHCI input queue (with QEMU `mouse_move` injection), paces 4 frames via WAIT_NEXT_FRAME,
#      and verifies monotonic CLOCK_TICK.
#   4. QEMU monitor `screendump` PPM pixel verification: confirms canvas color (0x12,0x5A,0x73), cursor color (0xFF,0xD7,0x00)
#      at exact reported `(cx, cy)`, and zero unauthorized magenta (0xFF,0x00,0xFF) pixel at (0,0).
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

echo "[1/4] Building 15 Ring 3 ELF64s (including ui_demo & sec_nocap) and kernel EFI..."
"$SIQ_BIN" build "$(to_compiler_path "$REPO_ROOT/os/user/init_sup")" \
  --target x86_64-none --base 0x8000400000 \
  -o "$(to_compiler_path "$TMP/init.elf")" || exit 11

for prog in shell ping dns tcp_cli sec_bad hello_user sec_nocap sec_ro ui_demo; do
  "$SIQ_BIN" build "$(to_compiler_path "$REPO_ROOT/os/user/${prog}.sq")" \
    --target x86_64-none --base 0x8000400000 \
    -o "$(to_compiler_path "$TMP/${prog}.elf")" || exit 11
done

for tool in cat ls echo wc grep; do
  "$SIQ_BIN" build "$(to_compiler_path "$REPO_ROOT/os/user/coreutils/src/${tool}.sq")" \
    --target x86_64-none --base 0x8000400000 \
    -o "$(to_compiler_path "$TMP/${tool}.elf")" || exit 11
done

"$SIQ_BIN" build "$(to_compiler_path "$REPO_ROOT/os/kernel")" \
  --target uefi-x86_64 \
  -o "$(to_compiler_path "$TMP/KERNELX64.EFI")" || exit 11

bash "$REPO_ROOT/os/tools/mkdisk.sh" "$TMP/disk.img" \
  "init=$TMP/init.elf" "shell=$TMP/shell.elf" \
  "ls=$TMP/ls.elf" "cat=$TMP/cat.elf" "echo=$TMP/echo.elf" "wc=$TMP/wc.elf" "grep=$TMP/grep.elf" \
  "ping=$TMP/ping.elf" "dns=$TMP/dns.elf" "tcp=$TMP/tcp_cli.elf" \
  "sec_bad=$TMP/sec_bad.elf" "hello=$TMP/hello_user.elf" \
  "sec_nocap=$TMP/sec_nocap.elf" "sec_ro=$TMP/sec_ro.elf" "ui_demo=$TMP/ui_demo.elf" || exit 11

mkdir -p "$TMP/esp/EFI/BOOT" "$TMP/esp/SQDIR001"
: > "$TMP/esp/SQDIR001/BOOTLOG.OFF"  # QEMU fat:rw: damages other files when the guest creates one (BOOTLOG.TXT)
cp "$TMP/KERNELX64.EFI" "$TMP/esp/EFI/BOOT/BOOTX64.EFI"
for name in init shell ls cat echo wc grep ping dns tcp_cli sec_bad hello_user sec_nocap sec_ro ui_demo; do
  dst_name="$name"
  [ "$name" = "tcp_cli" ] && dst_name="tcp"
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

echo "[2/4] Running QEMU+OVMF Phase 14a boot (negative FB tests + ui_demo + mouse_move + screendump)..."
LOG="$TMP/phase14.log"
PPM="$TMP/phase14_screen.ppm"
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
  -device qemu-xhci \
  -nic none \
  -device isa-debug-exit,iobase=0xf4,iosize=0x04 \
  -vga std -display none \
  -monitor "pipe:$TMP/mon" \
  -serial "file:$LOG" -no-reboot > /dev/null 2>&1 &
QPID=$!

exec 8<"$TMP/mon.out"
{
  wait_for_ready_count "$LOG" 1 || { echo "WARN: timeout waiting for SHELL_READY #1" >&2; }
  # 1. Unauthorized capability test (ops 1..9 + FB 11..13 + INPUT 14 -> all EACCES)
  send_cmd_line "run sec_nocap"
  wait_for_ready_count "$LOG" 2 || true
  # 2. Unauthorized direct write to USER_FB_VA -> hardware #PF (PROC_FAULT_ISOLATED)
  send_cmd_line "run sec_nocap fb_fault"
  wait_for_ready_count "$LOG" 3 || true
  # 3. Authorized ui_demo with mouse_move injection
  send_cmd_line "run ui_demo"
  sleep 0.12
  printf "mouse_move 12 8\n"
  wait_for_ready_count "$LOG" 4 || true
  # 4. Capture framebuffer screendump before exiting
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

echo "=== Phase 14a QEMU run (qemu-exit: $RC) ==="
cat "$LOG"

if [ "$RC" -ne 49 ]; then
  echo "FAIL (exit 20): expected qemu-exit 49, got $RC" >&2
  exit 20
fi

echo "[3/4] Verifying serial markers (negative FB isolation + ui_demo output)..."
check_line "$LOG" "SEC_NOCAP_DENIED_OK" 21
check_line "$LOG" "PROC_FAULT_ISOLATED" 22
check_line "$LOG" "UI_DEMO_OK" 23
check_line "$LOG" "XHCI_READY_OK" 24
check_line "$LOG" "PHASE6_BOOT1_PASS" 25

# Verify at least 3 PROC_FAULT_ISOLATED lines (init's hello crash, sec_bad's fault, AND sec_nocap fb_fault)
pf_cnt=$(grep -c "PROC_FAULT_ISOLATED" "$LOG" 2>/dev/null || true)
if [ "$pf_cnt" -lt 3 ]; then
  echo "FAIL (exit 26): expected >= 3 PROC_FAULT_ISOLATED (including sec_nocap fb_fault), got $pf_cnt" >&2
  exit 26
fi

echo "[4/4] Verifying QEMU screendump PPM pixels (canvas color, cursor sprite, and no unauthorized write)..."
if [ ! -s "$PPM" ]; then
  echo "FAIL (exit 27): screendump PPM missing or empty" >&2
  exit 27
fi

python3 - "$PPM" "$LOG" <<'PYEOF' || exit 28
import re, sys

ppm_path, log_path = sys.argv[1], sys.argv[2]
log_txt = open(log_path, "r", errors="replace").read()
m = re.search(r"UI_DEMO_OK w=(\d+) h=(\d+) fmt=(\d+) ticks=(\d+) frames=(\d+) events=(\d+) ovf=(\d+) dmg=(\d+) cx=(\d+) cy=(\d+)", log_txt)
if not m:
    print("FAIL: could not parse UI_DEMO_OK metrics", file=sys.stderr)
    sys.exit(1)

fbw, fbh, fmt, ticks, frames, events, ovf, dmg, cx, cy = [int(x) for x in m.groups()]
if frames < 4 or dmg < 1 or ovf != 0:
    print(f"FAIL: unexpected UI_DEMO_OK metrics frames={frames} dmg={dmg} ovf={ovf}", file=sys.stderr)
    sys.exit(1)

data = open(ppm_path, "rb").read()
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
assert magic == "P6" and w == fbw and h == fbh, f"PPM geometry mismatch: {magic} {w}x{h} vs {fbw}x{fbh}"
pix = data[idx:]

def get_px(x, y):
    o = (y * w + x) * 3
    return (pix[o], pix[o+1], pix[o+2])

# 1. Verify unauthorized magenta write (0xFF, 0x00, 0xFF) did NOT land at (0,0)
p00 = get_px(0, 0)
if p00 == (0xFF, 0x00, 0xFF):
    print("FAIL: unauthorized sec_nocap write modified pixel (0,0)!", file=sys.stderr)
    sys.exit(1)

# 2. Count canvas teal pixels (0x12, 0x5A, 0x73) inside (100..419, 100..299)
canvas_hits = 0
for y in range(100, 300):
    for x in range(100, 420):
        if get_px(x, y) == (0x12, 0x5A, 0x73):
            canvas_hits += 1

# 3. Count cursor gold pixels (0xFF, 0xD7, 0x00) inside (cx+1..cx+14, cy+1..cy+14)
cursor_hits = 0
for y in range(cy + 1, cy + 15):
    for x in range(cx + 1, cx + 15):
        if get_px(x, y) == (0xFF, 0xD7, 0x00):
            cursor_hits += 1

print(f"PHASE14_PPM_OK ({w}x{h}, canvas_px={canvas_hits}, cursor_px={cursor_hits}, cx={cx}, cy={cy}, frames={frames}, ticks={ticks}ms, events={events}, dmg={dmg})")
if canvas_hits < 50000:
    print(f"FAIL: too few canvas teal pixels ({canvas_hits} < 50000)", file=sys.stderr)
    sys.exit(1)
if cursor_hits < 150:
    print(f"FAIL: too few cursor gold pixels ({cursor_hits} < 150) at ({cx},{cy})", file=sys.stderr)
    sys.exit(1)
PYEOF

echo "PASS: SiqodOS Phase 14a Display + Input + Frame-Pacing harness succeeded!"
