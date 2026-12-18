# `sched`

The scheduler and IPC state machine of SiqodOS as a pure host library (R52 stage 4; design in `docs/design.md`, "Scheduler and IPC model").

- `kern`: the kernel path, `!noalloc !nopanic`: 64 priority levels with a ready bitmap, round robin by slice, sporadic scheduling contexts, endpoints with Call and ReplyRecv and context donation to a passive server, notifications with badges and a bound notification, timers ordered by (vt, event_seq, id), generation and epoch checked handles, O(1) kills with lazy bounded clean-up, an event ring. No clock of its own: virtual time moves in `step` and `advance_to`.
- `harness`: the test bench (scripted threads, external events, the text journal `SIQ-SCHED-JOURNAL 1`, replay diff).
- `check`: checks that count violations (state invariants, budget windows, latency, fairness).
- `scen`: scenario builders (random worlds, the display-server scenario).
- `props`: the tests, properties and mutants.

Zero `unsafe` code, zero capabilities required (`caps.allow = []`).
