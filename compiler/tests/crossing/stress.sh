#!/bin/sh
# Runs a program of this directory many times, several copies at once, and counts how the runs ended: for a machine whose processors order memory
# weakly (AArch64), where a missing barrier of the runtime shows as `memory leaked`, `invalid memory access`, another number or a run that never ends.
#
#   siq build stress.sq --check-leaks --target linux-arm64 -o stress      (on any machine; `--target macos` for macOS)
#   sh stress.sh ./stress [RUNS] [AT ONCE] [THREADS...]                   (on the AArch64 machine; 2000 runs, 8 at once, on 2, 4, 8 and 24 threads)
#
# Every run must print what the first run on one thread prints and end with status 0 within 300 seconds. Under qemu-user: RUNNER=qemu-aarch64-static sh stress.sh ...
# (the order of x86-64 holds there, so it shows races of the program's logic and not missing barriers). The exit status is 1 when a run failed.
set -u
program=$1
runs=${2:-2000}
jobs=${3:-8}
[ $# -gt 3 ] && shift 3 || set -- 2 4 8 24
RUNNER=${RUNNER:-}
PROGRAM=$program
dir=$(mktemp -d) || exit 2
export RUNNER PROGRAM dir
trap 'rm -rf "${dir:?}"' EXIT
SIQ_THREADS=1 $RUNNER "$PROGRAM" > "$dir/want" || { echo "the program fails on one thread"; exit 2; }
bad=0
for threads in "$@"; do
    export threads
    seq "$runs" | xargs -P "$jobs" -I{} sh -c '
        limit=; command -v timeout > /dev/null && limit="timeout 300"
        SIQ_THREADS=$threads $limit $RUNNER "$PROGRAM" > "$dir/out{}" 2> "$dir/err{}"
        status=$?
        if [ $status -ne 0 ]; then echo "status $status: $(head -n 1 "$dir/err{}")"
        elif cmp -s "$dir/out{}" "$dir/want"; then echo ok
        else echo "other output"; fi
        rm -f "$dir/out{}" "$dir/err{}"' | sort | uniq -c > "$dir/sum"
    echo "$threads threads:"
    cat "$dir/sum"
    grep -qv ' ok$' "$dir/sum" && bad=1
done
exit $bad
