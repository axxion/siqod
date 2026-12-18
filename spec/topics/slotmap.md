# Topic: slotmap

`std.slotmap`: a generational arena (`use std.slotmap`). `SlotMap[T]` keeps values in slots and gives each a `Key` (the slot's `index` and the slot's `generation` when the value went in). Insert, get, set, replace, remove and contains are O(1); a key stays good until its value is removed, and then it is stale for good, even when a later value takes the slot (no ABA). Use it where a program keeps things by a handle that must not dangle: scene trees, graphs, entities of a game, resources, timers, callbacks. A `Map[Int, T]` with a counter works too; the arena inserts and churns about twice as fast, iterates about nine times as fast, reuses slots, and a key says when it is out of date.

```siqod run
use std.slotmap

fn main() {
    var m: slotmap.SlotMap[Str] = slotmap.SlotMap.new()
    let a = m.insert("a")
    let b = m.insert("b")
    print(m.remove(a).show())
    let c = m.insert("c")
    print("{a} {b} {c}")
    print(m.get(a).show())
    print(m.get(c).show())
    print(m)
    var hp: slotmap.SecondaryMap[Int] = slotmap.SecondaryMap.new()
    let _old = hp.insert(c, 30)
    print("{hp.get(c).show()} {hp.get(a).show()} {hp.len()}")
}
```

```output
some("a")
0v1 1v1 0v3
none
some("c")
{0v3: "c", 1v1: "b"}
some(30) none 1
```

`Key` is `Key { index, generation }` (both `Int`, public), `Eq`, `Ord` (by index, then generation), `Hash`, `Clone`, `Json`; `Show` is `0v3` (slot 0, generation 3). It does not say which map it belongs to: a key of another map is another map's key if its slot has that generation (keep one map per kind of thing, or wrap the key in a struct of its own: `struct EntityId { key: slotmap.Key }`). `Opt[Key]` is the way to say "no key".

```
SlotMap: new() with_capacity(n) with_generation_limit(n)
  insert(v)->Key  insert_with(|key| v)->Key  (the value knows its own key)
  get(k)->Opt[T]  get_or(k, d)  contains(k)  set(k, v)->Bool  replace(k, v)->Opt[T]  update(k, |v| w)->Bool  edit(k, |mut v| r)->Opt[R]
  remove(k)->Opt[T]  clear()  retain(|k, v| keep)
  keys()  values()  entries()->List[(Key, T)]  for_each(|k, v| ..)    (all in slot order)
  len() is_empty() slots() retired() is_valid()
SecondaryMap: new() insert(k, v)->Opt[T] get get_or contains update edit remove clear retain keys values entries for_each len is_empty
  prune(owner)  (drops the entries of keys that are no longer in the owner)  is_valid()
```

## Stale keys

A stale key, a made-up one (negative or large index, generation 0 or even) and a key of a map that does not have it all give `none` or `false` and change nothing; no call traps on a key (only `unwrap` on the `none` does). `set` and `update` say with their `Bool` whether the key was good; `remove` and `replace` return the value that was there.

```
let k = m.insert(7)
m.remove(k)         // some(7)
m.remove(k)         // none: the second call finds nothing, and does not remove the value that took the slot
m.get(k)            // none, also after m.insert(8) reused the slot
```

## Order

Iteration is by slot index, the same on every run and target (the interpreter, native on 1 or 8 threads, wasm, arm64, riscv64): `for e in m.entries()`, `m.for_each(..)`, `m.keys()`. The slot emptied last is used first by `insert` (so a free list is a stack; `clear` makes the next inserts use slots from the lowest index up), which means iteration order follows slot reuse, not insertion time: sort by a field of your own when order means something. `retain` and `for_each` call the closure in slot order. A closure given to `retain`, `for_each`, `update` or `insert_with` cannot change the map it is called on (E0484); collect the keys first (`for k in m.keys() { ... m.remove(k) }`) when a loop has to change it.

## Generations

