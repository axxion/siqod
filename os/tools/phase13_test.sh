#!/usr/bin/env bash
# Single-command Phase 13 ("gercek PC'ye guvenli ilk acilis") harness for SiqodOS (WSL Ubuntu + QEMU/OVMF).
# Tests every real-PC safety & bring-up property that QEMU 8.2.2 can exercise:
#   Profile 1: `-m 6144 -smp 8` (>4 GiB RAM, <0x9F000 trampoline, <4G CR3, ECAM_OK, GOP stage banner screendump)
#   Profile 2: `-nic none` without virtio-blk (P1 soft-fail `NET_NONE`, ESP-only boot reaches `SHELL_READY`)
#   Profile 3: `-machine q35,hpet=off -smp 20` (PM-timer fallback without HPET + 20-CPU SMP, no false SMP_4CORE_ATOMIC_OK)
#   Profile 4A: P0 NVMe protective MBR (`0x55 0xAA`) + sentinel -> `NVME_RO_PROBE_OK` & sentinel bytes intact
#   Profile 4B: P5 NVMe `logical_block_size=4096` (4Kn) -> `NVME_LBA_4096_SKIP` & continues to `SHELL_READY`
#   Profile 4C: P5 NVMe `blkdebug` read error injection -> typed `[WARN] NVMe probe failed` & continues to `SHELL_READY`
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

echo "[1/8] Building Ring 3 ELF64s, Phase 13 kernel EFI, and disk.img..."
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

mkdir -p "$TMP/esp_sqdir/EFI/BOOT" "$TMP/esp_sqdir/SQDIR001"
: > "$TMP/esp_sqdir/SQDIR001/BOOTLOG.OFF"  # QEMU fat:rw: damages other files when the guest creates one (BOOTLOG.TXT)
cp "$TMP/KERNELX64.EFI" "$TMP/esp_sqdir/EFI/BOOT/BOOTX64.EFI"
for name in init shell ls cat echo wc grep ping dns tcp_cli sec_bad hello_user sec_nocap sec_ro; do
  dst_name="$name"
  [ "$name" = "tcp_cli" ] && dst_name="tcp"
  [ "$name" = "hello_user" ] && dst_name="hello"
  cp "$TMP/${name}.elf" "$TMP/esp_sqdir/SQDIR001/${dst_name}.elf"
done

cp "$OVMF_VARS" "$TMP/ovmf_vars.fd"

# Create P0 protected NVMe image (protective MBR 0x55AA + sentinel "SIQOD_PROTECT_13" at offset 0)
python3 - "$TMP/nvme_prot.img" <<'PYEOF'
import sys
buf = bytearray(4 * 1024 * 1024)
buf[0:16] = b"SIQOD_PROTECT_13"
buf[510] = 0x55
buf[511] = 0xAA
with open(sys.argv[1], "wb") as f:
    f.write(buf)
PYEOF

truncate -s 4M "$TMP/nvme_4k.img"
truncate -s 4M "$TMP/nvme_err.img"

# P0 gate profiles: a disk that carries another OS' partition (Windows basic data) beside a CASFS partition, and a foreign VirtIO disk
bash "$REPO_ROOT/os/tools/mkgpt.sh" "$TMP/nvme_foreign.img" 4 foreign || exit 11
python3 - "$TMP/virtio_foreign.img" <<'PYEOF'
import hashlib, sys
buf = bytearray(4 * 1024 * 1024)
x = 12345
for i in range(41 * 512):           # sectors 0..40: not blank, no SQDIR001 header at sector 32, no GPT
    x = (x * 1103515245 + 12345) & 0x7FFFFFFF
    buf[i] = 1 + (x >> 16) % 254
buf[0:16] = b"SIQOD_FOREIGN_13"
buf[510] = 0x55
buf[511] = 0xAA
with open(sys.argv[1], "wb") as f:
    f.write(buf)
PYEOF
VFOREIGN_SHA="$(sha256sum "$TMP/virtio_foreign.img" | cut -d' ' -f1)"
NFOREIGN_SHA="$(sha256sum "$TMP/nvme_foreign.img" | cut -d' ' -f1)"

cat > "$TMP/blkdebug.conf" <<'EOF'
[inject-error]
event = "read_aio"
errno = "5"
sector = "0"
EOF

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

run_profile() {
  local log="$1"
  local ppm="$2"
  local machine="$3"
  local ram="$4"
  local smp="$5"
  shift 5
  local extra_args=()
  while [ "$#" -gt 0 ] && [ "$1" != "--" ]; do
    extra_args+=("$1")
    shift
  done
  [ "$#" -gt 0 ] && [ "$1" = "--" ] && shift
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
    -machine "$machine" -cpu "qemu64,+smep,+smap" -smp "$smp" -m "$ram" \
    -boot menu=off -vga std -display none -no-reboot \
    -drive "if=pflash,format=raw,readonly=on,file=$OVMF_CODE" \
    -drive "if=pflash,format=raw,file=$TMP/ovmf_vars.fd" \
    -drive "format=raw,file=fat:rw:$TMP/esp_sqdir" \
    "${extra_args[@]}" \
    -device isa-debug-exit,iobase=0xf4,iosize=0x04 \
    -serial "file:$log" \
    -monitor stdio >/dev/null 2>&1
  return $?
}

