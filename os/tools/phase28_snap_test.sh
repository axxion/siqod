#!/usr/bin/env bash
# Phase 28 (I5): End-to-end QEMU harness for agent workspace snapshots, subtree rollback,
# quotas (EQUOTA), AgentGate audit log integration (op 39), cold-reboot persistence,
# and foreign-disk byte-identity on `cas_fs2` behind `PartitionGate`.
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

echo "[1/5] Building Ring 3 ELF64s (including ws_agent_a & ws_agent_b) and kernel EFI..."
"$SIQ_BIN" build "$(to_compiler_path "$REPO_ROOT/os/user/init_sup")" \
  --target x86_64-none --base 0x8000400000 \
  -o "$(to_compiler_path "$TMP/init.elf")" || exit 11

for prog in shell sec_bad hello_user sec_nocap sec_ro ws_agent_a ws_agent_b; do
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

mkdir -p "$TMP/esp/EFI/BOOT" "$TMP/esp/SQDIR001"
: > "$TMP/esp/SQDIR001/BOOTLOG.OFF"  # QEMU fat:rw: damages other files when the guest creates one (BOOTLOG.TXT)
cp "$TMP/KERNELX64.EFI" "$TMP/esp/EFI/BOOT/BOOTX64.EFI"
for name in init shell ls cat echo wc grep sec_bad hello_user sec_nocap sec_ro ws_agent_a ws_agent_b; do
  dst_name="$name"
  [ "$name" = "hello_user" ] && dst_name="hello"
  cp "$TMP/${name}.elf" "$TMP/esp/SQDIR001/${dst_name}.elf"
done
cp "$OVMF_VARS" "$TMP/ovmf_vars.fd"

bash "$REPO_ROOT/os/tools/mkgpt.sh" "$TMP/casfs2.img" 4 casfs || exit 11
bash "$REPO_ROOT/os/tools/mkgpt.sh" "$TMP/foreign.img" 4 foreign || exit 11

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

hash_file() {
  python3 - "$1" <<'PYEOF'
import hashlib, sys
print(hashlib.sha256(open(sys.argv[1], "rb").read()).hexdigest())
PYEOF
}

exec 9>"$LOCK_FILE"
flock -w "$LOCK_WAIT" 9 || { echo "ERR: flock timeout on $LOCK_FILE" >&2; exit 13; }

wait_for_ready_count() {
  local log="$1"
  local want="$2"
  local i=0
  while [ "$i" -lt 1200 ]; do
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
      "/") key="slash" ;;
      ">") key="shift-dot" ;;
      *) key="$ch" ;;
    esac
    printf "sendkey %s\n" "$key"
    sleep 0.05
    idx=$((idx + 1))
  done
  printf "sendkey ret\n"
  sleep 0.15
}

run_boot() {
  local disk="$1"
  local log="$2"
  shift 2
  local cmds=("$@")

  : > "$log"
  cp "$OVMF_VARS" "$TMP/ovmf_vars_run.fd"

  (
    local ready=1
    for cmd in "${cmds[@]}"; do
      if ! wait_for_ready_count "$log" "$ready"; then
        echo "ERR: timeout waiting for SHELL_READY #$ready before '$cmd'" >&2
        break
      fi
      sleep 0.15
      send_cmd_line "$cmd"
      ready=$((ready + 1))
    done
    sleep 30
  ) | timeout "$QEMU_TIMEOUT" "$QEMU_BIN" \
    -machine q35 -cpu "qemu64,+smep,+smap" -smp 2 -m 256 \
    -boot menu=off -vga std -display none -no-reboot -nic none \
    -drive "if=pflash,format=raw,readonly=on,file=$OVMF_CODE" \
    -drive "if=pflash,format=raw,file=$TMP/ovmf_vars_run.fd" \
    -drive "format=raw,file=fat:rw:$TMP/esp" \
    -drive "file=$disk,format=raw,if=none,id=d0" \
    -device virtio-blk-pci,drive=d0,disable-legacy=on \
    -device isa-debug-exit,iobase=0xf4,iosize=0x04 \
    -serial "file:$log" \
    -monitor stdio >/dev/null 2>&1
  return $?
}

echo "[2/5] Profile A Boot 1: workspace agents, snapshots, rollback, quota EQUOTA, audit log..."
OUT_BEFORE="$(hash_outside_casfs "$TMP/casfs2.img")"
run_boot "$TMP/casfs2.img" "$TMP/boot1.log" \
  "run sec_nocap" \
  "run ws_agent_b setup" \
  "run ws_agent_a" \
  "run ws_agent_b verify" \
  "snap create root1" \
  "snap list" \
  "quota 3 4096 32" \
  "usage" \
  "echo ok3 > /root_ok.txt" \
  "echo fail4 > /root_fail.txt" \
  "snap rollback root1" \
  "usage" \
  "audit" \
  "exit 24"
RC1=$?

if [ "$RC1" -ne 49 ]; then
  echo "FAIL: Boot 1 exit=$RC1 (expected 49)" >&2
  tail -n 60 "$TMP/boot1.log" >&2
  exit 1
fi

