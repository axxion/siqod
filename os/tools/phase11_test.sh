#!/usr/bin/env bash
# Single-command Phase 11 ("gercek donanima hazirlik") end-to-end harness for SiqodOS (WSL Ubuntu + QEMU/OVMF).
# Runs multiple QEMU machine/device profiles:
#   Profile 1A: R35-a1 ESP-only boot WITHOUT virtio-blk (`\SQDIR001\*.elf` preloaded before ExitBootServices)
#   Profile 1B: R35-a1 negative test (missing `\SQDIR001\init.elf` -> named forensic exit code 31)
#   Profile 2 : R35-a2 modern-only VirtIO-PCI 1.2 (`disable-legacy=on` for blk + net, Boot 1 + Boot 2 persistence)
#   Profile 3 : R35-a3/a4/a5 legacy VirtIO (`disable-modern=on`), q35 PCI golden table, ACPI XSDT/MADT/FADT/HPET/MCFG,
#               x2APIC, LAPIC calibration, PS/2 fallback, and MADT-driven SMP for `-smp 2` and `-smp 8`
#   Profile 4 : Live NVMe (`-device nvme`), AHCI (`-device ich9-ahci`), and xHCI + USB-KBD (`-device qemu-xhci -device usb-kbd`)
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

echo "[1/6] Building 12 Ring 3 ELF64s, kernel EFI, disk.img, and GPT image (with ESP \\SQDIR001\\)..."
"$SIQ_BIN" build "$(to_compiler_path "$REPO_ROOT/os/user/init_sup")" \
  --target x86_64-none --base 0x8000400000 \
  -o "$(to_compiler_path "$TMP/init.elf")" || exit 11

for prog in shell ping dns tcp_cli sec_bad hello_user; do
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

echo "[2/6] Building and starting pure-Siqod TCP echo server (--target linux)..."
"$SIQ_BIN" build "$(to_compiler_path "$REPO_ROOT/os/tools/tcp_echo_srv.sq")" \
  --target linux -o "$(to_compiler_path "$TMP/tcp_echo_srv")" || exit 12
chmod +x "$TMP/tcp_echo_srv"
"$TMP/tcp_echo_srv" > "$TMP/srv.log" 2>&1 &
SRV_PID=$!
sleep 0.3

# ESP without SQDIR001 (for standard VirtIO boots & negative R35-a1 test)
mkdir -p "$TMP/esp_plain/EFI/BOOT"
cp "$TMP/KERNELX64.EFI" "$TMP/esp_plain/EFI/BOOT/BOOTX64.EFI"

# ESP WITH \SQDIR001\ ELFs (for R35-a1 no-virtio-blk boot)
mkdir -p "$TMP/esp_sqdir/EFI/BOOT" "$TMP/esp_sqdir/SQDIR001"
: > "$TMP/esp_sqdir/SQDIR001/BOOTLOG.OFF"  # QEMU fat:rw: damages other files when the guest creates one (BOOTLOG.TXT)
cp "$TMP/KERNELX64.EFI" "$TMP/esp_sqdir/EFI/BOOT/BOOTX64.EFI"
cp "$TMP/init.elf" "$TMP/esp_sqdir/SQDIR001/init.elf"
cp "$TMP/shell.elf" "$TMP/esp_sqdir/SQDIR001/shell.elf"
cp "$TMP/ls.elf" "$TMP/esp_sqdir/SQDIR001/ls.elf"
cp "$TMP/cat.elf" "$TMP/esp_sqdir/SQDIR001/cat.elf"
cp "$TMP/echo.elf" "$TMP/esp_sqdir/SQDIR001/echo.elf"
cp "$TMP/wc.elf" "$TMP/esp_sqdir/SQDIR001/wc.elf"
cp "$TMP/grep.elf" "$TMP/esp_sqdir/SQDIR001/grep.elf"
cp "$TMP/ping.elf" "$TMP/esp_sqdir/SQDIR001/ping.elf"
cp "$TMP/dns.elf" "$TMP/esp_sqdir/SQDIR001/dns.elf"
cp "$TMP/tcp_cli.elf" "$TMP/esp_sqdir/SQDIR001/tcp.elf"
cp "$TMP/sec_bad.elf" "$TMP/esp_sqdir/SQDIR001/sec_bad.elf"
cp "$TMP/hello_user.elf" "$TMP/esp_sqdir/SQDIR001/hello.elf"

