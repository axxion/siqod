#!/usr/bin/env bash
# R53-A: nightly-sized crash-injection sweep of cas_fs over SimBlockDevice (host only, no disk is touched).
#   os/tools/crash_nightly.sh FROM COUNT [PROFILE...]
# runs the seeds FROM..FROM+COUNT-1 for each PROFILE (default 6 = tier 1 and 30 = tier 2; see crash_test.sq), natively
# (`siq test --native`), in JOBS parallel slices (default 4). Env: SIQ = the compiler, JOBS, IMGS (post-crash images per
# event, default 2), STORE = which store: v2 (default, `cas_fs2` in crash_test2.sq: tier 2 keeps P2 within its stated bound),
# v1 (`cas_fs`, crash_test.sq) or up (the in-place upgrade v1 -> v2: a power cut at every point of it, profile 6 only).
# Prints one summary line per slice; status 1 and the failing seed on a violation.
# Replay a failure: `siq test --native --filter crash` in os/libs/fs with run_seed(SEED, PROFILE, 0, 8, 2), or shrink it.
set -u
FROM="${1:-1}"; COUNT="${2:-100000}"; shift 2 2>/dev/null || true
PROFILES="${*:-6 30}"
SIQ="${SIQ:-siq}"; JOBS="${JOBS:-4}"; IMGS="${IMGS:-2}"; STORE="${STORE:-v2}"
case "$STORE" in
  v1) CALL="crash_test.run_seed(s,@P@,cas_fs.MUT_NONE,crash_test.MAX_OPS,@I@)";;
  v2) CALL="crash_test2.run_seed(s,@P@,cas_fs2.MUT_NONE,crash_test2.MAX_OPS2,@I@)";;
  up) CALL="crash_test2.run_upgrade_seed(s,@P@,@I@)";;
  *) echo "STORE must be v1, v2 or up"; exit 2;;
esac
ROOT="$(cd "$(dirname "$0")/../.." && { pwd -W 2>/dev/null || pwd; })"
WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT
SLICE=$(( (COUNT + JOBS - 1) / JOBS ))
status=0
for P in $PROFILES; do
  CALLX="${CALL//@P@/$P}"; CALLX="${CALLX//@I@/$IMGS}"
  for J in $(seq 0 $((JOBS - 1))); do
    A=$(( FROM + J * SLICE )); B=$(( A + SLICE )); END=$(( FROM + COUNT ))
    [ "$B" -gt "$END" ] && B=$END
    [ "$A" -ge "$B" ] && continue
    D="$WORK/p$P-$J"; mkdir -p "$D/src"
    cat > "$D/siq.toml" <<TOML
[package]
name = "crash_sweep"
version = "0.1.0"
edition = "2027"

[caps]
allow = []

[deps]
cas_fs = { path = "$ROOT/os/libs/fs", caps = [] }
TOML
    cat > "$D/src/lib.sq" <<SQ
use cas_fs.crash_test
use cas_fs.crash_test2
use cas_fs.cas_fs
use cas_fs.cas_fs2
test"sweep profile $P seeds $A..$B"{
var s=$A
var images=0
while s<$B{
match $CALLX{
ok(st)=>images+=st.images
err(e)=>{
print("VIOLATION {e}")
assert false
}
}
s+=1
}
print("$STORE profile $P seeds $A..$B clean, {images} post-crash states mounted")
}
SQ
    ( cd "$D" && "$SIQ" test --native --show-output 2>&1 | grep -E "VIOLATION|clean|FAIL|error" ) > "$D/out.txt" &
  done
  wait
  for F in "$WORK"/p$P-*/out.txt; do cat "$F"; grep -q -E "VIOLATION|FAIL|error" "$F" && status=1; done
done
exit $status
