#!/usr/bin/env bash
# Single-command Phase 24 (R67 step 5 / Task I1: A/B slot boot selection & tries counter) QEMU+OVMF harness.
#
# Scenarios (each runs against a real FAT32 ESP image under QEMU+OVMF with shared lock):
#   1. slot_a_good             : Default A/B ESP boots Slot A -> kernel reaches SHELL_READY ->
#                                SLOT_MARKED_GOOD slot=a -> `run sec_nocap` confirms ops 77/78 denied.
#   2. slot_a_corrupt_fallback : Intentionally corrupted \EFI\Siqod\SLOT_A.EFI -> bootloader emits
#                                `SLOT_FALLBACK a->b`, boots Slot B -> SHELL_READY -> SLOT_MARKED_GOOD slot=b.
#   3. both_slots_corrupt_recovery : Both SLOT_A.EFI and SLOT_B.EFI corrupted -> the stub starts
#                                \EFI\Siqod\RECOVERY.EFI with the load option RECOVERY: the kernel logs
#                                `RECOVERY_MODE_ACTIVE reason=load_options` and the recovery shell comes up (I3).
#   3b. both_slots_and_recovery_corrupt : the recovery image corrupted as well -> clear `SLOT_BOOT_FAILED` /
#                                `SLOT_RECOVERY_FAIL` message, distinct exit code 93 (0x2E*2+1), no kernel boot.
#   4. good_flag_persisted     : Two full boots on the same writable ESP + OVMF_VARS:
#                                Boot 1 boots A (a_tries 3->2), marks good (SLOT_MARKED_GOOD slot=a);
#                                Boot 2 commits good flag to \EFI\Siqod\BOOTSTATE (SLOT_GOOD_COMMITTED slot=a),
#                                boots A with a_good=1 a_tries=0, and host verifies on-disk BOOTSTATE CRC + fields.
#
# Needs WSL Ubuntu with QEMU + OVMF. Env: SIQ, QEMU_BIN, OVMF_CODE, OVMF_VARS, SIQ_QEMU_LOCK.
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

if ! command -v python3 >/dev/null 2>&1; then
  echo "ERR: python3 is required" >&2
  exit 10
fi

TMP="$(mktemp -d /tmp/siq_phase24_XXXXXX)"
cleanup() {
  rm -rf "$TMP" 2>/dev/null || true
}
trap cleanup EXIT

echo "[1/3] Building deterministic A/B FAT32 ESP image via make_esp_image.sh..."
BASE_ESP="$TMP/base_esp.img"
SIQ="$SIQ_BIN" bash "$REPO_ROOT/os/tools/make_esp_image.sh" "$BASE_ESP" || exit 11

