#!/usr/bin/env bash
# Single-command Phase 22 (H3: live Intel 82574L e1000e NIC driver + LiveNic abstraction)
# end-to-end harness for SiqodOS (WSL Ubuntu + QEMU/OVMF).
# Verifies that the exact same Ring 3 network programs (`ip`, `ping`, `dns`, `tcp`) and
# capability enforcement (`sec_nocap`) run over `-device e1000e` with zero VirtIO-net present.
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
LOCK_WAIT="${SIQ_QEMU_LOCK_WAIT:-900}"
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

echo "[1/4] Building Ring 3 ELF64s, kernel EFI, and disk.img..."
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

echo "[2/4] Building and starting pure-Siqod TCP echo server (--target linux)..."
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

echo "[3/4] Booting SiqodOS on QEMU q35 with Intel 82574L (-device e1000e, no virtio-net)..."
: > "$TMP/e1000e.log"
(
  n=1
  for cmd in "ip" "ping" "dns" "tcp" "ping" "exit 24"; do
    if ! wait_for_ready_count "$TMP/e1000e.log" "$n"; then
      break
    fi
    sleep 0.15
    send_cmd_line "$cmd"
    n=$((n + 1))
  done
  sleep 30
) | timeout "$QEMU_TIMEOUT" "$QEMU_BIN" \
  -machine q35 -cpu qemu64,+smep,+smap -smp 2 -m 512 \
  -boot menu=off -vga std -display none -no-reboot \
  -drive "if=pflash,format=raw,readonly=on,file=$OVMF_CODE" \
  -drive "if=pflash,format=raw,file=$TMP/ovmf_vars.fd" \
  -drive "format=raw,file=fat:rw:$TMP/esp" \
  -drive "file=$TMP/disk.img,format=raw,if=none,id=d0" \
  -device virtio-blk-pci,drive=d0,disable-modern=on \
  -netdev user,id=n0 \
  -device e1000e,netdev=n0,romfile= \
  -device isa-debug-exit,iobase=0xf4,iosize=0x04 \
  -serial "file:$TMP/e1000e.log" \
  -monitor stdio >/dev/null 2>&1
RC=$?
echo "=== Phase 22 e1000e Boot (qemu-exit: $RC) ==="
cat "$TMP/e1000e.log"

echo "[4/4] Verifying e1000e init, ARP/ICMP/DHCP, Ring 3 ping/dns/tcp, and ring wrap-around..."
check_line "$TMP/e1000e.log" "E1000E_INIT_OK" 21
check_line "$TMP/e1000e.log" "pci=8086:10d3" 21
check_line "$TMP/e1000e.log" "link=true" 21
check_line "$TMP/e1000e.log" "NET_ARP_ICMP_DHCP_OK" 22
check_line "$TMP/e1000e.log" "SEC_NOCAP_DENIED_OK" 23
check_line "$TMP/e1000e.log" "IP_OK:10.0.2.15/24 gw=10.0.2.2" 24
check_line "$TMP/e1000e.log" "PING_ELF_OK" 25
check_line "$TMP/e1000e.log" "DNS_ELF_OK" 26
check_line "$TMP/e1000e.log" "TCP_ECHO_ELF_OK" 27
check_line "$TMP/e1000e.log" "PHASE6_BOOT1_PASS" 28

PING_COUNT=$(grep -c "PING_ELF_OK" "$TMP/e1000e.log" || true)
if [ "$PING_COUNT" -lt 2 ]; then
  echo "FAIL (exit 29): expected at least 2 PING_ELF_OK lines (ring persistence/wrap), got $PING_COUNT" >&2
  exit 29
fi

if [ "$RC" -ne 49 ]; then
  echo "FAIL (exit 30): expected qemu-exit 49, got $RC" >&2
  exit 30
fi

echo "PASS: SiqodOS Phase 22 live e1000e harness succeeded (ARP/ICMP/DHCP + Ring 3 ip/ping/dns/tcp + ring wrap)!"
exit 0
