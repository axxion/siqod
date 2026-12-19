#!/usr/bin/env bash
# Hardware matrix harness for SiqodOS under QEMU+OVMF (WSL Ubuntu).
# Exercises real-PC diversity across:
#   - Machine types : pc (i440fx), q35
#   - Memory        : 512M, 1024M, 2048M, 4096M, 8192M
#   - CPU count     : 1, 2, 4
#   - GOP resolution: 800x600, 1024x768, 1280x800, 1920x1080
#   - Storage       : esp-only, esp-virtio, esp-nvme-empty, esp-ahci-foreign
#   - Input         : ps2, xhci (qemu-xhci + usb-kbd)
#   - Network       : offline (-nic none)
#
# Safety guarantees:
#   - Does NOT modify kernel source or any existing repo files.
#   - Records SHA-256 of every attached non-VirtIO disk (empty NVMe / foreign AHCI GPT)
#     BEFORE and AFTER QEMU, failing immediately on ANY byte change.
#   - Boots the ESP image with snapshot=on.
#
# Usage:
#   bash os/tools/matrix_test.sh [--suite 12|expanded|all] [--esp-img PATH] [--work-dir DIR] [--only ID1,ID2,...]
set -u

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"

SUITE="12"
ESP_IMG=""
WORK_DIR=""
ONLY_IDS=""

while [ "$#" -gt 0 ]; do
  case "$1" in
    --suite)
      SUITE="$2"; shift 2 ;;
    --esp-img)
      ESP_IMG="$2"; shift 2 ;;
    --work-dir)
      WORK_DIR="$2"; shift 2 ;;
    --only)
      ONLY_IDS="$2"; shift 2 ;;
    -h|--help)
      sed -n '1,22p' "$0"
      exit 0 ;;
    *)
      echo "ERR: unknown argument: $1" >&2
      exit 2 ;;
  esac
done

case "$SUITE" in
  12|expanded|all) ;;
  *) echo "ERR: --suite must be 12, expanded, or all (got: $SUITE)" >&2; exit 2 ;;
esac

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

if [ -n "${SIQ:-}" ]; then
  SIQ_BIN="$SIQ"
elif [ -x "$REPO_ROOT/bin/siq" ]; then
  SIQ_BIN="$REPO_ROOT/bin/siq"
elif [ -x "$REPO_ROOT/bin/siq.exe" ]; then
  SIQ_BIN="$REPO_ROOT/bin/siq.exe"
else
  SIQ_BIN=""
fi

to_compiler_path() {
  case "$SIQ_BIN" in
    *.exe) wslpath -w "$1" ;;
    *) printf '%s' "$1" ;;
  esac
}

if [ -n "$WORK_DIR" ]; then
  mkdir -p "$WORK_DIR"
  TMP="$WORK_DIR"
  KEEP_TMP=1
else
  TMP="$(mktemp -d /tmp/siq_matrix_XXXXXX)"
  KEEP_TMP=0
fi

cleanup() {
  if [ "$KEEP_TMP" -eq 0 ]; then
    rm -rf "$TMP" 2>/dev/null || true
  fi
}
trap cleanup EXIT

mkdir -p "$TMP/logs" "$TMP/disks" "$TMP/ppm"

# Locate or build ESP image
if [ -z "$ESP_IMG" ]; then
  if [ -f "$REPO_ROOT/build/siqodos-esp.img" ]; then
    ESP_IMG="$REPO_ROOT/build/siqodos-esp.img"
    echo "[init] Reusing existing ESP image: $ESP_IMG"
  else
    echo "[init] Building ESP image via os/tools/make_esp_image.sh..."
    ESP_IMG="$TMP/siqodos-esp.img"
    bash "$REPO_ROOT/os/tools/make_esp_image.sh" "$ESP_IMG" || exit 11
  fi
fi

if [ ! -f "$ESP_IMG" ]; then
  echo "ERR: ESP image not found: $ESP_IMG" >&2
  exit 2
fi
ESP_SHA="$(sha256sum "$ESP_IMG" | awk '{print $1}')"
echo "[init] ESP SHA-256: $ESP_SHA"