echo "[2/8] Profile 1 (P4/P3/P8): -m 6144 -smp 8 (>4 GiB RAM, <0x9F000 trampoline, <4G CR3, ECAM_OK, banner PPM)..."
run_profile "$TMP/p1.log" "$TMP/p1.ppm" "q35" 6144 8 -nic none -- "exit 24"
RC1=$?
echo "=== Profile 1 -m 6144 -smp 8 (qemu-exit: $RC1) ==="
check_line "$TMP/p1.log" "ECAM_OK" 21
check_line "$TMP/p1.log" "MEM_SUMMARY" 21
check_line "$TMP/p1.log" "SMP_NCORE_ATOMIC_OK cpus=8" 21
check_line "$TMP/p1.log" "NET_NONE" 21
check_line "$TMP/p1.log" "SHELL_READY" 21
if [ "$RC1" -ne 49 ]; then
  echo "FAIL (exit 21): Profile 1 expected 49, got $RC1" >&2
  cat "$TMP/p1.log" >&2
  exit 21
fi
python3 - "$TMP/p1.ppm" <<'PYEOF' || exit 21
import sys
raw = open(sys.argv[1], "rb").read()
lines, pos = [], 0
while len(lines) < 3:
    nl = raw.index(b"\n", pos)
    line = raw[pos:nl].strip()
    pos = nl + 1
    if not line.startswith(b"#"):
        lines.append(line)
w, h = map(int, lines[1].split())
px = raw[pos:]
# Check top-right Stage Banner box (x in [w-312, w-8], y in [8, 24]) has banner background or cyan pixels
banner_hits = 0
for y in range(8, 24):
    for x in range(w - 312, w - 8):
        o = (y * w + x) * 3
        r, g, b = px[o], px[o+1], px[o+2]
        if (r, g, b) == (30, 41, 59) or (r, g, b) == (124, 196, 255):
            banner_hits += 1
assert banner_hits > 1000, f"stage banner missing (hits={banner_hits})"
print(f"STAGE_BANNER_PPM_OK ({w}x{h}, banner_px={banner_hits})")
PYEOF

echo "[3/8] Profile 2 (P4/P1): -machine q35,hpet=off -smp 20 (PM-timer fallback + 20 CPUs, no false SMP_4CORE)..."
run_profile "$TMP/p2.log" "" "q35,hpet=off" 512 20 -nic none -- "exit 24"
RC2=$?
echo "=== Profile 2 hpet=off -smp 20 (qemu-exit: $RC2) ==="
check_line "$TMP/p2.log" "ACPI_HPET_BASE=0x0" 22
check_line "$TMP/p2.log" "ACPI_PM_TMR=0x608" 22
check_line "$TMP/p2.log" "LAPIC_CALIB_OK" 22
check_line "$TMP/p2.log" "ACPI_MADT_CPUS=20" 22
check_line "$TMP/p2.log" "SMP_NCORE_ATOMIC_OK cpus=20" 22
if grep -Fq "SMP_4CORE_ATOMIC_OK" "$TMP/p2.log"; then
  echo "FAIL (exit 22): false SMP_4CORE_ATOMIC_OK printed for -smp 20!" >&2
  exit 22
fi
check_line "$TMP/p2.log" "SHELL_READY" 22
if [ "$RC2" -ne 49 ]; then
  echo "FAIL (exit 22): Profile 2 expected 49, got $RC2" >&2
  cat "$TMP/p2.log" >&2
  exit 22
fi

echo "[4/8] Profile 3 (P0): NVMe with protective MBR (0x55AA) + sentinel MUST remain READ-ONLY..."
run_profile "$TMP/p3.log" "" "q35" 256 2 -nic none \
  -drive "file=$TMP/nvme_prot.img,format=raw,if=none,id=nvp" \
  -device "nvme,serial=prot0,drive=nvp" \
  -- "exit 24"
RC3=$?
echo "=== Profile 3 P0 NVMe RO guard (qemu-exit: $RC3) ==="
check_line "$TMP/p3.log" "NVME_RO_PROBE_OK" 23
if ! grep -F "NVME_RO_PROBE_OK" "$TMP/p3.log" | grep -Fq "bm=restored"; then
  echo "FAIL (exit 23): the NVMe read-only probe left bus mastering switched on (no bm=restored)" >&2
  exit 23
fi
if grep -Fq "NVME_CASFS_OK" "$TMP/p3.log"; then
  echo "FAIL (exit 23): P0 violation! NVMe wrote to a disk with 0x55AA protective MBR!" >&2
  exit 23
fi
python3 - "$TMP/nvme_prot.img" <<'PYEOF' || exit 23
import sys
data = open(sys.argv[1], "rb").read(512)
assert data[0:16] == b"SIQOD_PROTECT_13", "P0 violation: sentinel overwritten!"
assert data[510] == 0x55 and data[511] == 0xAA, "P0 violation: MBR signature overwritten!"
print("NVME_SENTINEL_INTACT_OK")
PYEOF
if [ "$RC3" -ne 49 ]; then
  echo "FAIL (exit 23): Profile 3 expected 49, got $RC3" >&2
  cat "$TMP/p3.log" >&2
  exit 23
