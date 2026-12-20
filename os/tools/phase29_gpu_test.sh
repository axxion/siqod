#!/usr/bin/env bash
# Single-command Phase 29 (I6: VirtIO-GPU 2D driver & screen resizing) harness for SiqodOS (WSL Ubuntu + QEMU/OVMF).
# Verifies:
#   1. VirtIO-GPU PCI discovery (1af4:1050), feature negotiation, controlq, GET_DISPLAY_INFO,
#      RESOURCE_CREATE_2D, ATTACH_BACKING, SET_SCANOUT, TRANSFER_TO_HOST_2D, RESOURCE_FLUSH.
#   2. Capability negative test: `sec_nocap` calling op 97 (GPU poll/resize) receives EACCES.
#   3. Run 1 (`-vga none -device virtio-gpu-pci,xres=800,yres=600` + GPU.ON):
#      - Draws deterministic 4-region pattern, verifies 800x600 PPM screendump pixels.
#      - Live resize to 1024x768 via op 97 (tears down res=1, creates res=2), draws pattern 2,
#        verifies 1024x768 PPM screendump pixels + rejects invalid 4096x4096 and 0x600 resizes.
#   4. Run 2 (`-vga none -device virtio-gpu-pci,xres=640,yres=480` + GPU.ON):
#      - Verifies boot-time GET_DISPLAY_INFO at a second initial resolution (640x480) + PPM pixels.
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

echo "[1/5] Building Ring 3 ELF64s (including gpu_demo & sec_nocap) and kernel EFI..."
"$SIQ_BIN" build "$(to_compiler_path "$REPO_ROOT/os/user/init_sup")" \
  --target x86_64-none --base 0x8000400000 \
  -o "$(to_compiler_path "$TMP/init.elf")" || exit 11

for prog in shell sec_bad hello_user sec_nocap sec_ro gpu_demo; do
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
  "sec_nocap=$TMP/sec_nocap.elf" "sec_ro=$TMP/sec_ro.elf" \
  "gpu_demo=$TMP/gpu_demo.elf" || exit 11

mkdir -p "$TMP/esp/EFI/BOOT" "$TMP/esp/SQDIR001"
: > "$TMP/esp/SQDIR001/BOOTLOG.OFF"  # QEMU fat:rw: damages other files when the guest creates one (BOOTLOG.TXT)
cp "$TMP/KERNELX64.EFI" "$TMP/esp/EFI/BOOT/BOOTX64.EFI"
for name in init shell sec_bad hello_user sec_nocap sec_ro gpu_demo; do
  dst_name="$name"
  [ "$name" = "hello_user" ] && dst_name="hello"
  cp "$TMP/${name}.elf" "$TMP/esp/SQDIR001/${dst_name}.elf"
done
printf "1\n" > "$TMP/esp/SQDIR001/GPU.ON"
cp "$OVMF_VARS" "$TMP/ovmf_vars.fd"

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

# a `fat:rw:` directory a guest has written to (BOOTLOG.TXT, H7) does not boot a second time: run 2 starts from this copy
cp -a "$TMP/esp" "$TMP/esp_run2"
echo "[2/5] Running QEMU+OVMF Run 1 (virtio-gpu-pci 800x600 -> draw -> screendump -> live resize 1024x768 -> screendump)..."
LOG1="$TMP/phase29_run1.log"
PPM1="$TMP/gpu1_800x600.ppm"
PPM2="$TMP/gpu2_1024x768.ppm"
rm -f "$TMP/mon.in" "$TMP/mon.out" "$LOG1" "$PPM1" "$PPM2"
mkfifo "$TMP/mon.in" "$TMP/mon.out"
: > "$LOG1"

timeout "$QEMU_TIMEOUT" "$QEMU_BIN" \
  -machine q35 -m 512 -smp 4 \
  -drive "if=pflash,format=raw,readonly=on,file=$OVMF_CODE" \
  -drive "if=pflash,format=raw,file=$TMP/ovmf_vars.fd" \
  -drive "format=raw,file=fat:rw:$TMP/esp" \
  -drive "if=none,id=d0,format=raw,file=$TMP/disk.img" \
  -device virtio-blk-pci,drive=d0 \
  -nic none \
  -device isa-debug-exit,iobase=0xf4,iosize=0x04 \
  -vga none -device virtio-gpu-pci,xres=800,yres=600 -display none \
  -monitor "pipe:$TMP/mon" \
  -serial "file:$LOG1" -no-reboot > /dev/null 2>&1 &
QPID=$!

