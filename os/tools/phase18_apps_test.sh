#!/usr/bin/env bash
# Phase 18 harness for SiqodOS: tests the three copied std.ui apps (files, settings_os, taskbar_view)
# one by one under the Phase 15 display server (`os/user/ui_desk.sq`, disk name `desktop_srv`)
# in WSL Ubuntu + QEMU/OVMF, following the exact pattern of `os/tools/phase15_test.sh`.
#
# Usage:
#   bash os/tools/phase18_apps_test.sh [files settings_os taskbar_view]
#
# For any app that passes, saves its QEMU screendump as PNG (or PPM if python3 is unavailable)
# under ${SIQ_OUT_DIR:-/mnt/e/siqod-tmp/ag3-out}/<app>.png.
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
LOCK_WAIT="${SIQ_QEMU_LOCK_WAIT:-1800}"
QEMU_TIMEOUT="${SIQ_QEMU_TIMEOUT:-180}"
OUT_DIR="${SIQ_OUT_DIR:-/mnt/e/siqod-tmp/ag3-out}"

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

if [ -d /mnt/e/siqod-tmp ]; then
  TMP="$(mktemp -d /mnt/e/siqod-tmp/phase18-XXXXXX)"
else
  TMP="$(mktemp -d)"
fi
MON_TMP="$(mktemp -d)"
cleanup() {
  rm -rf "$TMP" "$MON_TMP" 2>/dev/null || true
}
trap cleanup EXIT

mkdir -p "$OUT_DIR"

if [ "$#" -gt 0 ]; then
  APPS=("$@")
else
  APPS=(files settings_os taskbar_view)
fi

echo "[1/3] Building shared Ring 3 binaries, display server (desktop_srv), and kernel EFI..."
BASE=0x8000400000
"$SIQ_BIN" build "$(to_compiler_path "$REPO_ROOT/os/user/init_sup")" --target x86_64-none --base $BASE \
  -o "$(to_compiler_path "$TMP/init.elf")" || exit 11
for prog in shell sec_bad hello_user sec_nocap sec_ro win_client; do
  "$SIQ_BIN" build "$(to_compiler_path "$REPO_ROOT/os/user/${prog}.sq")" --target x86_64-none --base $BASE \
    -o "$(to_compiler_path "$TMP/${prog}.elf")" || exit 11
done
"$SIQ_BIN" build "$(to_compiler_path "$REPO_ROOT/os/user/ui_desk.sq")" --target x86_64-none --base $BASE \
  -o "$(to_compiler_path "$TMP/desktop_srv.elf")" || exit 11
"$SIQ_BIN" build "$(to_compiler_path "$REPO_ROOT/os/kernel")" --target uefi-x86_64 \
  -o "$(to_compiler_path "$TMP/KERNELX64.EFI")" || exit 11

wait_for_ready_or_pattern() {
  local log="$1"
  local pat="$2"
  local secs="$3"
  local i=0
  while [ "$i" -lt $((secs * 10)) ]; do
    if grep -Fq "$pat" "$log" 2>/dev/null; then
      return 0
    fi
    local c
    c=$(grep -c "SHELL_READY" "$log" 2>/dev/null || true)
    if [ "$c" -ge 2 ]; then
      return 2
    fi
    sleep 0.1
    i=$((i + 1))
  done
  return 1
}

wait_for_ready_count() {
  local log="$1"
  local want="$2"
  local max_ticks="${3:-600}"
  local i=0
  while [ "$i" -lt "$max_ticks" ]; do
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

ppm_to_png() {
  local ppm="$1"
  local png="$2"
  if command -v python3 >/dev/null 2>&1; then
    python3 - "$ppm" "$png" <<'PYEOF'
import struct, sys, zlib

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
assert toks[0] == "P6"
w, h = int(toks[1]), int(toks[2])
pix = data[idx:]
raw = bytearray()
stride = w * 3
for y in range(h):
    raw.append(0)
    raw.extend(pix[y * stride:(y + 1) * stride])

def chunk(tag, payload):
    return struct.pack(">I", len(payload)) + tag + payload + struct.pack(">I", zlib.crc32(tag + payload) & 0xFFFFFFFF)

png = b"\x89PNG\r\n\x1a\n"
png += chunk(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 2, 0, 0, 0))
png += chunk(b"IDAT", zlib.compress(bytes(raw), 6))
png += chunk(b"IEND", b"")
open(sys.argv[2], "wb").write(png)
PYEOF
  else
    cp "$ppm" "${png%.png}.ppm"
  fi
}