# Helper: locate or mutate a file inside \EFI\Siqod\ of our FAT32 ESP GPT image (LBA 2048).
python3 - "$TMP/fat32_helper.py" <<'PYEOF'
import sys
helper_code = r'''
import struct, sys, zlib

SECTOR = 512
ESP_OFF = 2048 * SECTOR

def read_bpb(img: bytearray):
    bpb = img[ESP_OFF : ESP_OFF + SECTOR]
    rsvd = struct.unpack_from("<H", bpb, 14)[0]
    nfats = bpb[16]
    fatsz = struct.unpack_from("<I", bpb, 36)[0]
    spc = bpb[13]
    data_sec0 = rsvd + nfats * fatsz
    return rsvd, nfats, fatsz, spc, data_sec0

def clus_off(data_sec0: int, spc: int, c: int) -> int:
    return ESP_OFF + (data_sec0 + (c - 2) * spc) * SECTOR

def fat_next(img: bytearray, rsvd: int, c: int) -> int:
    off = ESP_OFF + rsvd * SECTOR + c * 4
    return struct.unpack_from("<I", img, off)[0] & 0x0FFFFFFF

def find_dir_entry(img: bytearray, rsvd: int, data_sec0: int, spc: int, dir_clus: int, target_short_prefix: bytes):
    c = dir_clus
    while 2 <= c < 0x0FFFFFF8:
        base = clus_off(data_sec0, spc, c)
        for i in range(0, spc * SECTOR, 32):
            e = img[base + i : base + i + 32]
            if e[0] == 0:
                return None
            if e[0] == 0xE5 or e[11] == 0x0F:
                continue
            name11 = bytes(e[0:11])
            if name11 == target_short_prefix or name11.startswith(target_short_prefix):
                hi = struct.unpack_from("<H", e, 20)[0]
                lo = struct.unpack_from("<H", e, 26)[0]
                sz = struct.unpack_from("<I", e, 28)[0]
                return ((hi << 16) | lo, sz)
        c = fat_next(img, rsvd, c)
    return None

def find_siqod_file(img: bytearray, name11: bytes):
    rsvd, nfats, fatsz, spc, data_sec0 = read_bpb(img)
    efi = find_dir_entry(img, rsvd, data_sec0, spc, 2, b"EFI        ")
    if not efi:
        raise SystemExit("EFI dir not found")
    siqod = find_dir_entry(img, rsvd, data_sec0, spc, efi[0], b"SIQOD      ")
    if not siqod:
        raise SystemExit("EFI/Siqod dir not found")
    entry = find_dir_entry(img, rsvd, data_sec0, spc, siqod[0], name11)
    if not entry:
        raise SystemExit(f"EFI/Siqod/{name11!r} not found")
    return rsvd, data_sec0, spc, entry[0], entry[1]

def read_chain(img: bytearray, rsvd: int, data_sec0: int, spc: int, start_c: int, size: int) -> bytes:
    out = bytearray()
    c = start_c
    while 2 <= c < 0x0FFFFFF8 and len(out) < size:
        off = clus_off(data_sec0, spc, c)
        take = min(spc * SECTOR, size - len(out))
        out += img[off : off + take]
        c = fat_next(img, rsvd, c)
    return bytes(out)

def corrupt_slot(img_path: str, slot_name11: bytes):
    with open(img_path, "r+b") as f:
        img = bytearray(f.read())
        rsvd, data_sec0, spc, start_c, sz = find_siqod_file(img, slot_name11)
        off = clus_off(data_sec0, spc, start_c)
        # Overwrite PE MZ header & first 512 bytes with deterministic garbage
        for k in range(min(512, sz)):
            img[off + k] = (0xDE + k) & 0xFF
        f.seek(0)
        f.write(img)

def inspect_bootstate(img_path: str):
    with open(img_path, "rb") as f:
        img = bytearray(f.read())
    rsvd, data_sec0, spc, start_c, sz = find_siqod_file(img, b"BOOTST~1   ")
    data = read_chain(img, rsvd, data_sec0, spc, start_c, sz)
    if len(data) < 256:
        raise SystemExit(f"BOOTSTATE too short: {len(data)}")
    valid = []
    for idx in (0, 1):
        rec = data[idx * 128 : (idx + 1) * 128]
        magic, ver, flags, seq, min_seq, active, a_tries, a_failed, a_good, b_tries, b_failed, b_good, last_b, fb_cnt, _r0, a_ver, b_ver, min_ver = struct.unpack_from("<QIIQQIIIIIIIIIIQQQ", rec, 0)
        crc = struct.unpack_from("<I", rec, 124)[0]
        calc = zlib.crc32(rec[:124]) & 0xFFFFFFFF
        if magic == 0x545342514F444953 and ver == 2 and crc == calc:
            valid.append((idx, seq, min_seq, active, a_tries, a_failed, a_good, b_tries, b_failed, b_good, last_b, fb_cnt, a_ver, b_ver, min_ver))
    if not valid:
        raise SystemExit("BOOTSTATE has zero valid copies!")
    best = max(valid, key=lambda x: x[1])
    print(f"BOOTSTATE_DISK valid_copies={len(valid)} best_copy={best[0]} seq={best[1]} min_seq={best[2]} active={best[3]} a_tries={best[4]} a_failed={best[5]} a_good={best[6]} b_tries={best[7]} b_failed={best[8]} b_good={best[9]} last={best[10]} fb={best[11]} a_ver={best[12]} b_ver={best[13]} min_ver={best[14]}")

cmd = sys.argv[1]
if cmd == "corrupt_a":
    corrupt_slot(sys.argv[2], b"SLOT_A  EFI")
elif cmd == "corrupt_b":
    corrupt_slot(sys.argv[2], b"SLOT_B  EFI")
elif cmd == "corrupt_r":
    corrupt_slot(sys.argv[2], b"RECOVERYEFI")
elif cmd == "inspect":
    inspect_bootstate(sys.argv[2])
else:
    raise SystemExit(f"unknown cmd: {cmd}")
'''
with open(sys.argv[1], "w", encoding="utf-8") as f:
    f.write(helper_code)