# Build VirtIO disk.img (mkdisk.sh) only if needed
VIRTIO_BASE_DISK="$TMP/disks/virtio_base.img"
build_virtio_disk() {
  if [ -f "$VIRTIO_BASE_DISK" ]; then
    return 0
  fi
  if [ -d "$REPO_ROOT/build/esp_files/SQDIR001" ]; then
    echo "[init] Packing VirtIO disk.img from build/esp_files/SQDIR001/*.elf..."
    local args=()
    for f in init shell sec_bad hello sec_nocap sec_ro win_client desktop_srv desktop_cli; do
      if [ -f "$REPO_ROOT/build/esp_files/SQDIR001/${f}.elf" ]; then
        args+=("${f}=$REPO_ROOT/build/esp_files/SQDIR001/${f}.elf")
      fi
    done
    bash "$REPO_ROOT/os/tools/mkdisk.sh" "$VIRTIO_BASE_DISK" "${args[@]}" || return 1
    return 0
  fi
  if [ -z "$SIQ_BIN" ]; then
    echo "ERR: need siq compiler or build/esp_files/SQDIR001 to build VirtIO disk.img" >&2
    return 1
  fi
  echo "[init] Building Ring 3 ELFs for VirtIO disk.img..."
  local elfdir="$TMP/elfs"
  mkdir -p "$elfdir"
  local BASE=0x8000400000
  "$SIQ_BIN" build "$(to_compiler_path "$REPO_ROOT/os/user/init_sup")" --target x86_64-none --base "$BASE" -o "$(to_compiler_path "$elfdir/init.elf")" || return 1
  for prog in shell sec_bad sec_nocap sec_ro win_client; do
    "$SIQ_BIN" build "$(to_compiler_path "$REPO_ROOT/os/user/${prog}.sq")" --target x86_64-none --base "$BASE" -o "$(to_compiler_path "$elfdir/${prog}.elf")" || return 1
  done
  "$SIQ_BIN" build "$(to_compiler_path "$REPO_ROOT/os/user/hello_user.sq")" --target x86_64-none --base "$BASE" -o "$(to_compiler_path "$elfdir/hello.elf")" || return 1
  "$SIQ_BIN" build "$(to_compiler_path "$REPO_ROOT/os/user/ui_desk.sq")" --target x86_64-none --base "$BASE" -o "$(to_compiler_path "$elfdir/desktop_srv.elf")" || return 1
  "$SIQ_BIN" build "$(to_compiler_path "$REPO_ROOT/os/user/ui_notepad")" --target x86_64-none --base "$BASE" -o "$(to_compiler_path "$elfdir/desktop_cli.elf")" || return 1
  bash "$REPO_ROOT/os/tools/mkdisk.sh" "$VIRTIO_BASE_DISK" \
    "init=$elfdir/init.elf" "shell=$elfdir/shell.elf" \
    "sec_bad=$elfdir/sec_bad.elf" "hello=$elfdir/hello.elf" \
    "sec_nocap=$elfdir/sec_nocap.elf" "sec_ro=$elfdir/sec_ro.elf" \
    "win_client=$elfdir/win_client.elf" \
    "desktop_srv=$elfdir/desktop_srv.elf" "desktop_cli=$elfdir/desktop_cli.elf" || return 1
}

# Prepare immutable reference images for empty NVMe and foreign GPT AHCI
NVME_EMPTY_REF="$TMP/disks/nvme_empty_ref.img"
truncate -s 4M "$NVME_EMPTY_REF"
NVME_EMPTY_SHA="$(sha256sum "$NVME_EMPTY_REF" | awk '{print $1}')"

AHCI_FOREIGN_REF="$TMP/disks/ahci_foreign_ref.img"
bash "$REPO_ROOT/os/tools/mkgpt.sh" "$AHCI_FOREIGN_REF" 4 foreign >/dev/null || exit 11
AHCI_FOREIGN_SHA="$(sha256sum "$AHCI_FOREIGN_REF" | awk '{print $1}')"

echo "[init] NVMe empty SHA-256  : $NVME_EMPTY_SHA"
echo "[init] AHCI foreign SHA-256: $AHCI_FOREIGN_SHA"

wait_for_ready_count() {
  local log="$1"
  local want="$2"
  local max_ticks="${3:-900}"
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

wait_for_pattern() {
  local log="$1"
  local pat="$2"
  local max_ticks="$3"
  local i=0
  while [ "$i" -lt "$max_ticks" ]; do
    if grep -Fq "$pat" "$log" 2>/dev/null; then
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

id_selected() {
  local id="$1"
  if [ -z "$ONLY_IDS" ]; then
    return 0
  fi
  case ",$ONLY_IDS," in
    *",$id,"*) return 0 ;;
    *) return 1 ;;
  esac
}

RESULTS_TSV="$TMP/results.tsv"
printf "id\tmachine\tram\tcpus\tgop\tstorage\tinput\tstatus\tqemu_rc\tactual_gop\tboot_ok\tshell_ok\tuidesk_ok\tinput_ok\tsmp_ok\thash_ok\tnotes\n" > "$RESULTS_TSV"

