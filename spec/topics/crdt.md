# Topic: crdt (`std.crdt`)

State-based replicated types: `join` is idempotent, commutative and associative, so replicas that send their whole state to each other, in any order, twice, or late, are equal once every state has reached every replica. `use std.crdt` (times come from `std.order`; nothing here reads a clock or a network). Four types and one trait, no delta-state, no operation-based, no text or JSON document type: a program that needs those brings its own.

```siqod run
use std.crdt
use std.order

fn main() {
    let a = crdt.gcounter().incr("a", 2)
    let b = crdt.gcounter().incr("b", 5)
    print(a.join(b).value())
    print(a.join(b) == b.join(a))
    let p = crdt.pncounter().add("a", 10).add("a", -3)
    print(p.value())
    let r1 = crdt.lww("x", order.hlc(5, 0), "a")
    let r2 = crdt.lww("y", order.hlc(5, 0), "b")
    print(r1.join(r2).get())
    let s1 = crdt.orset().add("a", 1)
    let s2 = s1.remove("a", 1)
    let s3 = s1.add("b", 1)
    print(s2.join(s3).items())
}
```

```output
7
true
7
y
[1]
```

- `trait crdt.Join { fn join(self, other: Self) -> Self }`: a replica keeps `state = state.join(received)`.
- `GCounter` (`crdt.gcounter()`, `incr(replica, by)`, `value()`): one count per replica, the sum is the value; a replica raises only its own. `PNCounter` (`crdt.pncounter()`, `add(replica, delta)`, `value()`): two of them, up and down.
- `LwwRegister[T]` (`crdt.lww(value, hlc, replica)`, `get()`, `set(value, hlc, replica)`): the larger `(hlc, replica)` wins, the replica name only breaks a tie. A concurrent write is lost, and a replica whose clock runs ahead wins every race until the others catch up (the time is the caller's: `siq topic order`).
- `OrSet[T]` (`crdt.orset()`, `add(replica, x)`, `remove(replica, x)`, `contains`, `items()`, `len()`; `T` has `==` and `Json`): every add has a tag (replica and its count), a `remove` marks the tags it has seen, so an add that a remove did not see stays (the example above: `[1]`). Marks only grow: `compact(stable)` drops those every replica has seen (`stable` is the smallest `seen_events()` of all replicas), and is safe only when no older state can still arrive, because an add that comes after its mark is gone comes back.
- Forms: `@derive(Json)` on every type; `json.encode(x)` and `json.decode`; CBOR through `cbor.from_json(json.to_value(x))` and `cbor.to_json`. Equal replicas have equal encodings.
- Tested, not proved: the laws of `join` are `prop` blocks (the prover has no map theory); the example `examples/sim/gossip.sq` runs five replicas under duplication, reordering and a partition that heals, and finds a join that is not commutative on ties within 200 seeds.
