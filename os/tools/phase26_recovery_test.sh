#!/usr/bin/env bash
# Single-command Phase 26 (R67 step 8 / I3: recovery mode & disk repair commands) QEMU+OVMF harness.
#
# Scenarios (under shared /root/linux-slot.lock):
#   A (corrupt_primary_recovery_ro):
#     - Primary \EFI\BOOT\BOOTX64.EFI is corrupted (garbage bytes); \EFI\Siqod\RECOVERY.EFI is intact
#       (+ \startup.nsh fallback for OVMF UEFI Shell when primary boot image fails).
#     - Verifies automatic entry into recovery mode (`RECOVERY_MODE_ACTIVE reason=recovery_efi`,
#       `RECOVERY_SHELL_UP`), least-privilege capability confinement (`capcheck` -> `RECOVERY_LEAST_PRIV_OK`),
#       read-only `fsck` detecting corrupted root copy B (`FSCK_DEGRADED ... rootA=ok rootB=bad`),
#       default report-only `scrub` (`SCRUB_REPORT ... rootB=bad`), `snapshots`, `export`, `cat`,
#       cancelled `rollback` (`NO` -> `ROLLBACK_CANCELLED`), and ACPI S5 `shutdown` (`POWEROFF_S5_OK`).
#     - Verifies SHA-256 of the entire CASFS2 data partition is 100% UNCHANGED after all read-only commands.
#   B (flag_repair_and_rollback):
#     - Boots via `\SQDIR001\RECOVERY.ON` flag file (`RECOVERY_MODE_ACTIVE reason=flag_file`).
#     - Runs `scrub --repair` (`SCRUB_REPAIR clean=1 rootB_fix=1`) -> `fsck` (`FSCK_OK strict=1 rootA=ok rootB=ok`).
#     - Runs `rollback s1` + `YES` -> `cat /ver.txt` == `gen1_alpha`.
#     - Runs `rollback s2` + `YES` -> `cat /ver.txt` == `gen2_beta`.
#     - Verifies outside-CASFS (MBR/GPT/ESP/backup GPT) SHA-256 remains 100% byte-identical.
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
cleanup() {
  rm -rf "$TMP" 2>/dev/null || true
}
trap cleanup EXIT

echo "[1/4] Building kernel EFI, recovery shell ELF64, and degraded CASFS2 disk..."
"$SIQ_BIN" build "$(to_compiler_path "$REPO_ROOT/os/user/recovery_shell.sq")" \
  --target x86_64-none --base 0x8000400000 \
  -o "$(to_compiler_path "$TMP/recovery.elf")" || exit 11

"$SIQ_BIN" build "$(to_compiler_path "$REPO_ROOT/os/kernel")" \
  --target uefi-x86_64 \
  -o "$(to_compiler_path "$TMP/KERNELX64.EFI")" || exit 11

"$SIQ_BIN" run "$(to_compiler_path "$REPO_ROOT/os/tools/casfs2_prep")" \
  -- "$(to_compiler_path "$TMP/casfs2_degraded.bin")" corrupt_root_b || exit 11

bash "$REPO_ROOT/os/tools/mkgpt.sh" "$TMP/data_disk.img" 4 casfs || exit 11

python3 - "$TMP/data_disk.img" "$TMP/casfs2_degraded.bin" <<'PYEOF'
import sys
disk_p, part_p = sys.argv[1], sys.argv[2]
part = open(part_p, "rb").read()
assert len(part) == 128 * 512, f"unexpected part size {len(part)}"
with open(disk_p, "r+b") as f:
    f.seek(4096 * 512)
    f.write(part)
PYEOF

hash_casfs_part() {
  python3 - "$1" <<'PYEOF'
import hashlib, sys
data = open(sys.argv[1], "rb").read()
h = hashlib.sha256(data[4096 * 512:(4096 + 128) * 512]).hexdigest()
print(h)
PYEOF
}

hash_outside_casfs() {
  python3 - "$1" <<'PYEOF'
import hashlib, sys
data = open(sys.argv[1], "rb").read()
h = hashlib.sha256()
h.update(data[:4096 * 512])
h.update(data[-33 * 512:])
print(h.hexdigest())
PYEOF
}

PART_SHA_BEFORE="$(hash_casfs_part "$TMP/data_disk.img")"
OUTSIDE_SHA_BEFORE="$(hash_outside_casfs "$TMP/data_disk.img")"

exec 9>"$LOCK_FILE"
flock -w "$LOCK_WAIT" 9 || { echo "ERR: flock timeout on $LOCK_FILE" >&2; exit 13; }