PYEOF

exec 9>"$LOCK_FILE"
flock -w "$LOCK_WAIT" 9 || { echo "ERR: flock timeout on $LOCK_FILE" >&2; exit 13; }

FAILS=0
CUR=""

fail() {
  echo "FAIL [$CUR]: $*" >&2
  FAILS=$((FAILS + 1))
}

expect_in() {
  if ! grep -Fq -- "$2" "$1"; then
    fail "missing '$2'"
  fi
}

expect_not_in() {
  if grep -Fq -- "$2" "$1"; then
    fail "unexpected '$2'"
  fi
}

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
      *) key="$ch" ;;
    esac
    printf "sendkey %s\n" "$key"
    sleep 0.06
    idx=$((idx + 1))
  done
  printf "sendkey ret\n"
  sleep 0.15
}

# Run one interactive QEMU boot against an ESP image + OVMF_VARS file.
# Args: NAME ESP_IMG VARS_FD LOG_FILE CMDS_MODE(normal|nocap|expect_fail)
run_boot() {
  local name="$1" esp_img="$2" vars_fd="$3" log="$4" mode="$5"
  local mon="$TMP/${name}.mon.in"
  rm -f "$mon" "$log"
  mkfifo "$mon"
  : >"$log"

  timeout "$QEMU_TIMEOUT" "$QEMU_BIN" \
    -machine q35 \
    -m 512M -smp 4 \
    -drive "if=pflash,format=raw,readonly=on,file=$OVMF_CODE" \
    -drive "if=pflash,format=raw,file=$vars_fd" \
    -drive "format=raw,file=$esp_img" \
    -device isa-debug-exit,iobase=0xf4,iosize=0x04 \
    -nic none \
    -serial "file:$log" \
    -display none \
    -monitor stdio \
    -no-reboot <"$mon" >/dev/null 2>&1 &
  local qpid=$!
  exec 3>"$mon"

  if [ "$mode" = "expect_fail" ]; then
    # Wait for QEMU to exit on its own via isa-debug-exit (0x2E -> 93)
    local i=0
    while kill -0 "$qpid" 2>/dev/null && [ "$i" -lt 600 ]; do
      sleep 0.1
      i=$((i + 1))
    done
    if kill -0 "$qpid" 2>/dev/null; then
      printf "quit\n" >&3 || true
    fi
  elif [ "$mode" = "recovery" ]; then
    # the recovery shell prints RECOVERY_READY and waits for input
    wait_count "$log" "RECOVERY_READY" 1 1800 || true
    sleep 1
    printf "quit\n" >&3 || true
  else
    if wait_count "$log" "SHELL_READY" 1 1200; then
      if [ "$mode" = "nocap" ]; then
        send_cmd_line "run sec_nocap" >&3
        wait_count "$log" "SHELL_READY" 2 600 || true
      fi
      send_cmd_line "exit 24" >&3
    else
      printf "quit\n" >&3 || true
    fi
  fi

  exec 3>&-
  wait "$qpid"
  LAST_RC=$?
  rm -f "$mon"
}

echo "[2/3] Running Phase 24 A/B slot scenarios..."

