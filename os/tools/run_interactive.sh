#!/usr/bin/env bash
# Interactive SiqodOS launcher for WSLg / Linux (QEMU `-display gtk` + `-serial mon:stdio`).
# Opens a graphical window displaying the live 8x16 colored UEFI GOP framebuffer console
# with PS/2 keyboard input, while keeping COM1 serial + QEMU monitor in the terminal.
#
# Usage:
#   bash os/tools/run_interactive.sh [--disk /path/to/persistent.img]
set -eu

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"

QEMU_BIN="${QEMU_BIN:-/usr/bin/qemu-system-x86_64}"
OVMF_CODE="${OVMF_CODE:-/usr/share/OVMF/OVMF_CODE_4M.fd}"
OVMF_VARS="${OVMF_VARS:-/usr/share/OVMF/OVMF_VARS_4M.fd}"

PERSIST_DISK=""
while [ "$#" -gt 0 ]; do
  case "$1" in
    --disk)
      PERSIST_DISK="${2:-}"
      shift 2
      ;;
    *)
      echo "usage: run_interactive.sh [--disk /path/to/disk.img]" >&2
      exit 2
      ;;
  esac
done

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

echo "[1/3] Building 12 Ring 3 ELF64 programs and kernel EFI..."
for prog in init shell ping dns tcp_cli sec_bad hello_user; do
  "$SIQ_BIN" build "$(to_compiler_path "$REPO_ROOT/os/user/${prog}.sq")" \
    --target x86_64-none --base 0x8000400000 \
    -o "$(to_compiler_path "$TMP/${prog}.elf")"
done
for tool in cat ls echo wc grep; do
  "$SIQ_BIN" build "$(to_compiler_path "$REPO_ROOT/os/user/coreutils/src/${tool}.sq")" \
    --target x86_64-none --base 0x8000400000 \
    -o "$(to_compiler_path "$TMP/${tool}.elf")"
done
"$SIQ_BIN" build "$(to_compiler_path "$REPO_ROOT/os/kernel")" \
  --target uefi-x86_64 \
  -o "$(to_compiler_path "$TMP/KERNELX64.EFI")"

DISK_PATH="${PERSIST_DISK:-$TMP/disk.img}"
if [ -z "$PERSIST_DISK" ] || [ ! -f "$PERSIST_DISK" ]; then
  echo "[2/3] Packing VirtIO-blk disk image ($DISK_PATH)..."
  bash "$REPO_ROOT/os/tools/mkdisk.sh" "$DISK_PATH" \
    "init=$TMP/init.elf" "shell=$TMP/shell.elf" \
    "ls=$TMP/ls.elf" "cat=$TMP/cat.elf" "echo=$TMP/echo.elf" "wc=$TMP/wc.elf" "grep=$TMP/grep.elf" \
    "ping=$TMP/ping.elf" "dns=$TMP/dns.elf" "tcp=$TMP/tcp_cli.elf" \
    "sec_bad=$TMP/sec_bad.elf" "hello=$TMP/hello_user.elf"
fi

mkdir -p "$TMP/esp/EFI/BOOT"
cp "$TMP/KERNELX64.EFI" "$TMP/esp/EFI/BOOT/BOOTX64.EFI"
cp "$OVMF_VARS" "$TMP/ovmf_vars.fd"

echo "[3/3] Launching interactive QEMU (WSLg GTK window + -serial mon:stdio)..."
echo "      Type commands directly in the QEMU window; press Ctrl+A X in terminal to quit."
exec "$QEMU_BIN" \
  -machine q35 -cpu qemu64,+smep,+smap -smp 4 -m 256 \
  -boot menu=off -vga std \
  -display gtk \
  -no-reboot \
  -drive "if=pflash,format=raw,readonly=on,file=$OVMF_CODE" \
  -drive "if=pflash,format=raw,file=$TMP/ovmf_vars.fd" \
  -drive "format=raw,file=fat:rw:$TMP/esp" \
  -drive "file=$DISK_PATH,format=raw,if=none,id=d0" \
  -device virtio-blk-pci,drive=d0,disable-modern=on \
  -netdev user,id=n0 \
  -device virtio-net-pci,netdev=n0,disable-modern=on,romfile= \
  -device isa-debug-exit,iobase=0xf4,iosize=0x04 \
  -serial mon:stdio