for marker in \
  "SEC_NOCAP_DENIED_OK" \
  "WS_AGENT_B_SETUP_OK" \
  "WS_AGENT_A_OK" \
  "WS_AGENT_B_INTACT_OK" \
  "SNAP_CREATE_OK:root1" \
  "QUOTA_SET_OK:files=3,bytes=4096,blocks=32" \
  "WRITE_OK:/root_ok.txt" \
  "WRITE_ERR:EQUOTA" \
  "SNAP_ROLLBACK_OK:root1" \
  "SHELL_BOOT1_PASS"; do
  if ! grep -Fq "$marker" "$TMP/boot1.log"; then
    echo "FAIL: Boot 1 missing marker: $marker" >&2
    tail -n 80 "$TMP/boot1.log" >&2
    exit 1
  fi
done

# Verify audit log recorded snapshot, rollback, quota, and deny entries via op 39
python3 - "$TMP/boot1.log" <<'PYEOF'
import re, sys
txt = open(sys.argv[1], "r", errors="replace").read()
m = re.search(r"AUDIT_FS:total=(\d+) snap=(\d+) rollback=(\d+) quota=(\d+) deny=(\d+)", txt)
assert m, f"missing AUDIT_FS line in boot1.log"
total, snap, rb, quota, deny = [int(x) for x in m.groups()]
print(f"  [audit] total={total} snap={snap} rollback={rb} quota={quota} deny={deny}")
assert snap >= 3, f"expected snap>=3, got {snap}"
assert rb >= 2, f"expected rollback>=2, got {rb}"
assert quota >= 1, f"expected quota>=1, got {quota}"
assert deny >= 1, f"expected deny>=1, got {deny}"
# Verify post-rollback usage preserved quota and snapshots and reverted root_ok.txt (files==2)
usages = re.findall(r"USAGE:files=(\d+) bytes=(\d+) blocks=(\d+) free=(\d+) res=(\d+) snaps=(\d+) q_files=(\d+) q_bytes=(\d+) q_blocks=(\d+)", txt)
assert len(usages) >= 2, f"expected >=2 USAGE lines, got {len(usages)}"
last = [int(x) for x in usages[-1]]
print(f"  [usage post-rollback] files={last[0]} bytes={last[1]} snaps={last[5]} q=({last[6]},{last[7]},{last[8]})")
assert last[0] == 2, f"expected files==2 after rollback, got {last[0]}"
assert last[5] == 3, f"expected snaps==3 after rollback, got {last[5]}"
assert (last[6], last[7], last[8]) == (3, 4096, 32), f"quota not preserved: {last[6:]}"
PYEOF
if [ $? -ne 0 ]; then
  tail -n 60 "$TMP/boot1.log" >&2
  exit 1
fi

OUT_AFTER="$(hash_outside_casfs "$TMP/casfs2.img")"
if [ "$OUT_BEFORE" != "$OUT_AFTER" ]; then
  echo "FAIL: bytes outside CASFS partition changed!" >&2
  exit 1
fi

echo "[3/5] Profile A Boot 2: cold-reboot persistence of workspaces, snapshots, and quota..."
run_boot "$TMP/casfs2.img" "$TMP/boot2.log" \
  "cat /ws/a/doc.txt" \
  "cat /ws/b/secret.txt" \
  "snap list" \
  "usage" \
  "exit 25"
RC2=$?

if [ "$RC2" -ne 51 ]; then
  echo "FAIL: Boot 2 exit=$RC2 (expected 51)" >&2
  tail -n 60 "$TMP/boot2.log" >&2
  exit 1
fi

for marker in "alpha-v1" "beta-keep-v1" "root1" "q_files=3 q_bytes=4096 q_blocks=32" "SHELL_BOOT2_PASS"; do
  if ! grep -Fq "$marker" "$TMP/boot2.log"; then
    echo "FAIL: Boot 2 missing marker: $marker" >&2
    tail -n 60 "$TMP/boot2.log" >&2
    exit 1
  fi
done

echo "[4/5] Profile B: foreign GPT disk refuses snapshot/quota/write and stays 100% byte-identical..."
FOREIGN_BEFORE="$(hash_file "$TMP/foreign.img")"
run_boot "$TMP/foreign.img" "$TMP/foreign.log" \
  "snap create bad1" \
  "quota 5 5 5" \
  "echo nope > /nope.txt" \
  "exit 24"
RC3=$?

if [ "$RC3" -ne 49 ]; then
  echo "FAIL: Foreign disk boot exit=$RC3 (expected 49)" >&2
  tail -n 60 "$TMP/foreign.log" >&2
  exit 1
fi

for marker in "SNAP_ERR:EACCES" "QUOTA_ERR:EACCES" "WRITE_ERR:EACCES"; do
  if ! grep -Fq "$marker" "$TMP/foreign.log"; then
    echo "FAIL: Foreign disk boot missing refusal marker: $marker" >&2
    tail -n 60 "$TMP/foreign.log" >&2
    exit 1
  fi
done

FOREIGN_AFTER="$(hash_file "$TMP/foreign.img")"
if [ "$FOREIGN_BEFORE" != "$FOREIGN_AFTER" ]; then
  echo "FAIL: foreign disk image was modified! before=$FOREIGN_BEFORE after=$FOREIGN_AFTER" >&2
  exit 1
fi

echo "[5/5] PHASE28_SNAP_PASS: isolated agent workspaces, subtree rollback, EQUOTA, audit log, reboot persistence, and foreign-disk safety verified!"
exit 0
