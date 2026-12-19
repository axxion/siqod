#!/usr/bin/env bash
# Acceptance test: FADT IAPC_BOOT_ARCH bit 1 == 0 (QEMU -machine q35,i8042=off).
# Proves via QEMU's own memory_region_ops_read/write + pckbd_* trace that:
#   1) FADT IAPC_BOOT_ARCH bit 1 == 0 is parsed and logged by the kernel.
#   2) The kernel emits I8042_ABSENT_ACPI and brings up xHCI HID keyboard (XHCI_HID_KBD_OK).
#   3) Interactive shell input (echo i8042_off_ok + exit 24 -> rc=49) works purely over xHCI.
#   4) Once the kernel starts (observed via COM1 0x3f8 writes in the same QEMU trace),
#      ports 0x60/0x64 and pckbd/i8042 are NEVER touched (0 accesses).
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"

if [ ! -d /root/.siq ]; then
  echo "ERR: /root/.siq directory missing" >&2
  exit 10
fi

QEMU_BIN="${QEMU_BIN:-/usr/bin/qemu-system-x86_64}"
OVMF_CODE="${OVMF_CODE:-/usr/share/OVMF/OVMF_CODE_4M.fd}"
OVMF_VARS="${OVMF_VARS:-/usr/share/OVMF/OVMF_VARS_4M.fd}"
LOCK_FILE="${SIQ_QEMU_LOCK:-/root/linux-slot.lock}"

TMP="$(mktemp -d /tmp/siq_i8042_absent_XXXXXX)"
trap 'rm -rf "$TMP"' EXIT

ESP_IMG="${1:-}"
if [ -z "$ESP_IMG" ]; then
  ESP_IMG="$TMP/esp.img"
  bash "$REPO_ROOT/os/tools/make_esp_image.sh" "$ESP_IMG" >/dev/null
fi

LOG="$TMP/serial.log"
TRACE="$TMP/io_trace.log"
VARS="$TMP/ovmf_vars.fd"
cp "$OVMF_VARS" "$VARS"
: > "$LOG"
: > "$TRACE"

