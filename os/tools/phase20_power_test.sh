#!/usr/bin/env bash
# Single-command Phase 20 (R65 step 1: clean reboot and ACPI S5 power-off) QEMU+OVMF harness.
#
# Scenarios (each boots the real kernel, drives the shell through the QEMU monitor `sendkey`, one QEMU at a time under the shared lock):
#   shutdown  : q35 / pc / q35 with i8042=off + xHCI keyboard. NO `-no-reboot`, NO `-no-shutdown`: ACPI S5 must make QEMU quit by itself
#               (exit status 0), after `POWEROFF_S5_OK`, with exactly ONE boot banner (a reset would show a second one).
#   reboot    : with `-no-reboot` the reset ends QEMU (exit 0, `REBOOT_RESET_OK`, one banner); without it a second boot must appear
#               (two banners) and its shell must answer (`exit 24` -> QEMU exit status 49). q35, pc and the xHCI keyboard row.
#   methods   : the test hook `\SQDIR001\REBOOT.TST` skips leading reboot methods so every fallback (i8042, cf9, triple fault) really fires.
#   unknown S5: hook value `U` forces the "S5 values unknown" path: `POWEROFF_S5_UNKNOWN`, halt message, debug-exit status 0x2F (QEMU 95).
#   denial    : `run sec_nocap` (console-only sandbox) must be refused ops 51 and 52 (`SEC_NOCAP_DENIED_OK`), and the machine stays up.
# Needs WSL Ubuntu with QEMU + OVMF, like phase19_test.sh. Env: SIQ, QEMU_BIN, OVMF_CODE, OVMF_VARS, SIQ_QEMU_LOCK, PHASE20_ONLY (comma list of scenario names).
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
QEMU_TIMEOUT="${SIQ_QEMU_TIMEOUT:-150}"
ONLY="${PHASE20_ONLY:-}"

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

echo "[1/3] Building Ring 3 ELF64s and the kernel EFI..."
"$SIQ_BIN" build "$(to_compiler_path "$REPO_ROOT/os/user/init_sup")" \
  --target x86_64-none --base 0x8000400000 \
  -o "$(to_compiler_path "$TMP/init.elf")" || exit 11
for prog in shell sec_bad hello_user sec_nocap sec_ro; do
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

mkdir -p "$TMP/esp0/EFI/BOOT" "$TMP/esp0/SQDIR001"
: > "$TMP/esp0/SQDIR001/BOOTLOG.OFF"  # QEMU fat:rw: damages other files when the guest creates one (BOOTLOG.TXT)
cp "$TMP/KERNELX64.EFI" "$TMP/esp0/EFI/BOOT/BOOTX64.EFI"
for name in init shell sec_bad hello_user sec_nocap sec_ro; do
  dst_name="$name"
  [ "$name" = "hello_user" ] && dst_name="hello"
  cp "$TMP/${name}.elf" "$TMP/esp0/SQDIR001/${dst_name}.elf"
done

exec 9>"$LOCK_FILE"
flock -w "$LOCK_WAIT" 9 || { echo "ERR: flock timeout on $LOCK_FILE" >&2; exit 13; }

BANNER="[1 INFO] SiqodOS Phase 13 kernel up"
FAILS=0
RAN=0

count_in() { # file pattern
  local c
  c=$(grep -cF -- "$2" "$1" 2>/dev/null || true)
  echo "${c:-0}"
}

wait_count() { # log pattern want max_ticks
  local i=0
  while [ "$i" -lt "${4:-1200}" ]; do
    if [ "$(count_in "$1" "$2")" -ge "$3" ]; then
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
  sleep 0.15
}

selected() {
  [ -z "$ONLY" ] && return 0
  case ",$ONLY," in
    *",$1,"*) return 0 ;;
  esac
  return 1
}

fail() {
  echo "FAIL [$CUR]: $*" >&2
  FAILS=$((FAILS + 1))
}

expect_in() { # log pattern
  if ! grep -Fq -- "$2" "$1"; then
    fail "missing '$2'"
  fi
}

expect_not_in() { # log pattern
  if grep -Fq -- "$2" "$1"; then
    fail "unexpected '$2'"
  fi
}

