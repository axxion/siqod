#!/usr/bin/env bash
# Single-command Phase 8 end-to-end orchestration harness for SiqodOS (WSL Ubuntu + QEMU/OVMF).
# 1. Compiles all 12 Ring 3 ELF64s (including `init` supervisor, `sec_bad`, `hello_user`,
#    and coreutils `cat`, `ls`, `echo`, `wc`, `grep`) and `os/kernel` (--target uefi-x86_64),
#    then packs `disk.img` via `os/tools/mkdisk.sh`.
# 2. Compiles `os/tools/tcp_echo_srv.sq` (--target linux) and runs it in the background (killed on exit).
# 3. Boots QEMU+OVMF (Boot 1): verifies kernel Ring 3 child fault isolation (`PROC_FAULT_ISOLATED`),
#    `init` supervisor restarting crashed `sec_bad` and `hello` (`SUPERVISOR_RESTART_OK`),
#    and every interactive shell/coreutils/network/VFS marker (`qemu-exit: 49`).
# 4. Reboots QEMU+OVMF (Boot 2) on the same disk image and verifies persistence (`qemu-exit: 51`).
#
# Exit codes:
#   0  : All Boot 1 + Boot 2 checks passed (boot1=49, boot2=51)
#   10 : Missing prerequisite (/root/.siq, qemu-system-x86_64, OVMF, or siq compiler)
#   11 : Build or mkdisk.sh failure
#   12 : Failed to build/start pure-Siqod TCP echo server
#   13 : Lock acquisition timeout
#   21..31 : Boot 1 verification failure
#   32..36 : Boot 2 persistence verification failure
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
  rm -f "$TMP/esp/EFI/BOOT/BOOTX64.EFI"
  rmdir "$TMP/esp/EFI/BOOT" "$TMP/esp/EFI" "$TMP/esp" 2>/dev/null || true
  rm -f "$TMP/init.elf" "$TMP/shell.elf" "$TMP/ping.elf" "$TMP/dns.elf" \
        "$TMP/tcp_cli.elf" "$TMP/sec_bad.elf" "$TMP/hello_user.elf" \
        "$TMP/cat.elf" "$TMP/ls.elf" "$TMP/echo.elf" "$TMP/wc.elf" "$TMP/grep.elf" \
        "$TMP/KERNELX64.EFI" "$TMP/disk.img" "$TMP/tcp_echo_srv" \
        "$TMP/ovmf_vars.fd" "$TMP/srv.log" "$TMP/boot1.log" "$TMP/boot2.log"
  rmdir "$TMP" 2>/dev/null || true
}
trap cleanup EXIT

echo "[1/5] Building 12 Ring 3 ELF64 programs (supervisor init + coreutils) and kernel EFI..."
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
  shift
  : > "$log"
  (
    local n=1
    for cmd in "$@"; do
      if ! wait_for_ready_count "$log" "$n"; then
        break
      fi
      sleep 0.15
      send_cmd_line "$cmd"
      n=$((n + 1))
    done
    sleep 30
  ) | timeout "$QEMU_TIMEOUT" "$QEMU_BIN" \
    -machine q35 -cpu qemu64,+smep,+smap -smp 4 -m 256 \
    -boot menu=off \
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

echo "[3/5] Running Boot 1 (init supervisor restart + coreutils + network + VFS/cas_fs)..."
run_qemu_session "$TMP/boot1.log" \
  "echo x > a.txt" \
  "echo alpha beta > b.txt" \
  "echo siqod os phase8 > notes.txt" \
  "run echo merhaba faz8" \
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
check_exact_line "$TMP/boot1.log" "merhaba faz8" 24
check_exact_line "$TMP/boot1.log" "a.txt" 25
check_exact_line "$TMP/boot1.log" "b.txt" 25
check_exact_line "$TMP/boot1.log" "notes.txt" 25
check_line "$TMP/boot1.log" "alpha beta" 26
check_exact_line "$TMP/boot1.log" "0 3 15" 27
check_exact_line "$TMP/boot1.log" "siqod os phase8" 28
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

echo "[4/5] Running Boot 2 (reboot persistence via coreutils ls/cat/wc/grep)..."
run_qemu_session "$TMP/boot2.log" \
  "run ls" \
  "run cat b.txt" \
  "run wc notes.txt" \
  "run grep phase8 notes.txt" \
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
check_exact_line "$TMP/boot2.log" "siqod os phase8" 34
check_line "$TMP/boot2.log" "PHASE6_BOOT2_PASS" 35
if [ "$RC2" -ne 51 ]; then
  echo "FAIL (exit 35): Boot 2 expected qemu-exit 51, got $RC2" >&2
  exit 35
fi

echo "[5/5] PHASE8_E2E_ALL_PASS (boot1=$RC1, boot2=$RC2)"
exit 0