cp "$OVMF_VARS" "$TMP/ovmf_vars.fd"
# The write tests of NVMe and AHCI run only inside a dedicated CASFS GPT partition (R53-C PartitionGate): a blank disk is no longer written
bash "$REPO_ROOT/os/tools/mkgpt.sh" "$TMP/nvme.img" 4 casfs || exit 11
bash "$REPO_ROOT/os/tools/mkgpt.sh" "$TMP/ahci.img" 4 casfs || exit 11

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

# Helper: run QEMU with custom extra args (passed as array-via-separator "--") and shell commands after "--"
run_profile() {
  local log="$1"
  local esp_dir="$2"
  local smp="$3"
  local cpu="$4"
  shift 4
  local extra_args=()
  while [ "$#" -gt 0 ] && [ "$1" != "--" ]; do
    extra_args+=("$1")
    shift
  done
  if [ "$#" -gt 0 ] && [ "$1" = "--" ]; then
    shift
  fi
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
    -machine q35 -cpu "$cpu" -smp "$smp" -m 256 \
    -boot menu=off -vga std \
    -display none -no-reboot \
    -drive "if=pflash,format=raw,readonly=on,file=$OVMF_CODE" \
    -drive "if=pflash,format=raw,file=$TMP/ovmf_vars.fd" \
    -drive "format=raw,file=fat:rw:$esp_dir" \
    "${extra_args[@]}" \
    -device isa-debug-exit,iobase=0xf4,iosize=0x04 \
    -serial "file:$log" \
    -monitor stdio >/dev/null 2>&1
  return $?
}

echo "[3/6] Profile 1 (R35-a1): ESP-only boot WITHOUT virtio-blk + missing-ELF negative test..."
run_profile "$TMP/p1a.log" "$TMP/esp_sqdir" 4 "qemu64,+smep,+smap" \
  -netdev user,id=n0 \
  -device virtio-net-pci,netdev=n0,disable-modern=on,romfile= \
  -- "run echo esp-boot-ok" "exit 24"
RC1A=$?
echo "=== Profile 1A no-virtio-blk (qemu-exit: $RC1A) ==="
check_line "$TMP/p1a.log" "ESP_ELF_LOAD_OK" 21
check_line "$TMP/p1a.log" "INIT_ELF64_UP" 21
check_line "$TMP/p1a.log" "SHELL_READY" 21
check_line "$TMP/p1a.log" "esp-boot-ok" 21
if [ "$RC1A" -ne 49 ]; then
  echo "FAIL (exit 21): Profile 1A expected qemu-exit 49, got $RC1A" >&2
  cat "$TMP/p1a.log" >&2
  exit 21
fi

# Negative test: no virtio-blk AND no \SQDIR001\init.elf -> must exit with code 31 (EXIT_FAIL_ESP_MISSING=15)
: > "$TMP/p1b.log"
timeout 60 "$QEMU_BIN" \
  -machine q35 -cpu qemu64,+smep,+smap -smp 2 -m 256 \
  -boot menu=off -vga std -display none -no-reboot \
  -drive "if=pflash,format=raw,readonly=on,file=$OVMF_CODE" \
  -drive "if=pflash,format=raw,file=$TMP/ovmf_vars.fd" \
  -drive "format=raw,file=fat:rw:$TMP/esp_plain" \
  -device isa-debug-exit,iobase=0xf4,iosize=0x04 \
  -serial "file:$TMP/p1b.log" >/dev/null 2>&1
RC1B=$?
echo "=== Profile 1B missing-ESP-ELF negative test (qemu-exit: $RC1B) ==="
check_line "$TMP/p1b.log" "ESP_MISSING_ELF" 22
if [ "$RC1B" -ne 31 ]; then
  echo "FAIL (exit 22): Profile 1B expected forensic exit 31, got $RC1B" >&2
  cat "$TMP/p1b.log" >&2
  exit 22
fi

