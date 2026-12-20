#!/usr/bin/env bash
# H7 Crash Diagnostics QEMU+OVMF verification harness:
#   Profile A (Production kernel):
#     - Verifies PERSIST_KLOG_OK (reserved UEFI RAM, cold boot boot_seq=1, prev_valid=false)
#     - Verifies `sec_nocap` rejects op 71 (`dmesg`, EACCES) and op 72 (ENOSYS — compiled out in prod)
#     - Verifies `shell` `dmesg` returns current boot klog (`DMESG_CUR boot_seq=1`)
#     - Verifies `shell` `dmesg --prev` returns `DMESG_PREV_NONE` on cold boot
#   Profile B (Out-of-tree test/fuzz build in $TMP with panic_hook.sq enabled):
#     - Test B1: Deliberate Ring 0 #UD panic (`op 72 arg0=1`) with `-no-reboot -device isa-debug-exit`:
#       verifies exit code 17 (EXIT_FAIL_UD = 8 -> 2*8+1), serial `=== KERNEL PANIC ===`,
#       `PANIC_VEC=#UD`, `PANIC_REGS RIP=... RSP=... CR2=... CR3=... ERR=...`, `PANIC_BT count=...` (>0),
#       `PANIC_KLOG_TAIL:`, and `=== END KERNEL PANIC ===`.
#     - Test B2: Deliberate Ring 0 panic halt (`op 72 arg0=3`) + QEMU monitor `screendump` PPM:
#       verifies panic screen pixels (dark-red backdrop, bright-red top header, white/yellow 2x banner text)
#       are genuinely rendered onto the GOP framebuffer, then tests QEMU `system_reset` warm-reboot
#       behavior and reports whether OVMF preserved the reserved RAM region for `dmesg --prev`.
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
QEMU_TIMEOUT="${SIQ_QEMU_TIMEOUT:-120}"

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
KTEST_DIR="$REPO_ROOT/os/kernel/target/h7_panic_test"
cleanup() {
  if [ "${SIQ_KEEP_TMP:-0}" != "1" ]; then
    rm -rf "$TMP" 2>/dev/null || true
  else
    echo "kept: $TMP" >&2
  fi
  if [ -d "$KTEST_DIR" ]; then
    python3 -c 'import shutil, sys; shutil.rmtree(sys.argv[1], ignore_errors=True)' "$KTEST_DIR" 2>/dev/null || true
  fi
}
trap cleanup EXIT

echo "[1/4] Building production userland & kernel EFI..."
"$SIQ_BIN" build "$(to_compiler_path "$REPO_ROOT/os/user/init_sup")" \
  --target x86_64-none --base 0x8000400000 \
  -o "$(to_compiler_path "$TMP/init.elf")" || exit 11

for prog in shell sec_bad hello_user sec_nocap; do
  "$SIQ_BIN" build "$(to_compiler_path "$REPO_ROOT/os/user/${prog}.sq")" \
    --target x86_64-none --base 0x8000400000 \
    -o "$(to_compiler_path "$TMP/${prog}.elf")" || exit 11
done

"$SIQ_BIN" build "$(to_compiler_path "$REPO_ROOT/os/kernel")" \
  --target uefi-x86_64 \
  -o "$(to_compiler_path "$TMP/KERNEL_PROD.EFI")" || exit 11

