#!/bin/bash
# Run a UEFI application (`siq build --target uefi-x86_64`) under QEMU with OVMF and print what it wrote to the serial console.
#
#   run_qemu.sh IMAGE.efi [TIMEOUT_SECONDS]
#
# The image is started by the UEFI shell from a startup script (a file on a FAT volume that QEMU makes from a directory), which then prints the status
# the application returned and shuts the machine down, so that the run ends by itself. Standard output is the application's text (terminal escape
# sequences and carriage returns removed, from the line after the command to the line before the status), then one last line `uefi-status: 0x...`
# (the shell shows the status without the high bit that marks an error: `proc.exit(3)` shows 0x3, a trap 0x65). Exit status: 0, or 1 when the machine
# did not finish within the timeout or the shell did not run the application, 2 for a bad call, 77 (skipped) when `qemu-system-x86_64` or OVMF is not
# installed. Nothing is downloaded or installed. The firmware's variable store is a copy in a temporary directory, so the run changes no file of the system.
#
# Where OVMF is looked for: `SIQ_OVMF_CODE` and `SIQ_OVMF_VARS` (a pair of files, the code read-only and the variables copied), else the places of
# Debian and Ubuntu (`/usr/share/OVMF/OVMF_CODE_4M.fd`, `OVMF_CODE.fd`), Fedora (`/usr/share/edk2/ovmf`) and Arch (`/usr/share/edk2/x64`). `SIQ_QEMU` names
# another `qemu-system-x86_64`; `SIQ_QEMU_LOCK` a lock file taken with `flock` while the machine runs (for a host that shares its emulator).
set -u
image="${1:-}"
limit="${2:-90}"
[ -n "$image" ] && [ -f "$image" ] || { echo "usage: run_qemu.sh IMAGE.efi [TIMEOUT_SECONDS]" >&2; exit 2; }
qemu="${SIQ_QEMU:-qemu-system-x86_64}"
command -v "$qemu" >/dev/null 2>&1 || { echo "skipped: $qemu is not installed" >&2; exit 77; }
code="${SIQ_OVMF_CODE:-}"
vars="${SIQ_OVMF_VARS:-}"
if [ -z "$code" ]; then
  for pair in /usr/share/OVMF/OVMF_CODE_4M.fd:/usr/share/OVMF/OVMF_VARS_4M.fd /usr/share/OVMF/OVMF_CODE.fd:/usr/share/OVMF/OVMF_VARS.fd \
              /usr/share/edk2/ovmf/OVMF_CODE.fd:/usr/share/edk2/ovmf/OVMF_VARS.fd /usr/share/edk2/x64/OVMF_CODE.4m.fd:/usr/share/edk2/x64/OVMF_VARS.4m.fd; do
    if [ -f "${pair%%:*}" ] && [ -f "${pair##*:}" ]; then code="${pair%%:*}"; vars="${pair##*:}"; break; fi
  done
fi
[ -n "$code" ] && [ -f "$code" ] && [ -n "$vars" ] && [ -f "$vars" ] || { echo "skipped: no OVMF firmware found (set SIQ_OVMF_CODE and SIQ_OVMF_VARS)" >&2; exit 77; }
work="$(mktemp -d)" || exit 2
cleanup() {
  rm -f "$work/esp/app.efi" "$work/esp/startup.nsh" "$work/vars.fd" "$work/serial.txt"
  rmdir "$work/esp" 2>/dev/null
  rmdir "$work" 2>/dev/null
}
trap cleanup EXIT
mkdir "$work/esp"
cp "$image" "$work/esp/app.efi"
printf 'app.efi\r\necho uefi-status: %%lasterror%%\r\nreset -s\r\n' > "$work/esp/startup.nsh"
cp "$vars" "$work/vars.fd"
run() {
  # -net none: no network boot attempt; -no-reboot: a reset ends the machine; the shell waits five seconds for a key before it runs startup.nsh.
  timeout "$limit" "$qemu" -machine q35 -m 256 -display none -serial stdio -net none -no-reboot \
    -drive "if=pflash,format=raw,readonly=on,file=$code" -drive "if=pflash,format=raw,file=$work/vars.fd" \
    -drive "format=raw,file=fat:rw:$work/esp" < /dev/null > "$work/serial.txt" 2>&1
}
if [ -n "${SIQ_QEMU_LOCK:-}" ]; then
  ( flock 9; run ) 9>"$SIQ_QEMU_LOCK"
else
  run
fi
rc=$?
clean=$(sed -e 's/\x1b\[[0-9;=?]*[A-Za-z]//g' "$work/serial.txt" | tr -d '\r')
if [ $rc -ne 0 ] || ! printf '%s\n' "$clean" | grep -q '^uefi-status: '; then
  echo "the machine did not finish (qemu exit $rc); the serial text follows" >&2
  printf '%s\n' "$clean" | tail -40 >&2
  exit 1
fi
# From the line after `Shell> app.efi` to the line before the `echo`.
printf '%s\n' "$clean" | awk '/Shell> app.efi/{on=1;next} /Shell> echo uefi-status/{on=0} on{print} /^uefi-status: /{print}'
exit 0