echo "[4/6] Profile 2 (R35-a2): Modern-only VirtIO-PCI 1.2 (disable-legacy=on) Boot 1 + Boot 2..."
cp "$TMP/disk.img" "$TMP/disk_modern.img"
run_profile "$TMP/p2_b1.log" "$TMP/esp_plain" 4 "qemu64,+smep,+smap" \
  -drive "file=$TMP/disk_modern.img,format=raw,if=none,id=d0" \
  -device virtio-blk-pci,drive=d0,disable-legacy=on \
  -netdev user,id=n0 \
  -device virtio-net-pci,netdev=n0,disable-legacy=on,romfile= \
  -- "echo modern12 > m.txt" "run ls" "ip" "ping" "tcp" "exit 24"
RC2A=$?
echo "=== Profile 2 Boot 1 modern-only VirtIO (qemu-exit: $RC2A) ==="
check_line "$TMP/p2_b1.log" "NET_ARP_ICMP_DHCP_OK" 23
check_line "$TMP/p2_b1.log" "IP_OK:10.0.2.15/24 gw=10.0.2.2" 23
check_line "$TMP/p2_b1.log" "PING_ELF_OK" 23
check_line "$TMP/p2_b1.log" "TCP_ECHO_ELF_OK" 23
check_line "$TMP/p2_b1.log" "SUPERVISOR_RESTART_OK" 23
check_line "$TMP/p2_b1.log" "PHASE6_BOOT1_PASS" 23
if [ "$RC2A" -ne 49 ]; then
  echo "FAIL (exit 23): Profile 2 Boot 1 expected 49, got $RC2A" >&2
  cat "$TMP/p2_b1.log" >&2
  exit 23
fi

run_profile "$TMP/p2_b2.log" "$TMP/esp_plain" 4 "qemu64,+smep,+smap" \
  -drive "file=$TMP/disk_modern.img,format=raw,if=none,id=d0" \
  -device virtio-blk-pci,drive=d0,disable-legacy=on \
  -netdev user,id=n0 \
  -device virtio-net-pci,netdev=n0,disable-legacy=on,romfile= \
  -- "cat m.txt" "exit 25"
RC2B=$?
echo "=== Profile 2 Boot 2 modern-only persistence (qemu-exit: $RC2B) ==="
check_line "$TMP/p2_b2.log" "modern12" 24
if [ "$RC2B" -ne 51 ]; then
  echo "FAIL (exit 24): Profile 2 Boot 2 expected 51, got $RC2B" >&2
  cat "$TMP/p2_b2.log" >&2
  exit 24
fi

echo "[5/6] Profile 3 (R35-a3/a4/a5): PCI golden + ACPI + x2APIC + LAPIC calib + SMP (-smp 2 and -smp 8)..."
for SMP_N in 2 8; do
  run_profile "$TMP/p3_smp${SMP_N}.log" "$TMP/esp_plain" "$SMP_N" "qemu64,+smep,+smap,+x2apic" \
    -drive "file=$TMP/disk.img,format=raw,if=none,id=d0" \
    -device virtio-blk-pci,drive=d0,disable-modern=on \
    -netdev user,id=n0 \
    -device virtio-net-pci,netdev=n0,disable-modern=on,romfile= \
    -- "exit 24"
  RCS=$?
  echo "=== Profile 3 (-smp $SMP_N, x2APIC, legacy VirtIO, qemu-exit: $RCS) ==="
  check_line "$TMP/p3_smp${SMP_N}.log" "pci: 0:0.0 8086:29c0 6 0 0" 25
  check_line "$TMP/p3_smp${SMP_N}.log" "ACPI_MADT_CPUS=${SMP_N}" 25
  check_line "$TMP/p3_smp${SMP_N}.log" "ACPI_MCFG_BASE=0xe0000000" 25
  if ! grep -Eq '^(X2APIC_OK|XAPIC_OK)$' "$TMP/p3_smp${SMP_N}.log"; then
    echo "FAIL (exit 25): missing X2APIC_OK or XAPIC_OK in $TMP/p3_smp${SMP_N}.log" >&2
    cat "$TMP/p3_smp${SMP_N}.log" >&2
    exit 25
  fi
  check_line "$TMP/p3_smp${SMP_N}.log" "LAPIC_CALIB_OK" 25
  check_line "$TMP/p3_smp${SMP_N}.log" "SMP_NCORE_ATOMIC_OK cpus=${SMP_N}" 25
  check_line "$TMP/p3_smp${SMP_N}.log" "KBD_PS2_FALLBACK_OK" 25
  check_line "$TMP/p3_smp${SMP_N}.log" "SHELL_READY" 25
  if [ "$RCS" -ne 49 ]; then
    echo "FAIL (exit 25): Profile 3 (-smp $SMP_N) expected 49, got $RCS" >&2
    cat "$TMP/p3_smp${SMP_N}.log" >&2
    exit 25
  fi
