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
- Jobs run on several cores, whatever `SIQ_THREADS` says (`SIQ_THREADS=1` stops the pool of `par_map`, not a job). At most 64 threads run at once, the `par_*` pool's threads (one per core, started by the first `par_map`) included: past that `too many threads: at most 64 run at once` ends the program (a job holds its place until its result is taken), so start a few jobs that each take many items, not one per item.
- No threads, no concurrency: the interpreter (`siq run`, `siq test`, `--sim`), `wasm` and `freestanding` run the job at the call, to its end (the interpreter keeps the 64-job limit, so the 65th job with an untaken result traps as natively; with no `par_*` threads it may accept what a native program using `par_map` refuses; `wasm` and `freestanding` have no limit), so `spawn_thread` takes as long as the job, `poll` finds the result at once and the results are the same as native ones. Under `--sim` the draws a job makes come in program order, so a seed repeats. A frame loop that measures frame time must be built natively (`siq build`).
- Linux programs that link C libraries get their threads from the C library (`pthread_create`), so jobs, `par_map` and calls into C work on any of them. Android programs run `par_map` on one thread.
- `examples/background_worker.sq` starts a job of about 60 ms every second frame under a 16 ms loop and prints the work of the worst frame (about 0.2 ms): the same job called in the frame would cost four frames.
- An `err` is not lost. A handle whose result holds a `Res` and that is dropped, never read or given to `let _` is E0544: take the result and handle it, or give it up with `h.detach()` (a `Thread`, a `Job`, the handle of any task; it runs on, and a later `join` or `poll` stops the program). What the check cannot see fails at the end: when `main` or a test returns and nobody took the `err` of a job or of a `task.start` task, the program stops with ``a task or job started outside a scope returned `err` and nobody took its result``, unless `main` returns an `err` itself. The `err` may be anywhere in the result (a tuple, list, `Opt`, struct). The end waits up to 5 s for a job that still runs; one that goes on, or a `task.start` task that has not ended, stops the program too when its result can hold an `err`. Not seen: a program that ends by `proc.exit` or never, a page (its `main` returns while its tasks go on). `pool.close()` does not trap for it: the handles still live.

## A pool of workers for many jobs

A hundred chunks must not be a hundred threads: `let pool = task.job_pool(n)` (`task.job_pool_cores()`: one worker per core) makes a pool the program owns (the library has no global one), and `pool.submit(|| T) -> task.Job[T]` queues a job and returns at once.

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
    let pool = task.job_pool(4)
    var jobs: List[task.Job[Int]] = []
    for k in 0..100 {
        jobs.push(pool.submit(|| chunk(k)))
    }
    var sum = 0
    for j in jobs {
        sum += j.join()
    }
    pool.close()
    print(sum)
}
```

```output
46014008
```

- At most `n` jobs run at a time (1 or more; more than 32 is 32, as the 64 threads of the program are shared with `par_*` and `spawn_thread`: `job_pool_cores()` takes what the `par_*` pool, one thread per core, leaves, less 4); the others wait in the queue and start in the order submitted, so 200 jobs through 4 workers never meet `too many threads`. A worker thread is made when a job comes and none of the `n` is free, and ends when the queue is empty: an idle pool holds no thread, and one that runs dry again and again does not pile up slots (ended workers are joined by the next `submit`).
- `Job[T]` has `poll`, `join` and `is_done` as `Thread[T]` does (`poll` never waits, the result is given once). `pool.queued()` is the number of jobs not started. `pool.close()` waits for every job submitted and joins the workers, and so does `with pool { ... }` on every way out of the block; a `submit` after `close` stops the program (`job pool: submit after close`). A pool works without `close` and the program ends at once with jobs still queued, as with `spawn_thread`, but `--check-leaks` then reports the ended worker threads that nothing joined.
- The closure follows the rule of `spawn_thread`: `Send` captures (E0466), no wait (E0488), a trap ends the program with one report. A job may submit to its pool, but when every running thread of the pool waits in `join` for a job of the pool the program stops with ``deadlock: every thread of the job pool waits in `join` for a job of the pool`` (a `join` of a job queued behind the caller on a full pool); so does a job that closes its own pool. Copies of a pool are handles to one pool; call `close` after the last `submit`.
- The interpreter, `--sim` and `wasm` run a job at the `submit`, in program order: results and the draws of a seed repeat. `examples/chunk_queue.sq` queues 100 chunks of about 60 ms under a 16 ms loop (worst frame work about 0.7 ms with 24 workers, the submits included).
- Not there: stopping a job (`cancel`), priorities, a bound on the queue.
- Which thread ran a job: `task.worker_id() -> Int` is 0 on the main thread and else the thread's slot (1 to 64; threads that run at once differ, a slot is used again after its thread ended); it works in `spawn_thread`, pool jobs and `par_map` parts. A test that a pool really runs side by side collects the ids its jobs see (jobs of about a millisecond each, so that one worker cannot take them all) and asserts that there are several and none is 0, never which job got which: natively that follows the system's scheduling. The interpreter, `--sim` (the same in every run of a seed), `wasm` and `freestanding` have one thread and always say 0.

See also `siq topic tasks` (tasks, `par_map`), `siq topic sim`.