count_in() {
  local c
  c=$(grep -cF -- "$2" "$1" 2>/dev/null || true)
  echo "${c:-0}"
}

wait_count() {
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
      "/") key="slash" ;;
      A) key="shift-a" ;; B) key="shift-b" ;; C) key="shift-c" ;; D) key="shift-d" ;;
      E) key="shift-e" ;; F) key="shift-f" ;; G) key="shift-g" ;; H) key="shift-h" ;;
      I) key="shift-i" ;; J) key="shift-j" ;; K) key="shift-k" ;; L) key="shift-l" ;;
      M) key="shift-m" ;; N) key="shift-n" ;; O) key="shift-o" ;; P) key="shift-p" ;;
      Q) key="shift-q" ;; R) key="shift-r" ;; S) key="shift-s" ;; T) key="shift-t" ;;
      U) key="shift-u" ;; V) key="shift-v" ;; W) key="shift-w" ;; X) key="shift-x" ;;
      Y) key="shift-y" ;; Z) key="shift-z" ;;
      *) key="$ch" ;;
    esac
    printf "sendkey %s\n" "$key"
    sleep 0.06
    idx=$((idx + 1))
  done
  printf "sendkey ret\n"
  sleep 0.15
}

FAILS=0
fail() {
  echo "FAIL [$CUR]: $*" >&2
  FAILS=$((FAILS + 1))
}

expect_in() {
  if ! grep -Fq -- "$2" "$1"; then
    fail "missing '$2'"
  fi
}

# ---- Scenario A: Corrupt BOOTX64.EFI -> fallback to \EFI\Siqod\RECOVERY.EFI + RO inspection ----
CUR="corrupt_primary_recovery_ro"
echo "[2/4] Scenario A: corrupt BOOTX64.EFI -> \\EFI\\Siqod\\RECOVERY.EFI + read-only commands..."
DA="$TMP/run_a"
mkdir -p "$DA/esp/EFI/BOOT" "$DA/esp/EFI/Siqod" "$DA/esp/SQDIR001"
: > "$DA/esp/SQDIR001/BOOTLOG.OFF"  # QEMU fat:rw: damages other files when the guest creates one (BOOTLOG.TXT)
python3 - "$DA/esp/EFI/BOOT/BOOTX64.EFI" <<'PYEOF'
import sys
open(sys.argv[1], "wb").write(b"CORRUPT_PRIMARY_KERNEL_BOTH_SLOTS_BAD!" * 128)
PYEOF
cp "$TMP/KERNELX64.EFI" "$DA/esp/EFI/Siqod/RECOVERY.EFI"
cp "$TMP/recovery.elf" "$DA/esp/SQDIR001/recovery.elf"
printf 'fs0:\\EFI\\Siqod\\RECOVERY.EFI\r\n' > "$DA/esp/startup.nsh"
cp "$OVMF_VARS" "$DA/vars.fd"
LOG_A="$DA/serial.log"
: > "$LOG_A"
mkfifo "$DA/mon.in" "$DA/mon.out"

timeout "$QEMU_TIMEOUT" "$QEMU_BIN" \
  -machine q35 \
  -m 512M -smp 2 \
  -drive if=pflash,format=raw,readonly=on,file="$OVMF_CODE" \
  -drive if=pflash,format=raw,file="$DA/vars.fd" \
  -drive format=raw,file="fat:rw:$DA/esp" \
  -drive file="$TMP/data_disk.img",if=virtio,format=raw \
  -device isa-debug-exit,iobase=0xf4,iosize=0x04 \
  -serial "file:$LOG_A" \
  -monitor "pipe:$DA/mon" \
  -display none -net none \
  >"$DA/qemu.out" 2>"$DA/qemu.err" &
QPID=$!
exec 7>"$DA/mon.in"
cat "$DA/mon.out" >/dev/null &
DRAIN_PID=$!

