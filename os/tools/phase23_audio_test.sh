#!/usr/bin/env bash
# Single-command Phase 23 (H4: Intel HDA audio output driver, least-privilege KIND_AUDIO
# doorbell ops 59..61, and Ring 3 440 Hz integer sine audio_demo) QEMU+OVMF harness.
# Captures live HDA output via QEMU `-audiodev wav` and verifies 440 Hz dominant frequency,
# SNR, and playback duration using Python's standard library (`wave`, `struct`, `math`).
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

echo "[1/4] Building Ring 3 ELF64s (including audio_demo & sec_nocap) and kernel EFI..."
"$SIQ_BIN" build "$(to_compiler_path "$REPO_ROOT/os/user/init_sup")" \
  --target x86_64-none --base 0x8000400000 \
  -o "$(to_compiler_path "$TMP/init.elf")" || exit 11

for prog in shell sec_bad hello_user sec_nocap sec_ro audio_demo; do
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
  "audio_demo=$TMP/audio_demo.elf" || exit 11

mkdir -p "$TMP/esp/EFI/BOOT" "$TMP/esp/SQDIR001"
: > "$TMP/esp/SQDIR001/BOOTLOG.OFF"  # QEMU fat:rw: damages other files when the guest creates one (BOOTLOG.TXT)
cp "$TMP/KERNELX64.EFI" "$TMP/esp/EFI/BOOT/BOOTX64.EFI"
for name in init shell sec_bad hello_user sec_nocap sec_ro audio_demo; do
  dst_name="$name"
  [ "$name" = "hello_user" ] && dst_name="hello"
  cp "$TMP/${name}.elf" "$TMP/esp/SQDIR001/${dst_name}.elf"
done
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

echo "[2/4] Running QEMU+OVMF Phase 23 boot (Intel HDA + hda-duplex WAV capture + sec_nocap + audio_demo)..."
LOG="$TMP/phase23.log"
WAV="$TMP/hda_out.wav"
rm -f "$TMP/mon.in" "$TMP/mon.out" "$LOG" "$WAV"
mkfifo "$TMP/mon.in" "$TMP/mon.out"
: > "$LOG"

timeout "$QEMU_TIMEOUT" "$QEMU_BIN" \
  -machine q35 -m 512 -smp 4 \
  -drive "if=pflash,format=raw,readonly=on,file=$OVMF_CODE" \
  -drive "if=pflash,format=raw,file=$TMP/ovmf_vars.fd" \
  -drive "format=raw,file=fat:rw:$TMP/esp" \
  -drive "if=none,id=d0,format=raw,file=$TMP/disk.img" \
  -device virtio-blk-pci,drive=d0 \
  -nic none \
  -audiodev "wav,id=a,path=$WAV,out.frequency=48000,out.channels=2,out.format=s16" \
  -device intel-hda -device hda-duplex,audiodev=a \
  -device isa-debug-exit,iobase=0xf4,iosize=0x04 \
  -vga std -display none \
  -monitor "pipe:$TMP/mon" \
  -serial "file:$LOG" -no-reboot > /dev/null 2>&1 &
QPID=$!

exec 8<"$TMP/mon.out"
{
  wait_for_ready_count "$LOG" 1 || { echo "WARN: timeout waiting for SHELL_READY #1" >&2; }
  send_cmd_line "run sec_nocap"
  wait_for_ready_count "$LOG" 2 || true
  send_cmd_line "run audio_demo"
  wait_for_ready_count "$LOG" 3 || true
  sleep 0.5
  send_cmd_line "exit 24"
  sleep 1
} > "$TMP/mon.in" &
WPID=$!

wait "$QPID"
RC=$?
kill "$WPID" 2>/dev/null || true
wait "$WPID" 2>/dev/null || true
exec 8<&-

echo "=== Phase 23 QEMU run (qemu-exit: $RC) ==="
cat "$LOG"

if [ "$RC" -ne 49 ]; then
  echo "FAIL (exit 20): expected qemu-exit 49, got $RC" >&2
  exit 20
fi

echo "[3/4] Verifying serial markers (HDA_OK, sec_nocap audio EACCES, AUDIO_DEMO_OK)..."
check_line "$LOG" "HDA_OK" 21
check_line "$LOG" "SEC_NOCAP_DENIED_OK" 22
check_line "$LOG" "AUDIO_DEMO_OK rate=48000 freq=440 dur_ms=1000" 23
check_line "$LOG" "PHASE6_BOOT1_PASS" 24

echo "[4/4] Verifying captured WAV file ($WAV) for 440 Hz dominant frequency, SNR, and duration..."
if [ ! -s "$WAV" ]; then
  echo "FAIL (exit 25): WAV file missing or empty: $WAV" >&2
  exit 25
