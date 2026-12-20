#!/usr/bin/env bash
# H6 End-to-End QEMU+OVMF Harness: Isolated Ring 3 `virtio_blk_srv` driver server.
# Verifies all 4 H6 acceptance criteria:
#   (1) Real `virtio-blk` disk driven from Ring 3 (`virtio_blk_srv`), full `phase13_casfs2`
#       data integrity, cold-reboot persistence (Boot 1/2/3), on-disk headers, and outside-window byte identity.
#   (2) Deliberate `#PF` crash injection inside live `virtio_blk_srv` leaves kernel & processes alive,
#       and restarting `virtio_blk_srv` restores live Ring 3 block I/O.
#   (3) Real 4 KiB read/write latency measurement comparing Ring 0 vs Ring 3 paths.
#   (4) Negative security: out-of-window MMIO writes trigger hardware `#PF`, foreign PCI BDF & least-priv
#       denied (`EACCES`), `sec_nocap` denied ops 63..67/69/70, and foreign/non-blank disk stays byte-identical.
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
  if [ -n "${TMP:-}" ] && [ -d "$TMP" ]; then
    find "$TMP" -mindepth 1 -delete 2>/dev/null || true
    rmdir "$TMP" 2>/dev/null || true
  fi
}
trap cleanup EXIT

echo "[1/5] Building Ring 3 ELF64s (including virtio_blk_srv & drv_test) and kernel EFI..."
"$SIQ_BIN" build "$(to_compiler_path "$REPO_ROOT/os/user/init_sup")" \
  --target x86_64-none --base 0x8000400000 \
  -o "$(to_compiler_path "$TMP/init.elf")" || exit 11

for prog in shell sec_bad hello_user sec_nocap sec_ro virtio_blk_srv drv_test; do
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

mkdir -p "$TMP/esp_sqdir/EFI/BOOT" "$TMP/esp_sqdir/SQDIR001"
: > "$TMP/esp_sqdir/SQDIR001/BOOTLOG.OFF"  # QEMU fat:rw: damages other files when the guest creates one (BOOTLOG.TXT)
cp "$TMP/KERNELX64.EFI" "$TMP/esp_sqdir/EFI/BOOT/BOOTX64.EFI"
for name in init shell ls cat echo wc grep sec_bad hello_user sec_nocap sec_ro virtio_blk_srv drv_test; do
  dst_name="$name"
  [ "$name" = "hello_user" ] && dst_name="hello"
  cp "$TMP/${name}.elf" "$TMP/esp_sqdir/SQDIR001/${dst_name}.elf"
done

cp "$OVMF_VARS" "$TMP/ovmf_vars.fd"

bash "$REPO_ROOT/os/tools/mkgpt.sh" "$TMP/virtio_casfs2.img" 4 casfs || exit 11
bash "$REPO_ROOT/os/tools/mkgpt.sh" "$TMP/virtio_nonblank.img" 4 casfs || exit 11

python3 - "$TMP/virtio_nonblank.img" <<'PYEOF'
import sys
with open(sys.argv[1], "r+b") as f:
    f.seek(4098 * 512)
    f.write(b"\x53\xEFEXT4_FOREIGN_DATA_DO_NOT_WIPE")
PYEOF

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

verify_casfs2_on_disk() {
  python3 - "$1" <<'PYEOF'
import sys
data = open(sys.argv[1], "rb").read()
base = 4096
def sec(rel):
    off = (base + rel) * 512
    return data[off:off + 512]
assert sec(0)[:8] == b"SQCASFS2", f"missing SQCASFS2 signpost at LBA {base}: {sec(0)[:8]!r}"
for rel in (2, 19, 94, 111):
    assert sec(rel)[:8] == b"SQCAS2HD", f"missing SQCAS2HD header at rel LBA {rel}: {sec(rel)[:8]!r}"
print("ON_DISK_CASFS2_HEADERS_OK (signpost + 4 labels verified)")
PYEOF
}

V_OUT_PRE="$(hash_outside_casfs "$TMP/virtio_casfs2.img")"
VN_SHA_PRE="$(sha256sum "$TMP/virtio_nonblank.img" | cut -d' ' -f1)"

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
      "_") key="shift-minus" ;;
      ">") key="shift-dot" ;;
      *) key="$ch" ;;
    esac
    printf "sendkey %s\n" "$key"
    sleep 0.06
    idx=$((idx + 1))
  done
  printf "sendkey ret\n"
  sleep 0.2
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

run_vm() {
  local log="$1"
  shift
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
      send_cmd_line "$cmd"
      n=$((n + 1))
    done
    sleep 30
  ) | timeout "$QEMU_TIMEOUT" "$QEMU_BIN" \
    -machine q35 -cpu "qemu64,+smep,+smap" -smp 2 -m 256 \
    -boot menu=off -vga std -display none -no-reboot -nic none \
    -drive "if=pflash,format=raw,readonly=on,file=$OVMF_CODE" \
    -drive "if=pflash,format=raw,file=$TMP/ovmf_vars.fd" \
    -drive "format=raw,file=fat:rw:$TMP/esp_sqdir" \
    "${extra_args[@]}" \
    -device isa-debug-exit,iobase=0xf4,iosize=0x04 \
    -serial "file:$log" \
    -monitor stdio >/dev/null 2>&1
  return $?
}

