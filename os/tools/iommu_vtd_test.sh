#!/usr/bin/env bash
# Intel VT-d IOMMU (I7) QEMU+OVMF verification harness.
# Scenarios:
#   1. vtd_active_devices : q35 + intel-iommu (caching-mode=on) + IOMMU.ON + VirtIO-blk (iommu_platform=on)
#                           + xHCI kbd + empty NVMe + foreign AHCI (SHA-256 unchanged, zero unexpected faults).
#   2. vtd_fault_isolation: q35 + intel-iommu + IOMMU.ON + IOMMU.TST -> intentional unmapped DMA triggers
#                           hardware IOMMU_FAULT, sentinel RAM untouched, kernel survives and reaches shell.
#   3. vtd_no_dmar_fallback: pc machine (no DMAR) + IOMMU.ON -> IOMMU_ABSENT_FALLBACK, boots cleanly.
#   4. vtd_m03_256m       : 256M 1-CPU q35 + intel-iommu + IOMMU.ON (M03-equivalent).
#   5. vtd_m06_xhci_no_i8042: q35 i8042=off + intel-iommu + IOMMU.ON + xHCI kbd (M06-equivalent).
#   6. vtd_ring3_driver   : q35 + intel-iommu + IOMMU.ON + the Ring 3 `virtio_blk_srv` (H6) on a virtio-blk behind the IOMMU
#                           (iommu_platform=on): the DMA pool of op 64 must be mapped in the device's domain and the server must
#                           take VIRTIO_F_ACCESS_PLATFORM, else the driver faults; `drv_test` (I/O, deliberate #PF and restart)
#                           must pass with no IOMMU_FAULT.
#   7. vtd_e1000e         : q35 + intel-iommu + IOMMU.ON + `-device e1000e` (H3): the card's rings and buffers are mapped, so the
#                           boot probe (ARP, ICMP, DHCP) passes with no IOMMU_FAULT.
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
QEMU_TIMEOUT="${SIQ_QEMU_TIMEOUT:-120}"

if [ -n "${SIQ:-}" ]; then
  SIQ_BIN="$SIQ"
elif [ -x "$REPO_ROOT/bin/siq" ]; then
  SIQ_BIN="$REPO_ROOT/bin/siq"
elif [ -x "$REPO_ROOT/bin/siq.exe" ]; then
  SIQ_BIN="$REPO_ROOT/bin/siq.exe"
else
  echo "ERR: siq compiler not found" >&2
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

echo "[1/3] Building Ring 3 ELFs and kernel EFI..."
"$SIQ_BIN" build "$(to_compiler_path "$REPO_ROOT/os/user/init_sup")" \
  --target x86_64-none --base 0x8000400000 \
  -o "$(to_compiler_path "$TMP/init.elf")" || exit 11
for prog in shell sec_bad hello_user sec_nocap sec_ro virtio_blk_srv drv_test; do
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
  "sec_nocap=$TMP/sec_nocap.elf" "sec_ro=$TMP/sec_ro.elf" || exit 11

truncate -s 4M "$TMP/nvme_empty.img"
NVME_SHA_BEFORE="$(sha256sum "$TMP/nvme_empty.img" | awk '{print $1}')"
bash "$REPO_ROOT/os/tools/mkgpt.sh" "$TMP/ahci_foreign.img" 4 foreign >/dev/null || exit 11
AHCI_SHA_BEFORE="$(sha256sum "$TMP/ahci_foreign.img" | awk '{print $1}')"

make_esp_dir() {
  local dir="$1"
  local iommu_on="$2"
  local iommu_tst="$3"
  mkdir -p "$dir/EFI/BOOT" "$dir/SQDIR001"
  : > "$dir/SQDIR001/BOOTLOG.OFF"  # QEMU fat:rw: damages other files when the guest creates one (BOOTLOG.TXT)
  cp "$TMP/KERNELX64.EFI" "$dir/EFI/BOOT/BOOTX64.EFI"
  for name in init shell sec_bad hello_user sec_nocap sec_ro; do
    local dst="$name"
    [ "$name" = "hello_user" ] && dst="hello"
    cp "$TMP/${name}.elf" "$dir/SQDIR001/${dst}.elf"
  done
  if [ "$iommu_on" = "1" ]; then
    printf '1\n' > "$dir/SQDIR001/IOMMU.ON"
  fi
  if [ "$iommu_tst" = "1" ]; then
    printf '1\n' > "$dir/SQDIR001/IOMMU.TST"
  fi
}

exec 9>"$LOCK_FILE"
flock -w "$LOCK_WAIT" 9 || { echo "ERR: flock timeout on $LOCK_FILE" >&2; exit 13; }

