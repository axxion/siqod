#!/usr/bin/env bash
# Single-command Phase 12 ("cekirdek bastan sona yetenek denetimli") end-to-end harness for SiqodOS.
# Verifies T1 (R4-F-011/F-018), T2 (R4-F-014 + sec_nocap), T3 (per-process CSpace & exec attenuation),
# T4 (R4-F-015 unified ABI, generation handles, EAGAIN backpressure), T5 (R4-F-016 slice conservation),
# T7 (separate IST1/IST2 stacks + guard pages), T8 (R4-F-013/F-017 virtq_layout + oversized queue rejection),
# T9 (R4-F-012/F-019b ELF mapping plan + PF_R enforcement via sec_ro), and T11 (bounded kbd poll + watchdog).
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

echo "[1/5] Building 14 Ring 3 ELF64s (incl. sec_nocap & sec_ro), kernel EFI, and disk.img..."
"$SIQ_BIN" build "$(to_compiler_path "$REPO_ROOT/os/user/init_sup")" \
  --target x86_64-none --base 0x8000400000 \
  -o "$(to_compiler_path "$TMP/init.elf")" || exit 11

for prog in shell ping dns tcp_cli sec_bad hello_user sec_nocap sec_ro; do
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
  "sec_nocap=$TMP/sec_nocap.elf" "sec_ro=$TMP/sec_ro.elf" || exit 11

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

run_qemu_session() {
  local log="$1"
  shift 1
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
    -boot menu=off -vga std -display none -no-reboot \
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

echo "[3/5] Running Boot 1 (T1..T5, T7, T8, T9, T11 full capability-checked kernel)..."
run_qemu_session "$TMP/boot1.log" \
  "echo phase12ok > p12.txt" \
  "run ls" \
  "run cat p12.txt" \
  "ip" \
  "ping" \
  "tcp" \
  "exit 24"
RC1=$?
echo "=== Boot 1 (qemu-exit: $RC1) ==="
cat "$TMP/boot1.log"

check_line "$TMP/boot1.log" "KSTACK_GUARD_OK" 21
check_line "$TMP/boot1.log" "IST_SEPARATE_OK" 21
check_line "$TMP/boot1.log" "HANDLE_GEN_CHECK_OK" 21
check_line "$TMP/boot1.log" "SCOPED_CAP_ENFORCED_OK" 21
check_line "$TMP/boot1.log" "IPC_NOOVERWRITE_OK" 21
check_line "$TMP/boot1.log" "NET_ARP_ICMP_DHCP_OK" 22
check_line "$TMP/boot1.log" "SMP_4CORE_ATOMIC_OK" 22
check_line "$TMP/boot1.log" "SCHED_QOS_AGING_OK" 22
check_line "$TMP/boot1.log" "INIT_ELF64_UP" 22
check_line "$TMP/boot1.log" "WATCHDOG_TICK_OK" 22
check_line "$TMP/boot1.log" "SEC_BAD_IPC_CLAMP_OK" 23
check_line "$TMP/boot1.log" "SLICE_CONSERVED_OK" 23
check_line "$TMP/boot1.log" "SEC_BAD_INPUTS_REJECTED_OK" 23
check_line "$TMP/boot1.log" "SUPERVISOR_RESTART_OK" 23
check_line "$TMP/boot1.log" "SUPERVISOR_POLICY_OK" 23
check_line "$TMP/boot1.log" "SEC_NOCAP_DENIED_OK" 24
check_line "$TMP/boot1.log" "PER_PROC_CSPACE_OK" 24
check_line "$TMP/boot1.log" "ELF_RO_ENFORCED_OK" 24
check_line "$TMP/boot1.log" "phase12ok" 25
check_line "$TMP/boot1.log" "IP_OK:10.0.2.15/24 gw=10.0.2.2" 25
check_line "$TMP/boot1.log" "PING_ELF_OK" 25
check_line "$TMP/boot1.log" "TCP_ECHO_ELF_OK" 25
check_line "$TMP/boot1.log" "PHASE6_BOOT1_PASS" 25
if [ "$RC1" -ne 49 ]; then
  echo "FAIL (exit 25): Boot 1 expected qemu-exit 49, got $RC1" >&2
  exit 25
fi

echo "[4/5] Running Boot 2 (persistence check)..."
run_qemu_session "$TMP/boot2.log" \
  "cat p12.txt" \
  "exit 25"
RC2=$?
echo "=== Boot 2 (qemu-exit: $RC2) ==="
check_line "$TMP/boot2.log" "phase12ok" 26
check_line "$TMP/boot2.log" "PHASE6_BOOT2_PASS" 26
if [ "$RC2" -ne 51 ]; then
  echo "FAIL (exit 26): Boot 2 expected qemu-exit 51, got $RC2" >&2
  exit 26
fi

echo "[5/5] T8 negative test: VirtIO-blk oversized queue-size=1024 must be cleanly rejected (R4-F-013)..."
: > "$TMP/q1024.log"
timeout 60 "$QEMU_BIN" \
  -machine q35 -cpu qemu64,+smep,+smap -smp 2 -m 256 \
  -boot menu=off -vga std -display none -no-reboot \
  -drive "if=pflash,format=raw,readonly=on,file=$OVMF_CODE" \
  -drive "if=pflash,format=raw,file=$TMP/ovmf_vars.fd" \
  -drive "format=raw,file=fat:rw:$TMP/esp" \
  -drive "file=$TMP/disk.img,format=raw,if=none,id=d0" \
  -device virtio-blk-pci,drive=d0,disable-modern=on,queue-size=1024 \
  -device isa-debug-exit,iobase=0xf4,iosize=0x04 \
  -serial "file:$TMP/q1024.log" >/dev/null 2>&1
RCQ=$?
echo "=== T8 queue-size=1024 rejection (qemu-exit: $RCQ) ==="
check_line "$TMP/q1024.log" "virtqueue qsize must be power of two in 2..=256" 27
if [ "$RCQ" -ne 29 ]; then
  echo "FAIL (exit 27): expected clean ELF/virtq rejection exit 29, got $RCQ" >&2
  cat "$TMP/q1024.log" >&2
  exit 27
fi

echo "PASS: SiqodOS Phase 12 end-to-end capability-checked kernel harness succeeded!"
exit 0