if wait_count "$LOG_A" "RECOVERY_READY" 1 1200; then
  send_cmd_line "capcheck" >&7
  wait_count "$LOG_A" "RECOVERY_READY" 2 300 || fail "timeout after capcheck"

  send_cmd_line "fsck" >&7
  wait_count "$LOG_A" "RECOVERY_READY" 3 300 || fail "timeout after fsck"

  send_cmd_line "scrub" >&7
  wait_count "$LOG_A" "RECOVERY_READY" 4 300 || fail "timeout after scrub"

  send_cmd_line "snapshots" >&7
  wait_count "$LOG_A" "RECOVERY_READY" 5 300 || fail "timeout after snapshots"

  send_cmd_line "export" >&7
  wait_count "$LOG_A" "RECOVERY_READY" 6 300 || fail "timeout after export"

  send_cmd_line "export /ver.txt" >&7
  wait_count "$LOG_A" "RECOVERY_READY" 7 300 || fail "timeout after export /ver.txt"

  send_cmd_line "cat /ver.txt" >&7
  wait_count "$LOG_A" "RECOVERY_READY" 8 300 || fail "timeout after cat"

  send_cmd_line "rollback s1" >&7
  wait_count "$LOG_A" "CONFIRM_ROLLBACK s1" 1 300 || fail "timeout waiting for rollback confirm"
  send_cmd_line "NO" >&7
  wait_count "$LOG_A" "RECOVERY_READY" 9 300 || fail "timeout after cancelled rollback"

  send_cmd_line "shutdown" >&7
else
  fail "timed out waiting for RECOVERY_READY via RECOVERY.EFI fallback"
  printf "quit\n" >&7
fi

wait "$QPID"
RC_A=$?
exec 7>&-
kill "$DRAIN_PID" 2>/dev/null || true
wait "$DRAIN_PID" 2>/dev/null || true

if [ "$RC_A" -ne 0 ]; then
  fail "expected QEMU ACPI S5 exit 0, got $RC_A"
fi
expect_in "$LOG_A" "RECOVERY_MODE_ACTIVE reason=recovery_efi"
expect_in "$LOG_A" "RECOVERY_SHELL_UP"
expect_in "$LOG_A" "RECOVERY_LEAST_PRIV_OK"
expect_in "$LOG_A" "FSCK_DEGRADED"
expect_in "$LOG_A" "strict=0"
expect_in "$LOG_A" "rootA=ok rootB=bad"
expect_in "$LOG_A" "SCRUB_REPORT clean=0"
expect_in "$LOG_A" "SNAPS_OK"
expect_in "$LOG_A" "s1@"
expect_in "$LOG_A" "s2@"
expect_in "$LOG_A" "EXPORT_LIST"
expect_in "$LOG_A" "EXPORT_FILE name=ver.txt size=9 sha256="
expect_in "$LOG_A" "CAT_OK:gen3_live"
expect_in "$LOG_A" "ROLLBACK_CANCELLED"
expect_in "$LOG_A" "POWEROFF_S5_OK"

PART_SHA_AFTER_RO="$(hash_casfs_part "$TMP/data_disk.img")"
OUTSIDE_SHA_AFTER_RO="$(hash_outside_casfs "$TMP/data_disk.img")"
if [ "$PART_SHA_AFTER_RO" != "$PART_SHA_BEFORE" ]; then
  fail "CASFS2 partition SHA-256 changed during read-only commands ($PART_SHA_BEFORE != $PART_SHA_AFTER_RO)"
fi
if [ "$OUTSIDE_SHA_AFTER_RO" != "$OUTSIDE_SHA_BEFORE" ]; then
  fail "Outside-CASFS SHA-256 changed during Scenario A"
fi

if [ "$FAILS" -ne 0 ]; then
  echo "--- Scenario A serial.log ---" >&2
  cat "$LOG_A" >&2
  exit 1
fi
echo "  Scenario A PASS (RECOVERY.EFI fallback, least-priv, RO fsck/scrub/snapshots/export, SHA-256 unchanged, S5 shutdown)"

# ---- Scenario B: RECOVERY.ON flag -> scrub --repair -> fsck clean -> rollback s1 & s2 ----
CUR="flag_repair_and_rollback"
echo "[3/4] Scenario B: RECOVERY.ON -> scrub --repair -> fsck clean -> rollback s1 & s2..."
DB="$TMP/run_b"
mkdir -p "$DB/esp/EFI/BOOT" "$DB/esp/SQDIR001"
: > "$DB/esp/SQDIR001/BOOTLOG.OFF"  # QEMU fat:rw: damages other files when the guest creates one (BOOTLOG.TXT)
cp "$TMP/KERNELX64.EFI" "$DB/esp/EFI/BOOT/BOOTX64.EFI"
cp "$TMP/recovery.elf" "$DB/esp/SQDIR001/recovery.elf"
printf '1\n' > "$DB/esp/SQDIR001/RECOVERY.ON"
cp "$OVMF_VARS" "$DB/vars.fd"
LOG_B="$DB/serial.log"
: > "$LOG_B"
mkfifo "$DB/mon.in" "$DB/mon.out"

