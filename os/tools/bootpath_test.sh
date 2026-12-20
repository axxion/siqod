#!/usr/bin/env bash
# Boot-path harness (real-PC blockers D1, D5, D6 of the boot path): the console, the choice of the screen and the start of the other processors.
# Each scenario boots the kernel under QEMU+OVMF (WSL Ubuntu), one QEMU at a time under the shared lock, from a FAT directory copy of the ESP files.
#   flood      : the test hook `\SQDIR001\FB.TST` ('F') prints 400 numbered lines on the bare console (VGA 640x480) and stops. The kernel's serial line
#                `FB_FLOOD_DONE` carries the number of jump scrolls and a checksum of the console cells; the screendump (QMP-free, `screendump` on the monitor) is checksummed
#                here. Both must equal the numbers `klog.con_model` (the host model of the console, `siq test os/libs/klog`) computes: the console never reads video memory
#                (it keeps its cells in RAM and redraws on a jump), and the real pixels are the model's pixels.
#   smp_ok     : -smp 4: `SMP_TRAMP pa=... vector=...` (a page the firmware gave, never a fixed one) and `SMP_NCORE_ATOMIC_OK cpus=4`.
#   smp_nolow  : the test hook `\SQDIR001\SMP.TST` ('N') takes the page away: `SMP_SKIPPED reason=no_low_page`, no start-up interrupt, the shell still comes up.
#   gop_vga    : one display device (and the `FB_CACHE` line, the MTRR and PAT type of the framebuffer): its handle and the console splitter's are listed (`GOP_CAND`), one is chosen (`GOP_CHOSEN`), BGRX layout, the mode QEMU was asked for.
#   gop_two    : two display devices: both cards listed, the console splitter (Blt only with two cards) refused (`check=blt_only`), the first card chosen, shell up.
#   gop_virtio : virtio-vga (its GOP is what OVMF makes of it): listed and chosen (or refused with a reason), shell up.
#   gop_ramfb  : ramfb (a framebuffer the firmware configures through fw_cfg): listed, shell up.
# Env: SIQ (compiler), QEMU_BIN, OVMF_CODE, OVMF_VARS, SIQ_QEMU_LOCK, SIQ_QEMU_LOCK_WAIT, SIQ_QEMU_LOCK_HELD=1 (the caller holds the lock), BOOTPATH_ONLY (comma list), BOOTPATH_ESP_DIR (an existing plain ESP file tree, skips the build).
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
LOCK_WAIT="${SIQ_QEMU_LOCK_WAIT:-3600}"
QEMU_TIMEOUT="${SIQ_QEMU_TIMEOUT:-150}"
ONLY="${BOOTPATH_ONLY:-}"

# Numbers of the host model (`os/libs/klog/src/con_model.sq`, test "400 lines on 640x480"): keep in step with it.
FLOOD_LINES=400
FLOOD_JUMPS=54
FLOOD_CELLS_FNV=9838502845290129924
FLOOD_SCREEN_FNV=13480948139075826481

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

TMP="$(mktemp -d)"
cleanup() {
  rm -rf "$TMP" 2>/dev/null || true
}
trap cleanup EXIT

ESP_TREE="${BOOTPATH_ESP_DIR:-}"
if [ -z "$ESP_TREE" ]; then
  echo "[init] building the ESP file tree via os/tools/make_esp_image.sh..."
  if [ -z "${SIQ:-}" ]; then
    for c in "$REPO_ROOT/bin/siq" "$REPO_ROOT/bin/siq.exe"; do
      if [ -x "$c" ]; then SIQ="$c"; export SIQ; break; fi
    done
  fi
  export SIQ
  bash "$REPO_ROOT/os/tools/make_esp_image.sh" "$TMP/esp.img" --stage-dir "$TMP/esp_tree" >/dev/null || { echo "ERR: image build failed" >&2; exit 11; }
  ESP_TREE="$TMP/esp_tree"
fi
if [ ! -f "$ESP_TREE/EFI/BOOT/BOOTX64.EFI" ]; then
  echo "ERR: $ESP_TREE has no EFI/BOOT/BOOTX64.EFI" >&2
  exit 11
fi

# The shared QEMU lock is taken once for the whole script (the scenarios are short; waiting for it between them would let other scripts in and out all day).
if [ "${SIQ_QEMU_LOCK_HELD:-0}" != "1" ]; then
  exec 9>"$LOCK_FILE"
  flock -w "$LOCK_WAIT" 9 || { echo "ERR: flock timeout on $LOCK_FILE" >&2; exit 13; }
fi