fi

echo "[5/8] Profile 4 (P5): NVMe 4Kn (logical_block_size=4096) -> NVME_LBA_4096_SKIP..."
run_profile "$TMP/p4.log" "" "q35" 256 2 -nic none \
  -drive "file=$TMP/nvme_4k.img,format=raw,if=none,id=nv4k" \
  -device "nvme,id=nvc4k,serial=nv4k0" \
  -device "nvme-ns,drive=nv4k,bus=nvc4k,nsid=1,logical_block_size=4096,physical_block_size=4096" \
  -- "exit 24"
RC4=$?
echo "=== Profile 4 NVMe 4Kn (qemu-exit: $RC4) ==="
check_line "$TMP/p4.log" "NVME_LBA_4096_SKIP" 24
check_line "$TMP/p4.log" "SHELL_READY" 24
if [ "$RC4" -ne 49 ]; then
  echo "FAIL (exit 24): Profile 4 expected 49, got $RC4" >&2
  cat "$TMP/p4.log" >&2
  exit 24
fi

echo "[6/8] Profile 5 (P5): NVMe blkdebug read error injection -> typed WARN & continues to SHELL_READY..."
run_profile "$TMP/p5.log" "" "q35" 256 2 -nic none \
  -drive "file=blkdebug:$TMP/blkdebug.conf:$TMP/nvme_err.img,format=raw,if=none,id=nve" \
  -device "nvme,serial=nverr,drive=nve" \
  -- "exit 24"
RC5=$?
echo "=== Profile 5 blkdebug read error (qemu-exit: $RC5) ==="
check_line "$TMP/p5.log" "[WARN] NVMe probe failed: NVME_CMD_ERR" 25
check_line "$TMP/p5.log" "SHELL_READY" 25
if [ "$RC5" -ne 49 ]; then
  echo "FAIL (exit 25): Profile 5 expected 49, got $RC5" >&2
  cat "$TMP/p5.log" >&2
  exit 25
fi

echo "[7/8] Profile 6 (R53-C): NVMe GPT with a Windows partition beside a CASFS partition -> gate refuses, disk byte-identical..."
run_profile "$TMP/p6.log" "" "q35" 256 2 -nic none \
  -drive "file=$TMP/nvme_foreign.img,format=raw,if=none,id=nvf" \
  -device "nvme,serial=foreign0,drive=nvf" \
  -- "exit 24"
RC6=$?
echo "=== Profile 6 NVMe foreign GPT (qemu-exit: $RC6) ==="
check_line "$TMP/p6.log" "NVME_RO_PROBE_OK" 27
check_line "$TMP/p6.log" "gate=none" 27
if grep -Fq "NVME_CASFS_OK" "$TMP/p6.log"; then
  echo "FAIL (exit 27): P0 violation! NVMe wrote to a disk that carries another OS' partition!" >&2
  exit 27
fi
if [ "$(sha256sum "$TMP/nvme_foreign.img" | cut -d' ' -f1)" != "$NFOREIGN_SHA" ]; then
  echo "FAIL (exit 27): P0 violation! the foreign NVMe disk image changed!" >&2
  exit 27
fi
echo "NVME_FOREIGN_GPT_UNTOUCHED_OK"
if [ "$RC6" -ne 49 ]; then
  echo "FAIL (exit 27): Profile 6 expected 49, got $RC6" >&2
  cat "$TMP/p6.log" >&2
  exit 27
fi

echo "[8/8] Profile 7 (R53-C, P0 data-loss): a foreign VirtIO-blk disk is never formatted or written by a file-system write..."
run_profile "$TMP/p7.log" "" "q35" 256 2 -nic none \
  -drive "file=$TMP/virtio_foreign.img,format=raw,if=none,id=vf0" \
  -device virtio-blk-pci,drive=vf0,disable-legacy=on \
  -- "echo x > a.txt" "cat a.txt" "exit 24"
RC7=$?
echo "=== Profile 7 VirtIO foreign disk (qemu-exit: $RC7) ==="
check_line "$TMP/p7.log" "SHELL_READY" 28
if [ "$(sha256sum "$TMP/virtio_foreign.img" | cut -d' ' -f1)" != "$VFOREIGN_SHA" ]; then
  echo "FAIL (exit 28): P0 violation! the foreign VirtIO disk image changed (formatted or written)!" >&2
  exit 28
fi
echo "VIRTIO_FOREIGN_DISK_UNTOUCHED_OK"
if [ "$RC7" -ne 49 ]; then
  echo "FAIL (exit 28): Profile 7 expected 49, got $RC7" >&2
  cat "$TMP/p7.log" >&2
  exit 28
fi

echo "PASS: SiqodOS Phase 13 real-PC safety & bring-up harness succeeded across all 7 profiles!"
exit 0
