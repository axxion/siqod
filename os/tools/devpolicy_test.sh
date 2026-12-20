#!/usr/bin/env bash
# Device-policy acceptance under QEMU + OVMF (WSL Ubuntu), matrix style (hash of every attached disk before and after, serial markers):
#   D3  NOSTOR.ON      the kernel touches no NVMe, AHCI or virtio-blk controller: the disks stay byte-identical AND QEMU's own trace shows no
#                      access to those controllers after the kernel banner. The control run without the marker must show such accesses, otherwise
#                      the zero proves nothing.
#   D4  keyboard path  every xHCI controller is tried (keyboard on the SECOND one); XHCI.OFF forces the path off (also for the QEMU model); the
#                      automatic decision (no PS/2 controller) enables xHCI without XHCI.ON (the QEMU model is made to behave like silicon with the
#                      test hook `XHCI.TST`); a machine with PS/2 keeps its behaviour.
#   D7  AMD IOMMU      an IVRS table is parsed and reported (`IVRS_PRESENT`), nothing is refused.
# The flag files are placed into a copy of the staged ESP tree, which QEMU serves as a FAT drive (the shipped image never contains them).
#
# Usage: bash os/tools/devpolicy_test.sh [--stage-dir DIR] [--only ID1,ID2,...] [--work-dir DIR]
#   ids: S1 S2 S3 (storage), K1 K2 K3 K4 K5 K6 K7 (keyboard), A1 (IVRS)
set -u

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"
STAGE_DIR=""
ONLY_IDS=""
WORK_DIR=""
ORIG_ARGS=("$@")
while [ "$#" -gt 0 ]; do
  case "$1" in
    --stage-dir) STAGE_DIR="$2"; shift 2 ;;
    --only) ONLY_IDS="$2"; shift 2 ;;
    --work-dir) WORK_DIR="$2"; shift 2 ;;
    -h|--help) sed -n '1,17p' "$0"; exit 0 ;;
    *) echo "ERR: unknown argument: $1" >&2; exit 2 ;;
  esac
done

# One lock for the whole script (like the phase scripts): every scenario boots QEMU, and the lock is shared with the other agents
LOCK_FILE="${SIQ_QEMU_LOCK:-/root/linux-slot.lock}"
LOCK_WAIT="${SIQ_QEMU_LOCK_WAIT:-1800}"
if [ "${SIQ_DP_LOCKED:-0}" != "1" ] && [ -d /root/.siq ]; then
  SIQ_DP_LOCKED=1 exec flock -w "$LOCK_WAIT" "$LOCK_FILE" bash "$0" "${ORIG_ARGS[@]}"
fi
if [ ! -d /root/.siq ]; then
  echo "ERR: /root/.siq directory missing" >&2
  exit 10
fi
QEMU_BIN="${QEMU_BIN:-/usr/bin/qemu-system-x86_64}"
OVMF_CODE="${OVMF_CODE:-/usr/share/OVMF/OVMF_CODE_4M.fd}"
OVMF_VARS="${OVMF_VARS:-/usr/share/OVMF/OVMF_VARS_4M.fd}"
QEMU_TIMEOUT="${SIQ_QEMU_TIMEOUT:-240}"
for req in "$QEMU_BIN" "$OVMF_CODE" "$OVMF_VARS"; do
  [ -e "$req" ] || { echo "ERR: missing prerequisite $req" >&2; exit 10; }
done

