# Topic: tasks (concurrency)

Structured concurrency: tasks live inside a scope that waits for them; there are no data races (only `Send` values cross task boundaries: plain values, `Shared[T]`, `Atomic[T]`). Waiting needs `!async`.

```siqod run
use std.task
fn work()->Int!async{
task.scope(|s|{
let a=s.spawn(||40)
let b=s.spawn(||2)
a.join()+b.join()
})
}
fn pipe()->Int!async{
let ch=task.channel()
task.scope(|s|{
s.spawn(||{
for i in 1..=3{
ch.send(i)
}
ch.close()
})
var sum=0
loop{
match ch.recv(){
some(x)=>sum+=x
none=>break
}
}
sum
})
}
print(work())
print(pipe())
```

```output
42
6
```

- `task.scope(|s| ...)` returns its closure's value after waiting for the tasks it spawned; `s` and handles cannot leave it, by any name or closure (E0540) (it may change outer `var`s; the closures it spawns hold copies, and changing an outer `var` there is E0483: return values instead); `s.spawn(|| ...)` returns a handle, `h.join()` its result; an `err` of a task nobody joins traps when the scope ends (W0023), unless the scope body answers `err` itself or `h.detach()` gave the result up. A trap (index, `unwrap` of `none`, division by zero, `panic`) in ANY task ends the program at once: status 101 and the first `error:` line of that trap; nothing else runs. `siq test` ends only the test that trapped and `--sim` prints the seed to repeat. A task that fails alone: `task.supervise(|s| ..)` (interpreter, `siq test`, `--sim`; native: `siq build --contain-traps` on x86-64 Windows and Linux, else E0526, also when only a `test` block uses it: `build` lowers tests): a child that traps neither fails the scope nor stops its siblings; `h.try_join()` gives `err(Trap{message, where, at})`, `s.failures()` counts them (and `err` results), one nobody joins is dropped, `h.join()` still fails with the trap. Never contained: stack overflow, out of memory, `deadlock`, a trap in a C callback or in an in-place change of a `Shared` (`lock`, `update_owned`, a captured heap `var`); in `read`, `update`, `modify`, `get`, `set` the value stays as it was. `!nopanic` code cannot trap (E0512); `freestanding` and `wasm` end at the first trap.
- `task.channel()`: `send(x)` (traps once closed), `try_send(x) -> Bool` (never waits: `false` when closed or, for a bounded channel, full), `is_closed()`, `recv() -> Opt` (`none` once closed and empty), `close()`. `task.channel_bounded(n)` holds at most `n` values: `send` waits while it is full.
- `task.yield_now()`, `task.sleep(ms)` (others run meanwhile; `time.sleep` stops everything: W0025), `task.select(channels)` (the first ready one in list order; `--sim` draws: do not rely on it).
- Data parallelism: `xs.par_map(f)`, `xs.par_filter(keep)`, `xs.par_reduce(init, f)` (methods of `List`, no `use`; also `task.par_map(xs, f)`; they use the cores). The list is cut by its length alone (one element a part up to 1024 elements, else 1024 parts), never by the threads: `par_map` and `par_filter` keep the order of `xs`, and `par_reduce` folds each part from `init`, then the partial results from `init` in order, so a float sum has the same bits with any `SIQ_THREADS`. `png.decode_all(files)` does a list of PNGs the same way. A trap in `f` ends the program (above), `parallel_*` too; when several threads trap together exactly one whole `error:` report is written.
- Loops over an index range (`use std.task`; `lo..hi`, `hi` not included, `0..n` written as an argument would be a stored `List`, so the loops take `lo` and `hi`). The range is cut in fixed chunks (`n/1024` rounded up, or the `_chunked` variant's `chunk`), so results do not depend on the thread count. A chunk runs its indexes in order in a plain loop, with no allocation per index.
  - `task.parallel_for(lo, hi, |i| ...)`: `f` returns `()` and must not depend on the order (it writes to a `Shared`, a channel, or an `Atomic`: one `Atomic` all threads hit is slow; prefer the next two). `task.parallel_map_range(lo, hi, |i| y) -> List[U]` is in index order.
  - `task.parallel_reduce_range(lo, hi, init, |acc, i| acc2, |a, b| c)` folds each chunk from `init`, then joins the chunk results in a tree whose shape depends only on the chunk count: a float sum has the same bits for any thread count (not the bits of a plain loop). `init` must be the identity of the join (`0` for `+`).
  - `task.parallel_find_first(lo, hi, |i| Bool) -> Opt[Int]`: the smallest hit; later chunks are not started once an earlier one hits.
  - `task.parallel_sweep(axes, |point| y) -> List[U]` evaluates every combination of a `List[List[T]]` of axes (the first slowest, lexicographic as `itertools.product`; a point is a `List[T]`); `parallel_sweep2(xs, ys, |x, y| ..)` and `parallel_sweep3` take axes of different types.
  - `parallel_for_chunked`, `parallel_map_range_chunked`, `parallel_reduce_range_chunked`, `parallel_find_first_chunked` take `chunk` after `hi` (below 1 stops the program).

```siqod run
use std.task
fn main()!async{
    let squares = task.parallel_map_range(0, 6, |i| i * i)
    print(squares)
    let sum = task.parallel_reduce_range(0, 1000000, 0.0, |acc, i| acc + 1.0 / (i.to[Float]() + 1.0), |a, b| a + b)
    print(sum)
    print(task.parallel_find_first(0, 100000, |i| i * i > 5000000).unwrap())
    print(task.parallel_sweep([[1, 2], [10, 20, 30]], |p| p[0] * 100 + p[1]))
    print(task.parallel_sweep2([1, 2], [3, 4], |a, b| a - b))
}
```

```output
[0, 1, 4, 9, 16, 25]
14.392726722865724
2237
[110, 120, 130, 210, 220, 230]
[-2, -3, -1, -2]
```

- A closure given directly as an argument may change an outer `var` while the call runs (`xs.for_each(|x| total += x)`, `task.scope`), unless the var is the receiver or another argument (E0484). A kept closure (stored, returned, `s.spawn`, in a `let`) copies it: E0483 (`Shared`). A `serve` handler may too, unless it waits (E0485).
- A program in which every task waits stops with a deadlock error.
- Plain tasks run on ONE thread in a fixed order on every target; only `par_map`/`par_filter`/`par_reduce` use the cores. `task.pool(n)` or `SIQ_THREADS=n` runs every task on `n` threads (no fixed order); `SIQ_THREADS=1` stops the pool, not `spawn_thread`. The fixed order holds when the sleeps are further apart than the jitter of the clock (`--sim`: the seed's, `siq topic sim`), and `par_*` results do not depend on the thread count. Timers are a heap (tasks wake by time, equal times by who waited first; ready sockets wake in the order their tasks waited), sockets are waited for with epoll in native x86-64 Linux programs and polled elsewhere and on the interpreter. The fakes of tests (`net.fake`, `fs.memory()`, `rand.seeded`, `time.fixed`, `io.input`) are thread-safe.
- Cancel and deadlines: `h.cancel()` stops a task where it waits; then its `defer`s and `with` ends that cannot wait run, one that waits does not (W0026). `net.group()` (`g.hold(conn)`) closes `net.Conn`s. `task.scope_fail_fast(|s| ..)` with `s.spawn(|| -> Res[U,E])` (`h.join()` is an `Opt`, `none` when cancelled; `s.failed()`) cancels the rest at the first `err` and answers it; `task.with_deadline(ms, f)` gives `Res[T, task.TimedOut]` by the scheduler's clock (virtual under `--sim`). Only a wait can be cut: a body that never waits runs on (`SIQ_THREADS` above 1 lets timers fire).
- A host loop of your own (a window, a page): `task.start(|| ...)` starts a task outside any scope (its waits are yours: `async`), `task.sys_drive()` runs the ready tasks and returns what to wait for (`deadline`, `sockets`), `h.poll()` does not wait, `h.cancel()` (`s.cancel()` for a scope) stops tasks and releases what they hold, `ch.post(x)` sends from anywhere; a lost `err` is E0544 (`siq topic jobs`).
- `Shared.new(x)`: `get()`, `set(x)`, `update(|v| new)`, `modify(|v| (new, result)) -> result` (change and result in one step: `(v+1, v)` counts), `read(|v| ..)` (no waiting inside), `lock(|mut v| ..)` (changes the value in place with no copy, gives the closure's result: `s.lock(|mut v| v.push(x))`). `Atomic.new(0)`: `load`, `store`, `add`, `swap`, `compare_exchange`: sequentially consistent on every target. Spawn, join, scope end, send/recv and `Shared` calls order what comes before and after. `siq test` fails tasks that nest `Shared` locks in opposite orders (deadlock).
- A job on a thread: `siq topic jobs`.
- Network limits: `net.connect_within(host, port, ms)`, `c.with_timeout(ms)` fail with `net.Err.Timeout`.
- `task.hub(cap, policy)`: one publisher, many subscribers with queues of at most `cap` values; `publish` never waits (`Slow.DropOldest` or `Slow.Disconnect` for a full queue), `subscribe()` gives a `Sub` with `recv()`. See `siq topic ws2`.
- `task.read_line_within(ms) -> Res[Opt[Str], io.Err]`: a line of standard input or `none` after `ms` milliseconds, while other tasks run (`err(Eof)` at the end); `task.stdin_ready() -> Bool` says whether a read would wait. Windows (pipe, file, console), Linux, macOS; the interpreter and wasm cannot ask and wait like `read_line`; a Windows console shows what is typed only after Enter.
