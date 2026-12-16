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
# another `qemu-system-x86_64`; `SIQ_QEMU_LOCK` a lock file taken with `flock` while the machine runs (for a host that shares its emulator), and
# `SIQ_QEMU_LOCK_WAIT` the seconds to wait for it (default: for ever; a run that cannot get the lock in time is skipped, exit 77).
# `SIQ_QEMU_EXIT_DEVICE=1` adds the `isa-debug-exit` device at port 0xF4 (size 4): an image that writes `v` there ends the machine with the QEMU status
# `2v+1`, and the script prints the serial text from the line after `Shell> app.efi` and a last line `qemu-exit: N` (exit 0); a run that ends any other way (and `v` 0) is exit 1 as before
# (9.580: the text and the status of an image that does not return to the shell).
# `SIQ_QEMU_ARGS` adds arguments to QEMU (`-vga std`, `-m 512`). `SIQ_QEMU_MONITOR` sends commands to QEMU's monitor while the application runs: lines of
# `MARKER::COMMAND` (or joined by `|||`), each sent once, when MARKER has appeared in the serial text (for example `drawn::screendump /tmp/x.ppm`, or
# `ready::sendkey x`; `@3 ` before the command waits three seconds first); the monitor is on a TCP port of the loopback interface for the length of the run
# (9.578). `SIQ_QEMU_DATA=DIR` copies the files of DIR (a path as the script sees it, no sub-directories) to the root of the volume beside `app.efi`, so that an image can read
# them from the EFI system partition it was loaded from (9.588); they are taken off again at the end. `SIQ_QEMU_SHUTDOWN=1` says the application ends the machine itself (`reset_system`): no status line is expected, the text after the command is printed.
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
  [ -z "${watch_pid:-}" ] || kill "$watch_pid" 2>/dev/null
  # The files of the volume: the application, the script, the data, and what the application wrote (all in the one level of the directory this script made).
  for f in "$work/esp"/*; do
    [ -f "$f" ] && rm -f "$f"
  done
  rm -f "$work/vars.fd" "$work/serial.txt"
  rmdir "$work/esp" 2>/dev/null
  rmdir "$work" 2>/dev/null
}
trap cleanup EXIT
mkdir "$work/esp"
cp "$image" "$work/esp/app.efi"
if [ -n "${SIQ_QEMU_DATA:-}" ]; then
  for f in "$SIQ_QEMU_DATA"/*; do
    [ -f "$f" ] && cp "$f" "$work/esp/"
  done
fi
printf 'app.efi\r\necho uefi-status: %%lasterror%%\r\nreset -s\r\n' > "$work/esp/startup.nsh"
cp "$vars" "$work/vars.fd"
SIQ_QEMU_MONITOR="${SIQ_QEMU_MONITOR:-}"
SIQ_QEMU_MONITOR="${SIQ_QEMU_MONITOR//|||/$'\n'}"
monitor_args=""
watch_pid=""
if [ -n "$SIQ_QEMU_MONITOR" ]; then
  port=$(( 20000 + RANDOM % 20000 ))
  monitor_args="-monitor tcp:127.0.0.1:$port,server,nowait"
  (
    sent=""
    while :; do
      n=0
      while IFS= read -r line; do
        n=$((n + 1))
        [ -n "$line" ] || continue
        marker="${line%%::*}"
        cmd="${line#*::}"
        case " $sent " in *" $n "*) continue ;; esac
        if grep -qF -- "$marker" "$work/serial.txt" 2>/dev/null; then
          if exec 3<>"/dev/tcp/127.0.0.1/$port" 2>/dev/null; then
            case "$cmd" in @[0-9]*) delay="${cmd%% *}"; sleep "${delay#@}"; cmd="${cmd#* }" ;; esac
            printf '%s\n' "$cmd" >&3
            sleep 2
            exec 3>&-
            sent="$sent $n"
          fi
        fi
      done <<< "$SIQ_QEMU_MONITOR"
      sleep 0.3
    done
  ) &
  watch_pid=$!
fi
extra=""
[ -n "${SIQ_QEMU_EXIT_DEVICE:-}" ] && extra="-device isa-debug-exit,iobase=0xf4,iosize=0x04"
run() {
  # -net none: no network boot attempt; -no-reboot: a reset ends the machine; the shell waits five seconds for a key before it runs startup.nsh.
  # shellcheck disable=SC2086
  timeout "$limit" "$qemu" -machine q35 -m 256 -display none -serial stdio -net none -no-reboot $extra $monitor_args ${SIQ_QEMU_ARGS:-} \
    -drive "if=pflash,format=raw,readonly=on,file=$code" -drive "if=pflash,format=raw,file=$work/vars.fd" \
    -drive "format=raw,file=fat:rw:$work/esp" < /dev/null > "$work/serial.txt" 2>&1
}
if [ -n "${SIQ_QEMU_LOCK:-}" ]; then
  waitopt=""
  [ -n "${SIQ_QEMU_LOCK_WAIT:-}" ] && waitopt="-w $SIQ_QEMU_LOCK_WAIT"
  # shellcheck disable=SC2086
  ( flock $waitopt 9 || exit 99; run ) 9>"$SIQ_QEMU_LOCK"
else
  run
fi
rc=$?
[ -z "$watch_pid" ] || kill "$watch_pid" 2>/dev/null
if [ $rc -eq 99 ]; then
  echo "skipped: the lock $SIQ_QEMU_LOCK was not free within ${SIQ_QEMU_LOCK_WAIT:-?} seconds" >&2
  exit 77
fi
clean=$(sed -e 's/\x1b\[[0-9;=?]*[A-Za-z]//g' "$work/serial.txt" | tr -d '\r')
if [ -n "${SIQ_QEMU_EXIT_DEVICE:-}" ] && [ $rc -ge 3 ] && [ $rc -ne 124 ] && [ $((rc % 2)) -eq 1 ]; then
  printf '%s\n' "$clean" | awk '/Shell> app.efi/{on=1;next} on{print}'
  echo "qemu-exit: $rc"
  exit 0
fi
if [ -n "${SIQ_QEMU_SHUTDOWN:-}" ] && [ $rc -eq 0 ]; then
  printf '%s\n' "$clean" | awk '/Shell> app.efi/{on=1;next} on{print}'
  exit 0
fi
if [ $rc -ne 0 ] || ! printf '%s\n' "$clean" | grep -q '^uefi-status: '; then
  echo "the machine did not finish (qemu exit $rc); the serial text follows" >&2
  printf '%s\n' "$clean" | tail -40 >&2
  exit 1
fi
# From the line after `Shell> app.efi` to the line before the `echo`.
printf '%s\n' "$clean" | awk '/Shell> app.efi/{on=1;next} /Shell> echo uefi-status/{on=0} on{print} /^uefi-status: /{print}'
exit 0