# run_scenario NAME MACHINE INPUT(ps2|xhci) NOREBOOT(1|0) HOOK(""|1|2|3|U) ACTION(shutdown|reboot|reboot2|deny_shutdown) EXPECT_RC
run_scenario() {
  local name="$1" machine="$2" input="$3" noreboot="$4" hook="$5" action="$6" want_rc="$7"
  selected "$name" || return 0
  CUR="$name"
  RAN=$((RAN + 1))
  local d="$TMP/run_$name"
  mkdir -p "$d"
  cp -r "$TMP/esp0" "$d/esp"
  if [ -n "$hook" ]; then
    printf '%s' "$hook" > "$d/esp/SQDIR001/REBOOT.TST"
  fi
  cp "$OVMF_VARS" "$d/vars.fd"
  local log="$d/serial.log"
  : > "$log"
  mkfifo "$d/mon.in" "$d/mon.out"
  local args=(-machine "$machine" -m 512 -smp 4
    -drive "if=pflash,format=raw,readonly=on,file=$OVMF_CODE"
    -drive "if=pflash,format=raw,file=$d/vars.fd"
    -drive "format=raw,file=fat:rw:$d/esp"
    -drive "if=none,id=d0,format=raw,file=$TMP/disk.img,snapshot=on"
    -device virtio-blk-pci,drive=d0
    -nic none
    -device isa-debug-exit,iobase=0xf4,iosize=0x04
    -vga std -display none
    -monitor "pipe:$d/mon"
    -serial "file:$log")
  if [ "$input" = "xhci" ]; then
    args+=(-device "qemu-xhci,id=xhci0" -device "usb-kbd,bus=xhci0.0")
  fi
  if [ "$noreboot" = "1" ]; then
    args+=(-no-reboot)
  fi
  echo ""
  echo ">>> [$name] machine=$machine input=$input no_reboot=$noreboot hook='${hook}' action=$action"
  timeout "$QEMU_TIMEOUT" "$QEMU_BIN" "${args[@]}" > /dev/null 2>&1 &
  local qpid=$!
  exec 8<"$d/mon.out"
  {
    wait_count "$log" "SHELL_READY" 1 1800 || echo "WARN: no SHELL_READY #1" >&2
    sleep 0.3
    case "$action" in
      deny_shutdown)
        send_cmd_line "run sec_nocap"
        wait_count "$log" "SEC_NOCAP_DENIED_OK" 1 600 || true
        wait_count "$log" "SHELL_READY" 2 600 || true
        sleep 0.3
        send_cmd_line "shutdown"
        ;;
      shutdown)
        send_cmd_line "shutdown"
        ;;
      reboot|reboot2)
        send_cmd_line "reboot"
        if [ "$action" = "reboot2" ]; then
          wait_count "$log" "$BANNER" 2 1800 || echo "WARN: no second boot banner" >&2
          wait_count "$log" "SHELL_READY" 2 1800 || echo "WARN: no SHELL_READY after reboot" >&2
          sleep 0.5
          send_cmd_line "exit 24"
        fi
        ;;
    esac
    sleep 2
  } > "$d/mon.in" &
  local wpid=$!
  wait "$qpid"
  local rc=$?
  kill "$wpid" 2>/dev/null || true
  wait "$wpid" 2>/dev/null || true
  exec 8<&-

  local banners ready
  banners="$(count_in "$log" "$BANNER")"
  ready="$(count_in "$log" "SHELL_READY")"
  echo "    qemu rc=$rc banners=$banners shell_ready=$ready"
  grep -E "POWER_PLAN|POWER_REQUEST|POWER_FLUSH|POWER_CPUS|POWER_XHCI|POWEROFF_|REBOOT_|SEC_NOCAP|SHUTDOWN_|BOOT1_PASS" "$log" | sed 's/^/    | /'

  if [ "$rc" -ne "$want_rc" ]; then
    fail "qemu exit status $rc, wanted $want_rc"
  fi
  expect_in "$log" "POWER_PLAN s5="
  if [ "$input" = "xhci" ]; then
    # the controller is halted (USBSTS.HCH), reset and has bus mastering switched off before the machine goes away
    expect_in "$log" "POWER_XHCI halted=1 reset=1 inte=0 bm_off=1"
  else
    expect_not_in "$log" "POWER_XHCI halted"
  fi
  case "$action" in
    shutdown|deny_shutdown)
      if [ "$hook" = "U" ]; then
        expect_in "$log" "POWEROFF_S5_UNKNOWN reason="
        expect_in "$log" "POWEROFF_HALT"
        expect_not_in "$log" "POWEROFF_S5_OK"
      else
        expect_in "$log" "POWER_REQUEST kind=poweroff"
        expect_in "$log" "POWER_FLUSH virtio=ok"
        expect_in "$log" "POWEROFF_S5_OK typa="
        expect_not_in "$log" "POWEROFF_S5_UNKNOWN"
        expect_not_in "$log" "POWEROFF_S5_NO_EFFECT"
      fi
      expect_not_in "$log" "REBOOT_METHOD="
      if [ "$banners" -ne 1 ]; then
        fail "expected exactly one boot banner, saw $banners (a reset happened)"
      fi
      if [ "$action" = "deny_shutdown" ]; then
        expect_in "$log" "SEC_NOCAP_DENIED_OK"
      fi
      ;;
    reboot)
      expect_in "$log" "POWER_REQUEST kind=reboot"
      expect_in "$log" "POWER_FLUSH virtio=ok"
      expect_in "$log" "REBOOT_RESET_OK method="
      expect_not_in "$log" "POWEROFF_S5_OK"
      if [ "$banners" -ne 1 ]; then
        fail "with -no-reboot expected one boot banner, saw $banners"
      fi
      ;;
    reboot2)
      expect_in "$log" "REBOOT_RESET_OK method="
      expect_not_in "$log" "POWEROFF_S5_OK"
      if [ "$banners" -ne 2 ]; then
        fail "expected two boot banners (second boot), saw $banners"
      fi
      expect_in "$log" "SHELL_BOOT1_PASS"
      ;;
  esac
  case "$hook" in
    1) expect_in "$log" "REBOOT_METHOD_SKIPPED acpi_reset_reg" ;;
    2) expect_in "$log" "REBOOT_METHOD_SKIPPED i8042" ;;
    3) expect_in "$log" "REBOOT_METHOD_SKIPPED cf9" ;;
  esac
  case "$WANT_METHOD" in
    "") ;;
    *) expect_in "$log" "REBOOT_METHOD=$WANT_METHOD" ;;
  esac
  METHOD_SEEN="$(grep -o 'REBOOT_METHOD=[a-z0-9_]*' "$log" | head -1)"
  WANT_METHOD=""
}