PASS_COUNT=0
FAIL_COUNT=0
TOTAL_COUNT=0

run_case() {
  local id="$1"
  local machine="$2"
  local ram="$3"
  local cpus="$4"
  local gop="$5"
  local storage="$6"
  local input="$7"

  id_selected "$id" || return 0

  TOTAL_COUNT=$((TOTAL_COUNT + 1))
  local log="$TMP/logs/${id}.log"
  local ppm="$TMP/ppm/${id}.ppm"
  local vars="$TMP/ovmf_vars_${id}.fd"
  cp "$OVMF_VARS" "$vars"
  : > "$log"

  local xres="${gop%x*}"
  local yres="${gop#*x}"

  local qemu_args=(
    -machine "$machine"
    -cpu "qemu64,+smep,+smap"
    -smp "$cpus"
    -m "$ram"
    -boot menu=off
    -device "VGA,edid=on,xres=${xres},yres=${yres},vgamem_mb=32"
    -display none
    -no-reboot
    -drive "if=pflash,format=raw,readonly=on,file=$OVMF_CODE"
    -drive "if=pflash,format=raw,file=$vars"
    -drive "format=raw,file=$ESP_IMG,snapshot=on"
    -nic none
    -device isa-debug-exit,iobase=0xf4,iosize=0x04
    -serial "file:$log"
    -monitor stdio
  )

  # Input axis
  if [ "$input" = "xhci" ]; then
    qemu_args+=( -device "qemu-xhci,id=xhci0" -device "usb-kbd,bus=xhci0.0" )
  fi

  # Storage axis + immutable disk copy for hash verification
  local check_disk=""
  local before_sha=""
  case "$storage" in
    esp-only)
      ;;
    esp-virtio)
      build_virtio_disk || { echo "FAIL $id: cannot build VirtIO disk" >&2; FAIL_COUNT=$((FAIL_COUNT + 1)); return 1; }
      local vdisk="$TMP/disks/${id}_virtio.img"
      cp "$VIRTIO_BASE_DISK" "$vdisk"
      qemu_args+=( -drive "if=none,id=d0,format=raw,file=$vdisk" -device "virtio-blk-pci,drive=d0,disable-modern=on" )
      ;;
    esp-nvme-empty)
      check_disk="$TMP/disks/${id}_nvme_empty.img"
      cp "$NVME_EMPTY_REF" "$check_disk"
      before_sha="$NVME_EMPTY_SHA"
      qemu_args+=( -drive "file=$check_disk,format=raw,if=none,id=nv0" -device "nvme,serial=matnv0,drive=nv0" )
      ;;
    esp-ahci-foreign)
      check_disk="$TMP/disks/${id}_ahci_foreign.img"
      cp "$AHCI_FOREIGN_REF" "$check_disk"
      before_sha="$AHCI_FOREIGN_SHA"
      if [ "$machine" = "pc" ]; then
        qemu_args+=( -drive "file=$check_disk,format=raw,if=none,id=ah0" -device "ich9-ahci,id=ahci0" -device "ide-hd,drive=ah0,bus=ahci0.0" )
      else
        # On q35, the default ESP drive occupies ide.0; attach foreign AHCI disk to ide.1
        qemu_args+=( -drive "file=$check_disk,format=raw,if=none,id=ah0" -device "ide-hd,drive=ah0,bus=ide.1" )
      fi
      ;;
    *)
      echo "ERR: unknown storage mode: $storage" >&2
      exit 2 ;;
  esac

  echo ""
  echo ">>> [$id] machine=$machine ram=${ram}M cpus=$cpus gop=$gop storage=$storage input=$input"

  local rc=0
  (
    exec 9>"$LOCK_FILE"
    flock -w "$LOCK_WAIT" 9 || { echo "ERR: flock timeout on $LOCK_FILE" >&2; exit 13; }

    local mon_in="$TMP/mon_${id}.in"
    local mon_out="$TMP/mon_${id}.out"
    rm -f "$mon_in" "$mon_out"
    mkfifo "$mon_in" "$mon_out"

    # Replace -monitor stdio with pipe so we can wait deterministically
    local run_args=()
    local skip_next=0
    for a in "${qemu_args[@]}"; do
      if [ "$skip_next" -eq 1 ]; then skip_next=0; continue; fi
      if [ "$a" = "-monitor" ]; then skip_next=1; continue; fi
      run_args+=( "$a" )
    done
    run_args+=( -monitor "pipe:$TMP/mon_${id}" )

    timeout "$QEMU_TIMEOUT" "$QEMU_BIN" "${run_args[@]}" >/dev/null 2>&1 &
    local qpid=$!

    exec 8<"$mon_out"
    {
      if wait_for_ready_count "$log" 1 900; then
        sleep 0.3
        printf "screendump %s\n" "$ppm"
        sleep 0.3
        send_cmd_line "echo mat_ok"
        if wait_for_ready_count "$log" 2 300; then
          sleep 0.2
          send_cmd_line "run desktop_srv"
          # The notepad starts under every storage mode (its program is read from the ESP or from the VirtIO disk) and must be
          # closed with esc, else the shell is not back in time for the exit command. Only the virtio row types text into it.
          if wait_for_pattern "$log" "UI_NOTEPAD_READY" 200; then
            sleep 0.8
            if [ "$storage" = "esp-virtio" ]; then
              printf "sendkey tab\n"; sleep 1.0
              printf "sendkey h\n"; sleep 1.0
              printf "sendkey i\n"; sleep 1.0
            fi
            printf "sendkey esc\n"
          fi
          wait_for_ready_count "$log" 3 300 || true
          sleep 0.2
          send_cmd_line "exit 24"
          sleep 0.5
        else
          send_cmd_line "exit 24"
          sleep 0.5
        fi
      fi
      sleep 1
    } > "$mon_in" &
    local wpid=$!

    wait "$qpid"
    local qrc=$?
    kill "$wpid" 2>/dev/null || true
    wait "$wpid" 2>/dev/null || true
    exec 8<&-
    rm -f "$mon_in" "$mon_out"
    exit "$qrc"
  )
  rc=$?

  # Evaluate markers
  local notes=()
  local boot_ok=0 shell_ok=0 uidesk_ok=0 input_ok=0 smp_ok=0 hash_ok=1
  local actual_gop="none"

  if [ -s "$ppm" ]; then
    actual_gop="$(python3 - "$ppm" <<'PYEOF'