FAILS=0
RAN=0

run_case() {
  local name="$1"
  local log="$TMP/${name}.log"
  local vars="$TMP/${name}_vars.fd"
  cp "$OVMF_VARS" "$vars"
  shift
  RAN=$((RAN + 1))
  echo "=== [CASE $RAN] $name ==="
  "$QEMU_BIN" \
    -display none -no-reboot -no-shutdown -nic none \
    -device isa-debug-exit,iobase=0xf4,iosize=0x04 \
    -drive if=pflash,format=raw,readonly=on,file="$OVMF_CODE" \
    -drive if=pflash,format=raw,file="$vars" \
    -serial "file:$log" \
    "$@" >/dev/null 2>&1 &
  local qpid=$!
  local waited=0
  while kill -0 "$qpid" 2>/dev/null && [ "$waited" -lt "$QEMU_TIMEOUT" ]; do
    if [ -s "$log" ] && grep -qF -- "siqod>" "$log" 2>/dev/null; then
      sleep 1
      break
    fi
    sleep 1
    waited=$((waited + 1))
  done
  kill "$qpid" 2>/dev/null || true
  wait "$qpid" 2>/dev/null || true
  if [ ! -s "$log" ]; then
    echo "FAIL [$name]: empty serial log"
    FAILS=$((FAILS + 1))
    return 1
  fi
  return 0
}

check_grep() {
  local name="$1"
  local log="$2"
  local pat="$3"
  if ! grep -qF -- "$pat" "$log"; then
    echo "FAIL [$name]: missing expected marker: $pat"
    FAILS=$((FAILS + 1))
    return 1
  fi
  return 0
}

check_not_grep() {
  local name="$1"
  local log="$2"
  local pat="$3"
  if grep -qF -- "$pat" "$log"; then
    echo "FAIL [$name]: unexpected marker found: $pat"
    FAILS=$((FAILS + 1))
    return 1
  fi
  return 0
}

# ---- Case 1: q35 + intel-iommu + IOMMU.ON + VirtIO-blk (iommu_platform=on) + xHCI + NVMe + AHCI ----
make_esp_dir "$TMP/esp1" 1 0
cp "$TMP/disk.img" "$TMP/disk1.img"
if run_case "vtd_active_devices" \
  -machine q35 -cpu qemu64 -m 512M -smp 2 \
  -device intel-iommu,intremap=off,caching-mode=on \
  -drive format=raw,file="fat:rw:$TMP/esp1" \
  -drive id=hd0,if=none,format=raw,file="$TMP/disk1.img" \
  -device virtio-blk-pci,drive=hd0,disable-legacy=on,iommu_platform=on \
  -device qemu-xhci,id=xhci -device usb-kbd,bus=xhci.0 \
  -drive id=nv0,if=none,format=raw,file="$TMP/nvme_empty.img" \
  -device nvme,drive=nv0,serial=SIQNVME0 \
  -drive id=ah0,if=none,format=raw,file="$TMP/ahci_foreign.img" \
  -device ide-hd,drive=ah0,bus=ide.1; then
  LOG="$TMP/vtd_active_devices.log"
  grep -E "IOMMU_|DMAR_|NVME_|AHCI_|XHCI_|init ELF64|siqod>" "$LOG" | head -n 30 || true
  check_grep "vtd_active_devices" "$LOG" "IOMMU_VTD_OK"
  check_grep "vtd_active_devices" "$LOG" "init ELF64 loaded"
  check_grep "vtd_active_devices" "$LOG" "vtd=IOMMU_ACTIVE"
  check_not_grep "vtd_active_devices" "$LOG" "IOMMU_FAULT "
  NVME_SHA_AFTER="$(sha256sum "$TMP/nvme_empty.img" | awk '{print $1}')"
  AHCI_SHA_AFTER="$(sha256sum "$TMP/ahci_foreign.img" | awk '{print $1}')"
  if [ "$NVME_SHA_BEFORE" != "$NVME_SHA_AFTER" ]; then
    echo "FAIL [vtd_active_devices]: NVMe empty disk modified!"
    FAILS=$((FAILS + 1))
  fi
  if [ "$AHCI_SHA_BEFORE" != "$AHCI_SHA_AFTER" ]; then
    echo "FAIL [vtd_active_devices]: AHCI foreign disk modified!"
    FAILS=$((FAILS + 1))
  fi
fi