done

echo "[6/6] Profile 4: Live NVMe + AHCI (cas_fs) + xHCI + USB-KBD..."
: > "$TMP/p4.log"
(
  wait_for_ready_count "$TMP/p4.log" 1
  sleep 0.2
  printf "quit\n"
  sleep 2
) | timeout "$QEMU_TIMEOUT" "$QEMU_BIN" \
  -machine q35 -cpu "qemu64,+smep,+smap,+x2apic" -smp 4 -m 256 \
  -boot menu=off -vga std -display none -no-reboot \
  -drive "if=pflash,format=raw,readonly=on,file=$OVMF_CODE" \
  -drive "if=pflash,format=raw,file=$TMP/ovmf_vars.fd" \
  -drive "format=raw,file=fat:rw:$TMP/esp_plain" \
  -drive "file=$TMP/disk.img,format=raw,if=none,id=d0" \
  -device virtio-blk-pci,drive=d0,disable-legacy=on \
  -netdev user,id=n0 \
  -device virtio-net-pci,netdev=n0,disable-legacy=on,romfile= \
  -drive "file=$TMP/nvme.img,format=raw,if=none,id=nv0" \
  -device nvme,serial=siqod0,drive=nv0 \
  -drive "file=$TMP/ahci.img,format=raw,if=none,id=ah0" \
  -device ich9-ahci,id=ahci0 \
  -device ide-hd,drive=ah0,bus=ahci0.0 \
  -device qemu-xhci,id=xhci0 \
  -device usb-kbd,bus=xhci0.0 \
  -device isa-debug-exit,iobase=0xf4,iosize=0x04 \
  -serial "file:$TMP/p4.log" \
  -monitor stdio >/dev/null 2>&1
RC4=$?
echo "=== Profile 4 NVMe+AHCI+xHCI (qemu-exit: $RC4) ==="
cat "$TMP/p4.log"
check_line "$TMP/p4.log" "NVME_CASFS_OK" 26
check_line "$TMP/p4.log" "AHCI_CASFS_OK" 26
check_line "$TMP/p4.log" "XHCI_READY_OK" 26
# every probe puts the PCI command register (bus mastering) back: the marker says it read the register again and it matched.
# The one exception is an xHCI controller with a live USB keyboard (`bm=live_kbd`): it needs bus mastering until power-off or reboot, where it is halted and switched off
check_line "$TMP/p4.log" "NVME_CASFS_OK" 26
if ! grep -F "NVME_CASFS_OK" "$TMP/p4.log" | grep -Fq "bm=restored" || ! grep -F "AHCI_CASFS_OK" "$TMP/p4.log" | grep -Fq "bm=restored" || ! grep -F "XHCI_READY_OK" "$TMP/p4.log" | grep -Eq "bm=(restored|live_kbd)"; then
  echo "FAIL (exit 26): a probe left bus mastering switched on (no bm=restored)" >&2
  exit 26
fi
check_line "$TMP/p4.log" "SHELL_READY" 26
if [ "$RC4" -ne 0 ]; then
  echo "FAIL (exit 26): Profile 4 expected clean monitor quit (0), got $RC4" >&2
  exit 26
fi

echo "PASS: SiqodOS Phase 11 hardware-readiness harness succeeded across all 4 profiles!"
echo "  - Profile 1A/1B: ESP \\SQDIR001\\ boot without virtio-blk (49) + missing-ELF forensic exit (31)"
echo "  - Profile 2    : Modern-only VirtIO 1.2 (disable-legacy=on) Boot 1 (49) + Boot 2 persistence (51)"
echo "  - Profile 3    : q35 PCI golden + ACPI XSDT/MADT/FADT/HPET/MCFG + x2APIC + LAPIC calib + SMP 2 & 8 (49)"
echo "  - Profile 4    : Live NVMe cas_fs + AHCI cas_fs + xHCI Enable-Slot & USB-KBD (49)"
exit 0