# ---- Scenario 1: Slot A good + sec_nocap negative test ----
CUR="slot_a_good"
echo "  -> [$CUR]"
cp "$BASE_ESP" "$TMP/s1_esp.img"
cp "$OVMF_VARS" "$TMP/s1_vars.fd"
run_boot "s1" "$TMP/s1_esp.img" "$TMP/s1_vars.fd" "$TMP/s1.log" "nocap"
expect_in "$TMP/s1.log" "SLOT_BOOT slot=a"
expect_in "$TMP/s1.log" "[1 INFO] SiqodOS Phase 13 kernel up"
expect_in "$TMP/s1.log" "SLOT_MARKED_GOOD slot=a"
expect_in "$TMP/s1.log" "SHELL_READY"
expect_in "$TMP/s1.log" "SEC_NOCAP_DENIED_OK"
expect_not_in "$TMP/s1.log" "SLOT_FALLBACK"
if [ "$LAST_RC" -ne 49 ]; then
  fail "expected qemu exit 49, got $LAST_RC"
fi

# ---- Scenario 2: Slot A corrupt -> automatic fallback a->b ----
CUR="slot_a_corrupt_fallback"
echo "  -> [$CUR]"
cp "$BASE_ESP" "$TMP/s2_esp.img"
cp "$OVMF_VARS" "$TMP/s2_vars.fd"
python3 "$TMP/fat32_helper.py" corrupt_a "$TMP/s2_esp.img" || exit 12
run_boot "s2" "$TMP/s2_esp.img" "$TMP/s2_vars.fd" "$TMP/s2.log" "normal"
expect_in "$TMP/s2.log" "SLOT_LOAD_FAIL slot=a"
expect_in "$TMP/s2.log" "SLOT_FALLBACK a->b"
expect_in "$TMP/s2.log" "SLOT_BOOT slot=b"
expect_in "$TMP/s2.log" "[1 INFO] SiqodOS Phase 13 kernel up"
expect_in "$TMP/s2.log" "SLOT_MARKED_GOOD slot=b"
expect_in "$TMP/s2.log" "SHELL_READY"
if [ "$LAST_RC" -ne 49 ]; then
  fail "expected qemu exit 49, got $LAST_RC"
fi

# ---- Scenario 3: Both slots corrupt -> the stub starts \EFI\Siqod\RECOVERY.EFI, the kernel comes up in recovery mode ----
CUR="both_slots_corrupt_recovery"
echo "  -> [$CUR]"
cp "$BASE_ESP" "$TMP/s3r_esp.img"
cp "$OVMF_VARS" "$TMP/s3r_vars.fd"
python3 "$TMP/fat32_helper.py" corrupt_a "$TMP/s3r_esp.img" || exit 12
python3 "$TMP/fat32_helper.py" corrupt_b "$TMP/s3r_esp.img" || exit 12
run_boot "s3r" "$TMP/s3r_esp.img" "$TMP/s3r_vars.fd" "$TMP/s3r.log" "recovery"
expect_in "$TMP/s3r.log" "SLOT_LOAD_FAIL slot=a"
expect_in "$TMP/s3r.log" "SLOT_FALLBACK a->b"
expect_in "$TMP/s3r.log" "SLOT_LOAD_FAIL slot=b"
expect_in "$TMP/s3r.log" "SLOT_BOOT_FAILED"
expect_in "$TMP/s3r.log" "SLOT_RECOVERY_BOOT"
expect_in "$TMP/s3r.log" "RECOVERY_MODE_ACTIVE reason=load_options"
expect_in "$TMP/s3r.log" "RECOVERY_SHELL_UP"
expect_in "$TMP/s3r.log" "RECOVERY_READY"
expect_not_in "$TMP/s3r.log" "SHELL_READY"

