# Topic: order (`std.order`)

Logical time for replicas: a Lamport clock, a hybrid logical clock (Kulkarni, Demirbas and others, OPODIS 2014) and a version vector. `use std.order`. Pure: nothing here reads a clock, the physical time is an argument (`now_ms`), so the code is the same in production and under `siq test --sim`. It is not TrueTime: it gives no bound on the real time of an event, only an order that agrees with the messages, and `l` stays within a bound of the time the caller passes.

```siqod run
use std.order

fn main() {
    let a = order.hlc(100, 0)
    let b = a.send(100)
    print(b)
    print(b.receive(order.hlc(150, 3), 120, 100).unwrap())
    print(b.receive(order.hlc(900, 0), 120, 100).is_err())
    print(b.pack())
    let x = order.version_vector().incr("a").unwrap()
    let y = order.version_vector().incr("b").unwrap()
    print(x.compare(y))
    print(x.merge(y).compare(x))
}
```

```output
order.Hlc { l: 100, c: 1 }
order.Hlc { l: 150, c: 4 }
true
6553601
Concurrent
After
```

- `order.lamport(t)`: `tick()` (local or send event), `merge(remote)` (receive): above both.
- `order.hlc(l, c)`: `l` is milliseconds (0 to 2^47-1), `c` a counter (0 to 65,535); `==` and `<` compare `l` then `c`. `h.send(now_ms)` (a local or send event: `l` is the larger of the old `l` and `now_ms`, `c` counts what shares it) and `h.receive(remote, now_ms, bound_ms) -> Res[Hlc, order.Drift]` (above `h` and `remote`; a `remote.l` more than `bound_ms` ahead of `now_ms` is `err(Drift)`, with `.text()`, and the clock is not moved). Both results are above their inputs; a counter past 65,535 moves to the next millisecond.
- Forms: `h.pack()` is the 64 bits (`l` times 65,536 plus `c`; its number order is the time order), `Hlc.unpack(n)`; `h.key()` is 16 bytes big-endian (`l`, then `c`, 8 bytes each: a sort key), `Hlc.from_key(bytes)` is `none` for a wrong length or range.
- `order.version_vector()`, `version_vector_of([("a", 2)])` (a count of 0 or less is dropped); `v.get(replica)`, `v.len()`, `v.replicas()`; `v.incr(replica) -> Res[VersionVector, Int]` (a new replica past `order.MAX_REPLICAS` is `err(len)`); `v.merge(w)` is the larger count of each replica (commutative, associative, idempotent); `v.dominates(w)`; `v.compare(w)` is `order.Causal.Before | After | Equal | Concurrent`. A received vector is as large as its sender made it: check `len()` before keeping it.
- Under a clock that jumps back, an event is still ordered after what it saw (the test of three replicas with seeded jumps). Two replicas that write without seeing each other have equal or unordered times: break a tie by replica name.