# Build out-of-tree test/fuzz kernel in $KTEST_DIR (gitignored os/kernel/target/) with panic_hook.sq enabled
echo "[2/4] Building out-of-tree test/fuzz kernel with op 72 panic hook..."
python3 -c 'import shutil, sys; shutil.rmtree(sys.argv[1], ignore_errors=True)' "$KTEST_DIR"
mkdir -p "$KTEST_DIR"
cp "$REPO_ROOT/os/kernel/siq.toml" "$KTEST_DIR/siq.toml"
cp "$REPO_ROOT/os/kernel/siq.lock" "$KTEST_DIR/siq.lock"
cp -r "$REPO_ROOT/os/kernel/src" "$KTEST_DIR/src"
sed -i 's|\.\./libs/|../../../libs/|g' "$KTEST_DIR/siq.toml"
cat > "$KTEST_DIR/src/panic_hook.sq" <<'SQEOF'
// Out-of-tree test-only panic hook (compiled ONLY in $KTEST_DIR by panic_diag_test.sh).
use std.x86
use pkg.crash_live
pub const TEST_PANIC_OP_ENABLED:Bool=true
pub fn maybe_trigger_test_panic(gs:Ptr[U64],op:U64,arg0:U64)->Bool!ring0!unsafe{
let _=op
unsafe{
if arg0==1{
// Real hardware #UD (vector 6) -> ud_isr -> on_ud_full -> panic record + COM1 + GOP + qemu_exit(8)
x86.ud2()
return true
}
if arg0==2{
// Real hardware Ring 0 #PF on unmapped KSTACK guard page -> pf_isr -> on_pf_full -> qemu_exit(3)
let guard:Ptr[U64]=Ptr.from_addr(0xFFFF880000100000)
let _=guard.read_volatile()
return true
}
if arg0==3{
// Invoke full Ring 0 panic screen + COM1 + persistent RAM record, then halt for PPM screendump
crash_live.handle_ring0_panic_nopanic(gs.addr(),232,430,431,1,235,236,465,80,78,0xFFFF880000109999,0xFFFF880000110EE0,0x00000000DEADBEEF,x86.read_cr3(),0x42,x86.read_rflags(),0)
while true{
x86.cli()
x86.hlt()
}
}
}
false
}
SQEOF

"$SIQ_BIN" build "$(to_compiler_path "$KTEST_DIR")" \
  --target uefi-x86_64 \
  -o "$(to_compiler_path "$TMP/KERNEL_TEST.EFI")" || exit 11

# Build out-of-tree test shell in $TMP with `panic1` / `panic3` commands calling op 72
cp "$REPO_ROOT/os/user/shell.sq" "$TMP/shell_test.sq"
python3 - "$TMP/shell_test.sq" <<'PYEOF'
import sys
p = sys.argv[1]
s = open(p, "r", encoding="utf-8").read()
needle = '}else if cmd=="exit"{'
add = '''}else if cmd=="panic1"{
let _=ipc_call_raw(72,1,0)
}else if cmd=="panic3"{
let _=ipc_call_raw(72,3,0)
}else if cmd=="exit"{'''
assert needle in s, "needle not found in shell.sq"
open(p, "w", encoding="utf-8").write(s.replace(needle, add, 1))
PYEOF

"$SIQ_BIN" build "$(to_compiler_path "$TMP/shell_test.sq")" \
  --target x86_64-none --base 0x8000400000 \
  -o "$(to_compiler_path "$TMP/shell_test.elf")" || exit 11

# In the test/fuzz kernel, op 72 IS enabled but MUST still return EACCES to sec_nocap!
cp "$REPO_ROOT/os/user/sec_nocap.sq" "$TMP/sec_nocap_test.sq"
sed -i 's/call_raw(72,0,0)!=ENOSYS/call_raw(72,0,0)!=EACCES/' "$TMP/sec_nocap_test.sq"
"$SIQ_BIN" build "$(to_compiler_path "$TMP/sec_nocap_test.sq")" \
  --target x86_64-none --base 0x8000400000 \
  -o "$(to_compiler_path "$TMP/sec_nocap_test.elf")" || exit 11

# Prepare ESP directories for Profile A (prod) and Profile B (test)
mkdir -p "$TMP/esp_prod/EFI/BOOT" "$TMP/esp_prod/SQDIR001"
: > "$TMP/esp_prod/SQDIR001/BOOTLOG.OFF"  # QEMU fat:rw: damages other files when the guest creates one (BOOTLOG.TXT)
cp "$TMP/KERNEL_PROD.EFI" "$TMP/esp_prod/EFI/BOOT/BOOTX64.EFI"
cp "$TMP/init.elf" "$TMP/esp_prod/SQDIR001/init.elf"
cp "$TMP/shell.elf" "$TMP/esp_prod/SQDIR001/shell.elf"
cp "$TMP/sec_bad.elf" "$TMP/esp_prod/SQDIR001/sec_bad.elf"
cp "$TMP/hello_user.elf" "$TMP/esp_prod/SQDIR001/hello.elf"
cp "$TMP/sec_nocap.elf" "$TMP/esp_prod/SQDIR001/sec_nocap.elf"

