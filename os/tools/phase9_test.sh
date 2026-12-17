#!/usr/bin/env bash
# Single-command Phase 9 end-to-end orchestration harness for SiqodOS (WSL Ubuntu + QEMU/OVMF).
# 1. Compiles all 12 Ring 3 ELF64s, `os/kernel` (--target uefi-x86_64), packs `disk.img` via `mkdisk.sh`,
#    and generates + validates a single GPT disk image via `os/tools/mkimage.sh`.
# 2. Compiles and starts pure-Siqod `tcp_echo_srv.sq` (--target linux).
# 3. Boots QEMU+OVMF (Boot 1) with `-vga std` + `-monitor stdio`:
#    - Captures live GOP framebuffer via QEMU monitor `screendump` to PPM.
#    - Verifies exact pixel coordinates/colors of the first line (`[1 INFO] ...` at (10,10)),
#      background pixel at (0,0), and green `COLOR_OK` pixels rendered by `klog/gop_fb`.
#    - Verifies supervisor restart (`PROC_FAULT_ISOLATED` x2, `SUPERVISOR_RESTART_OK`),
#      coreutils (`echo`, `ls`, `cat`, `wc`, `grep`), `hello`, `ip`, `ping`, `dns`, `tcp` (`qemu-exit: 49`).
# 4. Reboots QEMU+OVMF (Boot 2) on the same disk image and verifies persistence (`qemu-exit: 51`).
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
SRV_PID=""
cleanup() {
  if [ -n "$SRV_PID" ]; then
    kill "$SRV_PID" 2>/dev/null || true
    wait "$SRV_PID" 2>/dev/null || true
  fi
  rm -rf "$TMP" 2>/dev/null || true
}
trap cleanup EXIT

echo "[1/5] Building 12 Ring 3 ELF64s, kernel EFI, disk.img, and single GPT image (mkimage.sh)..."
for prog in init shell ping dns tcp_cli sec_bad hello_user; do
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
  "sec_bad=$TMP/sec_bad.elf" "hello=$TMP/hello_user.elf" || exit 11

bash "$REPO_ROOT/os/tools/mkimage.sh" "$TMP/siqodos_gpt.img" "$TMP/KERNELX64.EFI" "$TMP/disk.img" || exit 11
if command -v sgdisk >/dev/null 2>&1; then
  sgdisk -v "$TMP/siqodos_gpt.img" >/dev/null || { echo "FAIL (exit 11): GPT validation failed" >&2; exit 11; }
fi

echo "[2/5] Building and starting pure-Siqod TCP echo server (--target linux)..."
"$SIQ_BIN" build "$(to_compiler_path "$REPO_ROOT/os/tools/tcp_echo_srv.sq")" \
  --target linux -o "$(to_compiler_path "$TMP/tcp_echo_srv")" || exit 12
chmod +x "$TMP/tcp_echo_srv"
"$TMP/tcp_echo_srv" > "$TMP/srv.log" 2>&1 &
SRV_PID=$!
sleep 0.3

mkdir -p "$TMP/esp/EFI/BOOT"
cp "$TMP/KERNELX64.EFI" "$TMP/esp/EFI/BOOT/BOOTX64.EFI"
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
      ">") key="shift-dot" ;;
      "-") key="minus" ;;
      "/") key="slash" ;;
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

