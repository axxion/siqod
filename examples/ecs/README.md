# ecs

A small entity-component world on `std.slotmap`, headless: entities are `Key`s of a `SlotMap`, each kind of component is a `SecondaryMap` under the same keys, and the systems are `dyn System` values run in order every tick.

| File | What it is |
|---|---|
| `ecs.sq` | The world, four systems (`Move`, `Chase`, `Burn`, `Reap`) and a scripted run of eight ticks: `siq run ecs.sq`. |
| `expected.txt` | The lines it prints, the same on the interpreter, in a native program (1, 2 and 8 threads) and on wasm (`compiler/tests/slotmap.rs`). |

What it shows: a despawned entity's slot is used again by the next spawn (`moss` takes the rock's slot as `0v3`), and the key a chaser kept for the rock (`0v1`) finds nothing instead of the new entity, so the wolf loses its target rather than following the moss. Iterating a `SecondaryMap` is in slot order, so the systems act in the same order on every target. `siq topic slotmap` has the whole API.