mkdir -p "$TMP/esp_test/EFI/BOOT" "$TMP/esp_test/SQDIR001"
: > "$TMP/esp_test/SQDIR001/BOOTLOG.OFF"  # QEMU fat:rw: damages other files when the guest creates one (BOOTLOG.TXT)
cp "$TMP/KERNEL_TEST.EFI" "$TMP/esp_test/EFI/BOOT/BOOTX64.EFI"
cp "$TMP/init.elf" "$TMP/esp_test/SQDIR001/init.elf"
cp "$TMP/shell_test.elf" "$TMP/esp_test/SQDIR001/shell.elf"
cp "$TMP/sec_bad.elf" "$TMP/esp_test/SQDIR001/sec_bad.elf"
cp "$TMP/hello_user.elf" "$TMP/esp_test/SQDIR001/hello.elf"
cp "$TMP/sec_nocap_test.elf" "$TMP/esp_test/SQDIR001/sec_nocap.elf"
# the guest writes `\SQDIR001\BOOTLOG.TXT` into a `fat:rw:` directory; Profile B2 starts from a pristine copy (a directory left by an
# aborted run made OVMF fail to load the image)
cp -a "$TMP/esp_test" "$TMP/esp_test_b2"
cp -a "$TMP/esp_test" "$TMP/esp_test_b3"

cp "$OVMF_VARS" "$TMP/ovmf_vars.fd"

exec 9>"$LOCK_FILE"
flock -w "$LOCK_WAIT" 9 || { echo "ERR: flock timeout on $LOCK_FILE" >&2; exit 13; }

wait_for_pattern() {
  local log="$1"
  local pat="$2"
  local want="${3:-1}"
  local i=0
  while [ "$i" -lt 800 ]; do
    local c
    c=$(grep -c -- "$pat" "$log" 2>/dev/null || true)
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
      *) key="$ch" ;;
    esac
    printf "sendkey %s\n" "$key"
    sleep 0.05
    idx=$((idx + 1))
  done
  printf "sendkey ret\n"
  sleep 0.15
}

# ---- Profile A: Production kernel (`dmesg`, `dmesg --prev`, `sec_nocap`) ----
echo "[3/4] Profile A (Production): PERSIST_KLOG_OK + sec_nocap (op 71/72) + dmesg + dmesg --prev..."
SERIAL_A="$TMP/serial_a.log"
: > "$SERIAL_A"
(
  if wait_for_pattern "$SERIAL_A" "SHELL_READY" 1; then
    sleep 0.15
    send_cmd_line "run sec_nocap"
  fi
  if wait_for_pattern "$SERIAL_A" "SHELL_READY" 2; then
    sleep 0.15
    send_cmd_line "dmesg"
  fi
  if wait_for_pattern "$SERIAL_A" "SHELL_READY" 3; then
    sleep 0.15
    send_cmd_line "dmesg --prev"
  fi
  if wait_for_pattern "$SERIAL_A" "SHELL_READY" 4; then
    sleep 0.15
    send_cmd_line "exit 24"
  fi
  sleep 20
) | timeout "$QEMU_TIMEOUT" "$QEMU_BIN" \
  -machine q35 -cpu qemu64,+smep,+smap -m 1024 -smp 2 \
  -boot menu=off -vga std -display none -no-reboot -nic none \
  -device isa-debug-exit,iobase=0xf4,iosize=0x04 \
  -drive if=pflash,format=raw,readonly=on,file="$OVMF_CODE" \
  -drive if=pflash,format=raw,file="$TMP/ovmf_vars.fd" \
  -drive format=raw,file="fat:rw:$TMP/esp_prod" \
  -serial "file:$SERIAL_A" \
  -monitor stdio >/dev/null 2>&1
RC_A=$?

if [ "$RC_A" -ne 49 ]; then
  echo "FAIL A: expected rc=49, got rc=$RC_A"
  cat "$SERIAL_A"
  exit 1
fi
for marker in "PERSIST_KLOG_OK" "boot_seq=1 prev_valid=false" "SEC_NOCAP_DENIED_OK" "DMESG_CUR boot_seq=1" "DMESG_PREV_NONE"; do
  if ! grep -Fq -- "$marker" "$SERIAL_A"; then
    echo "FAIL A: missing marker '$marker'"
    cat "$SERIAL_A"
    exit 1
  fi