exec 8<"$TMP/mon.out"
{
  wait_for_ready_count "$LOG1" 1 || { echo "WARN: timeout waiting for SHELL_READY #1" >&2; }
  send_cmd_line "run sec_nocap"
  wait_for_ready_count "$LOG1" 2 || true
  send_cmd_line "run gpu_demo"
  wait_for_ready_count "$LOG1" 3 || true
  printf "screendump %s\n" "$PPM1"
  sleep 0.5
  send_cmd_line "run gpu_demo resize"
  wait_for_ready_count "$LOG1" 4 || true
  printf "screendump %s\n" "$PPM2"
  sleep 0.5
  send_cmd_line "exit 24"
  sleep 1
} > "$TMP/mon.in" &
WPID=$!

wait "$QPID"
RC1=$?
kill "$WPID" 2>/dev/null || true
wait "$WPID" 2>/dev/null || true
exec 8<&-

echo "=== Phase 29 Run 1 (qemu-exit: $RC1) ==="
cat "$LOG1"

if [ "$RC1" -ne 49 ]; then
  echo "FAIL (exit 20): expected qemu-exit 49, got $RC1" >&2
  exit 20
fi

check_line "$LOG1" "VIRTIO_GPU_2D_OK" 21
check_line "$LOG1" "mode=800x600 res=1" 22
check_line "$LOG1" "SEC_NOCAP_DENIED_OK" 23
check_line "$LOG1" "GPU_DEMO_DRAW_OK mode=800x600 res=1" 24
check_line "$LOG1" "GPU_DEMO_RESIZE_OK mode=1024x768 res=2" 25

echo "[3/5] Verifying Run 1 PPM screenshots (800x600 initial + 1024x768 post-resize)..."
for f in "$PPM1" "$PPM2"; do
  if [ ! -s "$f" ]; then
    echo "FAIL (exit 30): screendump PPM missing or empty: $f" >&2
    exit 30
  fi
done

python3 - "$PPM1" "$PPM2" <<'PYEOF' || exit 31
import sys

def load_ppm(path):
    data = open(path, "rb").read()
    idx = 0
    toks = []
    while len(toks) < 4:
        while idx < len(data) and data[idx] in b" \t\r\n":
            idx += 1
        if data[idx:idx+1] == b"#":
            while idx < len(data) and data[idx] != 10:
                idx += 1
            continue
        start = idx
        while idx < len(data) and data[idx] not in b" \t\r\n":
            idx += 1
        toks.append(data[start:idx].decode())
    idx += 1
    magic, w, h, maxv = toks[0], int(toks[1]), int(toks[2]), int(toks[3])
    assert magic == "P6" and maxv == 255
    return w, h, data[idx:]

def count_rect(pix, w, x0, y0, rw, rh, rgb):
    hits = 0
    for y in range(y0, y0 + rh):
        for x in range(x0, x0 + rw):
            o = (y * w + x) * 3
            if (pix[o], pix[o+1], pix[o+2]) == rgb:
                hits += 1
    return hits

