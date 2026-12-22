# Topic: deterministic simulation (`siq test --sim`)

`siq test --sim` runs each `test` block many times in a world that one number, the seed, decides: which task runs next, how long a wait takes, what the clock says, which write fails, which packet is lost. A failing run prints its seed; `--seed N` runs it again bit for bit.

```siqod run
use std.sim
use std.task
fn main(){
print(sim.active())
print(sim.pick(10))
print(sim.chance(2))
}
```

```output
false
0
false
```

Outside `--sim`, `sim.active()` is false, `sim.pick(n)` is 0 and `sim.chance(n)` is false: code may ask without a flag.

## What the seed decides

- **The scheduler.** When more than one task may run, the seed picks the next, not the first in line. Every point where a task waits (`yield_now`, `sleep`, `recv`, `send`, `join`, a lock held by a waiting task) is a point where the order can change.
- **The clock.** `time.now`, `time.unix_millis`, `time.sleep`, `task.sleep` and the scheduler's timers read one virtual clock that moves only when the program sleeps or every task waits for a time. A run takes no time; `time.elapsed` says what the program waited, to the nanosecond. The wall clock starts at 2023-11-14. `with time = time.fixed(ms)` still replaces it inside its block; `std.tls` checks certificate dates by the clock in force.
- **Latency.** `task.sleep(ms)` lasts `ms` plus a number the seed picks from `0` to `ms / 2`, so two tasks that sleep alike meet in either order.
- **Randomness.** `std.rand` (`rand.bytes`, `rand.int`, `rand.token`, the salts of `crypto.password_hash`) and `net.sys_random` come from the seed; `with rand = rand.seeded(n){}` still wins.
- **The file system.** Under `--sim` only (without it `fs.memory()` never fails by chance, and `fault_rate()` of `with_faults` is 0), in `with fs = fs.memory(){}`: one write in eight fails and writes nothing (`fs.Err.Other(path, "simulated disk error")`, `append_text` too), one in sixteen is torn (a prefix is stored and the write fails with `"simulated torn write"`), one read in sixteen is short (the first bytes, no error). `with_faults(0)` does not end these; `@sim(clean)` does.
- **A disk that loses power.** `fs.memory().with_power_loss()` records the writes, syncs, renames and `sync_dir` calls of a program; `fs.power_cut()` is the disk a restart finds (per file the last synced bytes and any subset of the later writes, torn at sectors; new and renamed names are lost until `sync_dir`), and `with_faults(kinds)` fails handle calls (`siq topic files`), `with_sector(4096)` lets an unsynced write wreck its sector.
- **The network.** In `with net = net.fake(routes){}`: one `connect` in sixteen is `Timeout`, one in sixteen `Refused`; a reply is lost, cut short or delivered twice, one in twelve each.
- **Tasks over a socket.** `net.listen` under `net.fake` is a loopback inside the process: another task `connect`s to the listener (`"localhost"`, `"127.0.0.1"`, or its host) and `accept`, `read_line`, `write` and `close` work between them. The same faults of `connect` apply; a `write` is lost with its link (a partition: it and every later write of either end vanish; readers wait for their `with_timeout`, or deadlock) one in twenty-four, arrives twice one in twelve, or ahead of bytes not yet read one in twelve. A closed end gives the other its end after what was sent; a partitioned link none. A client is `127.0.0.1:` and a port from 32768 up, the next for each connection (`peer_addr()`): the same in every run of a seed.
- **Overlapping steps (`--sim-race`).** Natively tasks step on several threads; here a step is one unit unless asked, so no seed cancels a task mid-step or closes a channel while a receiver parks. With `--sim-race`, where a step takes the scheduler (the real lock points of `std.task`, and the cancel flag's) the seed may first run a whole step of another task (3 deep at most) or let the clock reach a timer within 20 ms. Cancel, deadline, close and bounded-channel races show as seeds that replay (`--seed N --sim-race`). Slower; atomics' memory order is not modelled.
- **Your own faults.** `sim.chance(n)` (true about once in `n`) and `sim.pick(n)` (a number below `n`) draw from the same stream, for your own fake services.

The real file system, sockets, `env` and `proc` are not simulated, and a test may not touch them silently: a call that reaches one ends the test with an error that names the effect and the call (`simulated test touched the real fs: fs.sys_read("x")`; never the contents). Fake them (`fs.memory()`, `net.fake`) or allow the effect on purpose: `--sim-allow fs,net,env,proc` (any of them) or `[sim] allow = ["fs"]` in `siq.toml`. An allowed effect still counts in the trace hash (below), so `--verify` finds a test that reads what the seed does not decide. `env` also covers arguments and standard input; the interpreter cannot start programs (`std.proc` answers `Unsupported`).

## Using it

```
siq test --sim                 # each test with seeds 1 to 100
siq test --sim --sim-runs 1000 # seeds 1 to 1000
siq test --sim --seed 20       # exactly seed 20 (what a failure prints)
siq test --sim --filter claim  # as usual, only some tests
siq test --sim --verify        # every seed twice, in a second interpreter: the two must agree
siq test --sim --seed 20 --trace run.txt   # the decisions of the run, one entry a line, for a diff
siq test --sim --keep-fs out            # a failing seed's memory file system as files in out/seed-20 (--keep-all: all)
siq test --sim --sim-race      # steps of tasks overlap, as on threads (below)
```

A test passes when every seed passes (`ok  f.sq "name" (100 seeds, 27010 us, trace 3fa9c1d27be04e55)`); the first failing seed ends it:

```
FAIL  race.sq "one worker gets the job (look, then write)": assertion failed: race(claim).len() == 1
  left: 2
  right: 1
  at race.sq:71:1
  simulated with seed 20: run it again with `siq test --sim --seed 20` (generator 2, trace 3fa9c1d27be04e55)
```

`--json` adds `"sim"`, `"seed"` (the failing one), `"hash"`. A seed is a number from 0 to 2^63-1.

**The trace hash.** Every decision of a run (each draw with its bound and answer, clock read, virtual sleep, and call to the host with its answer) goes into a 64-bit FNV hash, printed on every line of a simulated test (of the seed given or failing; for a sweep, of all). The same seed gives the same hash. `--verify` runs each seed again in a second interpreter and compares hashes and printed text; a difference names the first entry that differs, with both values, and means something outside the seed (a real clock or random source, a file, a socket, a state that outlives the test) decided part of the run. The generator has a version (printed with the hash). A seed means the same run only within one build of `siq`: when the bug is fixed keep the failure as a test of its own. A run starts from nothing: the same seed gives the same run with any other test, `--filter` or order, on any machine.

`examples/sim/race.sq`: `siq test` passes, `--sim` finds the seed on which two workers both claim a job.

## Rules

- Only `test` blocks are simulated. `prop` and `fuzz` blocks run once as before (they have their own seeds).
- **Per test: `@sim(once)`, `(clean)`, `(off)`** before a `test` (`once, clean` combine; `off` stands alone). `once`: one seed (1, or `--seed N`) for a deterministic test that 100 seeds only repeat. `clean`: no faults (`sim.faults()` is false, `sim.chance` never true: `fs.memory()`, `with_faults` and `net.fake` never fail; `power_cut` still follows the seed, so do the scheduler, clock and latency), for a test of a strict order. `off`: not run under `--sim`, shown as `skip`, counted as `N skipped` (`"skipped":true` in JSON), never as passed: for a real socket or file. Plain `siq test` runs all. Not `if sim.active(){return}`: it tests nothing.
- `--sim` runs one thread (`--jobs` and `SIQ_THREADS` change nothing; `par_map` and `task.pool` run their parts on it in the seed's order), and does not go with `--changed` or `--coverage`.
- **Built programs.** Simulated only if built with `siq build --sim` (Windows, Linux, macOS, `wasm`): run with `SIQ_SIM_SEED=N` (required; `SIQ_SIM_CLEAN=1`, `SIQ_SIM_RACE=1`; native: `SIQ_SIM_REPORT=1` writes the trace hash). Same seed, same run as the interpreter. A real file, socket, env, process, C call or `asm` traps. `siq test --sim --native` runs the tests so (no `--sim-allow`, `--trace`, `--keep-fs`).
- Do not depend on host limits (9.360): where recursion traps differs by backend; `List.with_capacity` from 2^40 is `out of memory` everywhere; `Ptr.addr` is synthetic when interpreted. `--sim` adds none.
- Not simulated: real threads of a built program (`SIQ_THREADS`; `--sim-race` models them), `std.http` over real sockets, `proc`, `env`, UDP between tasks, clock skew between nodes (the first four end the test unless allowed).

See also: `siq topic testing` (`test`, `prop`, `with fs = ...`), `siq topic tasks` (tasks, channels, `select`), `siq topic net`.
