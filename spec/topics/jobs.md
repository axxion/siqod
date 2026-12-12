# Topic: jobs (work on a thread of its own)

A job that must not stall a frame (terrain chunks, a decode, a search) runs on a thread of the operating system while the caller goes on: `task.spawn_thread(|| T)` starts it and returns a `task.Thread[T]` at once. `par_map` stops its caller until the parts are done and a `spawn`ed task shares one thread; a job is neither.

```siqod run
use std.task

fn chunk(k: Int) -> Int {
    var h = k + 1
    for i in 0..1000 {
        h = (h * 31 + i) % 1000003
    }
    h
}

fn main() {
    let a = task.spawn_thread(|| chunk(1))
    let b = task.spawn_thread(|| chunk(2))
    // A frame loop asks every frame; `poll` never waits.
    var got: Opt[Int] = none
    while got.is_none() {
        got = a.poll()
    }
    print(got.unwrap())
    print(b.join())
}
```

```output
744637
751967
```

- `h.poll() -> Opt[T]` is `none` while the job runs and `some(result)` once it is done; it never waits. `h.join() -> T` waits (it stops the calling thread, so in a task use `poll`). `h.is_done()` says whether a result is ready and not yet taken.
- The result is given once: a second `poll` or `join`, from this handle or a copy of it, stops the program with `thread: the result was taken already`. Poll or join every handle: a thread ends with its job, but its slot is held until the result is taken.
- The closure captures `Send` values only (E0466), as for `s.spawn`; `Shared` and `Atomic` are how a job and the loop share state. It cannot wait: no `!async` call in it or in what it calls, and not a function whose effects are a parameter (E0488). The effects of the closure (`!e`) are those of the call.
- A trap in a job ends the program like a trap anywhere: status 101 and one `error:` report, even when several jobs trap together. A `main` that returns while a job runs ends the program at once; under `--check-leaks` the job's captured values show as a leak.
- Jobs run on several cores, whatever `SIQ_THREADS` says (`SIQ_THREADS=1` stops the pool of `par_map`, not a job). At most 64 threads run at once, the `par_*` pool's threads (one per core, started by the first `par_map`) included: past that `too many threads: at most 64 run at once` ends the program, so start a few jobs that each take many items, not one per item.
- No threads, no concurrency: the interpreter (`siq run`, `siq test`, `--sim`), `wasm` and `freestanding` run the job at the call, to its end, so `spawn_thread` takes as long as the job, `poll` finds the result at once and the results are the same as native ones. Under `--sim` the draws a job makes come in program order, so a seed repeats. A frame loop that measures frame time must be built natively (`siq build`).
- Linux programs that link C libraries run on one thread for `par_map`, but a job still gets a thread of its own: keep calls into C out of it.
- `examples/background_worker.sq` starts a job of about 60 ms every second frame under a 16 ms loop and prints the work of the worst frame (about 0.2 ms): the same job called in the frame would cost four frames.

See also `siq topic tasks` (tasks, `par_map`), `siq topic sim`.