done
echo "  PASS Profile A (rc=49, PERSIST_KLOG_OK, SEC_NOCAP_DENIED_OK [op 71 EACCES + op 72 ENOSYS], DMESG_CUR, DMESG_PREV_NONE)"

# ---- Profile B1: Deliberate Ring 0 #UD panic with -no-reboot & isa-debug-exit ----
echo "[4/4] Profile B1 (Test/Fuzz): Ring 0 #UD panic -> serial record + backtrace + isa-debug-exit..."
SERIAL_B1="$TMP/serial_b1.log"
: > "$SERIAL_B1"
(
  if wait_for_pattern "$SERIAL_B1" "SHELL_READY" 1; then
    sleep 0.15
    send_cmd_line "panic1"
  fi
  sleep 20
) | timeout "$QEMU_TIMEOUT" "$QEMU_BIN" \
  -machine q35 -cpu qemu64,+smep,+smap -m 1024 -smp 2 \
  -boot menu=off -vga std -display none -no-reboot -nic none \
  -device isa-debug-exit,iobase=0xf4,iosize=0x04 \
  -drive if=pflash,format=raw,readonly=on,file="$OVMF_CODE" \
  -drive if=pflash,format=raw,file="$TMP/ovmf_vars.fd" \
  -drive format=raw,file="fat:rw:$TMP/esp_test" \
  -serial "file:$SERIAL_B1" \
  -monitor stdio >/dev/null 2>&1
RC_B1=$?

if [ "$RC_B1" -ne 17 ]; then
  echo "FAIL B1: expected rc=17 (EXIT_FAIL_UD=8 -> 2*8+1), got rc=$RC_B1"
  cat "$SERIAL_B1"
  exit 1
fi
for marker in "=== KERNEL PANIC ===" "PANIC_VEC=#UD" "PANIC_REGS RIP=0x" "RSP=0x" "CR2=0x" "CR3=0x" "ERR=0x" "PANIC_BT count=" "BT[0]=0x" "PANIC_KLOG_TAIL:" "=== END KERNEL PANIC ==="; do
  if ! grep -Fq -- "$marker" "$SERIAL_B1"; then
    echo "FAIL B1: missing panic marker '$marker'"
    cat "$SERIAL_B1"
    exit 1
  fi
done
echo "  PASS Profile B1 (rc=17, #UD structured panic + backtrace + klog tail on COM1)"

# ---- Profile B2: GOP Panic Screen PPM pixel verification + warm system_reset probe ----
echo "      Profile B2 (Test/Fuzz): GOP panic screen PPM pixel oracle + warm-reset probe..."
SERIAL_B2="$TMP/serial_b2.log"
PPM_B2="$TMP/panic_screen.ppm"
: > "$SERIAL_B2"
cp "$OVMF_VARS" "$TMP/ovmf_vars_b2.fd"
(
  if wait_for_pattern "$SERIAL_B2" "SHELL_READY" 1; then
    sleep 0.15
    send_cmd_line "panic3"
  fi
  if wait_for_pattern "$SERIAL_B2" "=== END KERNEL PANIC ===" 1; then
    sleep 0.4
    printf "screendump %s\n" "$PPM_B2"
    sleep 0.5
    printf "system_reset\n"
    if wait_for_pattern "$SERIAL_B2" "SHELL_READY" 2; then
      sleep 0.15
      send_cmd_line "dmesg --prev"
      wait_for_pattern "$SERIAL_B2" "SHELL_READY" 3 || true
    fi
  fi
  printf "quit\n"
  sleep 5
) | timeout "$QEMU_TIMEOUT" "$QEMU_BIN" \
  -machine q35 -cpu qemu64,+smep,+smap -m 1024 -smp 2 \
  -boot menu=off -vga std -display none -no-reboot -nic none \
  -device isa-debug-exit,iobase=0xf4,iosize=0x04 \
  -drive if=pflash,format=raw,readonly=on,file="$OVMF_CODE" \
  -drive if=pflash,format=raw,file="$TMP/ovmf_vars_b2.fd" \
  -drive format=raw,file="fat:rw:$TMP/esp_test_b2" \
  -serial "file:$SERIAL_B2" \
  -monitor stdio >/dev/null 2>&1 || true