run_qemu_session() {
  local log="$1"
  local ppm="$2"
  shift 2
  : > "$log"
  (
    local n=1
    for cmd in "$@"; do
      if ! wait_for_ready_count "$log" "$n"; then
        break
      fi
      sleep 0.15
      if [ "$n" -eq 1 ] && [ -n "$ppm" ]; then
        printf "screendump %s\n" "$ppm"
        sleep 0.3
      fi
      send_cmd_line "$cmd"
      n=$((n + 1))
    done
    sleep 30
  ) | timeout "$QEMU_TIMEOUT" "$QEMU_BIN" \
    -machine q35 -cpu qemu64,+smep,+smap -smp 4 -m 256 \
    -boot menu=off -vga std \
    -display none -no-reboot \
    -drive "if=pflash,format=raw,readonly=on,file=$OVMF_CODE" \
    -drive "if=pflash,format=raw,file=$TMP/ovmf_vars.fd" \
    -drive "format=raw,file=fat:rw:$TMP/esp" \
    -drive "file=$TMP/disk.img,format=raw,if=none,id=d0" \
    -device virtio-blk-pci,drive=d0,disable-modern=on \
    -netdev user,id=n0 \
    -device virtio-net-pci,netdev=n0,disable-modern=on,romfile= \
    -device isa-debug-exit,iobase=0xf4,iosize=0x04 \
    -serial "file:$log" \
    -monitor stdio >/dev/null 2>&1
  return $?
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

check_exact_line() {
  local log="$1"
  local pat="$2"
  local code="$3"
  if ! grep -Fxq "$pat" "$log"; then
    echo "FAIL (exit $code): missing exact line '$pat' in $log" >&2
    cat "$log" >&2
    exit "$code"
  fi
}

check_count_ge() {
  local log="$1"
  local pat="$2"
  local min_n="$3"
  local code="$4"
  local c
  c=$(grep -Fxc "$pat" "$log" 2>/dev/null || true)
  if [ "$c" -lt "$min_n" ]; then
    echo "FAIL (exit $code): expected >= $min_n occurrences of '$pat', got $c in $log" >&2
    cat "$log" >&2
    exit "$code"
  fi
}

echo "[3/5] Running Boot 1 (GOP framebuffer screendump + supervisor + coreutils + network + VFS)..."
run_qemu_session "$TMP/boot1.log" "$TMP/screen.ppm" \
  "echo x > a.txt" \
  "echo alpha beta > b.txt" \
  "echo siqod os phase9 > notes.txt" \
  "run echo merhaba faz9" \
  "run ls" \
  "run cat b.txt" \
  "run wc notes.txt" \
  "run grep siq notes.txt" \
  "run hello" \
  "ip" \
  "ping" \
  "dns" \
  "tcp" \
  "exit 24"
RC1=$?
echo "=== Boot 1 (qemu-exit: $RC1) ==="
cat "$TMP/boot1.log"

check_line "$TMP/boot1.log" "NET_ARP_ICMP_DHCP_OK" 21
check_line "$TMP/boot1.log" "SMP_4CORE_ATOMIC_OK" 21
check_line "$TMP/boot1.log" "SCHED_QOS_AGING_OK" 21
check_line "$TMP/boot1.log" "PROC1_FAULT_ISOLATED" 21
check_line "$TMP/boot1.log" "INIT_ELF64_UP" 21
check_count_ge "$TMP/boot1.log" "PROC_FAULT_ISOLATED" 2 22
check_line "$TMP/boot1.log" "SEC_BAD_INPUTS_REJECTED_OK" 22
check_exact_line "$TMP/boot1.log" "SUPERVISOR_RESTART_OK" 22
check_line "$TMP/boot1.log" "WRITE_OK:a.txt" 23
check_line "$TMP/boot1.log" "WRITE_OK:b.txt" 23
check_line "$TMP/boot1.log" "WRITE_OK:notes.txt" 23
check_exact_line "$TMP/boot1.log" "merhaba faz9" 24
check_exact_line "$TMP/boot1.log" "a.txt" 25
check_exact_line "$TMP/boot1.log" "b.txt" 25
check_exact_line "$TMP/boot1.log" "notes.txt" 25
check_line "$TMP/boot1.log" "alpha beta" 26
check_exact_line "$TMP/boot1.log" "0 3 15" 27
check_exact_line "$TMP/boot1.log" "siqod os phase9" 28
check_count_ge "$TMP/boot1.log" "ELF64_DISK_EXEC_OK" 2 28
check_line "$TMP/boot1.log" "IP_OK:10.0.2.15/24 gw=10.0.2.2" 29
check_line "$TMP/boot1.log" "PING_ELF_OK" 29
check_line "$TMP/boot1.log" "DNS_ELF_OK" 30
check_line "$TMP/boot1.log" "TCP_ECHO_ELF_OK" 31
check_line "$TMP/boot1.log" "PHASE6_BOOT1_PASS" 31
if [ "$RC1" -ne 49 ]; then
  echo "FAIL (exit 31): Boot 1 expected qemu-exit 49, got $RC1" >&2
  exit 31
fi

# Verify GOP framebuffer screendump PPM pixels:
# - (0,0) background == COLOR_BG (0x10, 0x18, 0x24)
# - First line char '[' at (8,8), font8x16 row 2 = 0x3C (cols 2..5 lit) => (10,10) == COLOR_INFO (0x7C, 0xC4, 0xFF)
# - Green COLOR_OK (0x38, 0xD9, 0x6C) pixels present from NET_ARP_ICMP_DHCP_OK / SUPERVISOR_RESTART_OK / SHELL_READY
python3 - "$TMP/screen.ppm" <<'PYEOF' || exit 31
import sys
path = sys.argv[1]
with open(path, "rb") as f:
    raw = f.read()
lines = []
pos = 0
while len(lines) < 3:
    nl = raw.index(b"\n", pos)
    line = raw[pos:nl].strip()
    pos = nl + 1
    if not line.startswith(b"#"):
        lines.append(line)
assert lines[0] == b"P6", f"expected P6 PPM, got {lines[0]}"
w, h = map(int, lines[1].split())
maxv = int(lines[2])
assert maxv == 255
pixels = raw[pos:]
assert len(pixels) >= w * h * 3

def px(x, y):
    o = (y * w + x) * 3
    return (pixels[o], pixels[o + 1], pixels[o + 2])

bg = px(0, 0)
line1_lit = px(10, 10)
line1_bg = px(8, 10)
assert bg == (0x10, 0x18, 0x24), f"unexpected bg at (0,0): {bg}"
assert line1_lit == (0x7C, 0xC4, 0xFF), f"unexpected line1 glyph pixel at (10,10): {line1_lit}"
assert line1_bg == (0x10, 0x18, 0x24), f"unexpected line1 glyph bg at (8,10): {line1_bg}"

green_target = bytes([0x38, 0xD9, 0x6C])
green_count = 0
for y in range(24, min(h, 240)):
    row_start = y * w * 3
    row = pixels[row_start:row_start + min(w, 400) * 3]
    for x in range(0, len(row), 3):
        if row[x:x + 3] == green_target:
            green_count += 1
assert green_count >= 50, f"expected >= 50 green COLOR_OK pixels on framebuffer, got {green_count}"
print(f"FB_SCREENDUMP_PIXEL_OK ({w}x{h}, bg={bg}, line1@(10,10)={line1_lit}, green_px={green_count})")
PYEOF

echo "[4/5] Running Boot 2 (reboot persistence via coreutils ls/cat/wc/grep)..."
run_qemu_session "$TMP/boot2.log" "" \
  "run ls" \
  "run cat b.txt" \
  "run wc notes.txt" \
  "run grep phase9 notes.txt" \
  "exit 25"
RC2=$?
echo "=== Boot 2 (qemu-exit: $RC2) ==="
cat "$TMP/boot2.log"

check_count_ge "$TMP/boot2.log" "PROC_FAULT_ISOLATED" 2 32
check_exact_line "$TMP/boot2.log" "SUPERVISOR_RESTART_OK" 32
check_exact_line "$TMP/boot2.log" "a.txt" 32
check_exact_line "$TMP/boot2.log" "b.txt" 32
check_exact_line "$TMP/boot2.log" "notes.txt" 32
check_line "$TMP/boot2.log" "alpha beta" 33
check_exact_line "$TMP/boot2.log" "0 3 15" 34
check_exact_line "$TMP/boot2.log" "siqod os phase9" 34
check_line "$TMP/boot2.log" "PHASE6_BOOT2_PASS" 35
if [ "$RC2" -ne 51 ]; then
  echo "FAIL (exit 35): Boot 2 expected qemu-exit 51, got $RC2" >&2
  exit 35
fi

echo "[5/5] PHASE9_E2E_ALL_PASS (boot1=$RC1, boot2=$RC2)"
exit 0
