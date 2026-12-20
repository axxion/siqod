#!/usr/bin/env bash
# R53-C end-to-end QEMU harness for `cas_fs2` behind `PartitionGate` on real VirtIO-blk and AHCI disks:
#   Profile A: VirtIO-blk GPT CASFS partition -> Boot 1 format+write -> Boot 2 read+update -> Boot 3 read
#              + on-disk `SQCASFS2`/`SQCAS2HD` verification + outside-window (MBR/GPT/ESP/backup) byte-identity.
#   Profile B: AHCI GPT CASFS partition -> Boot 1 format+write with ATA FLUSH CACHE EXT -> Boot 2 cold reboot
#              persistence (`AHCI_CASFS2_PERSIST_OK`) + outside-window byte-identity + `bm=restored`.
#   Profile C: Negative safety -> AHCI foreign GPT (`gate=none`) + VirtIO non-blank foreign FS inside CASFS GUID
#              -> both disk images remain 100% byte-identical.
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

echo "[1/6] Building Ring 3 ELF64s and kernel EFI..."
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

bash "$REPO_ROOT/os/tools/mkgpt.sh" "$TMP/virtio_casfs2.img" 4 casfs || exit 11
bash "$REPO_ROOT/os/tools/mkgpt.sh" "$TMP/ahci_casfs2.img" 4 casfs || exit 11
bash "$REPO_ROOT/os/tools/mkgpt.sh" "$TMP/ahci_foreign.img" 4 foreign || exit 11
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
# Default ring=16, nblocks=128 -> label starts at 2, 19, 94, 111
for rel in (2, 19, 94, 111):
    assert sec(rel)[:8] == b"SQCAS2HD", f"missing SQCAS2HD header at rel LBA {rel}: {sec(rel)[:8]!r}"
print("ON_DISK_CASFS2_HEADERS_OK (signpost + 4 labels verified)")
PYEOF
}

V_OUT_PRE="$(hash_outside_casfs "$TMP/virtio_casfs2.img")"
A_OUT_PRE="$(hash_outside_casfs "$TMP/ahci_casfs2.img")"
AF_SHA_PRE="$(sha256sum "$TMP/ahci_foreign.img" | cut -d' ' -f1)"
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

echo "[2/6] Profile A Boot 1: VirtIO-blk GPT CASFS partition (cas_fs2 format + write + ls)..."
run_vm "$TMP/v_b1.log" \
  -drive "file=$TMP/virtio_casfs2.img,format=raw,if=none,id=d0" \
  -device virtio-blk-pci,drive=d0,disable-legacy=on \
  -- "echo casfs2-persist-v1 > note.txt" "echo second-file > b.txt" "cat note.txt" "run ls" "exit 24"
RC=$?
echo "=== Profile A Boot 1 (qemu-exit: $RC) ==="
check_line "$TMP/v_b1.log" "casfs2-persist-v1" 21
check_line "$TMP/v_b1.log" "note.txt" 21
check_line "$TMP/v_b1.log" "b.txt" 21
[ "$RC" -eq 49 ] || { echo "FAIL (exit 21): expected 49, got $RC" >&2; cat "$TMP/v_b1.log" >&2; exit 21; }

echo "[3/6] Profile A Boot 2 & 3: VirtIO-blk GPT cold reboot read + overwrite + reboot verify..."
run_vm "$TMP/v_b2.log" \
  -drive "file=$TMP/virtio_casfs2.img,format=raw,if=none,id=d0" \
  -device virtio-blk-pci,drive=d0,disable-legacy=on \
  -- "cat note.txt" "cat b.txt" "echo updated-v2 > note.txt" "cat note.txt" "exit 25"
RC=$?
echo "=== Profile A Boot 2 (qemu-exit: $RC) ==="
check_line "$TMP/v_b2.log" "casfs2-persist-v1" 22
check_line "$TMP/v_b2.log" "second-file" 22
check_line "$TMP/v_b2.log" "updated-v2" 22
[ "$RC" -eq 51 ] || { echo "FAIL (exit 22): expected 51, got $RC" >&2; cat "$TMP/v_b2.log" >&2; exit 22; }

run_vm "$TMP/v_b3.log" \
  -drive "file=$TMP/virtio_casfs2.img,format=raw,if=none,id=d0" \
  -device virtio-blk-pci,drive=d0,disable-legacy=on \
  -- "cat note.txt" "exit 26"
RC=$?
echo "=== Profile A Boot 3 (qemu-exit: $RC) ==="
check_line "$TMP/v_b3.log" "updated-v2" 23
[ "$RC" -eq 53 ] || { echo "FAIL (exit 23): expected 53, got $RC" >&2; cat "$TMP/v_b3.log" >&2; exit 23; }

verify_casfs2_on_disk "$TMP/virtio_casfs2.img" || exit 23
V_OUT_POST="$(hash_outside_casfs "$TMP/virtio_casfs2.img")"
[ "$V_OUT_PRE" = "$V_OUT_POST" ] || { echo "FAIL (exit 23): outside-CASFS sectors modified on VirtIO disk!" >&2; exit 23; }
echo "VIRTIO_CASFS2_OUTSIDE_WINDOW_INTACT_OK"

