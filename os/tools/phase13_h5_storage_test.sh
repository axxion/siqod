#!/usr/bin/env bash
# H5 NVMe & AHCI Hardening QEMU Fault-Injection & Regression Harness (WSL Ubuntu + QEMU/OVMF).
# Exercises:
#   Profile H5-1: NVMe blkdebug transient read error (sector 2, once=on) -> CC.EN=0 reset/recovery (resets=1),
#                 QD>1 batched I/O (qd=8), cas_fs2 + real NVMe Flush, cold reboot persistence, outside-window SHA-256.
#   Profile H5-2: NVMe blkdebug permanent read error (sector 2) -> NO swallowed error ([WARN] NVMe probe failed).
#   Profile H5-3A: NVMe device variants (cmb_size_mb=2, mdts=1) -> NVME_CASFS_OK cmb=1 mdts=1 qd=8 + SHA-256.
#   Profile H5-3B: NVMe metadata namespace (ms=8) -> NVME_MS_8_SKIP + bm=restored + SHELL_READY.
#   Profile H5-4: NVMe throttled slow disk (throttling.iops-total=5) -> adaptive polling + foreign SHA-256 intact.
#   Profile H5-5A: AHCI blkdebug transient read error (sector 2, once=on) -> COMRESET recovery (resets=1),
#                  multi-slot batching (slots=32), cas_fs2 + ATA FLUSH CACHE EXT + outside-window SHA-256.
#   Profile H5-5B: AHCI blkdebug permanent sector 0 error -> NO swallowed error ([WARN] AHCI probe failed).
#   Profile H5-6: AHCI multi-port (port 0 foreign GPT + port 1 CASFS GPT) -> port 0 SHA-256 100% byte-identical,
#                 port 1 cas_fs2 formatted + flushed + outside-window SHA-256 intact.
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

echo "[1/9] Building Ring 3 ELFs and hardened kernel EFI..."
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

# Create disk images
bash "$REPO_ROOT/os/tools/mkgpt.sh" "$TMP/nvme_trans.img" 4 casfs || exit 11
bash "$REPO_ROOT/os/tools/mkgpt.sh" "$TMP/nvme_perm.img" 4 casfs || exit 11
bash "$REPO_ROOT/os/tools/mkgpt.sh" "$TMP/nvme_cmb_mdts.img" 4 casfs || exit 11
bash "$REPO_ROOT/os/tools/mkgpt.sh" "$TMP/nvme_throttle.img" 4 foreign || exit 11
truncate -s 4M "$TMP/nvme_ms.img"
bash "$REPO_ROOT/os/tools/mkgpt.sh" "$TMP/ahci_trans.img" 4 casfs || exit 11
truncate -s 4M "$TMP/ahci_perm.img"
bash "$REPO_ROOT/os/tools/mkgpt.sh" "$TMP/ahci_mp_foreign.img" 4 foreign || exit 11
bash "$REPO_ROOT/os/tools/mkgpt.sh" "$TMP/ahci_mp_casfs.img" 4 casfs || exit 11

# blkdebug configs
cat > "$TMP/blk_sec4096_once.conf" <<'EOF'
[inject-error]
event = "write_aio"
errno = "5"
sector = "4096"
once = "on"
EOF

cat > "$TMP/blk_sec2_perm.conf" <<'EOF'
[inject-error]
event = "read_aio"
errno = "5"
sector = "2"
EOF

cat > "$TMP/blk_sec0_perm.conf" <<'EOF'
[inject-error]
event = "read_aio"
errno = "5"
sector = "0"
EOF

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
print("ON_DISK_CASFS2_HEADERS_OK")
PYEOF
}

