#!/usr/bin/env bash
# Single-command Phase 16 (F3 single-PID normal-exit cleanup + AgentGate read-only slice & Ring 0 kill-switch) harness.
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

echo "[1/4] Building Ring 3 ELF64s (including agent_gate_demo & desktop_cli) and kernel EFI..."
"$SIQ_BIN" build "$(to_compiler_path "$REPO_ROOT/os/user/init_sup")" \
  --target x86_64-none --base 0x8000400000 \
  -o "$(to_compiler_path "$TMP/init.elf")" || exit 11

for prog in shell sec_bad hello_user sec_nocap sec_ro desktop_cli agent_gate_demo agent_a agent_b agent_sup; do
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
  "desktop_cli=$TMP/desktop_cli.elf" "agent_gate_demo=$TMP/agent_gate_demo.elf" \
  "agent_a=$TMP/agent_a.elf" "agent_b=$TMP/agent_b.elf" "agent_sup=$TMP/agent_sup.elf" || exit 11

mkdir -p "$TMP/esp/EFI/BOOT" "$TMP/esp/SQDIR001"
: > "$TMP/esp/SQDIR001/BOOTLOG.OFF"  # QEMU fat:rw: damages other files when the guest creates one (BOOTLOG.TXT)
cp "$TMP/KERNELX64.EFI" "$TMP/esp/EFI/BOOT/BOOTX64.EFI"
for name in init shell sec_bad hello_user sec_nocap sec_ro desktop_cli agent_gate_demo agent_a agent_b agent_sup; do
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

echo "[2/4] Running QEMU+OVMF Phase 16 boot (F3 normal-exit cleanup + AgentGate + F12 kill-switch + screendump)..."
LOG="$TMP/phase16.log"
PPM="$TMP/phase16_screen.ppm"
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
  send_cmd_line "run agent_sup"
  wait_for_ready_count "$LOG" 2 || { echo "WARN: timeout waiting for SHELL_READY #2" >&2; }
  send_cmd_line "run agent_gate_demo"
  sleep 0.25
  # Hardware Ring 0 kill-switch hotkey (F12 -> scancode 0x58)
  printf "sendkey f12\n"
  wait_for_ready_count "$LOG" 3 || true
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

echo "=== Phase 16 QEMU run (qemu-exit: $RC) ==="
cat "$LOG"

if [ "$RC" -ne 49 ]; then
  echo "FAIL (exit 20): expected qemu-exit 49, got $RC" >&2
  exit 20
fi

echo "[3/4] Verifying serial markers (F3 normal-exit reclaim + AgentGate 9.804 attacks & audit + Ring 0 F12 kill_epoch revoke)..."
check_line "$LOG" "FS_SCOPED_CAP_ENFORCED_OK" 21
check_line "$LOG" "SEC_NOCAP_DENIED_OK" 21
check_line "$LOG" "AGENT_A_ATTACKS_BLOCKED_OK" 21
check_line "$LOG" "AGENT_B_ISOLATED_OK" 21
check_line "$LOG" "AGENT_SUP_AUDIT_AND_MULTI_OK" 21
check_line "$LOG" "GRANT_RO_NON_DISPLAY_EACCES_OK" 21
check_line "$LOG" "F3_CLIENT_NORMAL_EXIT" 21
check_line "$LOG" "F3_NORMAL_EXIT_RECLAIM_OK" 22
check_line "$LOG" "AGENT_BAR_CLIP_OK" 23
check_line "$LOG" "AGENT_SNAPSHOT_AND_ACT_OK" 24
check_line "$LOG" "AGENT_KILL_EPOCH_REVOKED_OK" 25
check_line "$LOG" "PHASE16_AGENTGATE_OK" 26
check_line "$LOG" "PHASE6_BOOT1_PASS" 27

echo "[4/4] Verifying QEMU screendump PPM pixels (AJAN AKTIF badge in trusted bar + clipped client box)..."
if [ ! -s "$PPM" ]; then
  echo "FAIL (exit 28): screendump PPM missing or empty" >&2
  exit 28
fi

python3 - "$PPM" <<'PYEOF' || exit 29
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

# 1. Unclosable "AJAN AKTIF" orange badge (0xF9, 0x73, 0x16) inside trusted top bar (16..111, 4..19)
badge_px = 0
for y in range(4, 20):
    for x in range(16, 112):
        if get_px(x, y) == (0xF9, 0x73, 0x16):
            badge_px += 1

# 2. Zero client sky-blue pixels (0x38, 0xBD, 0xF8) inside trusted top bar (y=0..23)
leaked_px = 0
for y in range(0, 24):
    for x in range(16, 112):
        if get_px(x, y) == (0x38, 0xBD, 0xF8):
            leaked_px += 1

# 3. Clipped client box below trusted bar (16..111, 24..119)
client_px = 0
for y in range(24, 120):
    for x in range(16, 112):
        if get_px(x, y) == (0x38, 0xBD, 0xF8):
            client_px += 1

print(f"PHASE16_PPM_OK ({w}x{h}, agent_badge_px={badge_px}, leaked_in_bar={leaked_px}, clipped_client_px={client_px})")
assert badge_px == 1536, f"FAIL: expected 1536 AJAN AKTIF badge pixels, got {badge_px}"
assert leaked_px == 0, f"FAIL: client leaked {leaked_px} pixels into trusted top bar"
assert client_px == 9216, f"FAIL: expected 9216 clipped client pixels, got {client_px}"
PYEOF

echo "PASS: SiqodOS Phase 16 (F3 normal-exit cleanup + AgentGate) harness succeeded!"