import sys
raw = open(sys.argv[1], "rb").read(256)
toks, i = [], 0
while len(toks) < 4 and i < len(raw):
    while i < len(raw) and raw[i] in b" \t\r\n":
        i += 1
    if i < len(raw) and raw[i:i+1] == b"#":
        while i < len(raw) and raw[i] != 10:
            i += 1
        continue
    s = i
    while i < len(raw) and raw[i] not in b" \t\r\n":
        i += 1
    toks.append(raw[s:i].decode("ascii", "replace"))
print(f"{toks[1]}x{toks[2]}" if len(toks) >= 3 else "bad")
PYEOF
)"
  fi

  grep -Fq "[1 INFO] SiqodOS Phase 13 kernel up" "$log" && boot_ok=1 || notes+=("missing_boot_banner")
  if grep -Fq "SHELL_READY" "$log" && grep -Fq "mat_ok" "$log"; then
    shell_ok=1
  else
    notes+=("missing_shell_or_echo")
  fi

  if [ "$storage" = "esp-virtio" ]; then
    if grep -Fq "UI_DESK_OK windows=2" "$log" && grep -Fq "UI_NOTEPAD_TEXT=hi" "$log" && grep -Fq "UI_DESK_RO_ENFORCED_OK" "$log"; then
      uidesk_ok=1
    else
      notes+=("missing_phase15_uidesk")
    fi
  else
    if grep -Fq "CLIENT_RED_OK" "$log" && grep -Fq "UI_DESK_FOCUS_NOTEPAD" "$log"; then
      uidesk_ok=1
    else
      notes+=("missing_esp_uidesk")
    fi
  fi

  if [ "$input" = "ps2" ]; then
    grep -Fq "KBD_PS2_FALLBACK_OK" "$log" && input_ok=1 || notes+=("missing_ps2_marker")
  else
    if grep -Eq "XHCI_.*OK" "$log"; then
      input_ok=1
    else
      notes+=("missing_xhci_marker")
    fi
  fi

  if [ "$cpus" -eq 1 ]; then
    grep -Fq "SMP_SKIPPED single_cpu" "$log" && smp_ok=1 || notes+=("missing_smp_single")
  else
    grep -Fq "SMP_NCORE_ATOMIC_OK cpus=$cpus" "$log" && smp_ok=1 || notes+=("missing_smp_${cpus}")
  fi

  if [ -n "$check_disk" ]; then
    local after_sha
    after_sha="$(sha256sum "$check_disk" | awk '{print $1}')"
    if [ "$after_sha" != "$before_sha" ]; then
      hash_ok=0
      notes+=("HASH_CHANGED_${before_sha:0:8}_to_${after_sha:0:8}")
    fi
    if [ "$storage" = "esp-nvme-empty" ]; then
      if grep -Fq "NVME_CASFS_OK" "$log"; then
        hash_ok=0
        notes+=("NVME_CASFS_OK_FORBIDDEN")
      fi
      if ! grep -Fq "NVME_RO_PROBE_OK" "$log" || ! grep -F "NVME_RO_PROBE_OK" "$log" | grep -Fq "gate=none"; then
        notes+=("nvme_ro_or_gate_missing")
      fi
    elif [ "$storage" = "esp-ahci-foreign" ]; then
      if grep -Fq "AHCI_CASFS_OK" "$log"; then
        hash_ok=0
        notes+=("AHCI_CASFS_OK_FORBIDDEN")
      fi
      if ! grep -Fq "AHCI_RO_PROBE_OK" "$log" || ! grep -F "AHCI_RO_PROBE_OK" "$log" | grep -Fq "gate=none"; then
        notes+=("ahci_ro_or_gate_missing")
      fi
    fi
  fi

  if [ "$rc" -ne 49 ]; then
    notes+=("qemu_rc=${rc}")
  fi

  local gop_ok=1
  if [ "$actual_gop" != "$gop" ]; then
    notes+=("gop_actual=${actual_gop}")
    gop_ok=0
  fi

  local status="PASS"
  if [ "$rc" -ne 49 ] || [ "$boot_ok" -ne 1 ] || [ "$shell_ok" -ne 1 ] || [ "$uidesk_ok" -ne 1 ] || [ "$input_ok" -ne 1 ] || [ "$smp_ok" -ne 1 ] || [ "$hash_ok" -ne 1 ]; then
    status="FAIL"
    FAIL_COUNT=$((FAIL_COUNT + 1))
  else
    PASS_COUNT=$((PASS_COUNT + 1))
  fi

  local notes_str
  notes_str="$(IFS=,; echo "${notes[*]:-ok}")"
  printf "%s\t%s\t%sM\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\n" \
    "$id" "$machine" "$ram" "$cpus" "$gop" "$storage" "$input" \
    "$status" "$rc" "$actual_gop" "$boot_ok" "$shell_ok" "$uidesk_ok" "$input_ok" "$smp_ok" "$hash_ok" "$notes_str" \
    >> "$RESULTS_TSV"

  echo "    => $status (rc=$rc gop=$actual_gop boot=$boot_ok shell=$shell_ok uidesk=$uidesk_ok input=$input_ok smp=$smp_ok hash=$hash_ok notes=$notes_str)"
}