# Verify PPM panic screen pixels:
#   - Dark red panic backdrop (0x45, 0x0A, 0x0A)
#   - Bright red header bar (0x99, 0x1B, 0x1B) in y=0..47
#   - Bright white (0xFF, 0xFF, 0xFF) & yellow (0xFD, 0xE0, 0x47) 2x panic text glyphs in y=8..39 and register/klog rows
python3 - "$PPM_B2" <<'PYEOF'
import sys
path = sys.argv[1]
with open(path, "rb") as f:
    data = f.read()
assert data.startswith(b"P6\n"), "Not a P6 PPM"
idx = 3
tokens = []
while len(tokens) < 3:
    while idx < len(data) and data[idx] in b" \t\r\n":
        idx += 1
    if data[idx:idx+1] == b"#":
        while idx < len(data) and data[idx] != 10:
            idx += 1
        continue
    start = idx
    while idx < len(data) and data[idx] not in b" \t\r\n":
        idx += 1
    tokens.append(int(data[start:idx]))
idx += 1
w, h, maxv = tokens
rgb = data[idx:]
assert len(rgb) >= w * h * 3, f"Truncated PPM: {len(rgb)} < {w*h*3}"

hdr_red = 0
hdr_white = 0
hdr_yellow = 0
body_bg = 0
body_white = 0
for y in range(48):
    row_off = y * w * 3
    for x in range(w):
        r, g, b = rgb[row_off + x*3], rgb[row_off + x*3 + 1], rgb[row_off + x*3 + 2]
        if (r, g, b) == (0x99, 0x1B, 0x1B):
            hdr_red += 1
        elif (r, g, b) == (0xFF, 0xFF, 0xFF):
            hdr_white += 1
        elif (r, g, b) == (0xFD, 0xE0, 0x47):
            hdr_yellow += 1
for y in range(56, min(h, 400)):
    row_off = y * w * 3
    for x in range(min(w, 600)):
        r, g, b = rgb[row_off + x*3], rgb[row_off + x*3 + 1], rgb[row_off + x*3 + 2]
        if (r, g, b) == (0x45, 0x0A, 0x0A):
            body_bg += 1
        elif (r, g, b) == (0xFF, 0xFF, 0xFF):
            body_white += 1

print(f"  PPM {w}x{h}: hdr_red={hdr_red} hdr_white={hdr_white} hdr_yellow={hdr_yellow} body_bg={body_bg} body_white={body_white}")
assert hdr_red > 10000, f"Expected bright-red panic header bar, got {hdr_red}"
assert hdr_white > 1000, f"Expected 2x white 'KERNEL PANIC' glyphs in header, got {hdr_white}"
assert hdr_yellow > 150, f"Expected 2x yellow '#PN' vector glyphs in header, got {hdr_yellow}"
assert body_bg > 50000, f"Expected dark-red panic backdrop, got {body_bg}"
assert body_white > 1000, f"Expected white register/backtrace text in body, got {body_white}"
PYEOF
if [ $? -ne 0 ]; then
  echo "  FAIL Profile B2 (the panic screen PPM did not pass the pixel oracle)"
  exit 1
fi

if grep -Fq -- "PREV_PANIC vec=#PN" "$SERIAL_B2" && grep -Fq -- "DMESG_PREV boot_seq=1" "$SERIAL_B2"; then
  echo "  PASS Profile B2 (PPM panic screen verified + warm system_reset preserved persistent RAM -> dmesg --prev showed PREV_PANIC vec=#PN!)"
else
  echo "  PASS Profile B2 (PPM panic screen verified; note: QEMU OVMF system_reset did not preserve reserved RAM across reset — persistent RAM warm-reboot rotation is verified by host model tests in os/libs/klog/src/persist.sq)"
fi