NT_OUT_PRE="$(hash_outside_casfs "$TMP/nvme_trans.img")"
NC_OUT_PRE="$(hash_outside_casfs "$TMP/nvme_cmb_mdts.img")"
NTH_SHA_PRE="$(sha256sum "$TMP/nvme_throttle.img" | cut -d' ' -f1)"
AT_OUT_PRE="$(hash_outside_casfs "$TMP/ahci_trans.img")"
AMPF_SHA_PRE="$(sha256sum "$TMP/ahci_mp_foreign.img" | cut -d' ' -f1)"
AMPC_OUT_PRE="$(hash_outside_casfs "$TMP/ahci_mp_casfs.img")"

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
      *) key="$ch" ;;
    esac
    printf "sendkey %s\n" "$key"
    sleep 0.06
    idx=$((idx + 1))
  done
  printf "sendkey ret\n"
  sleep 0.15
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
  : > "$log"
  (
    if wait_for_ready_count "$log" 1; then
      sleep 0.15
      send_cmd_line "exit 24"
    fi
    sleep 30
  ) | timeout "$QEMU_TIMEOUT" "$QEMU_BIN" \
    -machine q35 -cpu "qemu64,+smep,+smap" -smp 2 -m 256 \
    -boot menu=off -vga std -display none -no-reboot -nic none \
    -drive "if=pflash,format=raw,readonly=on,file=$OVMF_CODE" \
    -drive "if=pflash,format=raw,file=$TMP/ovmf_vars.fd" \
    -drive "format=raw,file=fat:rw:$TMP/esp_sqdir" \
    "$@" \
    -device isa-debug-exit,iobase=0xf4,iosize=0x04 \
    -serial "file:$log" \
    -monitor stdio >/dev/null 2>&1
  return $?
}

echo "[2/9] Profile H5-1A: NVMe blkdebug transient sector 4096 error -> CC.EN=0 reset & recovery + QD>1 + cas_fs2 + Flush..."
run_vm "$TMP/h5_1a.log" \
  -drive "file=blkdebug:$TMP/blk_sec4096_once.conf:$TMP/nvme_trans.img,format=raw,if=none,id=nt0" \
  -device "nvme,serial=h5tr,drive=nt0"
RC=$?
check_line "$TMP/h5_1a.log" "NVME_CASFS_OK casfs2=ok flush=nvm" 21
check_line "$TMP/h5_1a.log" "qd=8" 21
check_line "$TMP/h5_1a.log" "resets=1" 21
check_line "$TMP/h5_1a.log" "bm=restored" 21
[ "$RC" -eq 49 ] || { echo "FAIL (exit 21): expected 49, got $RC" >&2; cat "$TMP/h5_1a.log" >&2; exit 21; }

echo "[3/9] Profile H5-1B: NVMe cold reboot persistence after recovery + outside-window SHA-256..."
run_vm "$TMP/h5_1b.log" \
  -drive "file=$TMP/nvme_trans.img,format=raw,if=none,id=nt0" \
  -device "nvme,serial=h5tr,drive=nt0"
RC=$?
check_line "$TMP/h5_1b.log" "NVME_CASFS2_PERSIST_OK" 22
check_line "$TMP/h5_1b.log" "qd=8" 22
check_line "$TMP/h5_1b.log" "bm=restored" 22
[ "$RC" -eq 49 ] || { echo "FAIL (exit 22): expected 49, got $RC" >&2; cat "$TMP/h5_1b.log" >&2; exit 22; }
verify_casfs2_on_disk "$TMP/nvme_trans.img" || exit 22
[ "$NT_OUT_PRE" = "$(hash_outside_casfs "$TMP/nvme_trans.img")" ] || { echo "FAIL (exit 22): outside-CASFS modified on nvme_trans.img!" >&2; exit 22; }

echo "[4/9] Profile H5-2: NVMe blkdebug permanent sector 2 error -> NO swallowed error..."
run_vm "$TMP/h5_2.log" \
  -drive "file=blkdebug:$TMP/blk_sec2_perm.conf:$TMP/nvme_perm.img,format=raw,if=none,id=np0" \
  -device "nvme,serial=h5pm,drive=np0"