# ---- Case 2: q35 + intel-iommu + IOMMU.ON + IOMMU.TST (intentional unmapped DMA -> IOMMU_FAULT + survival) ----
make_esp_dir "$TMP/esp2" 1 1
cp "$TMP/disk.img" "$TMP/disk2.img"
if run_case "vtd_fault_isolation" \
  -machine q35 -cpu qemu64 -m 512M -smp 2 \
  -device intel-iommu,intremap=off,caching-mode=on \
  -drive format=raw,file="fat:rw:$TMP/esp2" \
  -drive id=hd0,if=none,format=raw,file="$TMP/disk2.img" \
  -device virtio-blk-pci,drive=hd0,disable-legacy=on,iommu_platform=on; then
  LOG="$TMP/vtd_fault_isolation.log"
  grep -E "IOMMU_|init ELF64|siqod>" "$LOG" | head -n 20 || true
  check_grep "vtd_fault_isolation" "$LOG" "IOMMU_VTD_OK"
  check_grep "vtd_fault_isolation" "$LOG" "IOMMU_FAULT drhd=0"
  check_grep "vtd_fault_isolation" "$LOG" "IOMMU_FAULT_TEST_OK blocked=1"
  check_grep "vtd_fault_isolation" "$LOG" "sentinel_intact=1"
  check_grep "vtd_fault_isolation" "$LOG" "init ELF64 loaded"
fi

# ---- Case 3: pc machine (no DMAR) + IOMMU.ON -> safe fallback ----
make_esp_dir "$TMP/esp3" 1 0
cp "$TMP/disk.img" "$TMP/disk3.img"
if run_case "vtd_no_dmar_fallback" \
  -machine pc -cpu qemu64 -m 512M -smp 2 \
  -drive format=raw,file="fat:rw:$TMP/esp3" \
  -drive id=hd0,if=none,format=raw,file="$TMP/disk3.img" \
  -device virtio-blk-pci,drive=hd0; then
  LOG="$TMP/vtd_no_dmar_fallback.log"
  grep -E "IOMMU_|init ELF64" "$LOG" | head -n 10 || true
  check_grep "vtd_no_dmar_fallback" "$LOG" "IOMMU_ABSENT_FALLBACK"
  check_grep "vtd_no_dmar_fallback" "$LOG" "init ELF64 loaded"
fi

# ---- Case 4: M03-like 256M 1-CPU q35 + intel-iommu + IOMMU.ON ----
make_esp_dir "$TMP/esp4" 1 0
cp "$TMP/disk.img" "$TMP/disk4.img"
if run_case "vtd_m03_256m" \
  -machine q35 -cpu qemu64 -m 256M -smp 1 \
  -device intel-iommu,intremap=off,caching-mode=on \
  -drive format=raw,file="fat:rw:$TMP/esp4" \
  -drive id=hd0,if=none,format=raw,file="$TMP/disk4.img" \
  -device virtio-blk-pci,drive=hd0,disable-legacy=on,iommu_platform=on; then
  LOG="$TMP/vtd_m03_256m.log"
  grep -E "IOMMU_|init ELF64" "$LOG" | head -n 10 || true
  check_grep "vtd_m03_256m" "$LOG" "IOMMU_VTD_OK"
  check_grep "vtd_m03_256m" "$LOG" "init ELF64 loaded"
  check_not_grep "vtd_m03_256m" "$LOG" "IOMMU_FAULT "
fi

# ---- Case 5: M06-like q35 i8042=off + intel-iommu + IOMMU.ON + xHCI kbd ----
make_esp_dir "$TMP/esp5" 1 0
if run_case "vtd_m06_xhci_no_i8042" \
  -machine q35,i8042=off -cpu qemu64 -m 512M -smp 2 \
  -device intel-iommu,intremap=off,caching-mode=on \
  -drive format=raw,file="fat:rw:$TMP/esp5" \
  -device qemu-xhci,id=xhci -device usb-kbd,bus=xhci.0; then
  LOG="$TMP/vtd_m06_xhci_no_i8042.log"
  grep -E "IOMMU_|XHCI_|init ELF64" "$LOG" | head -n 10 || true
  check_grep "vtd_m06_xhci_no_i8042" "$LOG" "IOMMU_VTD_OK"
  check_grep "vtd_m06_xhci_no_i8042" "$LOG" "vtd=IOMMU_ACTIVE"
  check_grep "vtd_m06_xhci_no_i8042" "$LOG" "init ELF64 loaded"
  check_not_grep "vtd_m06_xhci_no_i8042" "$LOG" "IOMMU_FAULT "
fi

# ---- Case 6: Ring 3 `virtio_blk_srv` (H6) behind the IOMMU ----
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
  sleep 0.2
}

