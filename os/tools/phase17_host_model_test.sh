#!/usr/bin/env bash
# Phase 17 HOST MODEL harness. It runs the host tests of the scheduler STATE MACHINE (os/libs/sched, item 9.775) and then the
# Phase 14b display-server harness as a regression run. It does NOT test a kernel scheduler: SiqodOS has no preemptive
# scheduler or context switch yet (item 9.776 is open), so nothing here may be read as "Phase 17 kernel scheduling passes".
set -euo pipefail
SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"
SIQ_BIN="${SIQ:-$REPO_ROOT/bin/siq.exe}"

echo "[1/2] Running os/libs/sched host model tests (scheduler state machine only, no kernel)..."
(cd "$REPO_ROOT/os/libs/sched" && "$SIQ_BIN" test)
echo "HOST_MODEL_SCHED_OK (state machine 9.775 only)"

echo "[2/2] Running the Phase 14b display-server QEMU harness (regression run; the kernel has no scheduler yet)..."
bash "$SCRIPT_DIR/phase14b_test.sh"

echo "PASS: host model tests of os/libs/sched and the Phase 14b regression harness. The kernel scheduler (9.776) is NOT implemented and NOT tested here."