FAILS=0
RAN=0
CUR=""
fail() {
  echo "    FAIL [$CUR]: $1"
  FAILS=$((FAILS + 1))
}
selected() {
  [ -z "$ONLY" ] && return 0
  case ",$ONLY," in *",$1,"*) return 0 ;; *) return 1 ;; esac
}
expect_in() {
  grep -aFq -- "$2" "$1" || fail "missing '$2'"
}
expect_not_in() {
  if grep -aFq -- "$2" "$1"; then fail "unexpected '$2'"; fi
}
wait_for() {
  local log="$1" pat="$2" ticks="$3" i=0
  while [ "$i" -lt "$ticks" ]; do
    if grep -aFq -- "$pat" "$log" 2>/dev/null; then return 0; fi
    sleep 0.1
    i=$((i + 1))
  done
  return 1
}

# run_case NAME HOOKFILE HOOKBYTE WAIT_PATTERN SCREENDUMP(0|1) QEMU_ARGS...
run_case() {
  local name="$1" hookfile="$2" hookbyte="$3" waitpat="$4" dump="$5"
  shift 5
  selected "$name" || return 0
  CUR="$name"
  RAN=$((RAN + 1))
  local d="$TMP/run_$name"
  mkdir -p "$d"
  cp -r "$ESP_TREE" "$d/esp"
  : > "$d/esp/SQDIR001/BOOTLOG.OFF"  # QEMU fat:rw: damages other files when the guest creates one (BOOTLOG.TXT)
  python3 "$REPO_ROOT/os/tools/bootstate_good.py" "$d/esp/EFI/Siqod/BOOTSTATE"  # the stub then never writes (a guest write damages a fat:rw: directory)
  if [ -n "$hookfile" ]; then
    printf '%s' "$hookbyte" > "$d/esp/SQDIR001/$hookfile"
  fi
  cp "$OVMF_VARS" "$d/vars.fd"
  local log="$d/serial.log" ppm="$d/screen.ppm"
  : > "$log"
  mkfifo "$d/mon.in" "$d/mon.out"
  echo ""
  echo ">>> [$name] hook=${hookfile:-none}:${hookbyte:-} qemu: $*"
  (
    timeout "$QEMU_TIMEOUT" "$QEMU_BIN" -machine q35 -cpu qemu64,+smep,+smap -m 1024 -boot menu=off \
      -drive "if=pflash,format=raw,readonly=on,file=$OVMF_CODE" \
      -drive "if=pflash,format=raw,file=$d/vars.fd" \
      -drive "format=raw,file=fat:rw:$d/esp" \
      -nic none -display none -no-reboot \
      -device isa-debug-exit,iobase=0xf4,iosize=0x04 \
      -serial "file:$log" -monitor "pipe:$d/mon" "$@" >/dev/null 2>&1 &
    qpid=$!
    exec 8<"$d/mon.out"
    {
      if wait_for "$log" "$waitpat" 1500; then
        sleep 0.5
        if [ "$dump" = "1" ]; then
          printf "screendump %s\n" "$ppm"
          sleep 1
        fi
      else
        echo "WARN: '$waitpat' not seen" >&2
      fi
      printf "quit\n"
      sleep 1
    } > "$d/mon.in" &
    wpid=$!
    wait "$qpid"
    kill "$wpid" 2>/dev/null || true
    wait "$wpid" 2>/dev/null || true
    exec 8<&-
  )
  grep -a -E "GOP_|SMP_|FB_FLOOD|FB_CACHE|SHELL_READY|\[1 INFO\]" "$log" | cut -c1-200 | sed 's/^/    | /'
  expect_in "$log" "$waitpat"
}

ppm_fnv() {
  python3 - "$1" <<'PYEOF'
import sys
raw = open(sys.argv[1], "rb").read()
toks, i = [], 0
while len(toks) < 4:
    while raw[i] in b" \t\r\n":
        i += 1
    if raw[i:i+1] == b"#":
        while raw[i] != 10:
            i += 1
        continue
    s = i
    while raw[i] not in b" \t\r\n":
        i += 1
    toks.append(raw[s:i])
i += 1
w, h = int(toks[1]), int(toks[2])
px = raw[i:i + w * h * 3]
hv = 0xcbf29ce484222325
for k in range(0, len(px), 3):
    v = (px[k] << 16) | (px[k + 1] << 8) | px[k + 2]
    hv = ((hv ^ v) * 0x100000001b3) & 0xFFFFFFFFFFFFFFFF
print(f"{w}x{h} {hv}")
PYEOF
}