# ---- Scenario 3b: Both slots and the recovery image corrupt -> clear failure message ----
CUR="both_slots_and_recovery_corrupt"
echo "  -> [$CUR]"
cp "$BASE_ESP" "$TMP/s3_esp.img"
cp "$OVMF_VARS" "$TMP/s3_vars.fd"
python3 "$TMP/fat32_helper.py" corrupt_a "$TMP/s3_esp.img" || exit 12
python3 "$TMP/fat32_helper.py" corrupt_b "$TMP/s3_esp.img" || exit 12
python3 "$TMP/fat32_helper.py" corrupt_r "$TMP/s3_esp.img" || exit 12
run_boot "s3" "$TMP/s3_esp.img" "$TMP/s3_vars.fd" "$TMP/s3.log" "expect_fail"
expect_in "$TMP/s3.log" "SLOT_RECOVERY_FAIL"
expect_in "$TMP/s3.log" "SLOT_LOAD_FAIL slot=a"
expect_in "$TMP/s3.log" "SLOT_FALLBACK a->b"
expect_in "$TMP/s3.log" "SLOT_LOAD_FAIL slot=b"
expect_in "$TMP/s3.log" "SLOT_BOOT_FAILED"
expect_not_in "$TMP/s3.log" "[1 INFO] SiqodOS Phase 13 kernel up"
expect_not_in "$TMP/s3.log" "SHELL_READY"
if [ "$LAST_RC" -ne 93 ]; then
  fail "expected qemu exit 93 (0x2E*2+1), got $LAST_RC"
fi

# ---- Scenario 4: Good flag persisted to \EFI\Siqod\BOOTSTATE across reboot ----
CUR="good_flag_persisted"
echo "  -> [$CUR]"
cp "$BASE_ESP" "$TMP/s4_esp.img"
cp "$OVMF_VARS" "$TMP/s4_vars.fd"
# Boot 1: boots A with a_good=0 a_tries=2, kernel marks good via UEFI NV var
run_boot "s4_b1" "$TMP/s4_esp.img" "$TMP/s4_vars.fd" "$TMP/s4_b1.log" "normal"
expect_in "$TMP/s4_b1.log" "SLOT_BOOT slot=a seq=2 a_good=0 a_tries=2"
expect_in "$TMP/s4_b1.log" "SLOT_MARKED_GOOD slot=a seq=2"
expect_in "$TMP/s4_b1.log" "SHELL_READY"
if [ "$LAST_RC" -ne 49 ]; then
  fail "boot 1 expected qemu exit 49, got $LAST_RC"
fi
# Boot 2 on the SAME ESP + SAME OVMF_VARS: commits good=1 tries=0 to BOOTSTATE and boots A
run_boot "s4_b2" "$TMP/s4_esp.img" "$TMP/s4_vars.fd" "$TMP/s4_b2.log" "normal"
expect_in "$TMP/s4_b2.log" "SLOT_GOOD_COMMITTED slot=a seq=3"
expect_in "$TMP/s4_b2.log" "SLOT_BOOT slot=a seq=3 a_good=1 a_tries=0"
expect_in "$TMP/s4_b2.log" "SHELL_READY"
if [ "$LAST_RC" -ne 49 ]; then
  fail "boot 2 expected qemu exit 49, got $LAST_RC"
fi
# Verify on-disk \EFI\Siqod\BOOTSTATE directly from the FAT32 ESP image
DISK_OUT="$(python3 "$TMP/fat32_helper.py" inspect "$TMP/s4_esp.img" 2>&1)" || { fail "BOOTSTATE inspect failed: $DISK_OUT"; DISK_OUT=""; }
echo "      $DISK_OUT"
case "$DISK_OUT" in
  *"valid_copies=2"*"active=0"*"a_tries=0"*"a_good=1"*) ;;
  *) fail "on-disk BOOTSTATE did not record good=1 tries=0: $DISK_OUT" ;;
esac

echo "[3/3] Summary"
if [ "$FAILS" -gt 0 ]; then
  echo "PHASE24_SLOTS_FAIL ($FAILS failures)" >&2
  for f in "$TMP"/s*.log; do
    echo "=== $(basename "$f") (tail 25) ===" >&2
    tail -25 "$f" >&2 || true
  done
  exit 1
fi

echo "PHASE24_SLOTS_PASS (5/5 scenarios)"
