#!/usr/bin/env bash
# PE compliance gate for the UEFI kernel image (WSL / Linux).
#   1. `siq test os/tools/pe_check.sq`: the checker's own unit tests (a hand-made good image, 30+ mutants, each rejected for its own rule).
#   2. The real kernel image (`--target uefi-x86_64`) must pass the checker (exit 0).
#   3. Mutants of the real kernel image (NX_COMPAT cleared, a writable+executable section, console subsystem, no relocation directory,
#      a section at RVA 0, a truncated file) must each fail with exit 1 and name the right rule.
# Prints PE_CHECK_OK. `SIQ=/path/to/siq[.exe]` names the compiler.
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
command -v python3 >/dev/null 2>&1 || { echo "ERR: python3 is required" >&2; exit 10; }

to_compiler_path() {
  case "$SIQ_BIN" in
    *.exe) wslpath -w "$1" ;;
    *) printf '%s' "$1" ;;
  esac
}

BASE_TMP="${SIQ_REPRO_TMP:-}"
if [ -z "$BASE_TMP" ]; then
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
TMP="$(mktemp -d -p "$BASE_TMP" siqodos_pecheck_XXXXXX)"
cleanup() {
  [ -n "$TMP" ] && [ -d "$TMP" ] && rm -rf "$TMP" 2>/dev/null
  return 0
}
trap cleanup EXIT

CHECKER="$(to_compiler_path "$REPO_ROOT/os/tools/pe_check.sq")"

echo "[1/3] Unit tests of the checker..."
UT="$("$SIQ_BIN" test "$CHECKER" 2>&1)" || { printf '%s\n' "$UT" | tail -20 >&2; echo "FAIL (exit 11): pe_check unit tests" >&2; exit 11; }
printf '%s\n' "$UT" | tail -1
printf '%s\n' "$UT" | grep -q ' 0 failed' || { echo "FAIL (exit 11): pe_check unit tests reported failures" >&2; exit 11; }

echo "[2/3] Real kernel image..."
"$SIQ_BIN" build "$(to_compiler_path "$REPO_ROOT/os/kernel")" --target uefi-x86_64 -o "$(to_compiler_path "$TMP/BOOTX64.EFI")" >/dev/null || { echo "FAIL (exit 12): kernel build" >&2; exit 12; }
REAL_OUT="$("$SIQ_BIN" run "$CHECKER" -- "$(to_compiler_path "$TMP/BOOTX64.EFI")" 2>&1)"
REAL_RC=$?
if [ "$REAL_RC" -ne 0 ]; then
  printf '%s\n' "$REAL_OUT" | grep -E 'FAIL|result' >&2
  echo "FAIL (exit 13): the kernel image violates the PE/UEFI rules" >&2
  exit 13
fi
printf '%s\n' "$REAL_OUT" | grep '^result' | sed 's/^result [^:]*: /      /'

echo "[3/3] Mutants of the real image..."
python3 - "$TMP/BOOTX64.EFI" "$TMP" <<'PYEOF'
import struct, sys
src, out = sys.argv[1], sys.argv[2]
img = open(src, "rb").read()
pe = struct.unpack_from("<I", img, 60)[0]
opt = pe + 24
optsize = struct.unpack_from("<H", img, pe + 20)[0]
sec = opt + optsize

def write(name, data):
    open(f"{out}/{name}.efi", "wb").write(bytes(data))

def mut(name, fn):
    d = bytearray(img)
    fn(d)
    write(name, d)

mut("nx", lambda d: struct.pack_into("<H", d, opt + 70, 0))
mut("wx", lambda d: struct.pack_into("<I", d, sec + 36, struct.unpack_from("<I", d, sec + 36)[0] | 0x80000000))
mut("subsystem", lambda d: struct.pack_into("<H", d, opt + 68, 3))
mut("reloc", lambda d: struct.pack_into("<II", d, opt + 112 + 40, 0, 0))
mut("rva0", lambda d: struct.pack_into("<I", d, sec + 12, 0))
write("short", img[:1000])
PYEOF
check_mutant() {
  local name="$1" rule="$2" out rc
  out="$("$SIQ_BIN" run "$CHECKER" -- "$(to_compiler_path "$TMP/$name.efi")" 2>&1)"
  rc=$?
  if [ "$rc" -ne 1 ]; then
    echo "FAIL (exit 14): mutant $name was not rejected (exit $rc)" >&2
    printf '%s\n' "$out" >&2
    exit 14
  fi
  if ! printf '%s\n' "$out" | grep -q "  FAIL  $rule:"; then
    echo "FAIL (exit 15): mutant $name was rejected, but not for rule $rule" >&2
    printf '%s\n' "$out" | grep FAIL >&2
    exit 15
  fi
  echo "      $name -> rejected by $rule"
}
check_mutant nx nx-compat
check_mutant wx sec-wx
check_mutant subsystem subsystem
check_mutant reloc reloc-missing
check_mutant rva0 sec-rva-zero
check_mutant short sec-raw-range
echo "PE_CHECK_OK"