# ---- Profile B3: the same panic screen on a VirtIO-GPU display (`GPU.ON`): the panic path must flush it to the host ----
echo "      Profile B3 (Test/Fuzz): GOP-less VirtIO-GPU display (GPU.ON): panic screen reaches the host display (gpu_panic_flush_nopanic)..."
SERIAL_B3="$TMP/serial_b3.log"
PPM_B3="$TMP/panic_screen_gpu.ppm"
: > "$SERIAL_B3"
cp "$OVMF_VARS" "$TMP/ovmf_vars_b3.fd"
: > "$TMP/esp_test_b3/SQDIR001/GPU.ON"
(
  if wait_for_pattern "$SERIAL_B3" "SHELL_READY" 1; then
    sleep 0.15
    send_cmd_line "panic3"
  fi
  if wait_for_pattern "$SERIAL_B3" "=== END KERNEL PANIC ===" 1; then
    sleep 1.0
    printf "screendump %s\n" "$PPM_B3"
    sleep 1.0
  fi
  printf "quit\n"
  sleep 3
) | timeout "$QEMU_TIMEOUT" "$QEMU_BIN" \
  -machine q35 -cpu qemu64,+smep,+smap -m 2048 -smp 2 \
  -boot menu=off -vga none -device virtio-gpu-pci -display none -no-reboot -nic none \
  -device isa-debug-exit,iobase=0xf4,iosize=0x04 \
  -drive if=pflash,format=raw,readonly=on,file="$OVMF_CODE" \
  -drive if=pflash,format=raw,file="$TMP/ovmf_vars_b3.fd" \
  -drive format=raw,file="fat:rw:$TMP/esp_test_b3" \
  -serial "file:$SERIAL_B3" \
  -monitor stdio >/dev/null 2>&1 || true
if ! grep -Fq "VIRTIO_GPU_2D_OK" "$SERIAL_B3"; then
  echo "  FAIL Profile B3 (the VirtIO-GPU driver did not come up)"
  exit 1
fi
python3 - "$PPM_B3" <<'PYEOF'
import sys
path = sys.argv[1]
with open(path, "rb") as f:
    data = f.read()
assert data.startswith(b"P6\n"), "Not a P6 PPM"
idx = 3
tokens = []
while len(tokens) < 3:
    while idx < len(data) and data[idx] in b" \t\r\n":
        idx += 1
    if data[idx:idx+1] == b"#":
        while idx < len(data) and data[idx] != 10:
            idx += 1
        continue
    start = idx
    while idx < len(data) and data[idx] not in b" \t\r\n":
        idx += 1
    tokens.append(int(data[start:idx]))
idx += 1
w, h, maxv = tokens
rgb = data[idx:]
assert len(rgb) >= w * h * 3, f"Truncated PPM: {len(rgb)} < {w*h*3}"

hdr_red = 0
hdr_white = 0
hdr_yellow = 0
body_bg = 0
body_white = 0
for y in range(48):
    row_off = y * w * 3
    for x in range(w):
        r, g, b = rgb[row_off + x*3], rgb[row_off + x*3 + 1], rgb[row_off + x*3 + 2]
        if (r, g, b) == (0x99, 0x1B, 0x1B):
            hdr_red += 1
        elif (r, g, b) == (0xFF, 0xFF, 0xFF):
            hdr_white += 1
        elif (r, g, b) == (0xFD, 0xE0, 0x47):
            hdr_yellow += 1
for y in range(56, min(h, 400)):
    row_off = y * w * 3
    for x in range(min(w, 600)):
        r, g, b = rgb[row_off + x*3], rgb[row_off + x*3 + 1], rgb[row_off + x*3 + 2]
        if (r, g, b) == (0x45, 0x0A, 0x0A):
            body_bg += 1
        elif (r, g, b) == (0xFF, 0xFF, 0xFF):
            body_white += 1

print(f"  PPM {w}x{h}: hdr_red={hdr_red} hdr_white={hdr_white} hdr_yellow={hdr_yellow} body_bg={body_bg} body_white={body_white}")
assert hdr_red > 10000, f"Expected bright-red panic header bar, got {hdr_red}"
assert hdr_white > 1000, f"Expected 2x white 'KERNEL PANIC' glyphs in header, got {hdr_white}"
assert hdr_yellow > 150, f"Expected 2x yellow '#PN' vector glyphs in header, got {hdr_yellow}"
assert body_bg > 50000, f"Expected dark-red panic backdrop, got {body_bg}"
assert body_white > 1000, f"Expected white register/backtrace text in body, got {body_white}"
PYEOF
if [ $? -ne 0 ]; then
  echo "  FAIL Profile B3 (the panic screen did not reach the VirtIO-GPU display: no flush)"
  exit 1
fi
echo "  PASS Profile B3 (VirtIO-GPU: PPM panic screen verified after gpu_panic_flush_nopanic)"

echo "H7_PANIC_DIAG_TEST_PASS"