# ---------------------------------------------------------------- D1: the console scrolls without reading the screen
if selected flood; then
  run_case flood FB.TST F "FB_FLOOD_DONE" 1 -smp 1 -device "VGA,edid=on,xres=640,yres=480,vgamem_mb=32"
  log="$TMP/run_flood/serial.log"
  expect_in "$log" "FB_FLOOD_DONE lines=$FLOOD_LINES jumps=$FLOOD_JUMPS cells_fnv=$FLOOD_CELLS_FNV"
  if [ -s "$TMP/run_flood/screen.ppm" ]; then
    got="$(ppm_fnv "$TMP/run_flood/screen.ppm")"
    echo "    | screen $got"
    [ "$got" = "640x480 $FLOOD_SCREEN_FNV" ] || fail "screendump is not the model's screen: $got, wanted 640x480 $FLOOD_SCREEN_FNV"
  else
    fail "no screendump"
  fi
fi

# ---------------------------------------------------------------- D6: the page the other processors start from
if selected smp_ok; then
  run_case smp_ok "" "" "SHELL_READY" 0 -smp 4 -device "VGA,edid=on,xres=800,yres=600,vgamem_mb=32"
  log="$TMP/run_smp_ok/serial.log"
  expect_in "$log" "SMP_TRAMP pa=0x"
  expect_in "$log" "SMP_NCORE_ATOMIC_OK cpus=4"
  expect_not_in "$log" "SMP_SKIPPED reason="
  expect_not_in "$log" "SMP_PARTIAL"
fi
if selected smp_nolow; then
  run_case smp_nolow SMP.TST N "SHELL_READY" 0 -smp 4 -device "VGA,edid=on,xres=800,yres=600,vgamem_mb=32"
  log="$TMP/run_smp_nolow/serial.log"
  expect_in "$log" "SMP_SKIPPED reason=no_low_page"
  expect_not_in "$log" "SMP_TRAMP"
  expect_not_in "$log" "SMP_NCORE_ATOMIC_OK"
  expect_not_in "$log" "SMP_PARTIAL"
fi

# ---------------------------------------------------------------- D5: which screen
if selected gop_vga; then
  run_case gop_vga "" "" "SHELL_READY" 0 -smp 1 -device "VGA,edid=on,xres=1024,yres=768,vgamem_mb=32"
  log="$TMP/run_gop_vga/serial.log"
  # the firmware lists the card's handle and the console splitter's (one child: the same framebuffer); the splitter is the console-out handle and wins
  expect_in "$log" "GOP_CAND idx=0 "
  expect_in "$log" "GOP_CHOSEN idx="
  expect_in "$log" " 1024x768 "
  expect_in "$log" "fmt=BGRX"
  expect_in "$log" "layout=1 "
  expect_not_in "$log" "GOP_NONE"
  # the read-only look at the caching of video memory (QEMU has MTRRs and a PAT but no cache model: the line only has to be there and decoded)
  expect_in "$log" "FB_CACHE base=0x"
  expect_in "$log" " effective="
fi
if selected gop_two; then
  run_case gop_two "" "" "SHELL_READY" 0 -smp 1 -vga none -device "VGA,edid=on,xres=1024,yres=768,vgamem_mb=32" -device "bochs-display,edid=off"
  log="$TMP/run_gop_two/serial.log"
  expect_in "$log" "GOP_CAND idx=0 "
  expect_in "$log" "GOP_CAND idx=1 "
  # with two cards the console splitter has no linear framebuffer of its own (Blt only): refused, and a real card is chosen
  expect_in "$log" "check=blt_only"
  expect_in "$log" "GOP_CHOSEN idx=0/3 "
  expect_not_in "$log" "GOP_NONE"
fi
if selected gop_virtio; then
  run_case gop_virtio "" "" "SHELL_READY" 0 -smp 1 -vga none -device "virtio-vga"
  log="$TMP/run_gop_virtio/serial.log"
  expect_in "$log" "GOP_CAND idx=0 "
fi
if selected gop_ramfb; then
  run_case gop_ramfb "" "" "SHELL_READY" 0 -smp 1 -vga none -device "ramfb"
  log="$TMP/run_gop_ramfb/serial.log"
  expect_in "$log" "GOP_CAND idx=0 "
fi

echo ""
if [ "$RAN" -eq 0 ]; then
  echo "ERR: no scenario selected" >&2
  exit 2
fi
if [ "$FAILS" -ne 0 ]; then
  echo "BOOTPATH_TEST_FAIL ($FAILS failures in $RAN scenarios)"
  exit 1
fi
echo "BOOTPATH_TEST_OK ($RAN scenarios)"