timeout "$QEMU_TIMEOUT" "$QEMU_BIN" \
  -machine q35 \
  -m 512M -smp 2 \
  -drive if=pflash,format=raw,readonly=on,file="$OVMF_CODE" \
  -drive if=pflash,format=raw,file="$DB/vars.fd" \
  -drive format=raw,file="fat:rw:$DB/esp" \
  -drive file="$TMP/data_disk.img",if=virtio,format=raw \
  -device isa-debug-exit,iobase=0xf4,iosize=0x04 \
  -serial "file:$LOG_B" \
  -monitor "pipe:$DB/mon" \
  -display none -net none \
  >"$DB/qemu.out" 2>"$DB/qemu.err" &
QPID=$!
exec 7>"$DB/mon.in"
cat "$DB/mon.out" >/dev/null &
DRAIN_PID=$!

if wait_count "$LOG_B" "RECOVERY_READY" 1 1200; then
  send_cmd_line "scrub --repair" >&7
  wait_count "$LOG_B" "RECOVERY_READY" 2 300 || fail "timeout after scrub --repair"

  send_cmd_line "fsck" >&7
  wait_count "$LOG_B" "RECOVERY_READY" 3 300 || fail "timeout after fsck post-repair"

  send_cmd_line "rollback s1" >&7
  wait_count "$LOG_B" "CONFIRM_ROLLBACK s1" 1 300 || fail "timeout waiting for rollback s1 confirm"
  send_cmd_line "YES" >&7
  wait_count "$LOG_B" "RECOVERY_READY" 4 300 || fail "timeout after rollback s1"

  send_cmd_line "cat /ver.txt" >&7
  wait_count "$LOG_B" "RECOVERY_READY" 5 300 || fail "timeout after cat s1"

  send_cmd_line "rollback s2" >&7
  wait_count "$LOG_B" "CONFIRM_ROLLBACK s2" 1 300 || fail "timeout waiting for rollback s2 confirm"
  send_cmd_line "YES" >&7
  wait_count "$LOG_B" "RECOVERY_READY" 6 300 || fail "timeout after rollback s2"

  send_cmd_line "cat /ver.txt" >&7
  wait_count "$LOG_B" "RECOVERY_READY" 7 300 || fail "timeout after cat s2"

  send_cmd_line "fsck" >&7
  wait_count "$LOG_B" "RECOVERY_READY" 8 300 || fail "timeout after final fsck"

  send_cmd_line "exit 24" >&7
else
  fail "timed out waiting for RECOVERY_READY via RECOVERY.ON"
  printf "quit\n" >&7
fi

wait "$QPID"
RC_B=$?
exec 7>&-
kill "$DRAIN_PID" 2>/dev/null || true
wait "$DRAIN_PID" 2>/dev/null || true

if [ "$RC_B" -ne 49 ]; then
  fail "expected debug-exit 49 (exit 24), got $RC_B"
fi
expect_in "$LOG_B" "RECOVERY_MODE_ACTIVE reason=flag_file"
expect_in "$LOG_B" "SCRUB_REPAIR clean=1"
expect_in "$LOG_B" "rootB_fix=1"
expect_in "$LOG_B" "FSCK_OK strict=1"
expect_in "$LOG_B" "rootA=ok rootB=ok"
expect_in "$LOG_B" "ROLLBACK_OK snap=s1"
expect_in "$LOG_B" "CAT_OK:gen1_alpha"
expect_in "$LOG_B" "ROLLBACK_OK snap=s2"
expect_in "$LOG_B" "CAT_OK:gen2_beta"

PART_SHA_FINAL="$(hash_casfs_part "$TMP/data_disk.img")"
OUTSIDE_SHA_FINAL="$(hash_outside_casfs "$TMP/data_disk.img")"
if [ "$PART_SHA_FINAL" = "$PART_SHA_BEFORE" ]; then
  fail "CASFS2 partition SHA-256 did not change after scrub --repair and rollback"
fi
if [ "$OUTSIDE_SHA_FINAL" != "$OUTSIDE_SHA_BEFORE" ]; then
  fail "Outside-CASFS (MBR/GPT/ESP/backup GPT) SHA-256 changed!"
fi

if [ "$FAILS" -ne 0 ]; then
  echo "--- Scenario B serial.log ---" >&2
  cat "$LOG_B" >&2
  exit 1
fi
echo "  Scenario B PASS (RECOVERY.ON, scrub --repair, fsck strict=1, rollback s1/s2, outside-CASFS byte-identical)"
echo "[4/4] PHASE26_RECOVERY_PASS"
exit 0
