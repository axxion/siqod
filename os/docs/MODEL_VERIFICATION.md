# Bounded Model Verification of the SiqodOS Kernel State Machine

This document describes the pure-Siqod bounded exhaustive state-space explorer in `os/libs/kernel_core/src/model_check.sq` (Task 9.780 / G5). It serves as a self-contained, zero-dependency substitute for external model checkers (TLA+ / Kani) within the standard `siq test` workflow.

## Overview

The explorer performs exhaustive Breadth-First Search (`explore_bfs`) and Depth-First Search (`explore_dfs`) over an abstract model of the SiqodOS kernel state machine covering:

- **Capability space (CSpace)**: generation-tagged slots (`os/libs/cap` semantics), minting, monotone derivation/attenuation, revocation, ABA slot reuse, and `kill_epoch` binding.
- **IPC / Doorbell**: blocking receive, signal wakeup, immediate higher-priority preemption, and pending message queuing.
- **Preemptive scheduler**: single-CPU `cur_proc` dispatch, time-slice expiration, voluntary yield, process kill/fault isolation, and scheduler lock acquire/release discipline, plus direct exhaustive checks over `os/libs/kernel_core/src/sched.sq`.
- **Budget & quota U64 arithmetic**: checked U64 charge/refill/conservation plus exhaustive boundary checks across `0`, `1`, `2`, `3`, `U64_MAX - 2`, `U64_MAX - 1`, `U64_MAX`.

Because BFS explores states in non-decreasing transition depth, any invariant violation yields a **shortest counterexample trace** (`Counterexample`, formatted by `format_counterexample`).

## Verified Safety Invariants

Every reachable state (and transition) is checked against six safety invariants:

1. **INV-1 (No use-after-revoke / ABA safety)**: No previously revoked capability handle `(slot, gen, owner)` ever succeeds on access, even after its slot is recycled by a subsequent mint.
2. **INV-2 (Monotone attenuation / no escalation)**: Every derived capability requires `RIGHT_DERIVE` on its parent and holds only a subset of its parent's rights (`(child.rights & ~parent.rights) == 0`) with no high-bit injection outside `RIGHTS_ALL`.
3. **INV-3 (Single RUNNING process per CPU slot)**: At most one process is in `PROC_RUNNING` on the modelled CPU slot, and `cur_proc` agrees with that process (or is `-1` when idle).
4. **INV-4 (Budget and quota U64 arithmetic safety)**: `budget_rem <= budget_max`, `budget_used <= budget_max`, `budget_rem + budget_used == budget_max` (no U64 underflow/overflow wraparound), and global quota conservation holds across process kills.
5. **INV-5 (`kill_epoch` invalidation)**: Incrementing `kill_epoch` (modelling AgentGate `INQ_AGENT_KILL_EPOCH` / `os/libs/sched` agent epoch) immediately invalidates all capabilities bound to older epochs (`cap.epoch < kill_epoch`).
6. **INV-6 (Scheduler lock release on every path)**: Every scheduler entry path (timer tick, early no-switch return, idle return, yield, IPC block/signal, process kill) releases `sched_lock` before returning (`sched_lock == 0` at every quiescent state).

## Mutant Kill Evidence

To prove that every invariant check can genuinely fail and emit a counterexample, `model_check.sq` includes nine deliberate mutants covering all six invariants:

| Mutant | Fault Injected | Caught Invariant | Shortest Trace Depth |
| --- | --- | --- | --- |
| `MUT_USE_AFTER_REVOKE` | Skip generation check on active slot reuse | INV-1 | 2 (`cap_revoke -> cap_mint`) |
| `MUT_RIGHTS_ESCALATE` | Omit subset check `(clean & ~parent.rights) == 0` | INV-2 | 1 (`cap_derive_escalate`) |
| `MUT_DERIVE_NO_RIGHT` | Omit `RIGHT_DERIVE` check on parent | INV-2 | 2 (`cap_derive -> cap_derive`) |
| `MUT_DOUBLE_RUNNING` | Leave previous `cur_proc` in `PROC_RUNNING` on switch | INV-3 | 1 (`sched_yield`) |
| `MUT_IPC_PREEMPT_DOUBLE_RUN` | Leave `cur_proc` in `PROC_RUNNING` on IPC preemption | INV-3 | 2+ (`ipc_block -> ... -> ipc_signal`) |
| `MUT_BUDGET_WRAP` | Use unchecked `wrap_sub` on over-budget charge | INV-4 | 1 (`budget_overcharge`) |
| `MUT_QUOTA_LEAK_ON_KILL` | Drop `quota_held` without returning to global pool | INV-4 | 1 (`proc_kill`) |
| `MUT_STALE_EPOCH` | Skip `cap.epoch == kill_epoch` check | INV-5 | 1 (`bump_kill_epoch`) |
| `MUT_LOCK_LEAK` | Return early from `step_sched_tick` without unlock | INV-6 | 1 (`sched_tick`) |

## Configuration and Runtime Bounds

Default bounds in `siq test os/libs/kernel_core`: `num_procs = 3`, `num_caps = 4`, `num_objs = 3`, `max_depth = 5`, `max_states = 4000` (runs in ~2 seconds).

Larger explorations can be enabled via environment variables without modifying code:

- `SIQ_MC_DEPTH` (1..16)
- `SIQ_MC_MAX_STATES` (100..500000)
- `SIQ_MC_PROCS` (1..6)
- `SIQ_MC_CAPS` (1..8)
- `SIQ_MC_OBJS` (1..6)

## What This PROVES

- Within the configured finite bounds (`num_procs`, `num_caps`, `num_objs`, `max_depth`, `max_states`), **no reachable interleaving** of the modelled transitions violates INV-1 through INV-6.
- Checked U64 budget charge and refill arithmetic never underflows, overflows, or breaks conservation across all combinations of `{0, 1, 2, 3, U64_MAX-2, U64_MAX-1, U64_MAX}`.
- `os/libs/kernel_core/src/sched.sq` preserves strict 4-QoS ordering, task conservation, and U64-safe `next_wakeup_ns` across U64 deadline boundaries.
- Every invariant detector is non-vacuous: all 9 deliberate mutants are caught with concrete shortest traces.

## What This Does NOT Prove

- **Unbounded systems**: Exploration is bounded by depth, state cap, and small entity counts; bugs requiring more than `max_depth` steps or more than `num_procs`/`num_caps`/`num_objs` entities are outside the checked envelope.
- **Model-to-implementation equivalence**: The explorer checks an abstract Siqod model and `kernel_core.sched`, not the raw Ring 0 x86-64 assembly, `Ptr` volatile accesses, or hardware interrupt frames in `os/kernel/src/*.sq` (though the real code was audited alongside the model).
- **Liveness / fairness under unbounded traces**: Only safety invariants are checked; starvation freedom and bounded latency require temporal liveness/fairness checks (see `os/libs/sched/src/props.sq` for scenario-based fairness and latency checks).
- **True SMP concurrency and weak memory ordering**: The model checks a single-CPU state machine with atomic transitions, not multi-core interleavings inside a lock-free section, store-buffer reordering, or real hardware interrupt-off histograms / SAK latency.
- **Extreme timestamp wraparound in `os/libs/sched/src/kern.sq`**: `os/libs/sched/src/kern.sq` uses `wrap_add`/`wrap_mul` on signed `Int` for `rel = start + period` and merge penalty calculations; while safe for realistic monotonic virtual times, values near `Int.max_value()` are not guarded by checked arithmetic there.
