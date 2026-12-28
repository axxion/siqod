# Topic: time (`std.time`, `std.date` ISO 8601, retry, `--sim`)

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

## Dates and ISO 8601 (`std.date`, UTC)

`d.iso()` writes `2024-03-01T12:30:00Z` (`.mmm` when there are milliseconds); `date.parse` reads ISO 8601 text, with an offset converted to UTC.

```siqod run
use std.date
use std.time
let d=date.from_unix(1700000000)
print("{d.iso()} year {d.year} month {d.month} day {d.day}")
print(date.of(2024,3,1).plus(90).iso())
print(date.parse("2024-03-01T12:30:00+02:00").unwrap().iso())
with time=time.fixed(0){
print(date.now().iso())
}
```

```output
2023-11-14T22:13:20Z year 2023 month 11 day 14
2024-03-01T00:01:30Z
2024-03-01T10:30:00Z
1970-01-01T00:00:00Z
```

## Bounded parallel retry, with a fake clock

At most two jobs at once (a scope for each batch of two; tasks wait side by side; `par_map` is for CPU work), three tries each, the delay doubling. Under `time.fixed` the sleeps cost no real time and the clock shows the longest wait of each batch.

```siqod run
use std.task
use std.time
fn fetch(job:Int,attempt:Int)->Res[Int,Str]{
if attempt<job%3{
return err("busy")
}
ok(job*10)
}
fn retry(tries:Int,job:Int)->Res[Int,Str]!async{
var last:Res[Int,Str]=err("no tries")
for n in 0..tries{
last=fetch(job,n)
if last.is_ok()or n+1==tries{
break
}
task.sleep(100<<n)
}
last
}
with time=time.fixed(0){
var out=[]
for batch in [1,2,3,4,5].chunks(2){
task.scope(|s|{
let running=batch.map(|job|s.spawn(||retry(3,job).unwrap_or(-1)))
out+=running.map(_.join())
})
}
print("{out} after {time.unix_millis()} ms")
}
```

```output
[10, 20, 30, 40, 50] after 700 ms
```

## Under `--sim`

One virtual clock serves `time.now`, `time.unix_millis`, `time.sleep`, `task.sleep` and every timer. It moves only when the program sleeps or every task waits for a time, so a run takes no real time; the wall time is a fixed start plus the virtual time, so it never steps back and has no drift or suspend. Each task's sleep (not inside `time.fixed`) is made a little longer by an amount the seed picks, which is what makes two close timers meet in different orders. Clock skew between nodes and jumps of the wall clock are not simulated yet (9.361).
