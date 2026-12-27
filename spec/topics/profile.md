# Topic: profiling a program (`siq profile`)

`siq profile PROGRAM [ARGS]` builds the program natively with a sampling profiler, runs it with ARGS and reports where the time went. Use it when a whole program is slow and you do not know where; to compare two versions of one function use `siq topic bench`. The program's own output goes to standard error, the report to standard output; the status is the program's when it failed (the profile of a program that trapped is still written).

```
siq profile app.sq                 # text: functions by self and total time, hottest lines
siq profile --json app.sq          # the same for a program to read (below)
siq profile --folded app.sq        # collapsed stacks: "main;parse;next_token 412", for flamegraph.pl and the like
siq profile --svg -o flame.svg app.sq   # a flame graph, one self-contained SVG (width = share of samples; hover for names)
siq profile --callers parse app.sq # who calls `parse` and what it calls
siq profile --seconds 10 game.sq   # ends a program that never ends (a window, a server) after 10 s of running time
siq profile --allocs app.sq        # also count allocations and bytes, and charge them to the functions (the allocator counts: a little slower)
siq profile --budget 16.7 game.sq  # the frame budget in ms for the frame-time report
```

Options before the program belong to `siq profile`; everything after the program name goes to the program (`siq profile --json game.sq --level 3`), without the first `--`. `--ceiling` is refused here (it belongs to `siq run` and `siq test`); a program that takes such an option gets it after `--`.

## Reading the report

```
profile of app.sq: 912 samples in 0.9 s (about 1000 a second), 1 thread(s)

   self  total  function
  71.4%  71.4%  lex  (lexer.sq:41)
  12.0%  83.6%  parse  (parser.sq:88)
   0.0%  99.9%  main
```

- **self** is the share of samples that were in the function itself; **total** adds what it called. Optimise the largest *self* first: that is where the time is spent. A function with a big total and no self time only calls what is hot: go to its callees (`--callers NAME`).
- The line is where the sampler saw the function: a sample is taken where a function starts and where a loop begins again, so the line of a hot function is its hot loop. Time in straight-line code between polls is counted at the next poll; a short function that is called a million times shows as the loop that calls it. The library has names but no lines (`list.push (?:0)` says `List.push` is hot: look at who calls it too often).
- Decide from the shape: one function above 50% self is the target; a flat profile (nothing above 10%) means the algorithm or the data layout is the problem, not a function; a library function high up (`List.push`, `Map.insert`, string concatenation) means too many calls or copies at the caller; with `--allocs`, allocations per frame or per item above a few mean building values in a loop that could be built once.
- The profile is of the optimised program (inlined calls are credited to the function they were inlined into, or by name where the inliner left the name: `--opt=fold,params,branch,cfg,dce,sroa,loop,pure,memo` keeps every function apart). Sample after a change with the same input to see whether it helped; a change under 10% of the total self time of its function is noise.

## Hardware counters

The line `counters: 5.7 G instructions, 1.9 G cycles (IPC 2.86), 31.3 k branch misses (0.005 per 1000 instructions), ...` is what the processor counted for the whole run (threads included), next to the time: IPC under 1 means the program waits for memory or mispredicts, above 3 it is doing instructions, so look at the algorithm. Linux has all four, macOS instructions and cycles, Windows cycles; elsewhere (a virtual machine without a counter unit) the line says `counters: n/a`. The profiled build executes the polls too, so its instruction count is higher than a plain build's: compare counts with `siq bench`, not across the two. See `siq topic bench`.

## JSON (stable shape)

`samples`, `duration_ms`, `interval_us`, `rate_hz`, `threads` (`[{thread, samples}]`, thread 1 is the first one seen), `allocations` (`{count, bytes}` or `null`), `alloc_functions` (`null`, or `{samples, count, bytes, functions: [{name, self_count, self_bytes, total_count, total_bytes, file, line}]}` by own allocations, 100 at most), `counters` (`{instructions, cycles, branch_misses, cache_misses, ipc}` with `null` for what the system lacks, or `null`), `functions` (`[{name, self, self_pct, total, total_pct, file, line}]` by self), `lines` (`[{function, file, line, self, self_pct}]`, 100 at most), `edges` (`[{caller, callee, count}]`), `frames` (`null` or `{count, p50_ms, p95_ms, p99_ms, max_ms, budget_ms, over_budget}`).

## Allocations by function

With `--allocs` the report has a table `allocations by function`: what each function allocated itself (`allocs`, `bytes`, `self`) and with what it called (`total allocs`, `total bytes`); `--top N` sets the rows, `alloc_functions` is the JSON. It is a sample, not a trace: the allocator notes one allocation in about 256 of those so far (all of the first few hundred, then fewer: about 2,500 notes for a million allocations) and the next poll of the program puts down the stack, with the allocations and bytes the note stands for. The numbers are right on average: the total is within a few percent, and a function that makes under a thousandth of the allocations may be missing. An allocation is charged to the function whose poll comes next, usually the one that made it; a small function with no loop and no call has no poll, so its allocations go to its caller or to the next function called (`List.map` after a list literal of its caller). `allocations` keeps the exact totals. A few percent more time in a program that allocates all the time. Threads are included (each thread's notes are its own).

## Frames and threads

A program that runs `window.frame_loop` (or `fixed_step`) also reports the frame times: count, median, 95th and 99th percentile, the worst and how many were over the budget. A loop of your own can call `prof.frame(micros)` once per frame, with the microsecond the frame starts at (it costs nothing in a program that is not profiled). Every thread is sampled for about a millisecond of its own running, so a program with workers shows `threads: thread 1: 5%, thread 2: 47%, ...`; idle workers that spin in a scheduler loop are samples too (`SIQ_THREADS=1` runs the workers' work on one thread for a cleaner picture).

## What it costs, and what it cannot see

The program runs with a counter check at every function entry (not in the smallest leaf functions) and loop head: about 3 to 15% on loops and data structures, up to 50% on a program that is nothing but tiny recursive calls (`fib`), and about the same in a program with threads (each thread has a counter of its own). There is no signal and no debugger: it works the same on Windows, Linux and macOS and needs no rights. A function that runs a long time with no loop and no call (straight-line code, a long `asm` block) is not seen until it ends. Time spent waiting in the operating system (sleeping, reading a file or a socket) is not sampled: the profile is of the CPU time the program used.

`SIQ_PROFILE_OUT` and `SIQ_PROFILE_SECONDS` are what `siq profile` sets for the program it builds; the raw profile stays in `target/profile/last.profile` of the package (or the directory of the file).