A slot's generation goes up by one at each insert and each remove: odd while the slot holds a value, even while it is empty, and a key always has an odd one. It is stored as an `Int` with the limit `MAX_GENERATION` (2^32 - 1, about two billion values per slot). A slot whose next generation would pass the limit is retired: it holds nothing, is never used again (so no old key can match a new value), `retired()` counts it and `slots()` still counts it. `with_generation_limit(n)` sets a lower limit (tests, small keys); an even `n` counts as the odd number below it.

## Big values and `edit`

A closure's parameter is a borrow, so `m.update(k, |v| ...)` hands `f` a shared copy: fine for numbers, small structs and handles, and a list or `Str` inside is copied when `f` changes it. To change a value in place use `edit`: its closure takes the value as `mut` (`|mut v| ...`), the map holds no second reference to it while `f` runs, so nothing is copied (200,000 elements, 20,000 changes: 1 ms; with `update` 6.5 s). It gives `some(result)`, or `none` (`f` is not called) for a stale key; `SecondaryMap` has it too:

```
let n = world.bodies.edit(k, |mut b| {
    b.tags.push(1)
    b.tags.len()
})
```

The closure may not name the map (`E0510`: `m.edit(k, |mut v| m.len())`): the map is lent for the call, so read what you need first (`let n = m.len()`). Taking the value out with `replace` and putting it back with `set` does the same by hand.

A `SlotMap` in a field of a struct passed as `mut w: World` is changed in place the same way (no copy per call).

## Components and ECS

`SecondaryMap[T]` keeps one more value for each key of one `SlotMap`, indexed by slot, with the generation of the key it was stored under: `get(k)` is `none` when `k` is another key of that slot. An entity is the key; a kind of component is a `SecondaryMap`; a system is a function (or a `dyn System`, `siq topic dyn`) that loops over one map's `keys()` and looks the others up. `examples/ecs` does this with four systems and the stale-target case. Insert only keys of the owner: a key with index 1,000,000 makes the secondary map a million slots long (`prune(owner)` shortens it again). Storing under an older key than the entry's refuses and returns `none`, so a stale handle cannot overwrite a newer entry. The memory of a removed value's component stays until the entry is overwritten, removed or pruned: call `prune(owner)` now and then, or remove the components when you remove the entity.

## Why no dense map

`keys()`, `values()`, `entries()` and `for_each` walk the slots and skip the empty ones. With 1,000,000 slots and 1% full a walk takes about 1.3 ms (a list of the same 10,000 values 0.01 ms; `bench/perf/slotmap.sq`), so a world that is nearly empty pays for its past size. A dense map (values packed, removal moves the last value into the hole) would walk at the list's speed, but a remove then moves a value, the order of iteration depends on the history of removals, and the key-to-position table has to follow every move. The slot map keeps the order tied to the keys and costs nothing when it is mostly full, which is the case of a game's entities. For a mostly empty one, rebuild it from `entries()`: a new `SlotMap` has no holes (its keys are new).

## Traits and state

`SlotMap` and `SecondaryMap` are `Eq` and `Hash` (the whole state: slots, generations, the order the free slots are used in), `Clone`, `Show` (`{0v3: "c"}`, in slot order) and `Json` (the state itself, so a saved map gives back the same keys; hot reload keeps them). Reading `Json` does not check the text: after reading a file you did not write call `is_valid()`, which tests the lengths, the parities, the free list and the counts. A `T` that is an `Opt` loses its stored `none`s that way (`null` reads back as an empty slot, and `is_valid()` says so): wrap it in a struct.

## Cost

200,000 values, 10 rounds (`bench/perf/slotmap.sq`, Windows x86-64, least of five runs, ms; `Map[Int, Int]` in brackets): insert 6 (12), 2,000,000 gets 17 (20), 2,000,000 updates 45 (52), 1,000,000 removes with inserts 46 (89), 2,000,000 values read through `values()` 17 (151); changing 20,000 structs that hold a list, 10 times each, takes the same time (11 and 9). So a `SlotMap` costs about what a `Map` does for a lookup, less for a change of membership and for a walk, and it gives a key that cannot dangle. A key is two words; a slot is one word of generation, one `Opt[T]` and, when free, one word of the free list.