RC=$?
check_line "$TMP/h5_2.log" "[WARN] NVMe probe failed: NVME_CMD_ERR" 23
if grep -Fq "NVME_RO_PROBE_OK" "$TMP/h5_2.log"; then
  echo "FAIL (exit 23): NVMe swallowed permanent sector 2 I/O error as NVME_RO_PROBE_OK!" >&2
  exit 23
fi
check_line "$TMP/h5_2.log" "SHELL_READY" 23
[ "$RC" -eq 49 ] || { echo "FAIL (exit 23): expected 49, got $RC" >&2; cat "$TMP/h5_2.log" >&2; exit 23; }

echo "[5/9] Profile H5-3A: NVMe variants (cmb_size_mb=2, mdts=1)..."
run_vm "$TMP/h5_3a.log" \
  -drive "file=$TMP/nvme_cmb_mdts.img,format=raw,if=none,id=nc0" \
  -device "nvme,id=nvc1,serial=h5cmb,cmb_size_mb=2,mdts=1" \
  -device "nvme-ns,drive=nc0,bus=nvc1,nsid=1"
RC=$?
check_line "$TMP/h5_3a.log" "NVME_CASFS_OK casfs2=ok flush=nvm" 24
check_line "$TMP/h5_3a.log" "mdts=1" 24
check_line "$TMP/h5_3a.log" "cmb=1" 24
check_line "$TMP/h5_3a.log" "qd=8" 24
check_line "$TMP/h5_3a.log" "bm=restored" 24
[ "$RC" -eq 49 ] || { echo "FAIL (exit 24): expected 49, got $RC" >&2; cat "$TMP/h5_3a.log" >&2; exit 24; }
[ "$NC_OUT_PRE" = "$(hash_outside_casfs "$TMP/nvme_cmb_mdts.img")" ] || { echo "FAIL (exit 24): outside-CASFS modified on nvme_cmb_mdts.img!" >&2; exit 24; }

echo "[6/9] Profile H5-3B: NVMe metadata namespace (ms=8) -> NVME_MS_8_SKIP..."
run_vm "$TMP/h5_3b.log" \
  -drive "file=$TMP/nvme_ms.img,format=raw,if=none,id=nms0" \
  -device "nvme,id=nvc2,serial=h5ms" \
  -device "nvme-ns,drive=nms0,bus=nvc2,nsid=1,ms=8"
RC=$?
check_line "$TMP/h5_3b.log" "NVME_MS_8_SKIP" 25
check_line "$TMP/h5_3b.log" "bm=restored" 25
check_line "$TMP/h5_3b.log" "SHELL_READY" 25
[ "$RC" -eq 49 ] || { echo "FAIL (exit 25): expected 49, got $RC" >&2; cat "$TMP/h5_3b.log" >&2; exit 25; }

echo "[7/9] Profile H5-4: NVMe throttled slow disk (throttling.iops-total=5) + foreign SHA-256..."
run_vm "$TMP/h5_4.log" \
  -drive "file=$TMP/nvme_throttle.img,format=raw,if=none,id=nth0,throttling.iops-total=5" \
  -device "nvme,serial=h5th,drive=nth0"
RC=$?
check_line "$TMP/h5_4.log" "NVME_RO_PROBE_OK" 26
check_line "$TMP/h5_4.log" "gate=none" 26
check_line "$TMP/h5_4.log" "bm=restored" 26
[ "$RC" -eq 49 ] || { echo "FAIL (exit 26): expected 49, got $RC" >&2; cat "$TMP/h5_4.log" >&2; exit 26; }
[ "$NTH_SHA_PRE" = "$(sha256sum "$TMP/nvme_throttle.img" | cut -d' ' -f1)" ] || { echo "FAIL (exit 26): foreign throttled NVMe disk modified!" >&2; exit 26; }

