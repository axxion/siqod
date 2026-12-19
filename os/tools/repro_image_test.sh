#!/usr/bin/env bash
# Reproducible-image gate (WSL / Linux): the SiqodOS images must not depend on where, when or by whom they are built.
#
# The os/ tree is copied to two different directories (different names and depth, different file times) and the ESP image
# (os/tools/make_esp_image.sh), the GPT disk image (os/tools/mkimage.sh) and the small GPT test disks (os/tools/mkgpt.sh) are built in
# each with a different working directory, TMPDIR, TZ, locale, user, HOME, umask, SOURCE_DATE_EPOCH and wall-clock time (the second run
# starts at least 2 s after the first one). The SHA-256 of the UEFI kernel image, every Ring 3 ELF, the FAT32 ESP partition and the whole
# disk image of the two runs must be equal. Prints OS_IMAGE_REPRODUCIBLE_OK on success.
#
#   SIQ=/path/to/siq[.exe] bash os/tools/repro_image_test.sh
#
# What makes the images byte-stable (nothing here is a tuning knob): the FAT32 volume is written by the packer in make_esp_image.sh /
# mkimage.sh itself (no external image tool), with a constant volume id, all directory-entry timestamps zero, the directory order
# fixed by the program list, and constant GPT disk and partition GUIDs; the compiler writes no timestamp and no build path.
set -u

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"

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
case "$SIQ_BIN" in /*) ;; *) SIQ_BIN="$(cd "$(dirname "$SIQ_BIN")" && pwd)/$(basename "$SIQ_BIN")" ;; esac
for tool in python3 tar sha256sum dd; do
  command -v "$tool" >/dev/null 2>&1 || { echo "ERR: $tool is required" >&2; exit 10; }
done

# Where the two build trees live. A Windows compiler (siq.exe from WSL) cannot read a package from the WSL file system, so for it the trees go to the
# Windows temp directory; SIQ_REPRO_TMP names another existing directory (it must be visible to the compiler).
if [ -n "${SIQ_REPRO_TMP:-}" ]; then
  BASE_TMP="$SIQ_REPRO_TMP"
else
  BASE_TMP=""
  case "$SIQ_BIN" in
    *.exe)
      if command -v cmd.exe >/dev/null 2>&1 && command -v wslpath >/dev/null 2>&1; then
        WIN_TEMP_W="$(cmd.exe /c echo %TEMP% 2>/dev/null | tr -d '\r\n' || true)"
        [ -n "$WIN_TEMP_W" ] && BASE_TMP="$(wslpath -u "$WIN_TEMP_W" 2>/dev/null || true)"
      fi
      ;;
  esac
  [ -n "$BASE_TMP" ] && [ -d "$BASE_TMP" ] || BASE_TMP="${TMPDIR:-/tmp}"
fi
WORK="$(mktemp -d -p "$BASE_TMP" siqodos_repro_XXXXXX)"
cleanup() {
  [ -n "$WORK" ] && [ -d "$WORK" ] && rm -rf "$WORK" 2>/dev/null
  return 0
}
trap cleanup EXIT

DIR_A="$WORK/build-alpha"
DIR_B="$WORK/zz other.dir/deeper/tree"
mkdir -p "$DIR_A" "$DIR_B" "$WORK/tmpA" "$WORK/tmpB" "$WORK/homeA" "$WORK/homeB"

echo "[1/4] Copying os/ to two different directories..."
tar -C "$REPO_ROOT" --exclude=target --exclude=.git -cf - os | tar -C "$DIR_A" -xf -
UNIX_A="$(date +%s)"
sleep 2.2
tar -C "$REPO_ROOT" --exclude=target --exclude=.git -cf - os | tar -m -C "$DIR_B" -xf -
touch "$DIR_B/os"

# Hash everything a run produced, sorted by name, plus the FAT32 ESP partition cut out of each disk image.
manifest() {
  local out="$1"
  (
    cd "$out" || exit 1
    {
      find stage -type f | LC_ALL=C sort | while IFS= read -r f; do sha256sum "$f"; done
      for img in esp.img gpt.img casfs.img foreign.img; do
        sha256sum "$img"
      done
      for img in esp.img gpt.img; do
        printf '%s  %s\n' "$(dd if="$img" bs=512 skip=2048 count=67584 status=none | sha256sum | cut -d' ' -f1)" "$img#esp-partition"
      done
      printf '%s  %s\n' "$(cut -d' ' -f1 esp.img.sha256)" "esp.img.sha256-file"
      printf '%s  %s\n' "$(sha256sum < esp.img.files.txt | cut -d' ' -f1)" "esp.img.files.txt"
    } | LC_ALL=C sort -k2
  )
}

# One complete build. $1 = repo copy, $2 = output dir, $3 = working directory, remaining = environment assignments.
build() {
  local repo="$1" out="$2" cwd="$3"
  shift 3
  mkdir -p "$out"
  (
    cd "$cwd" || exit 1
    env "$@" SIQ="$SIQ_BIN" bash -c '
      set -e
      repo="$1"; out="$2"
      bash "$repo/os/tools/make_esp_image.sh" "$out/esp.img" --stage-dir "$out/stage" >"$out/esp.log" 2>&1
      bash "$repo/os/tools/mkimage.sh" "$out/gpt.img" >"$out/gpt.log" 2>&1
      bash "$repo/os/tools/mkgpt.sh" "$out/casfs.img" 4 casfs
      bash "$repo/os/tools/mkgpt.sh" "$out/foreign.img" 4 foreign
    ' bash "$repo" "$out"
  )
}

echo "[2/4] Build A: dir '$DIR_A', TZ=UTC, SOURCE_DATE_EPOCH=315532800, umask 022..."
T0="$(date +%s)"
(
  umask 022
  build "$DIR_A" "$WORK/outA" "$DIR_A" TZ=UTC LC_ALL=C LANG=C SOURCE_DATE_EPOCH=315532800 \
    TMPDIR="$WORK/tmpA" USER=alice LOGNAME=alice HOME="$WORK/homeA" SIQ_REPRO_NOISE=one
) || { echo "FAIL (exit 11): build A failed" >&2; tail -20 "$WORK/outA/esp.log" "$WORK/outA/gpt.log" >&2 2>/dev/null; exit 11; }
T1="$(date +%s)"

sleep 2.2
echo "[3/4] Build B: dir '$DIR_B', TZ=Pacific/Auckland, SOURCE_DATE_EPOCH=1893456000, umask 077, started later..."
T2="$(date +%s)"
(
  umask 077
  build "$DIR_B" "$WORK/outB" "$WORK" TZ=Pacific/Auckland LC_ALL=C.UTF-8 LANG=C.UTF-8 SOURCE_DATE_EPOCH=1893456000 \
    TMPDIR="$WORK/tmpB" USER=bob LOGNAME=bob HOME="$WORK/homeB" SIQ_REPRO_NOISE=two
) || { echo "FAIL (exit 12): build B failed" >&2; tail -20 "$WORK/outB/esp.log" "$WORK/outB/gpt.log" >&2 2>/dev/null; exit 12; }
T3="$(date +%s)"

echo "      build A ran at epoch $T0..$T1, build B at $T2..$T3 (copy A was made at $UNIX_A)"
if [ $((T2 - T0)) -lt 2 ]; then
  echo "FAIL (exit 13): the two builds did not differ in wall-clock time" >&2
  exit 13
fi

echo "[4/4] Comparing SHA-256 of every output..."
manifest "$WORK/outA" > "$WORK/manA.txt" || exit 14
manifest "$WORK/outB" > "$WORK/manB.txt" || exit 14
N="$(wc -l < "$WORK/manA.txt" | tr -d ' ')"
if [ "$N" -lt 28 ]; then
  echo "FAIL (exit 15): only $N outputs were hashed (kernel image, 19 ELFs, images and partitions expected)" >&2
  cat "$WORK/manA.txt" >&2
  exit 15
fi
if ! diff "$WORK/manA.txt" "$WORK/manB.txt" > "$WORK/man.diff"; then
  echo "FAIL (exit 16): the two builds differ:" >&2
  cat "$WORK/man.diff" >&2
  exit 16
fi
cat "$WORK/manA.txt" | sed 's/^\([0-9a-f]\{16\}\)[0-9a-f]*/\1.../'
echo "OS_IMAGE_REPRODUCIBLE_OK ($N outputs equal in two builds)"