verify_ppm() {
  local app="$1"
  local ppm="$2"
  python3 - "$app" "$ppm" <<'PYEOF'
import sys

app, path = sys.argv[1], sys.argv[2]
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
assert magic == "P6" and w >= 640 and h >= 480, f"bad PPM {magic} {w}x{h}"
pix = data[idx:]

def px(x, y):
    o = (y * w + x) * 3
    return (pix[o], pix[o+1], pix[o+2])

OX, OY = 24, 64
assert px(24, 10) == (0x7C, 0xC4, 0xFF), f"open badge {px(24,10)}"
assert px(56, 10) == (0x38, 0xD9, 0x6C), f"focused badge {px(56,10)}"
for x in range(0, 700, 7):
    assert px(x, 2) == (0x10, 0x20, 0x40), f"trusted bar touched at x={x}: {px(x,2)}"
assert px(30, 45) == (0x20, 0x30, 0x40), f"inert band {px(30,45)}"

# Client viewport (256x176 at OX, OY): must contain non-black rendered UI pixels
uniq = set()
for y in range(0, 176, 4):
    for x in range(0, 256, 4):
        uniq.add(px(OX + x, OY + y))
assert len(uniq) >= 3, f"expected rendered UI with >=3 colours, got {len(uniq)}"

# For settings_os after toggling Theme -> Dark, page background (OX+4, OY+4) should be dark (< 60)
if app == "settings_os":
    bg = px(OX + 4, OY + 4)
    assert bg[0] < 60 and bg[1] < 60 and bg[2] < 60, f"expected dark theme bg, got {bg}"
else:
    bg = px(OX + 4, OY + 4)
    assert bg == (245, 246, 248), f"expected light page colour (245,246,248), got {bg}"

red = 0
for y in range(60, 188):
    for x in range(360, 488):
        if px(x, y) == (0xE0, 0x30, 0x30):
            red += 1
assert red == 128 * 128, f"expected {128*128} red pixels, got {red}"
print(f"PHASE18_PPM_OK app={app} ({w}x{h}, colors={len(uniq)}, bg={bg}, red_px={red})")
PYEOF
}

exec 9>"$LOCK_FILE"
flock -w "$LOCK_WAIT" 9 || { echo "ERR: flock timeout on $LOCK_FILE" >&2; exit 13; }

echo "[2/3] Running per-app QEMU+OVMF tests under display server..."
PASSED=()
FAILED=()