fi

python3 - "$WAV" <<'PYEOF'
import math
import struct
import sys
import wave

wav_path = sys.argv[1]
with wave.open(wav_path, "rb") as w:
    nch = w.getnchannels()
    sw = w.getsampwidth()
    sr = w.getframerate()
    nframes = w.getnframes()
    raw = w.readframes(nframes)

if sw != 2 or nch < 1 or sr <= 0 or nframes == 0:
    print(f"FAIL: invalid WAV format ch={nch} sw={sw} sr={sr} frames={nframes}", file=sys.stderr)
    sys.exit(26)

total_samples = nframes * nch
samples_all = struct.unpack("<" + "h" * total_samples, raw)
left = samples_all[0::nch]
right = samples_all[1::nch] if nch >= 2 else left

peak_l = max(abs(x) for x in left)
peak_r = max(abs(x) for x in right)
peak = max(peak_l, peak_r)
if peak < 200:
    print(f"FAIL: WAV signal too quiet / silent (peak_l={peak_l}, peak_r={peak_r})", file=sys.stderr)
    sys.exit(27)
if peak_l < 200 or peak_r < 200:
    print(f"FAIL: stereo channel missing (peak_l={peak_l}, peak_r={peak_r})", file=sys.stderr)
    sys.exit(28)

thresh = max(100, int(peak * 0.05))
first_idx = next((i for i, x in enumerate(left) if abs(x) >= thresh), -1)
last_idx = next((len(left) - 1 - i for i, x in enumerate(reversed(left)) if abs(x) >= thresh), -1)
if first_idx < 0 or last_idx <= first_idx:
    print("FAIL: could not locate active audio window", file=sys.stderr)
    sys.exit(29)

active_frames = last_idx - first_idx + 1
dur_s = active_frames / float(sr)
# Target duration: 1.00 s; margin: [0.70 s, 1.50 s] for QEMU TCG timer/buffer jitter.
if dur_s < 0.70 or dur_s > 1.50:
    print(f"FAIL: active duration {dur_s:.3f}s outside [0.70s, 1.50s] (sr={sr}, frames={active_frames})", file=sys.stderr)
    sys.exit(30)

# Analyze steady-state center window (up to 0.50 s) via Goertzel algorithm.
margin = min(int(0.05 * sr), active_frames // 10)
seg = left[first_idx + margin : last_idx - margin + 1]
if len(seg) > sr // 2:
    mid = len(seg) // 2
    seg = seg[mid - sr // 4 : mid + sr // 4]

def goertzel_mag(buf, freq_hz, sample_rate):
    n = len(buf)
    omega = 2.0 * math.pi * freq_hz / sample_rate
    coeff = 2.0 * math.cos(omega)
    s0 = 0.0
    s1 = 0.0
    s2 = 0.0
    for x in buf:
        s0 = x + coeff * s1 - s2
        s2 = s1
        s1 = s0
    power = s1 * s1 + s2 * s2 - coeff * s1 * s2
    return math.sqrt(max(0.0, power)) / n

freqs = list(range(100, 2005, 5))
if 440 not in freqs:
    freqs.append(440)
mags = [(f, goertzel_mag(seg, f, sr)) for f in freqs]
dom_f, dom_mag = max(mags, key=lambda kv: kv[1])
out_of_band = [m for f, m in mags if abs(f - 440) > 30]
noise_peak = max(out_of_band) if out_of_band else 1e-9
snr = dom_mag / max(noise_peak, 1e-9)

print(
    f"WAV_VERIFY_INFO sr={sr} ch={nch} bits={sw*8} total_s={nframes/sr:.3f} "
    f"active_s={dur_s:.3f} peak_l={peak_l} peak_r={peak_r} dom_hz={dom_f} snr={snr:.1f}"
)

# Frequency tolerance: 440 Hz +/- 15 Hz; SNR >= 10.0 (20 dB) against out-of-band noise.
if abs(dom_f - 440) > 15:
    print(f"FAIL: dominant frequency {dom_f} Hz outside 440 +/- 15 Hz", file=sys.stderr)
    sys.exit(31)
if snr < 10.0:
    print(f"FAIL: out-of-band SNR {snr:.2f} below 10.0 (20 dB)", file=sys.stderr)
    sys.exit(32)

print("WAV_VERIFY_OK freq=440Hz dur_s={:.3f} snr={:.1f}".format(dur_s, snr))
PYEOF
PY_RC=$?
if [ "$PY_RC" -ne 0 ]; then
  exit "$PY_RC"
fi

echo "PASS: SiqodOS Phase 23 (Intel HDA audio output + WAV 440 Hz verification + least-privilege cap) succeeded!"
