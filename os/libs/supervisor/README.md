# `supervisor`

Pure Siqod process supervision state machine (`decide(state, event) -> actions`) for SiqodOS `init`:
- Sliding-window restart limit (`window_ticks`, `max_restarts`)
- Deterministic exponential backoff (zero jitter for `--sim` reproducibility)
- Escalation (`Action.Escalate`) when restart budget is exhausted
- Dependency ordering (`deps` must reach `Running` or `Done` before dependents start)
- Generation counter (`gen`) rejecting stale exit/fault/heartbeat events from prior instances
- Watchdog hang detection via `Event.Tick(now)`
