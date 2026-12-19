# Topic: benchmarks (`bench` blocks, `siq bench`)

A `bench` block times a piece of code the way a `test` block checks it. Put it beside the code; `siq test` leaves it alone, `siq check` checks its body, `siq bench` builds the program natively and runs every block (of every module of a package).

```siqod
fn sum_to(n:Int)->Int{
var s=0
for i in 0..n{
s+=i*i%7
}
s
}
bench"sum of 1000"{
bench.black_box(sum_to(bench.black_box(1000)))
}
test"sum"{
assert sum_to(10)==19
}
print(sum_to(10))
```

```output
19
```

- The body is **one iteration**; the compiler runs it `n` times in a loop and picks `n` so that a batch takes about two milliseconds. Setup that must not be timed goes in a function the body calls once per iteration cheaply, or in a `const`.
- **`bench.black_box(x)`** returns `x` and hides it from the optimizer. Without it a computation whose result is unused, or that does not depend on anything that changes, is removed or done once: a benchmark of 0.3 ns is that. Wrap the result *and* an input that would otherwise be a constant, as above.
- A benchmark is warmed up for 30 ms, then timed in batches for 400 ms (`--millis N`); the per-iteration times of the batches give the report.

```
siq bench [FILE|DIR] [--filter NAME]... [--list] [--json] [--millis N] [--save NAME] [--compare NAME] [--fail]
```

```
sum of 1000: 871.689 ns/op (min 866.855, p95 901.524, mad 2.090; 2296 x 199); 0.00 allocs/op, 0.07 bytes/op; 19022 instr/op, 5046 cycles/op (IPC 3.77), 1.06 branch-miss/op, 0.10 cache-miss/op
```

- **median** is the number to quote; **min** is the cost without the machine's noise (noise only adds time); **p95** the slow end; **mad** (median absolute deviation) the spread: a `mad` above 5% of the median means the machine was busy, run it again. `2296 x 199` is the iterations in a batch and the batches. `allocs/op` and `bytes/op` are what the allocator was asked for per iteration (a `List` grown by `push` to 100 elements is 6 allocations).
- **Hardware counters** (`instr/op`, `cycles/op`, `IPC`, `branch-miss/op`, `cache-miss/op`; the median over the batches, user space only, the cost of reading them taken off): **instructions retired are the number to compare**, because they do not move when the machine is busy while the time moves by tens of percent (two runs of one binary agreed within 0.01% where measured). Linux has all four (`perf_event_open`, allowed by `kernel.perf_event_paranoid` 2), macOS instructions and cycles (`proc_pid_rusage`), Windows cycles only. Where the system has none (a virtual machine without a counter unit, a locked-down kernel) the line says `counters n/a` and a `note:` on standard error says why; the numbers then are the time's alone. Counters count the compiled body, so they also move with the optimizer.
- `--filter NAME` (a part of the name, or a glob with `*` and `?`, repeatable) runs some; `--list` names them.
- **`--save NAME`** writes `target/bench/NAME.json`; **`--compare NAME`** reads it and adds `vs baseline X ns/op: +98.8% regression` to each line (`change_pct` and `verdict` in `--json`). **With instructions on both sides the verdict goes by them**: `regression` when the count grew by more than 2%, `improvement` when it fell by more than 2%, otherwise `same`, whatever the time did (`verdict_by` says `instructions`, the time's own verdict is `time_verdict`). Without them (a baseline made without counters, or a system with none) the verdict is `regression` or `improvement` only when the two intervals (from the fastest batch to the median plus three scaled deviations, at least 2%) do not overlap; otherwise `same`, whatever the percentage. `--fail` ends with status 1 when any benchmark regressed, for a script.
- `--json` prints `{"benches": [{name, median_ns, min_ns, p95_ns, mad_ns, mean_ns, iters, samples, allocs_per_op, bytes_per_op, instructions_per_op, cycles_per_op, branch_misses_per_op, cache_misses_per_op, ipc (each `null` where the system has none), baseline_ns?, change_pct?, verdict?, verdict_by?, time_verdict?, baseline_instructions_per_op?, instructions_change_pct?}], "regressions": N}`.

To find out *where* a whole program spends its time rather than how long a function takes, use `siq profile` (`siq topic profile`).

## A distribution, not one number (`std.hist`)

This sheet is where `std.hist` is documented (`use std.hist`; `siq topic hist` shows this sheet).

`hist.new()` is a log-linear histogram of non-negative `Int`s (latencies in ns, sizes): `h.record(v)` allocates nothing (about 6 ns), `h.percentile(p)` is the nearest-rank value at percentile `p`, taken as the top of its bucket: never below the true value and above it by less than `hist.width(5, v)` (exact below 32, then at most 1/32 of the value; `hist.with_bits(b)` for 1/2^b, b up to 10). One histogram a thread, then `a.merge(b)` in any order (or `hist.merge_all(list)`) gives the histogram of everything. `h.count()`, `min`, `max`, `sum`, `mean`, `buckets()` and `h.sketch(rows, width)` (text humps, so two modes show as two) say the rest. A counter and the count stop at the largest `Int` (no trap); `hist.width(bits, v)` panics for `bits` outside 1 to 10, as `with_bits` does.