# PPM 1: 800x600 Pattern 1
w1, h1, p1 = load_ppm(sys.argv[1])
assert (w1, h1) == (800, 600), f"FAIL: expected 800x600 PPM1, got {w1}x{h1}"
red = count_rect(p1, w1, 40, 40, 160, 120, (0xE0, 0x20, 0x20))
grn = count_rect(p1, w1, w1 - 200, 40, 160, 120, (0x20, 0xD0, 0x40))
blu = count_rect(p1, w1, 40, h1 - 160, 160, 120, (0x20, 0x60, 0xF0))
gld = count_rect(p1, w1, w1 // 2 - 60, h1 // 2 - 40, 120, 80, (0xF0, 0xC0, 0x10))
print(f"PHASE29_PPM1_OK ({w1}x{h1}, red={red}, green={grn}, blue={blu}, gold={gld})")
assert red == 19200 and grn == 19200 and blu == 19200 and gld == 9600

# PPM 2: 1024x768 Pattern 2 (post-resize)
w2, h2, p2 = load_ppm(sys.argv[2])
assert (w2, h2) == (1024, 768), f"FAIL: expected 1024x768 PPM2, got {w2}x{h2}"
mag = count_rect(p2, w2, 40, 40, 160, 120, (0xD0, 0x20, 0xD0))
cyn = count_rect(p2, w2, w2 // 2 - 60, h2 // 2 - 40, 120, 80, (0x20, 0xD0, 0xD0))
print(f"PHASE29_PPM2_RESIZE_OK ({w2}x{h2}, magenta={mag}, cyan={cyn})")
assert mag == 19200 and cyn == 9600
PYEOF

echo "[4/5] Running QEMU+OVMF Run 2 (second initial resolution: virtio-gpu-pci 640x480)..."
LOG2="$TMP/phase29_run2.log"
PPM3="$TMP/gpu3_640x480.ppm"
rm -f "$TMP/mon.in" "$TMP/mon.out" "$LOG2" "$PPM3"
mkfifo "$TMP/mon.in" "$TMP/mon.out"
: > "$LOG2"
cp "$OVMF_VARS" "$TMP/ovmf_vars2.fd"

timeout "$QEMU_TIMEOUT" "$QEMU_BIN" \
  -machine q35 -m 512 -smp 4 \
  -drive "if=pflash,format=raw,readonly=on,file=$OVMF_CODE" \
  -drive "if=pflash,format=raw,file=$TMP/ovmf_vars2.fd" \
  -drive "format=raw,file=fat:rw:$TMP/esp_run2" \
  -drive "if=none,id=d0,format=raw,file=$TMP/disk.img" \
  -device virtio-blk-pci,drive=d0 \
  -nic none \
  -device isa-debug-exit,iobase=0xf4,iosize=0x04 \
  -vga none -device virtio-gpu-pci,xres=640,yres=480 -display none \
  -monitor "pipe:$TMP/mon" \
  -serial "file:$LOG2" -no-reboot > /dev/null 2>&1 &
QPID=$!

exec 8<"$TMP/mon.out"
{
  wait_for_ready_count "$LOG2" 1 || { echo "WARN: timeout waiting for SHELL_READY #1" >&2; }
  send_cmd_line "run gpu_demo"
  wait_for_ready_count "$LOG2" 2 || true
  printf "screendump %s\n" "$PPM3"
  sleep 0.5
  send_cmd_line "exit 24"
  sleep 1
} > "$TMP/mon.in" &
WPID=$!

wait "$QPID"
RC2=$?
kill "$WPID" 2>/dev/null || true
wait "$WPID" 2>/dev/null || true
exec 8<&-

echo "=== Phase 29 Run 2 (qemu-exit: $RC2) ==="
cat "$LOG2"

if [ "$RC2" -ne 49 ]; then
  echo "FAIL (exit 40): expected qemu-exit 49, got $RC2" >&2
  exit 40
fi

check_line "$LOG2" "VIRTIO_GPU_2D_OK" 41
check_line "$LOG2" "mode=640x480 res=1" 42
check_line "$LOG2" "GPU_DEMO_DRAW_OK mode=640x480 res=1" 43

echo "[5/5] Verifying Run 2 PPM screenshot (640x480)..."
if [ ! -s "$PPM3" ]; then
  echo "FAIL (exit 44): screendump PPM3 missing or empty" >&2
  exit 44
fi

python3 - "$PPM3" <<'PYEOF' || exit 45
import sys
data = open(sys.argv[1], "rb").read()
idx = 0
toks = []
while len(toks) < 4:
    while idx < len(data) and data[idx] in b" \t\r\n":
        idx += 1
    if data[idx:idx+1] == b"#":
        while idx < len(data) and data[idx] != 10:
            idx += 1
        continue
    start = idx
    while idx < len(data) and data[idx] not in b" \t\r\n":
        idx += 1
    toks.append(data[start:idx].decode())
idx += 1
magic, w, h, maxv = toks[0], int(toks[1]), int(toks[2]), int(toks[3])
assert magic == "P6" and (w, h) == (640, 480), f"FAIL: expected 640x480 PPM3, got {w}x{h}"
pix = data[idx:]
def count_rect(x0, y0, rw, rh, rgb):
    hits = 0
    for y in range(y0, y0 + rh):
        for x in range(x0, x0 + rw):
            o = (y * w + x) * 3
            if (pix[o], pix[o+1], pix[o+2]) == rgb:
                hits += 1
    return hits
red = count_rect(40, 40, 160, 120, (0xE0, 0x20, 0x20))
grn = count_rect(w - 200, 40, 160, 120, (0x20, 0xD0, 0x40))
blu = count_rect(40, h - 160, 160, 120, (0x20, 0x60, 0xF0))
gld = count_rect(w // 2 - 60, h // 2 - 40, 120, 80, (0xF0, 0xC0, 0x10))
print(f"PHASE29_PPM3_OK ({w}x{h}, red={red}, green={grn}, blue={blu}, gold={gld})")
assert red == 19200 and grn == 19200 and blu == 19200 and gld == 9600
PYEOF

echo "PASS: SiqodOS Phase 29 VirtIO-GPU 2D + Live Resize harness succeeded!"