# run_case_keys NAME "COMMAND"... -- QEMU-ARGS: boots, types the commands at each shell prompt, stops after QEMU_KEYS_TIMEOUT or at qemu-exit
run_case_keys() {
  local name="$1"
  shift
  local log="$TMP/${name}.log"
  local vars="$TMP/${name}_vars.fd"
  local cmds=()
  while [ "$#" -gt 0 ] && [ "$1" != "--" ]; do
    cmds+=("$1")
    shift
  done
  [ "$#" -gt 0 ] && shift
  cp "$OVMF_VARS" "$vars"
  : > "$log"
  RAN=$((RAN + 1))
  echo "=== [CASE $RAN] $name ==="
  (
    local n=1
    for cmd in "${cmds[@]}"; do
      if ! wait_for_ready_count "$log" "$n"; then
        break
      fi
      sleep 0.15
      send_cmd_line "$cmd"
      n=$((n + 1))
    done
    sleep 60
  ) | timeout "${QEMU_KEYS_TIMEOUT:-300}" "$QEMU_BIN" \
    -display none -no-reboot -nic none \
    -device isa-debug-exit,iobase=0xf4,iosize=0x04 \
    -drive if=pflash,format=raw,readonly=on,file="$OVMF_CODE" \
    -drive if=pflash,format=raw,file="$vars" \
    -serial "file:$log" -monitor stdio \
    "$@" >/dev/null 2>&1
  return 0
}

make_esp_dir "$TMP/esp6" 1 0
cp "$TMP/virtio_blk_srv.elf" "$TMP/esp6/SQDIR001/virtio_blk_srv.elf"
cp "$TMP/drv_test.elf" "$TMP/esp6/SQDIR001/drv_test.elf"
bash "$REPO_ROOT/os/tools/mkgpt.sh" "$TMP/ring3_casfs2.img" 4 casfs >/dev/null || exit 11
run_case_keys "vtd_ring3_driver" "run drv_test" -- \
  -machine q35 -cpu qemu64,+smep,+smap -m 256M -smp 2 \
  -device intel-iommu,intremap=off,caching-mode=on \
  -drive format=raw,file="fat:rw:$TMP/esp6" \
  -drive id=hd0,if=none,format=raw,file="$TMP/ring3_casfs2.img" \
  -device virtio-blk-pci,drive=hd0,disable-legacy=on,iommu_platform=on
LOG="$TMP/vtd_ring3_driver.log"
grep -E "IOMMU_|VIRTIO_BLK_SRV|DRV_|H6_" "$LOG" | head -n 20 || true
check_grep "vtd_ring3_driver" "$LOG" "IOMMU_VTD_OK"
check_grep "vtd_ring3_driver" "$LOG" "VIRTIO_BLK_SRV_R3_UP"
check_grep "vtd_ring3_driver" "$LOG" "DRV_R3_ACTIVE_IO_OK"
check_grep "vtd_ring3_driver" "$LOG" "DRV_FAULT_RESTART_OK"
check_grep "vtd_ring3_driver" "$LOG" "H6_DRV_TEST_ALL_PASS"
check_not_grep "vtd_ring3_driver" "$LOG" "IOMMU_FAULT "

# ---- Case 7: Intel 82574L (e1000e, H3) behind the IOMMU ----
make_esp_dir "$TMP/esp7" 1 0
cp "$TMP/disk.img" "$TMP/disk7.img"
if run_case "vtd_e1000e" \
  -machine q35 -cpu qemu64 -m 512M -smp 2 \
  -device intel-iommu,intremap=off,caching-mode=on \
  -netdev user,id=n0 -device e1000e,netdev=n0,romfile= \
  -drive format=raw,file="fat:rw:$TMP/esp7" \
  -drive id=hd0,if=none,format=raw,file="$TMP/disk7.img" \
  -device virtio-blk-pci,drive=hd0,disable-legacy=on,iommu_platform=on; then
  LOG="$TMP/vtd_e1000e.log"
  grep -E "IOMMU_|E1000E_|NET_|NIC_" "$LOG" | head -n 12 || true
  check_grep "vtd_e1000e" "$LOG" "IOMMU_VTD_OK"
  check_grep "vtd_e1000e" "$LOG" "E1000E_INIT_OK"
  check_grep "vtd_e1000e" "$LOG" "NET_ARP_ICMP_DHCP_OK"
  # the card has a domain of its own (a card whose pages are not mapped stays in domain 0 and works, so only this line shows the mapping)
  check_grep "vtd_e1000e" "$LOG" "iommu_domain=true"
  check_not_grep "vtd_e1000e" "$LOG" "IOMMU_FAULT "
fi

echo "=== IOMMU VT-d TEST SUMMARY: $RAN cases, $FAILS failures ==="
if [ "$FAILS" -ne 0 ]; then
  exit 1
fi
echo "IOMMU_VTD_SUITE_OK"