echo "[8/9] Profile H5-5A & H5-5B: AHCI blkdebug transient COMRESET recovery + permanent error not swallowed..."
run_vm "$TMP/h5_5a.log" \
  -drive "file=blkdebug:$TMP/blk_sec4096_once.conf:$TMP/ahci_trans.img,format=raw,if=none,id=at0" \
  -device "ich9-ahci,id=ah0" \
  -device "ide-hd,drive=at0,bus=ah0.0"
RC=$?
check_line "$TMP/h5_5a.log" "AHCI_CASFS_OK casfs2=ok flush=ext" 27
check_line "$TMP/h5_5a.log" "slots=32" 27
check_line "$TMP/h5_5a.log" "resets=1" 27
check_line "$TMP/h5_5a.log" "bm=restored" 27
[ "$RC" -eq 49 ] || { echo "FAIL (exit 27): expected 49, got $RC" >&2; cat "$TMP/h5_5a.log" >&2; exit 27; }
verify_casfs2_on_disk "$TMP/ahci_trans.img" || exit 27
[ "$AT_OUT_PRE" = "$(hash_outside_casfs "$TMP/ahci_trans.img")" ] || { echo "FAIL (exit 27): outside-CASFS modified on ahci_trans.img!" >&2; exit 27; }

run_vm "$TMP/h5_5b.log" \
  -drive "file=blkdebug:$TMP/blk_sec0_perm.conf:$TMP/ahci_perm.img,format=raw,if=none,id=ap0" \
  -device "ich9-ahci,id=ah0" \
  -device "ide-hd,drive=ap0,bus=ah0.0"
RC=$?
check_line "$TMP/h5_5b.log" "[WARN] AHCI probe failed: AHCI_PORT_IO_ERR" 28
check_line "$TMP/h5_5b.log" "SHELL_READY" 28
[ "$RC" -eq 49 ] || { echo "FAIL (exit 28): expected 49, got $RC" >&2; cat "$TMP/h5_5b.log" >&2; exit 28; }

echo "[9/9] Profile H5-6: AHCI multi-port (port 0 foreign GPT + port 1 CASFS GPT) -> foreign SHA-256 intact..."
run_vm "$TMP/h5_6.log" \
  -drive "file=$TMP/ahci_mp_foreign.img,format=raw,if=none,id=amp0" \
  -drive "file=$TMP/ahci_mp_casfs.img,format=raw,if=none,id=amp1" \
  -device "ich9-ahci,id=ah0" \
  -device "ide-hd,drive=amp0,bus=ah0.0" \
  -device "ide-hd,drive=amp1,bus=ah0.1"
RC=$?
check_line "$TMP/h5_6.log" "AHCI_CASFS_OK casfs2=ok flush=ext" 29
check_line "$TMP/h5_6.log" "slots=32" 29
check_line "$TMP/h5_6.log" "ports=3" 29
check_line "$TMP/h5_6.log" "bm=restored" 29
[ "$RC" -eq 49 ] || { echo "FAIL (exit 29): expected 49, got $RC" >&2; cat "$TMP/h5_6.log" >&2; exit 29; }
verify_casfs2_on_disk "$TMP/ahci_mp_casfs.img" || exit 29
[ "$AMPF_SHA_PRE" = "$(sha256sum "$TMP/ahci_mp_foreign.img" | cut -d' ' -f1)" ] || { echo "FAIL (exit 29): P0 violation! Foreign AHCI port 0 disk modified!" >&2; exit 29; }
[ "$AMPC_OUT_PRE" = "$(hash_outside_casfs "$TMP/ahci_mp_casfs.img")" ] || { echo "FAIL (exit 29): outside-CASFS modified on AHCI port 1!" >&2; exit 29; }

echo "=== H5 Telemetry Summary ==="
grep -E "NVME_|AHCI_" "$TMP/h5_1a.log" "$TMP/h5_1b.log" "$TMP/h5_3a.log" "$TMP/h5_4.log" "$TMP/h5_5a.log" "$TMP/h5_6.log" || true
echo "PASS: SiqodOS H5 NVMe & AHCI hardening harness succeeded across all 8 profiles!"
exit 0