(
  exec 9>"$LOCK_FILE"
  flock -w 900 9

  mkfifo "$TMP/m.in" "$TMP/m.out"
  exec 8<>"$TMP/m.out"
  exec 7<>"$TMP/m.in"

  timeout 120 "$QEMU_BIN" \
    -machine q35,i8042=off \
    -cpu qemu64,+smep,+smap \
    -smp 2 \
    -m 1024 \
    -boot menu=off \
    -device VGA,edid=on,xres=1024,yres=768,vgamem_mb=32 \
    -display none \
    -no-reboot \
    -drive "if=pflash,format=raw,readonly=on,file=$OVMF_CODE" \
    -drive "if=pflash,format=raw,file=$VARS" \
    -drive "format=raw,file=$ESP_IMG,snapshot=on" \
    -nic none \
    -device isa-debug-exit,iobase=0xf4,iosize=0x04 \
    -device qemu-xhci,id=xhci0 \
    -device usb-kbd,bus=xhci0.0 \
    -d "trace:memory_region_ops_read,trace:memory_region_ops_write,trace:pckbd_*" \
    -D "$TRACE" \
    -serial "file:$LOG" \
    -monitor "pipe:$TMP/m" >/dev/null 2>&1 &
  qpid=$!

  {
    for i in $(seq 1 600); do
      if ! kill -0 "$qpid" 2>/dev/null; then break; fi
      if grep -Fq "SHELL_READY" "$LOG" 2>/dev/null; then break; fi
      sleep 0.1
    done
    sleep 0.3
    for k in e c h o spc i 8 0 4 2 shift-minus o f f shift-minus o k ret; do
      printf "sendkey %s\n" "$k" >&7; sleep 0.08
    done
    sleep 0.5
    for k in e x i t spc 2 4 ret; do
      printf "sendkey %s\n" "$k" >&7; sleep 0.08
    done
    sleep 2
  } &
  wpid=$!

  set +e
  wait "$qpid"
  qrc=$?
  set -e
  kill "$wpid" 2>/dev/null || true
  wait "$wpid" 2>/dev/null || true
  exec 7>&- 8<&-

  echo "=== i8042_absent_test rc=$qrc ==="
  grep -E "ACPI_BOOT_ARCH|I8042_|XHCI_|i8042_off_ok|SHELL_READY|WARN" "$LOG" || true

  if [ "$qrc" -ne 49 ]; then
    echo "FAIL: expected qemu exit code 49, got $qrc" >&2
    exit 1
  fi
  if ! grep -Fq "I8042_ABSENT_ACPI" "$LOG"; then
    echo "FAIL: missing I8042_ABSENT_ACPI in serial log" >&2
    exit 1
  fi
  if ! grep -Fq "XHCI_HID_KBD_OK" "$LOG"; then
    echo "FAIL: missing XHCI_HID_KBD_OK in serial log" >&2
    exit 1
  fi
  if ! grep -Fq "i8042_off_ok" "$LOG"; then
    echo "FAIL: missing i8042_off_ok shell echo in serial log" >&2
    exit 1
  fi

  python3 - "$LOG" "$TRACE" <<'PY'
import re, sys

log_path, trace_path = sys.argv[1], sys.argv[2]
with open(log_path, "r", errors="replace") as f:
    log_txt = f.read()

m = re.search(r"ACPI_BOOT_ARCH=0x([0-9a-fA-F]+)", log_txt)
if not m:
    print("FAIL: ACPI_BOOT_ARCH not found in serial log", file=sys.stderr)
    sys.exit(1)
boot_arch = int(m.group(1), 16)
if (boot_arch & 0x0002) != 0:
    print(f"FAIL: expected FADT IAPC_BOOT_ARCH bit 1 == 0, got 0x{boot_arch:x}", file=sys.stderr)
    sys.exit(1)

pat = re.compile(
    r"^(memory_region_ops_read|memory_region_ops_write)\s+cpu\s+\d+\s+mr\s+0x[0-9a-fA-F]+\s+"
    r"addr\s+0x([0-9a-fA-F]+)\s+value\s+0x([0-9a-fA-F]+)\s+size\s+\d+\s+name\s+'([^']*)'"
)
com1_buf = bytearray()
kernel_started = False
pre_kernel_i8042 = 0
post_kernel_i8042 = 0
pckbd_events = 0
total_io = 0

with open(trace_path, "r", errors="replace") as f:
    for line in f:
        s = line.strip()
        if s.startswith("pckbd_"):
            pckbd_events += 1
            continue
        mm = pat.match(s)
        if not mm:
            continue
        total_io += 1
        kind, addr_s, val_s, name = mm.group(1), mm.group(2), mm.group(3), mm.group(4)
        addr = int(addr_s, 16)
        val = int(val_s, 16)
        # QEMU serial MR logs THR writes as name='serial', addr=0x0 (or 0x3f8 depending on QEMU version)
        if kind == "memory_region_ops_write" and name == "serial" and addr in (0, 0x3F8):
            com1_buf.append(val & 0xFF)
            if not kernel_started and b"ACPI_BOOT_ARCH=" in com1_buf[-64:]:
                kernel_started = True
        is_i8042 = ("i8042" in name.lower()) or (name == "io" and addr in (0x60, 0x64))
        if is_i8042:
            if kernel_started:
                post_kernel_i8042 += 1
            else:
                pre_kernel_i8042 += 1

print(
    f"FADT IAPC_BOOT_ARCH=0x{boot_arch:x} (bit1=0) total_mr_ops={total_io} "
    f"pckbd_events={pckbd_events} pre_kernel_i8042={pre_kernel_i8042} post_kernel_i8042={post_kernel_i8042}"
)
if not kernel_started:
    print("FAIL: did not observe kernel COM1 marker in QEMU trace", file=sys.stderr)
    sys.exit(1)
if pckbd_events != 0 or post_kernel_i8042 != 0:
    print(f"FAIL: observed i8042/pckbd activity after kernel boot!", file=sys.stderr)
    sys.exit(1)
print("I8042_ABSENT_ACCEPTANCE_PASS")
PY
)