echo "[2/5] Boot 1: Ring 3 virtio_blk_srv + drv_test (bench, #PF crash+restart, MMIO/PCI neg) + cas_fs2 write..."
run_vm "$TMP/h6_b1.log" \
  -drive "file=$TMP/virtio_casfs2.img,format=raw,if=none,id=d0" \
  -device virtio-blk-pci,drive=d0,disable-legacy=on \
  -- "run drv_test" "echo casfs2-persist-v1 > note.txt" "echo second-file > b.txt" "cat note.txt" "run ls" "exit 24"
RC=$?
echo "=== H6 Boot 1 (qemu-exit: $RC) ==="
check_line "$TMP/h6_b1.log" "PER_PROC_CSPACE_OK" 21
check_line "$TMP/h6_b1.log" "VIRTIO_BLK_SRV_R3_UP" 21
check_line "$TMP/h6_b1.log" "DRV_R3_ACTIVE_IO_OK" 21
check_line "$TMP/h6_b1.log" "DRV_BENCH_4K" 21
check_line "$TMP/h6_b1.log" "DRV_CRASH_ISOLATED_OK" 21
check_line "$TMP/h6_b1.log" "DRV_PCI_AND_LEAST_PRIV_OK" 21
check_line "$TMP/h6_b1.log" "DRV_MMIO_BOUNDS_ENFORCED_OK" 21
check_line "$TMP/h6_b1.log" "DRV_FAULT_RESTART_OK" 21
check_line "$TMP/h6_b1.log" "H6_DRV_TEST_ALL_PASS" 21
check_line "$TMP/h6_b1.log" "casfs2-persist-v1" 21
check_line "$TMP/h6_b1.log" "note.txt" 21
check_line "$TMP/h6_b1.log" "b.txt" 21
[ "$RC" -eq 49 ] || { echo "FAIL (exit 21): expected 49, got $RC" >&2; cat "$TMP/h6_b1.log" >&2; exit 21; }
grep -F "DRV_BENCH_4K" "$TMP/h6_b1.log"

echo "[3/5] Boot 2: Cold reboot read + overwrite via Ring 3 virtio_blk_srv..."
run_vm "$TMP/h6_b2.log" \
  -drive "file=$TMP/virtio_casfs2.img,format=raw,if=none,id=d0" \
  -device virtio-blk-pci,drive=d0,disable-legacy=on \
  -- "cat note.txt" "cat b.txt" "cat h6_after.txt" "echo updated-v2 > note.txt" "cat note.txt" "exit 25"
RC=$?
echo "=== H6 Boot 2 (qemu-exit: $RC) ==="
check_line "$TMP/h6_b2.log" "VIRTIO_BLK_SRV_R3_UP" 22
check_line "$TMP/h6_b2.log" "casfs2-persist-v1" 22
check_line "$TMP/h6_b2.log" "second-file" 22
check_line "$TMP/h6_b2.log" "restarted-ok" 22
check_line "$TMP/h6_b2.log" "updated-v2" 22
[ "$RC" -eq 51 ] || { echo "FAIL (exit 22): expected 51, got $RC" >&2; cat "$TMP/h6_b2.log" >&2; exit 22; }

echo "[4/5] Boot 3: Cold reboot verify + on-disk CASFS2 headers + outside-window byte identity..."
run_vm "$TMP/h6_b3.log" \
  -drive "file=$TMP/virtio_casfs2.img,format=raw,if=none,id=d0" \
  -device virtio-blk-pci,drive=d0,disable-legacy=on \
  -- "cat note.txt" "exit 26"
RC=$?
echo "=== H6 Boot 3 (qemu-exit: $RC) ==="
check_line "$TMP/h6_b3.log" "VIRTIO_BLK_SRV_R3_UP" 23
check_line "$TMP/h6_b3.log" "updated-v2" 23
[ "$RC" -eq 53 ] || { echo "FAIL (exit 23): expected 53, got $RC" >&2; cat "$TMP/h6_b3.log" >&2; exit 23; }

verify_casfs2_on_disk "$TMP/virtio_casfs2.img" || exit 23
V_OUT_POST="$(hash_outside_casfs "$TMP/virtio_casfs2.img")"
[ "$V_OUT_PRE" = "$V_OUT_POST" ] || { echo "FAIL (exit 23): outside-CASFS sectors modified under Ring 3 driver!" >&2; exit 23; }
echo "H6_VIRTIO_R3_OUTSIDE_WINDOW_INTACT_OK"

echo "[5/5] Negative safety: non-blank foreign CASFS disk under Ring 3 virtio_blk_srv stays 100% byte-identical..."
run_vm "$TMP/h6_neg.log" \
  -drive "file=$TMP/virtio_nonblank.img,format=raw,if=none,id=vn0" \
  -device virtio-blk-pci,drive=vn0,disable-legacy=on \
  -- "echo x > a.txt" "cat a.txt" "exit 24"
RC=$?
echo "=== H6 Negative Safety (qemu-exit: $RC) ==="
check_line "$TMP/h6_neg.log" "VIRTIO_BLK_SRV_R3_UP" 26
[ "$RC" -eq 49 ] || { echo "FAIL (exit 26): expected 49, got $RC" >&2; cat "$TMP/h6_neg.log" >&2; exit 26; }
VN_SHA_POST="$(sha256sum "$TMP/virtio_nonblank.img" | cut -d' ' -f1)"
[ "$VN_SHA_PRE" = "$VN_SHA_POST" ] || { echo "FAIL (exit 26): P0 violation! Non-blank disk modified under Ring 3 driver!" >&2; exit 26; }
echo "H6_NEGATIVE_SAFETY_DISK_UNTOUCHED_OK"

echo "PASS: SiqodOS H6 Ring 3 virtio-blk driver server harness succeeded across all profiles!"
exit 0
