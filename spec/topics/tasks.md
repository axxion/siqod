# Topic: tasks (concurrency)

Structured concurrency: tasks live inside a scope that waits for them; there are no detached tasks and no data races (only `Send` values cross task boundaries: plain values, `Shared[T]`, `Atomic[T]`; not `Ref[T]`). Waiting needs `!async`.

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

- `task.scope(|s| ...)` returns its closure's value after waiting for the tasks it spawned (the closure may change outer `var`s while it runs; the closures it spawns hold copies, and changing an outer `var` in one is E0483: return values instead); `s.spawn(|| ...)` returns a handle, `h.join()` its result. A trap (index out of range, `unwrap` of `none`, division by zero, stack overflow, `panic`) in ANY task ends the whole program at once: status 101 and the first `error:` line of that trap, on the interpreter and in a native build alike. The unit of failure is the program, not the task: no other task runs on or prints after it, and no `deadlock` message hides it (a producer that trapped is named, not the consumer that waits). `siq test` ends only the test that trapped (the next one runs) and `--sim` prints the seed to repeat it. A task that fails alone: `task.supervise(|s| ..)` (interpreter, `siq test`, `--sim`; a build is E0526): a child that traps neither fails the scope nor stops its siblings; `h.try_join()` gives `err(Trap{message, where})` (first error line, function), `s.failures()` counts them, one nobody joins is dropped, `h.join()` still fails with the trap; a trap in a plain scope inside a child fails that scope. Never contained: stack overflow, out of memory, `deadlock`, a trap in a C callback or in `Shared.lock`/`update_owned` (in-place changes); in `read`, `update`, `modify`, `get`, `set` the value stays as it was. `!nopanic` code cannot trap (E0512); `freestanding` and `wasm` end at the first trap.
- `task.channel()`: `send(x)`, `recv() -> Opt` (`none` once closed and empty), `close()`. `task.channel_bounded(n)` holds at most `n` values: `send` waits while it is full (a producer cannot run ahead of its consumer).
- `task.yield_now()`, `task.sleep(ms)` (waits while other tasks run; `time.sleep` stops everything), `task.select(channels)`.
- Data parallelism: `xs.par_map(f)`, `xs.par_filter(keep)`, `xs.par_reduce(init, f)` (methods of `List`, no `use` needed; the same as `task.par_map(xs, f)`; they use the cores). The list is cut by its length alone (one element a part up to 1024 elements, else 1024 parts), never by the threads: `par_map` and `par_filter` keep the order of `xs`, and `par_reduce` folds each part from `init`, then the partial results from `init` in order, so a float sum has the same bits with any `SIQ_THREADS`. A trap in `f` ends the program, as in every task (above), for `par_map`, `par_filter`, `par_reduce` and every `parallel_*` alike. When several threads trap together (`par_map`, `parallel_for`, `SIQ_THREADS=n`) the first trap wins: exactly one whole `error:` report is written, the others write nothing. `png.decode_all(files)` decodes a list of PNGs the same way (a game's textures at the start).
- Loops over an index range, for sweeps of millions of points (`use std.task`; `lo..hi`, `hi` not included, an empty range does nothing; `0..n` written as an argument would be a stored `List`, so the loops take `lo` and `hi`). The range is cut in fixed chunks (`n/1024` rounded up, or the `_chunked` variant's `chunk`) that do not depend on the number of threads, so results are the same on 1 thread and on 64 (`SIQ_THREADS`, the interpreter, `wasm`, `--sim`). A chunk runs its indexes in order in a plain loop, with no allocation per index.
  - `task.parallel_for(lo, hi, |i| ...)`: `f` returns `()` and must not depend on the order (it writes to a `Shared`, a channel, or an `Atomic`: one `Atomic` all threads hit is slow; return results with the next two instead). `task.parallel_map_range(lo, hi, |i| y) -> List[U]` is in index order.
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
- `spawn` closures capture only `Send` values. A program in which every task waits stops with a deadlock error.
- Plain tasks (`scope`, `spawn`, channels, `select`, `sleep`, socket waits) run on ONE thread in a fixed order on every target, so a program prints what the interpreter prints; only `par_map`/`par_filter`/`par_reduce` use the cores. `task.pool(n)` or `SIQ_THREADS=n` runs every task on `n` threads (no fixed order); `SIQ_THREADS=1` means no threads at all. The fixed order holds when the sleeps are further apart than the jitter of the clock (timers follow the real clock; under `siq test --sim` the clock and the order are the seed's, `siq topic sim`), and the results of `par_*` do not depend on the thread count (a float sum has the same bits at 1 or 24). Waits cost no work per scheduling turn: timers are a heap (tasks wake by time, equal times by who waited first; ready sockets wake in the order their tasks waited), sockets are waited for with epoll in native x86-64 Linux programs and polled (linear in the sockets waited for) elsewhere and on the interpreter. The fakes of tests (`net.fake`, `fs.memory()`, `rand.seeded`, `time.fixed`, `io.input`) are safe with several threads: each operation on one is whole, whatever thread runs it (a fake `rand` is one stream the tasks share: which task gets which draw depends on the schedule).
- A host loop of your own (a window, a page): `task.start(|| ...)` starts a task outside any scope, `task.sys_drive()` runs the ready tasks and returns what to wait for (`deadline`, `sockets`), `h.poll()` is a join that does not wait, `h.cancel()` (and `s.cancel()` for a scope) stops tasks and releases what they hold, `ch.post(x)` sends from anywhere.
- `Shared.new(x)`: `get()`, `set(x)`, `update(|v| new)`, `modify(|v| (new, result)) -> result` (the change and a result in one step: `n.modify(|v| (v+1, v))` is a ticket counter), `read(|v| ..)` (no waiting inside), `lock(|mut v| ..)` (changes the value in place with no copy, gives the closure's result: `s.lock(|mut v| v.push(x))`). `Atomic.new(0)`: `load`, `store`, `add`, `swap`, `compare_exchange`.
- A job on a thread: `siq topic jobs`.
- Network waits take limits: `net.connect_within(host, port, ms)`, `c.with_timeout(ms)` fail with `net.Err.Timeout`.
- `task.hub(cap, policy)`: one publisher, many subscribers with queues of at most `cap` values; `publish` never waits (`Slow.DropOldest` or `Slow.Disconnect` for a full queue), `subscribe()` gives a `Sub` with `recv()`. See `siq topic ws2`.
- `task.read_line_within(ms) -> Res[Opt[Str], io.Err]`: a line of standard input or `none` after `ms` milliseconds, while other tasks run (`err(Eof)` at the end); `task.stdin_ready() -> Bool` says whether a read would wait. Windows (pipe, file, console), Linux, macOS; the interpreter and wasm cannot ask and wait like `read_line`; a Windows console shows what is typed only after Enter.