# 12 Representative Combinations (suite=12)
if [ "$SUITE" = "12" ] || [ "$SUITE" = "all" ]; then
  run_case M01 q35 512  1 800x600   esp-only         ps2
  run_case M02 q35 1024 2 1024x768  esp-only         ps2
  run_case M03 q35 2048 4 1280x800  esp-virtio       ps2
  run_case M04 q35 4096 4 1920x1080 esp-nvme-empty   ps2
  run_case M05 q35 8192 4 1280x800  esp-ahci-foreign ps2
  run_case M06 q35 1024 2 1024x768  esp-only         xhci
  run_case M07 pc  512  1 800x600   esp-only         ps2
  run_case M08 pc  1024 2 1024x768  esp-virtio       ps2
  run_case M09 pc  2048 4 1280x800  esp-nvme-empty   ps2
  run_case M10 pc  4096 4 1920x1080 esp-ahci-foreign ps2
  run_case M11 pc  2048 2 1024x768  esp-only         xhci
  run_case M12 q35 8192 4 1920x1080 esp-ahci-foreign xhci
fi

# Expanded Corner Combinations (suite=expanded)
if [ "$SUITE" = "expanded" ] || [ "$SUITE" = "all" ]; then
  run_case E01 q35 512  4 1920x1080 esp-only         ps2
  run_case E02 q35 8192 1 1024x768  esp-nvme-empty   ps2
  run_case E03 pc  8192 4 1280x800  esp-nvme-empty   xhci
  run_case E04 pc  512  2 1280x800  esp-ahci-foreign ps2
  run_case E05 q35 4096 2 800x600   esp-virtio       xhci
  run_case E06 pc  4096 1 1920x1080 esp-virtio       ps2
  run_case E07 q35 1024 4 800x600   esp-ahci-foreign xhci
  run_case E08 pc  1024 4 1920x1080 esp-only         xhci
fi

echo ""
echo "=== Hardware Matrix Summary: $PASS_COUNT/$TOTAL_COUNT PASS, $FAIL_COUNT FAIL ==="
column -t -s $'\t' "$RESULTS_TSV" || cat "$RESULTS_TSV"

if [ "$FAIL_COUNT" -gt 0 ]; then
  exit 1
fi
exit 0
