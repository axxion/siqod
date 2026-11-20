#!/bin/sh
# Runs the macOS window tests of `std.window` (5.6h4) in the logged-in desktop session. Over ssh there is no window server session, so
# `cargo test --test window` skips the tests that make a window (`skipped: no window server session`); run this from a Terminal window
# on the Mac instead:
#
#     sh compiler/tests/window/mac_verify.sh [SEED]
#
# SEED is a `siq` that builds the compiler (default: `bin/siq` of the repository, as `bootstrap/bootstrap.sh` installs it). The script
# runs `tests/window.rs` with its output shown (the surface and event test, and snake and breakout played in a hidden window by
# synthetic events), then builds the two games with `--target macos` into `$OUT` (default `~/siqod-window-verify`), ready to play:
#
#     $OUT/snake        arrows or WASD, Space starts, P pauses, F full screen, Escape or command-Q closes
#     $OUT/breakout     the mouse or the arrows, Space launches, P pauses
set -e
ROOT=$(cd "$(dirname "$0")/../../.." && pwd)
SEED=${1:-$ROOT/bin/siq}
OUT=${OUT:-$HOME/siqod-window-verify}
mkdir -p "$OUT"
cd "$ROOT/compiler"
SIQ_SEED="$SEED" caffeinate -i cargo test --release --test window -- --nocapture --test-threads=1
cd "$ROOT"
SIQ=$(ls -t selfhost/target/siq-test-* | grep -v stage1 | head -1)
for g in snake breakout; do
    (cd "examples/$g" && "$ROOT/$SIQ" build src/win_main.sq --target macos -o "$OUT/$g")
done
echo "built: $OUT/snake $OUT/breakout"