WANT_METHOD=""
METHOD_SEEN=""
echo "[2/3] Running QEMU scenarios..."

# ---- power off ----
run_scenario q35_shutdown      q35 ps2  0 ""  shutdown      0
run_scenario pc_shutdown       pc  ps2  0 ""  shutdown      0
run_scenario xhci_shutdown     "q35,i8042=off" xhci 0 "" shutdown 0
run_scenario q35_deny_shutdown q35 ps2  0 ""  deny_shutdown 0
run_scenario q35_s5_unknown    q35 ps2  0 "U" shutdown      95
# ---- reboot ----
WANT_METHOD="acpi_reset_reg"
run_scenario q35_reboot        q35 ps2  1 ""  reboot        0
echo "    method on q35: ${METHOD_SEEN}"
run_scenario pc_reboot         pc  ps2  1 ""  reboot        0
echo "    method on pc: ${METHOD_SEEN}"
WANT_METHOD="acpi_reset_reg"
run_scenario q35_reboot_second q35 ps2  0 ""  reboot2       49
run_scenario pc_reboot_second  pc  ps2  0 ""  reboot2       49
run_scenario xhci_reboot       "q35,i8042=off" xhci 1 "" reboot 0
echo "    method on xhci row: ${METHOD_SEEN}"
run_scenario xhci_reboot_second "q35,i8042=off" xhci 0 "" reboot2 49
# ---- every fallback method really fires (hook skips the leading ones) ----
WANT_METHOD="i8042"
run_scenario q35_reboot_i8042  q35 ps2  1 "1" reboot        0
WANT_METHOD="cf9"
run_scenario q35_reboot_cf9    q35 ps2  1 "2" reboot        0
WANT_METHOD="triple_fault"
run_scenario q35_reboot_triple q35 ps2  1 "3" reboot        0
WANT_METHOD="cf9"
run_scenario q35_cf9_second    q35 ps2  0 "2" reboot2       49
WANT_METHOD="triple_fault"
run_scenario q35_triple_second q35 ps2  0 "3" reboot2       49

echo "[3/3] Summary: $RAN scenarios run, $FAILS failed checks"
if [ "$RAN" -eq 0 ]; then
  echo "FAIL (exit 20): no scenario selected" >&2
  exit 20
fi
if [ "$FAILS" -ne 0 ]; then
  echo "FAIL (exit 21): $FAILS failed checks" >&2
  exit 21
fi
echo "PASS: SiqodOS Phase 20 (R65 step 1: reboot and ACPI S5 power-off) harness succeeded!"