if [ -n "$WORK_DIR" ]; then
  mkdir -p "$WORK_DIR"; TMP="$WORK_DIR"; KEEP=1
  case "$TMP" in /mnt/*) echo "ERR: --work-dir must be on a native Linux filesystem (monitor FIFOs), not $TMP" >&2; exit 2 ;; esac
else
  TMP="$(mktemp -d /tmp/siq_devpolicy_XXXXXX)"; KEEP=0
fi
cleanup() { if [ "$KEEP" -eq 0 ]; then rm -rf "$TMP" 2>/dev/null || true; fi; }
trap cleanup EXIT

if [ -z "$STAGE_DIR" ]; then
  echo "[init] building the staged ESP tree..."
  bash "$REPO_ROOT/os/tools/make_esp_image.sh" "$TMP/esp.img" --stage-dir "$TMP/stage" >/dev/null || exit 11
  STAGE_DIR="$TMP/stage"
fi
[ -f "$STAGE_DIR/EFI/BOOT/BOOTX64.EFI" ] || { echo "ERR: $STAGE_DIR has no EFI/BOOT/BOOTX64.EFI" >&2; exit 2; }

FOREIGN_REF="$TMP/foreign_ref.img"
bash "$REPO_ROOT/os/tools/mkgpt.sh" "$FOREIGN_REF" 4 foreign >/dev/null || exit 11
FOREIGN_SHA="$(sha256sum "$FOREIGN_REF" | awk '{print $1}')"
echo "[init] foreign GPT disk SHA-256: $FOREIGN_SHA"

selected() { [ -z "$ONLY_IDS" ] && return 0; case ",$ONLY_IDS," in *",$1,"*) return 0 ;; esac; return 1; }

wait_pattern() { # log pattern ticks(0.1s)
  local i=0
  while [ "$i" -lt "$3" ]; do
    grep -Fq -- "$2" "$1" 2>/dev/null && return 0
    sleep 0.1; i=$((i + 1))
  done
  return 1
}
wait_count() { # log pattern want ticks
  local i=0 c
  while [ "$i" -lt "$4" ]; do
    c=$(grep -c -- "$2" "$1" 2>/dev/null || true)
    [ "${c:-0}" -ge "$3" ] && return 0
    sleep 0.1; i=$((i + 1))
  done
  return 1
}
send_cmd_line() {
  local line="$1" len=${#1} idx=0 ch key
  while [ "$idx" -lt "$len" ]; do
    ch="${line:$idx:1}"
    case "$ch" in
      " ") key="spc" ;; ".") key="dot" ;; "-") key="minus" ;; "_") key="shift-minus" ;; *) key="$ch" ;;
    esac
    printf "sendkey %s\n" "$key"; sleep 0.05
    idx=$((idx + 1))
  done
  printf "sendkey ret\n"; sleep 0.15
}

FAILS=0
RAN=0
CUR=""
fail() { echo "FAIL [$CUR]: $*" >&2; FAILS=$((FAILS + 1)); }
expect_in() { grep -Fq -- "$2" "$1" || fail "missing '$2'"; }
expect_not_in() { ! grep -Fq -- "$2" "$1" || fail "unexpected '$2'"; }
expect_re() { grep -Eq -- "$2" "$1" || fail "missing /$2/"; }

# run_sc ID MACHINE FLAGS INPUT DISKS TRACE USB ACTION
#   FLAGS : space separated marker files (NOSTOR.ON XHCI.ON XHCI.OFF XHCI.TST) or "-"
#   INPUT : shell (type echo + exit, rc 49) | nokbd (no input device: wait for SHELL_READY, then quit) | shutdown (type shutdown, QEMU powers off)
#   DISKS : "-" or a list of nvme ahci virtio (foreign GPT disks)
#   TRACE : 1 = record QEMU's controller traces (see check_trace)
#   USB   : "-" | "kbd2" (two xHCI controllers, keyboard on the second) | "kbd" | "kbd+ps2off" (one xHCI with a keyboard)
#   EXTRA : more QEMU arguments (one string)
run_sc() {
  local id="$1" machine="$2" flags="$3" input="$4" disks="$5" trace="$6" usb="$7" extra="${8:-}"
  selected "$id" || return 0
  CUR="$id"
  RAN=$((RAN + 1))
  local d="$TMP/run_$id"
  rm -rf "$d"; mkdir -p "$d"
  cp -r "$STAGE_DIR" "$d/esp"
  local f
  for f in $flags; do
    [ "$f" = "-" ] || : > "$d/esp/SQDIR001/$f"
  done
: > "$d/esp/SQDIR001/BOOTLOG.OFF"  # QEMU fat:rw: damages other files when the guest creates one (BOOTLOG.TXT)
python3 "$REPO_ROOT/os/tools/bootstate_good.py" "$d/esp/EFI/Siqod/BOOTSTATE"  # the stub then never writes (a guest write damages a fat:rw: directory)
  cp "$OVMF_VARS" "$d/vars.fd"
  local log="$d/serial.log"
  : > "$log"
  local args=(-machine "$machine" -cpu "qemu64,+smep,+smap" -smp 2 -m 1024 -boot menu=off
    -device "VGA,edid=on,xres=1024,yres=768,vgamem_mb=32" -display none -no-reboot
    -drive "if=pflash,format=raw,readonly=on,file=$OVMF_CODE"
    -drive "if=pflash,format=raw,file=$d/vars.fd"
    -drive "format=raw,file=fat:rw:$d/esp"
    -nic none -device "isa-debug-exit,iobase=0xf4,iosize=0x04"
    -serial "file:$log")
  local base_machine="${machine%%,*}"
  local checked=()
  local dk
  for dk in $disks; do
    [ "$dk" = "-" ] && continue
    cp "$FOREIGN_REF" "$d/$dk.img"
    checked+=("$d/$dk.img")
    case "$dk" in
      nvme) args+=(-drive "file=$d/nvme.img,format=raw,if=none,id=nv0" -device "nvme,serial=dpnv0,drive=nv0") ;;
      ahci)
        if [ "$base_machine" = "pc" ]; then
          args+=(-drive "file=$d/ahci.img,format=raw,if=none,id=ah0" -device "ich9-ahci,id=ahci0" -device "ide-hd,drive=ah0,bus=ahci0.0")
        else
          args+=(-drive "file=$d/ahci.img,format=raw,if=none,id=ah0" -device "ide-hd,drive=ah0,bus=ide.1")
        fi ;;
      virtio) args+=(-drive "if=none,id=d0,format=raw,file=$d/virtio.img" -device "virtio-blk-pci,drive=d0,disable-modern=on") ;;
    esac
  done
  case "$usb" in
    -) ;;
    kbd) args+=(-device "qemu-xhci,id=xhci0" -device "usb-kbd,bus=xhci0.0") ;;
    kbd2) args+=(-device "qemu-xhci,id=x1" -device "usb-mouse,bus=x1.0" -device "qemu-xhci,id=x2" -device "usb-kbd,bus=x2.0") ;;
  esac
  if [ "$trace" = "1" ]; then
    args+=(-d "trace:pci_nvme_mmio_*,trace:ahci_mem_*,trace:ahci_port_*,trace:pci_cfg_write,trace:virtio_set_status,trace:virtio_queue_notify,trace:serial_write" -D "$d/trace.log")
  fi
  if [ -n "$extra" ]; then
    local ex
    read -r -a ex <<< "$extra"
    args+=("${ex[@]}")
  fi
  echo ""
  echo ">>> [$id] machine=$machine flags='$flags' input=$input disks='$disks' usb=$usb trace=$trace"

  local rc=0 t0
  t0="$(date +%s)"
  (
    mkfifo "$d/mon.in" "$d/mon.out"
    timeout "$QEMU_TIMEOUT" "$QEMU_BIN" "${args[@]}" -monitor "pipe:$d/mon" >/dev/null 2>&1 &
    qpid=$!
    exec 8<"$d/mon.out"
    {
      wait_pattern "$log" "SHELL_READY" 1800 || true
      sleep 0.4
      case "$input" in
        shell)
          send_cmd_line "echo dp_ok"
          wait_count "$log" "SHELL_READY" 2 300 || true
          sleep 0.2
          send_cmd_line "exit 24"
          sleep 0.5 ;;
        shutdown)
          send_cmd_line "echo dp_ok"
          wait_count "$log" "SHELL_READY" 2 300 || true
          sleep 0.2
          send_cmd_line "shutdown"
          sleep 3 ;;
        nokbd)
          sleep 0.5
          printf "quit\n"
          sleep 0.5 ;;
      esac
      sleep 1
    } > "$d/mon.in" &
    wpid=$!
    wait "$qpid"
    qrc=$?
    kill "$wpid" 2>/dev/null || true
    wait "$wpid" 2>/dev/null || true
    exec 8<&-
    exit "$qrc"
  )
  rc=$?
  echo "    (qemu rc=$rc, $(( $(date +%s) - t0 ))s)"

  local want_rc=49
  case "$input" in
    nokbd) want_rc=0 ;;
    shutdown) want_rc=0 ;;
  esac
  [ "$input" = "nokbd" ] && [ "$rc" -eq 161 ] && want_rc=161
  [ "$rc" -eq "$want_rc" ] || fail "qemu rc=$rc (want $want_rc)"
  expect_in "$log" "[1 INFO] SiqodOS Phase 13 kernel up"
  expect_in "$log" "SHELL_READY"
  if [ "$input" = "shell" ] || [ "$input" = "shutdown" ]; then
    expect_in "$log" "dp_ok"
  fi
  local c
  for c in "${checked[@]:-}"; do
    [ -n "$c" ] || continue
    [ "$(sha256sum "$c" | awk '{print $1}')" = "$FOREIGN_SHA" ] || fail "disk $(basename "$c") changed"
  done
  grep -E "KBD_POLICY|XHCI_CTRL|XHCI_READY_OK|XHCI_RO_PROBE|STORAGE_SKIPPED|NVME_|AHCI_|IVRS_|KBD_|POWER_XHCI|I8042" "$log" | sed 's/^/    | /'
  CASE_LOG="$log"; CASE_DIR="$d"
}

# check_trace DIR WANT(none|some): QEMU's own record of the storage controllers after the kernel banner.
check_trace() {
  local d="$1" want="$2"
  python3 - "$d/serial.log" "$d/trace.log" "$want" <<'PY' || fail "trace check ($want)"
import re, sys
log_path, trace_path, want = sys.argv[1:4]
banner = b"[1 INFO] SiqodOS Phase 13 kernel up"
ser = re.compile(r"serial_write.*?addr\s+(?:0x)?([0-9a-f]+)\s+val\s+(?:0x)?([0-9a-f]+)")
buf = bytearray()
started = False
pre = {"nvme": 0, "ahci": 0, "virtio": 0}
post = {"nvme": 0, "ahci": 0, "virtio": 0}
cfg_post = {}
# After the guest wrote the S5 sleep type, QEMU itself resets every device while it shuts down (a virtio_set_status with value 0): that is the
# emulator, not the kernel, so events after the kernel's own POWEROFF_S5_OK line are counted apart.
powered_off = False
emu_shutdown = 0
n = 0
with open(trace_path, "r", errors="replace") as f:
    for line in f:
        n += 1
        if "serial_write" in line:
            m = ser.search(line)
            if m and int(m.group(1), 16) == 0:
                buf.append(int(m.group(2), 16) & 0xFF)
                if not started and banner in buf[-80:]:
                    started = True
                if started and not powered_off and b"POWEROFF_S5_OK" in buf[-80:]:
                    powered_off = True
            continue
        kind = None
        if "pci_nvme_mmio_" in line:
            kind = "nvme"
        elif "ahci_mem_" in line or "ahci_port_" in line:
            kind = "ahci"
        elif "virtio_set_status" in line or "virtio_queue_notify" in line:
            kind = "virtio"
        elif "pci_cfg_write" in line:
            m = re.search(r"pci_cfg_write\s+(\S+)", line)
            name = m.group(1) if m else "?"
            if started:
                cfg_post[name] = cfg_post.get(name, 0) + 1
            continue
        if kind:
            if started and powered_off:
                emu_shutdown += 1
            else:
                (post if started else pre)[kind] += 1
print(f"trace lines={n} kernel_started={started} pre={pre} post={post} cfg_writes_after_kernel={cfg_post} emulator_events_after_poweroff={emu_shutdown}")
if not started:
    print("FAIL: the kernel banner was not seen in the trace", file=sys.stderr); sys.exit(1)
storage_cfg = sum(v for k, v in cfg_post.items() if any(s in k for s in ("nvme", "ahci", "ide", "virtio-blk")))
if want == "none":
    if sum(post.values()) != 0 or storage_cfg != 0:
        print("FAIL: storage controller accessed after the kernel banner", file=sys.stderr); sys.exit(1)
    print("NOSTOR_TRACE_CLEAN")
else:
    miss = [k for k in ("nvme", "ahci") if post[k] == 0]
    if miss or storage_cfg == 0:
        print(f"FAIL: control run shows no access ({miss}, cfg={storage_cfg}): the trace cannot prove anything", file=sys.stderr); sys.exit(1)
    print("CONTROL_TRACE_SHOWS_ACCESS")
PY
}

# ---- D3: storage skip -------------------------------------------------------------------------------------------------------------
if selected S1; then
  run_sc S1 q35 "NOSTOR.ON" shell "nvme ahci virtio" 1 -
  expect_in "$CASE_LOG" "STORAGE_SKIPPED reason=NOSTOR.ON"
  expect_not_in "$CASE_LOG" "NVME_RO_PROBE_OK"
  expect_not_in "$CASE_LOG" "AHCI_RO_PROBE_OK"
  expect_not_in "$CASE_LOG" "NVME_CASFS"
  expect_not_in "$CASE_LOG" "AHCI_CASFS"
  expect_in "$CASE_LOG" "ESP_ELF_LOAD_OK"
  check_trace "$CASE_DIR" none
fi
# S3: the same marker through a shutdown: the power-off path must not touch storage either (`POWER_FLUSH virtio=none`)
if selected S3; then
  run_sc S3 q35 "NOSTOR.ON" shutdown "nvme ahci virtio" 1 -
  expect_in "$CASE_LOG" "STORAGE_SKIPPED reason=NOSTOR.ON"
  expect_in "$CASE_LOG" "POWER_FLUSH virtio=none"
  check_trace "$CASE_DIR" none
fi
if selected S2; then
  run_sc S2 q35 "-" shell "nvme ahci virtio" 1 -
  expect_not_in "$CASE_LOG" "STORAGE_SKIPPED"
  expect_in "$CASE_LOG" "NVME_RO_PROBE_OK"
  expect_in "$CASE_LOG" "AHCI_RO_PROBE_OK"
  check_trace "$CASE_DIR" some
fi

# ---- D4: keyboard path ------------------------------------------------------------------------------------------------------------
# K1: two xHCI controllers, the keyboard is on the second; no PS/2 (FADT); only the keyboard of controller 2 can type the commands
if selected K1; then
  run_sc K1 "q35,i8042=off" "-" shell "-" 0 kbd2
  expect_re "$CASE_LOG" "XHCI_CTRL 1/2 bdf="
  expect_re "$CASE_LOG" "XHCI_CTRL 2/2 bdf="
  expect_re "$CASE_LOG" "XHCI_HID_KBD_OK .* ctrl=2"
  expect_in "$CASE_LOG" "KBD_POLICY ps2=0 xhci=auto"
  expect_not_in "$CASE_LOG" "KBD_NONE"
fi
# K2: the same, then a shutdown: the quiesce turns bus mastering off on the controller that owns the keyboard (the second one)
if selected K2; then
  run_sc K2 "q35,i8042=off" "-" shutdown "-" 0 kbd2
  expect_re "$CASE_LOG" "XHCI_HID_KBD_OK .* ctrl=2"
  expect_re "$CASE_LOG" "POWER_XHCI halted=1 reset=1 inte=0 bm_off=1"
fi
# K3: automatic decision on "silicon" (test hook): no 8042 in the FADT -> xHCI without XHCI.ON
if selected K3; then
  run_sc K3 "q35,i8042=off" "XHCI.TST" shell "-" 0 kbd
  expect_re "$CASE_LOG" "KBD_POLICY ps2=0 xhci=auto live_by_policy=1 .*why=fadt_no_i8042"
  expect_in "$CASE_LOG" "XHCI_HID_KBD_OK"
  expect_not_in "$CASE_LOG" "XHCI_RO_PROBE_OK"
fi
# K4: PS/2 present on "silicon": unchanged (xHCI only read, no keyboard warning). QEMU routes typed keys to the most recently added input device (the
# USB keyboard), so with both devices present nothing can be typed into the PS/2 controller: the PS/2 typing itself is covered by the PS/2 matrix rows.
if selected K4; then
  run_sc K4 q35 "XHCI.TST" nokbd "-" 0 kbd
  expect_re "$CASE_LOG" "KBD_POLICY ps2=1 xhci=auto live_by_policy=0 .*why=ps2_present"
  expect_in "$CASE_LOG" "XHCI_RO_PROBE_OK"
  expect_not_in "$CASE_LOG" "xhci=off"
  expect_not_in "$CASE_LOG" "KBD_NONE"
  expect_not_in "$CASE_LOG" "XHCI_HID_KBD_OK"
fi
# K5: XHCI.OFF on a machine without PS/2: forced off also for the QEMU model -> no keyboard, a clear warning, the boot goes on
if selected K5; then
  run_sc K5 "q35,i8042=off" "XHCI.OFF" nokbd "-" 0 kbd
  expect_re "$CASE_LOG" "KBD_POLICY ps2=0 xhci=off"
  expect_in "$CASE_LOG" "XHCI_RO_PROBE_OK"
  expect_in "$CASE_LOG" "KBD_NONE"
  expect_not_in "$CASE_LOG" "XHCI_HID_KBD_OK"
fi
# K6: XHCI.OFF wins over XHCI.ON, also for the QEMU model; the PS/2 machine has a keyboard (no KBD_NONE)
if selected K6; then
  run_sc K6 q35 "XHCI.ON XHCI.OFF" nokbd "-" 0 kbd
  expect_re "$CASE_LOG" "KBD_POLICY ps2=1 xhci=off .*why=xhci_off_wins"
  expect_in "$CASE_LOG" "XHCI_RO_PROBE_OK"
  expect_not_in "$CASE_LOG" "XHCI_HID_KBD_OK"
  expect_not_in "$CASE_LOG" "KBD_NONE"
fi
# K7: XHCI.ON forces the live path on silicon even with PS/2
if selected K7; then
  run_sc K7 q35 "XHCI.TST XHCI.ON" shell "-" 0 kbd
  expect_re "$CASE_LOG" "KBD_POLICY ps2=1 xhci=on live_by_policy=1"
  expect_in "$CASE_LOG" "XHCI_HID_KBD_OK"
fi

# ---- D7: AMD IOMMU report ----------------------------------------------------------------------------------------------------------
if selected A1; then
  run_sc A1 q35 "-" shell "-" 0 - "-device amd-iommu"
  expect_re "$CASE_LOG" "IVRS_PRESENT units=[1-9] parse=ok"
  expect_in "$CASE_LOG" "policy=unchanged"
fi

echo ""
echo "=== devpolicy_test: ran $RAN scenarios, $FAILS failure(s) ==="
[ "$FAILS" -eq 0 ] || exit 1
echo "DEVPOLICY_ALL_PASS"
exit 0
