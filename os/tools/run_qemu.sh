#!/usr/bin/env bash
# Draft QEMU x86-64 + OVMF runner for SiqodOS (runs inside WSL Ubuntu).
# Execution awaits `--target uefi-x86_64` `.efi` output from the compiler track.
#
# Usage (inside WSL Ubuntu):
#   bash os/tools/run_qemu.sh /path/to/BOOTX64.EFI [timeout_secs]

set -euo pipefail

# Guard: verify we are running in the expected WSL Ubuntu environment.
if ! test -d /root/.siq; then
    echo "error: expected WSL Ubuntu environment (/root/.siq not found)" >&2
    exit 1
fi

if [ "$#" -lt 1 ] || [ "$#" -gt 2 ]; then
    echo "usage: $0 <path-to-BOOTX64.EFI> [timeout_secs]" >&2
    exit 2
fi

EFI_BIN="$1"
TIMEOUT_SECS="${2:-15}"

QEMU_BIN="/usr/bin/qemu-system-x86_64"
OVMF_CODE="/usr/share/OVMF/OVMF_CODE_4M.fd"
OVMF_VARS="/usr/share/OVMF/OVMF_VARS_4M.fd"
LOCK_FILE="/root/linux-slot.lock"

if [ ! -f "$EFI_BIN" ]; then
    echo "error: EFI binary not found: $EFI_BIN" >&2
    exit 1
fi
if [ ! -x "$QEMU_BIN" ]; then
    echo "error: qemu-system-x86_64 not found at $QEMU_BIN" >&2
    exit 1
fi
if [ ! -f "$OVMF_CODE" ] || [ ! -f "$OVMF_VARS" ]; then
    echo "error: OVMF firmware files not found under /usr/share/OVMF" >&2
    exit 1
fi

WORK_DIR="$(mktemp -d)"

# Safe cleanup: remove only explicitly known files and empty directories (no rm -rf).
cleanup() {
    rm -f "$WORK_DIR/esp/EFI/BOOT/BOOTX64.EFI"
    rm -f "$WORK_DIR/OVMF_VARS.fd"
    rmdir "$WORK_DIR/esp/EFI/BOOT" 2>/dev/null || true
    rmdir "$WORK_DIR/esp/EFI" 2>/dev/null || true
    rmdir "$WORK_DIR/esp" 2>/dev/null || true
    rmdir "$WORK_DIR" 2>/dev/null || true
}
trap cleanup EXIT

mkdir -p "$WORK_DIR/esp/EFI/BOOT"
cp "$EFI_BIN" "$WORK_DIR/esp/EFI/BOOT/BOOTX64.EFI"
cp "$OVMF_VARS" "$WORK_DIR/OVMF_VARS.fd"

# Serialize QEMU runs across the host slot lock and enforce a hard timeout.
exec 9>"$LOCK_FILE"
flock 9

timeout "${TIMEOUT_SECS}s" "$QEMU_BIN" \
    -machine q35 \
    -m 256M \
    -smp 2 \
    -display none \
    -serial stdio \
    -monitor none \
    -no-reboot \
    -drive "if=pflash,format=raw,readonly=on,file=$OVMF_CODE" \
    -drive "if=pflash,format=raw,file=$WORK_DIR/OVMF_VARS.fd" \
    -drive "format=raw,file=fat:rw:$WORK_DIR/esp"