echo "[4/6] Profile B Boot 1: AHCI GPT CASFS partition (cas_fs2 + ATA FLUSH CACHE EXT)..."
run_vm "$TMP/a_b1.log" \
  -drive "file=$TMP/ahci_casfs2.img,format=raw,if=none,id=ah0" \
  -device ich9-ahci,id=ahci0 \
  -device ide-hd,drive=ah0,bus=ahci0.0 \
  -- "exit 24"
RC=$?
echo "=== Profile B Boot 1 (qemu-exit: $RC) ==="
check_line "$TMP/a_b1.log" "AHCI_CASFS_OK casfs2=ok flush=ext" 24
if ! grep -F "AHCI_CASFS_OK" "$TMP/a_b1.log" | grep -Fq "bm=restored"; then
  echo "FAIL (exit 24): AHCI Boot 1 missing bm=restored" >&2
  cat "$TMP/a_b1.log" >&2
  exit 24
fi
[ "$RC" -eq 49 ] || { echo "FAIL (exit 24): expected 49, got $RC" >&2; cat "$TMP/a_b1.log" >&2; exit 24; }

echo "[5/6] Profile B Boot 2: AHCI GPT cold reboot persistence (cas_fs2 mount without wipe)..."
run_vm "$TMP/a_b2.log" \
  -drive "file=$TMP/ahci_casfs2.img,format=raw,if=none,id=ah0" \
  -device ich9-ahci,id=ahci0 \
  -device ide-hd,drive=ah0,bus=ahci0.0 \
  -- "exit 25"
RC=$?
echo "=== Profile B Boot 2 (qemu-exit: $RC) ==="
check_line "$TMP/a_b2.log" "AHCI_CASFS2_PERSIST_OK" 25
if ! grep -F "AHCI_CASFS2_PERSIST_OK" "$TMP/a_b2.log" | grep -Fq "bm=restored"; then
  echo "FAIL (exit 25): AHCI Boot 2 missing bm=restored" >&2
  cat "$TMP/a_b2.log" >&2
  exit 25
fi
[ "$RC" -eq 51 ] || { echo "FAIL (exit 25): expected 51, got $RC" >&2; cat "$TMP/a_b2.log" >&2; exit 25; }

verify_casfs2_on_disk "$TMP/ahci_casfs2.img" || exit 25
A_OUT_POST="$(hash_outside_casfs "$TMP/ahci_casfs2.img")"
[ "$A_OUT_PRE" = "$A_OUT_POST" ] || { echo "FAIL (exit 25): outside-CASFS sectors modified on AHCI disk!" >&2; exit 25; }
echo "AHCI_CASFS2_OUTSIDE_WINDOW_INTACT_OK"

echo "[6/6] Profile C: Negative safety (AHCI foreign GPT + VirtIO non-blank foreign FS in CASFS GUID)..."
run_vm "$TMP/neg.log" \
  -drive "file=$TMP/virtio_nonblank.img,format=raw,if=none,id=vn0" \
  -device virtio-blk-pci,drive=vn0,disable-legacy=on \
  -drive "file=$TMP/ahci_foreign.img,format=raw,if=none,id=af0" \
  -device ich9-ahci,id=ahci0 \
  -device ide-hd,drive=af0,bus=ahci0.0 \
  -- "echo x > a.txt" "cat a.txt" "exit 24"
RC=$?
echo "=== Profile C Negative Safety (qemu-exit: $RC) ==="
check_line "$TMP/neg.log" "AHCI_RO_PROBE_OK" 26
check_line "$TMP/neg.log" "gate=none" 26
if ! grep -F "AHCI_RO_PROBE_OK" "$TMP/neg.log" | grep -Fq "bm=restored"; then
  echo "FAIL (exit 26): AHCI foreign probe missing bm=restored" >&2
  cat "$TMP/neg.log" >&2
  exit 26
fi
[ "$RC" -eq 49 ] || { echo "FAIL (exit 26): expected 49, got $RC" >&2; cat "$TMP/neg.log" >&2; exit 26; }
AF_SHA_POST="$(sha256sum "$TMP/ahci_foreign.img" | cut -d' ' -f1)"
VN_SHA_POST="$(sha256sum "$TMP/virtio_nonblank.img" | cut -d' ' -f1)"
[ "$AF_SHA_PRE" = "$AF_SHA_POST" ] || { echo "FAIL (exit 26): P0 violation! AHCI foreign GPT disk modified!" >&2; exit 26; }
[ "$VN_SHA_PRE" = "$VN_SHA_POST" ] || { echo "FAIL (exit 26): P0 violation! VirtIO non-blank CASFS disk formatted/modified!" >&2; exit 26; }
echo "NEGATIVE_SAFETY_BOTH_DISKS_UNTOUCHED_OK"

echo "PASS: SiqodOS R53-C cas_fs2 VirtIO + AHCI persistence & safety harness succeeded across all 3 profiles!"
exit 0
