# Topic: deterministic simulation (`siq test --sim`)

`siq test --sim` runs each `test` block many times in a world that one number, the seed, decides: which task runs next, how long a wait takes, what the clock says, which write fails, which packet is lost. A failing run prints its seed, and `--seed N` runs it again bit for bit. It finds the bug that shows once in a thousand real runs (a race, a missing retry, an order nobody thought of) in one run of the suite, as a seed.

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

Outside `--sim`: `sim.active()` is false, `sim.pick(n)` is 0 and `sim.chance(n)` is false, so code may ask without a flag of its own.

## What the seed decides

- **The scheduler.** Whenever more than one task may run (`task.scope`, `spawn`, channels, `select`, `par_map`), the next one is picked by the seed, not the first in line. Every point where a task waits (`yield_now`, `sleep`, `recv`, `send`, `join`, a lock held by a waiting task) is a point where the order can change.
- **The clock.** `time.now`, `time.unix_millis`, `time.sleep`, `task.sleep` and the timers of the scheduler read one virtual clock that moves only when the program sleeps or every task waits for a time. A run takes no time (a test that sleeps ten seconds is over at once), and `time.elapsed` says what the program waited, to the nanosecond, the same each run. The wall clock starts at 2023-11-14. `with time = time.fixed(ms)` still replaces it inside its block.
- **Latency.** `task.sleep(ms)` lasts `ms` plus a number the seed picks from `0` to `ms / 2` (a timer that fires late, a slow answer), so two tasks that sleep about the same time meet in either order.
- **Randomness.** `std.rand` (`rand.bytes`, `rand.int`, `rand.token`, the salts of `crypto.password_hash`) and `net.sys_random` (the bytes behind keys and `netplay`'s tokens) come from the seed; `with rand = rand.seeded(n) { }` still wins inside its block.
- **The file system.** Under `--sim` only (without it `fs.memory()` never fails by chance, and `fault_rate()` of `with_faults` is 0), in `with fs = fs.memory() { }`: one write in eight fails and writes nothing (`fs.Err.Other(path, "simulated disk error")`, `append_text` too), one in sixteen is torn (a prefix of the data is stored and the write fails with `"simulated torn write"`), one read in sixteen is short (the first bytes of the file, no error).
- **A disk that loses power.** `fs.memory().with_power_loss()` records the writes, syncs, renames and `sync_dir` calls of a program; `fs.power_cut()` is the disk a restart finds (per file the last synced bytes and any subset of the later writes, torn at sectors; new and renamed names are lost until `sync_dir`), and `with_faults(kinds)` fails handle calls (`siq topic files`), `with_sector(4096)` lets an unsynced write wreck the rest of its sector. It draws from the seed only when asked.
- **The network.** In `with net = net.fake(routes) { }`: one `connect` in sixteen is `Timeout`, one in sixteen `Refused`; a reply is lost (nothing to read), cut short or delivered twice, one in twelve each.
- **Tasks over a socket.** `net.listen` under `net.fake` is a loopback inside the process: another task `connect`s to the listener (`"localhost"`, `"127.0.0.1"`, or the host it listens on) and `accept`, `read_line`, `write` and `close` work between them, in the order the seed gives the tasks. The same faults of `connect` apply; a `write` is lost with its link (a partition: that write and every later one of either end vanish, and the readers wait for their `with_timeout`, or deadlock if they set none) one in twenty-four, arrives twice one in twelve, or arrives ahead of the bytes the reader has not taken yet one in twelve. A closed end gives the other one its end after what was sent; a partitioned link gives none.
- **Your own faults.** `sim.chance(n)` (true about once in `n`) and `sim.pick(n)` (a number below `n`) draw from the same stream, so a handler of your own, a fake of a service, fails and varies by seed too.

The real file system, real sockets, the real `env` and `proc` are not simulated, and a simulated test may not touch them silently: a call that reaches one ends the test with an error that names the effect and the call (`simulated test touched the real fs: fs.sys_read("x")`; never the contents). Put them behind `fs.memory()` and `net.fake`, as without `--sim`, or allow the effect on purpose: `--sim-allow fs,net,env,proc` (any of them) or `[sim] allow = ["fs"]` in `siq.toml`. An allowed effect still counts in the trace hash (below), so a test that reads something the seed does not decide is found by `--verify`. `env` also covers the arguments and standard input; `proc` is accepted for a host that can start programs (the interpreter cannot: `std.proc` answers `Unsupported`).

## Using it

```
siq test --sim                 # each test with seeds 1 to 100
siq test --sim --sim-runs 1000 # seeds 1 to 1000
siq test --sim --seed 20       # exactly seed 20 (what a failure prints)
siq test --sim --filter claim  # as usual, only some tests
siq test --sim --verify        # every seed twice, in a second interpreter: the two must agree
siq test --sim --seed 20 --trace run.txt   # the decisions of the run, one entry a line, for a diff
siq test --sim --keep-fs out            # the memory file system of a failing seed as real files in out/seed-20 (--keep-all: every seed)
```

A test passes when every seed passes (`ok  f.sq "name" (100 seeds, 27010 us, trace 3fa9c1d27be04e55)`); the first failing seed ends it:

```
FAIL  race.sq "one worker gets the job (look, then write)": assertion failed: race(claim).len() == 1
  left: 2
  right: 1
  at race.sq:71:1
  simulated with seed 20: run it again with `siq test --sim --seed 20` (generator 2, trace 3fa9c1d27be04e55)
```

`--json` adds `"sim"` (seeds run), `"seed"` (the failing one), `"hash"`. A seed is a number from 0 to 2^63-1 and all its bits count.

**The trace hash.** Every decision of a run (each draw with its bound and answer, each clock read, each virtual sleep, each call that went to the host with its answer) goes into a 64-bit FNV hash, printed on every line of a simulated test (the one of the seed given or failing; for a sweep, of all seeds). The same seed gives the same hash. `--verify` runs each seed a second time in a second interpreter and compares the hashes and the printed text; a difference names the first entry that differs and both of its values, and means something outside the seed (a real clock or random source, a file, a socket, a state that outlives the test) decided part of the run. The generator has a version (printed with the hash). A seed means the same run only within one build of `siq`: when the bug is fixed keep the failure as a test of its own (or `--seed 20` in the build script). A run starts from nothing (clock at zero, the generator from the seed, a new scheduler): the same seed gives the same run with any other test, `--filter` or order, on any machine.

`examples/sim/race.sq`: two workers claim a job (look, wait, write); `siq test` passes, `--sim` finds the seed on which both write, and checking and writing in one step passes every seed. A file written and read back without a retry fails on a seed too.

## Rules

- Only `test` blocks are simulated. `prop` and `fuzz` blocks run once as before (they have their own seeds).
- **Per test: `@sim(once)`, `@sim(clean)`, `@sim(off)`** before a `test` (`once, clean` combine; `off` stands alone). `once`: one seed (1, or `--seed N`) for a deterministic test (a golden hash, one signature) that 100 seeds only repeat; the line says `(1 seed (@sim(once)), ...)`. `clean`: no faults (`sim.faults()` is false, `sim.chance` never true: `fs.memory()`, `with_faults` and `net.fake` never fail; `power_cut` is asked for and still follows the seed; the scheduler, clock and latency too), for a test of a strict order. `off`: not run under `--sim`, shown as `skip`, counted as `N skipped` (`"skipped":true` in JSON), never as passed: for a real socket or file. Plain `siq test` runs all. Not `if sim.active() { return }`: it tests nothing.
- `--sim` runs on the interpreter, on one thread (`--jobs` and `SIQ_THREADS` change nothing; `par_map`, `par_filter`, `par_reduce` and `task.pool` run their parts on it in the seed's order), and does not go with `--changed` or `--coverage`. Programs built natively or for wasm are never simulated: `sim.active()` is false there.
- A test must not depend on what the seed leaves open: an exact order of tasks that nothing orders is a bug the simulation finds, as is a retry loop that gives up after one try.
- Not simulated: real threads of a built program (`SIQ_THREADS`), `std.http` over real sockets, `proc`, `env`, UDP between tasks, clock skew between nodes (the first four end the test unless allowed, see above); `siq test --sim` natively.

See also: `siq topic testing` (`test`, `prop`, `with fs = ...`), `siq topic tasks` (tasks, channels, `select`), `siq topic net`.