for app in "${APPS[@]}"; do
  echo ""
  echo "============================================================"
  echo "=== App: $app ==="
  echo "============================================================"
  APP_DIR="$REPO_ROOT/os/user/apps/$app"
  if [ ! -d "$APP_DIR" ]; then
    echo "FAIL [$app]: directory $APP_DIR not found"
    FAILED+=("$app (missing dir)")
    continue
  fi

  case "$app" in
    files)        PREFIX="APP_FILES" ;;
    settings_os)  PREFIX="APP_SETTINGS" ;;
    taskbar_view) PREFIX="APP_TASKBAR" ;;
    *)            PREFIX="APP_$(printf '%s' "$app" | tr '[:lower:]' '[:upper:]')" ;;
  esac

  ELF="$TMP/${app}.elf"
  if ! "$SIQ_BIN" build "$(to_compiler_path "$APP_DIR")" --target x86_64-none --base $BASE \
      -o "$(to_compiler_path "$ELF")"; then
    echo "FAIL [$app]: build failed"
    FAILED+=("$app (build error)")
    continue
  fi
  ELF_SZ="$(stat -c%s "$ELF")"
  echo "Built $app ELF: $ELF_SZ bytes"

  DISK="$TMP/disk_${app}.img"
  ESP="$TMP/esp_${app}"
  VARS="$TMP/ovmf_vars_${app}.fd"
  LOG="$TMP/${app}.log"
  PPM="$TMP/${app}.ppm"
  rm -rf "$ESP" "$DISK" "$VARS" "$LOG" "$PPM" "$MON_TMP/mon.in" "$MON_TMP/mon.out"

  if ! bash "$REPO_ROOT/os/tools/mkdisk.sh" "$DISK" \
      "init=$TMP/init.elf" "shell=$TMP/shell.elf" \
      "sec_bad=$TMP/sec_bad.elf" "hello=$TMP/hello_user.elf" \
      "sec_nocap=$TMP/sec_nocap.elf" "sec_ro=$TMP/sec_ro.elf" \
      "win_client=$TMP/win_client.elf" \
      "desktop_srv=$TMP/desktop_srv.elf" "desktop_cli=$ELF"; then
    echo "FAIL [$app]: mkdisk.sh failed"
    FAILED+=("$app (mkdisk error)")
    continue
  fi

  mkdir -p "$ESP/EFI/BOOT" "$ESP/SQDIR001"
  : > "$ESP/SQDIR001/BOOTLOG.OFF"  # QEMU fat:rw: damages other files when the guest creates one (BOOTLOG.TXT)
  cp "$TMP/KERNELX64.EFI" "$ESP/EFI/BOOT/BOOTX64.EFI"
  for name in init shell sec_bad hello_user sec_nocap sec_ro win_client desktop_srv; do
    dst_name="$name"
    [ "$name" = "hello_user" ] && dst_name="hello"
    cp "$TMP/${name}.elf" "$ESP/SQDIR001/${dst_name}.elf"
  done
  cp "$ELF" "$ESP/SQDIR001/desktop_cli.elf"
  cp "$OVMF_VARS" "$VARS"

  mkfifo "$MON_TMP/mon.in" "$MON_TMP/mon.out"
  : > "$LOG"

  timeout "$QEMU_TIMEOUT" "$QEMU_BIN" \
    -machine q35 -m 512 -smp 4 \
    -drive "if=pflash,format=raw,readonly=on,file=$OVMF_CODE" \
    -drive "if=pflash,format=raw,file=$VARS" \
    -drive "format=raw,file=fat:rw:$ESP" \
    -drive "if=none,id=d0,format=raw,file=$DISK" \
    -device virtio-blk-pci,drive=d0 \
    -nic none \
    -device isa-debug-exit,iobase=0xf4,iosize=0x04 \
    -vga std -display none \
    -monitor "pipe:$MON_TMP/mon" \
    -serial "file:$LOG" -no-reboot > /dev/null 2>&1 &
  QPID=$!

  exec 8<"$MON_TMP/mon.out"
  {
    wait_for_ready_count "$LOG" 1 600 || { echo "WARN [$app]: timeout waiting for SHELL_READY #1" >&2; }
    send_cmd_line "run desktop_srv"
    wait_for_ready_or_pattern "$LOG" "${PREFIX}_READY" 45
    WRC=$?
    if [ "$WRC" -eq 0 ]; then
      sleep 1
      case "$app" in
        files)
          # Focus first item ("notes") and activate it, then close
          printf "sendkey tab\n"; sleep 1.2
          printf "sendkey ret\n"; sleep 1.2
          printf "sendkey esc\n"
          ;;
        settings_os)
          # Focus first toggle ("Theme: Light") and toggle to Dark, then close
          printf "sendkey tab\n"; sleep 1.2
          printf "sendkey spc\n"; sleep 1.2
          printf "sendkey esc\n"
          ;;
        taskbar_view)
          # Move focus to second item ("Editor #2") and activate it, then close
          printf "sendkey tab\n"; sleep 1.0
          printf "sendkey tab\n"; sleep 1.0
          printf "sendkey ret\n"; sleep 1.2
          printf "sendkey esc\n"
          ;;
      esac
      wait_for_ready_count "$LOG" 2 300 || true
    fi
    sleep 0.5
    printf "screendump %s\n" "$PPM"
    sleep 0.6
    send_cmd_line "exit 24"
    sleep 1
  } > "$MON_TMP/mon.in" &
  WPID=$!

  wait "$QPID"
  RC=$?
  kill "$WPID" 2>/dev/null || true
  wait "$WPID" 2>/dev/null || true
  exec 8<&-

  echo "--- Serial log for $app (qemu-exit=$RC, elf=$ELF_SZ B) ---"
  cat "$LOG"
  echo "--- End serial log for $app ---"

  APP_OK=1
  REASON=""
  if [ "$RC" -ne 49 ]; then
    APP_OK=0
    REASON="qemu-exit=$RC (expected 49)"
  fi
  for pat in \
    "${PREFIX}_NOCAP_OK" \
    "${PREFIX}_BG_EACCES_OK" \
    "UI_DESK_FOCUS_NOTEPAD" \
    "${PREFIX}_READY" \
    "changed=true" \
    "UI_DESK_RO_ENFORCED_OK" \
    "UI_BAND_INERT_OK" \
    "UI_DESK_OK windows=2" \
    "PHASE6_BOOT1_PASS"; do
    if [ "$APP_OK" -eq 1 ] && ! grep -Fq "$pat" "$LOG"; then
      APP_OK=0
      REASON="missing serial marker '$pat'"
    fi
  done

  if [ "$APP_OK" -eq 1 ]; then
    if [ ! -s "$PPM" ]; then
      APP_OK=0
      REASON="screendump PPM missing or empty"
    elif ! verify_ppm "$app" "$PPM"; then
      APP_OK=0
      REASON="PPM pixel verification failed"
    fi
  fi

  if [ "$APP_OK" -eq 1 ]; then
    ppm_to_png "$PPM" "$OUT_DIR/${app}.png"
    echo "PASS [$app]: screenshot saved to $OUT_DIR/${app}.png"
    PASSED+=("$app")
  else
    echo "FAIL [$app]: $REASON"
    FAILED+=("$app ($REASON)")
  fi
done

echo ""
echo "[3/3] Phase 18 Summary:"
echo "  PASSED (${#PASSED[@]}): ${PASSED[*]:-none}"
echo "  FAILED (${#FAILED[@]}): ${FAILED[*]:-none}"
if [ "${#FAILED[@]}" -gt 0 ]; then
  exit 1
fi
echo "PASS: All Phase 18 apps succeeded!"
