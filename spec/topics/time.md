# Topic: time (`std.time`, `std.order`, `--sim`)

Four notions of time, kept apart: a monotonic clock (how long), a wall clock (what day it is), logical time (what happened before what) and simulated time (`siq test --sim`). A function that reads a clock has the effect `!time`; a test replaces the clocks with `with time = time.fixed(ms) { ... }`.

```siqod run
use std.time
use std.task

fn main() !time !async {
    with time = time.fixed(1000) {
        let start = time.now()
        task.sleep(250)
        print(time.elapsed(start).millis())
        let deadline = start.plus(time.Duration.from_millis(300))
        print(time.now() < deadline)
        time.sleep(time.Duration.from_millis(100))
        print(time.now() < deadline)
        print(time.unix_millis())
    }
}
```

```output
250
true
false
1350
```

## The four clocks

- **Monotonic**: `time.now() -> Instant`, `time.elapsed(start) -> Duration`. Only differences mean something, and it never goes back while the program runs. A `Duration` is nanoseconds (`from_nanos`, `from_millis`, `from_secs`, `nanos()`, `millis()`, `secs()`, `plus`, `minus`, may be negative). `Instant` has `since(earlier)`, `plus(d)` and `minus(d)` (a deadline is an instant), and `Instant` and `Duration` compare with `==` and `<` (an `Instant` has no `Show`: print a `Duration`). An `Instant` does not mean the same thing across processes or machines: do not store it or send it.
- **Wall**: `time.unix_millis() -> Int`, milliseconds since 1970-01-01 UTC, with no error bound. It is what the operating system says: it can step backwards or forwards when someone sets the date or a time service corrects it, and a server may smear a leap second over a day; it knows nothing of leap seconds. Use it for dates and log lines, never to measure a span.
- **Logical**: `std.order` (`siq topic order`): `Lamport`, `Hlc` (hybrid logical clock) and `VersionVector` order what messages order. It is pure: the caller passes the wall time, `h = h.send(time.unix_millis())`, so the same code runs natively and under `--sim`. It is not TrueTime.
- **Simulated**: `siq test --sim` (`siq topic sim`) runs the program on one virtual clock.

## What stops

`time.sleep(d)` stops the whole program. `task.sleep(ms)` stops one task and the others run; `task.with_deadline(ms, f)` and the time limits of `std.net`, `std.http` and `std.ws` count milliseconds of the scheduler's clock. A body that never waits is not stopped by a deadline (`siq topic tasks`).

## What the monotonic clock does while the machine sleeps

It is not specified, and differs by target: on Linux it stops while the machine is suspended, on Windows it follows the performance counter, on macOS it is the system's `CLOCK_MONOTONIC`, and wasm and the interpreter use the host's clock. A program that must count time spent asleep keeps the wall time as well and compares the two. Every target reads the clock at a cost of a system call or a counter read: do not read it in the innermost loop of a program that is measured in nanoseconds.

## Fakes

- `with time = time.fixed(ms) { ... }` makes `time.now` (as `ms` times a million nanoseconds), `time.unix_millis`, `time.sleep`, `task.sleep`, `task.with_deadline` and the time limits of the library read one clock that stands still until the program sleeps. `time.sleep` moves it on without waiting, and when every task waits for a time the scheduler moves it to the first of them, so a test that waits a second takes no time and gives the same answer on every run, on the interpreter, natively and on wasm. `std.tls` checks certificate dates against it.
- A wait for a socket is the system's and takes real time, and that time (whole milliseconds) is added to the clock: a time limit that sits beside it (a `net` timeout) comes due after the time it names, and `time.unix_millis` has moved by as much. Such a run is not exact to the millisecond. Test network timeouts with `net.fake` (`siq topic net`) under `--sim`.
- Only `time.fixed` can be installed, and it cannot step backwards: write a clock jump as a different `now_ms` argument of `std.order`.

## Under `--sim`

One virtual clock serves `time.now`, `time.unix_millis`, `time.sleep`, `task.sleep` and every timer. It moves only when the program sleeps or every task waits for a time, so a run takes no real time; the wall time is a fixed start plus the virtual time, so it never steps back and has no drift or suspend. Each task's sleep is made a little longer by an amount the seed picks, which is what makes two close timers meet in different orders. Clock skew between nodes and jumps of the wall clock are not simulated yet (9.361).
