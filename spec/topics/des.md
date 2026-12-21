# Topic: des

`std.des`: deterministic discrete-event simulation (`use std.des`) for hardware, network, and queueing models. The module is pure (zero effects): virtual time is `Int` nanoseconds starting at `0`, randomness comes from an internal seeded SplitMix64 generator (`des.Rng`), and simultaneous events always execute in strict insertion order (FIFO tie-breaking on `(time_ns, seq)`). Every run with the same seed produces the exact same event log and 64-bit FNV-1a `trace_hash()` across interpreter and native targets.

```siqod run
use std.des

fn main() {
    var s = des.new(42)
    let r = s.add_resource("cpu", 1)
    let _ = s.spawn("job_a", |mut sim| {
        sim.acquire(r, |mut s1| {
            let _ = s1.delay(25, |mut s2| {
                s2.inc("done", 1)
                s2.release(r)
            })
        })
    })
    let _ = s.spawn("job_b", |mut sim| {
        sim.acquire(r, |mut s1| {
            let _ = s1.delay(15, |mut s2| {
                s2.inc("done", 1)
                s2.release(r)
            })
        })
    })
    s.run()
    print("{s.now()} {s.count("done")} {s.resource_wait_hist(r).mean()}")
}
```

```output
40 2 12.5
```

## Event queue, time, and processes

- **Constructors**: `des.new(seed)` starts at `now() == 0`; `des.with_cycle(seed, period_ns)` also enables cycle mode (`period_ns > 0`).
- **Scheduling**: `schedule(at_ns, action)`, `delay(dt_ns, action)`, `spawn(name, action) -> pid`, `spawn_at(name, at_ns, action) -> pid`, `cancel(event_seq) -> Bool` (true only for a queued event, false for one that already ran). Scheduling in the past or with `dt_ns < 0` panics; a time (`now + dt`, a timeout, `cycles * period`) that does not fit `Int` stops at `Int.max`.
- **Tie-breaking**: events are ordered by `(time_ns, seq)` in a min-heap (`std.heap`). Two events scheduled for the same `time_ns` execute in the exact order they were scheduled.
- **Run and stop**: `step() -> Bool`, `run()`, `run_until(end_ns)` (advances `now()` to `end_ns` when not stopped), `run_events(max_events)`, `run_until_cond(|sim| ...)`, `stop()`, `resume()`, `is_stopped()`.
- **Cycle mode**: `set_cycle_period(period_ns)`, `cycle_period()`, `cycle()`, `delay_cycles(n, action)`, `step_cycle() -> events`, `run_cycles(n)`.
- **Process context**: `current_pid()` returns the executing process ID (`0` at top level); `process_name(pid)` returns its name.

## Resources, stores, flags, and deadlock detection

| Primitive | Operations | Notes |
|---|---|---|
| Resource (`FIFO` / `PRIORITY`) | `add_resource(name, cap)`, `add_priority_resource(name, cap)`, `try_acquire(r)`, `acquire(r, cb)`, `acquire_prio(r, prio, cb)`, `acquire_timeout(r, prio, timeout_ns, cb)`, `release(r)` | `cap >= 1`; lower `prio` served first (FIFO on ties); `timeout_ns < 0` means no timeout |
| Store (FIFO buffer) | `add_store(name, cap)`, `try_put(st, item)`, `try_get(st)`, `put(st, item, cb)`, `put_timeout(st, item, timeout_ns, cb)`, `get(st, cb)`, `get_timeout(st, timeout_ns, cb)` | `cap <= 0` is unbounded; `cb` on `get_timeout` receives `Opt[Int]` |
| Event flag | `add_flag(name)`, `is_flag_set(f)`, `set_flag(f)`, `clear_flag(f)`, `pulse_flag(f)`, `wait_flag(f, cb)`, `wait_flag_timeout(f, timeout_ns, cb)` | `set_flag` stays set; `pulse_flag` wakes current waiters in FIFO order without staying set |

- **Deadlock detection**: `detect_deadlock() -> Opt[des.Deadlock]` inspects the resource wait-for graph (waiter PID -> holder PID) and returns `some(Deadlock { cycle_pids, cycle_resources })` if a cycle exists, or `none`.

## Pure RNG, statistics, and tracing

- **Pure RNG (`des.Rng`)**: `des.rng(seed)` or `sim.rand_float()`, `rand_uniform(lo, hi)`, `rand_int(lo, hi)`, `rand_bernoulli(p)`, `rand_exp(rate)`, `rand_exp_ns(mean_ns)`, `rand_normal(mean, std_dev)`, `fork_rng()`. Uses SplitMix64 and in-tree `std.math` (`log`, `sqrt`, `cos`), so every target produces identical bits.
- **Counters and gauges**: `inc(name, delta)`, `count(name)`, `gauge_set(name, val)`, `gauge_add(name, delta)`, `gauge_val(name)`, `gauge_mean(name)`, `gauge_min(name)`, `gauge_max(name)`, plus standalone `des.TimeWeighted`.
- **Histograms**: `record_latency(name, ns)`, `latency_hist(name)`, `latency_mean(name)`, `latency_percentile(name, p)`, `latency_count(name)` backed by `std.hist`.
- **Resource & store metrics**: `resource_busy`, `resource_capacity`, `resource_queue_len`, `resource_utilization`, `resource_mean_queue_len`, `resource_wait_hist`, `resource_acquisitions`, `resource_timeouts`; `store_len`, `store_capacity`, `store_mean_len`, `store_puts`, `store_gets`, `store_put_wait_hist`, `store_get_wait_hist`.
- **Analytical helpers**: `des.mm1_theory(lambda, mu)`, `des.mmc_theory(lambda, mu, c)` returning `(rho, wq, w, lq, l)`; `des.little_law_rel_error(l, lambda, w)`, `des.check_little_law(l, lambda, w, tol)`.
- **Zero-drift replay**: `trace_hash()` maintains a running 64-bit FNV-1a fingerprint over every executed event (time, seq, kind, pid, target, detail). `enable_trace(true)` also records `List[des.TraceEvent]` retrievable via `trace()` and cleared via `clear_trace()`.

## Rules

- `std.des` is for discrete-event modelling; for randomized concurrency and fault testing of real `std.task`/`fs`/`net` code, use `siq test --sim` (`siq topic sim`).
- Never mix real clocks (`std.time`) or OS entropy (`std.rand`) inside a DES callback if you need zero-drift replay.
- `release(r)` must be called by a process holding `r` (or from top-level `pid == 0`); releasing an unheld resource panics.
