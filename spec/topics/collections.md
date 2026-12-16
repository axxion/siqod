# Topic: collections

`List[T]`, `Map[K,V]`, `Set[T]`, `Bytes`, `Buf[T]`. Maps and sets go by key order (`K`, `T` need `Ord`: a struct or enum key needs `@derive(Eq, Ord)`, E0428 offers it), and so is every walk over them: `for`, `keys()`, `values()` and the printed form go in key order, every run (`OrdMap`: insertion order). Tuple keys work (`seen.insert((y,x))`).

```siqod run
var xs=[5,3,8,1]
xs.push(9)
let words=["b","a","b","c","b"]
let counts=words.counts()
var m:Map[Str,Int]=Map.new()
m["x"]=1
m["x"]+=2
var seen:Set[(Int,Int)]=Set.new()
seen.insert((1,2))
print(xs.sorted())
print(xs.map(_*2).filter(_>8).sum())
print(counts["b"])
print(m.get("x").show())
print(m.get("y").show())
print(seen.contains((1,2)))
print(xs.enumerate().max_by(_.1).show())
```

```output
[1, 3, 5, 8, 9]
44
3
some(3)
none
true
some((4, 9))
```

List:
```
with_capacity(n) (a hint: natively a request that cannot be reserved is `out of memory`; the interpreter reserves nothing) len() is_empty() push(x) pop()->Opt get(i)->Opt contains(x) insert(i,x) remove(i)->T (the removed element: a statement may drop it) set(i,x) reverse() sort() clear()
map(f) filter(f) any(f) all(f) count(f) fold(init,f) sum() prod() join(sep)->Str xs[i] xs[a..b]
first() last()->Opt reversed() enumerate()->List[(Int,T)] zip(ys) index_of(x) take(n) drop(n) windows(n) chunks(n) flat_map(f)
max_by(f) min_by(f)->Opt sort_by(f) (a sorted copy, stable; f is a key `|x| x.age` or a comparator `|a, b| a.age - b.age` or `|a, b| b.age.cmp(a.age)` returning a number, an `Order`, or a `Bool` that says a comes first (`|a, b| a.id < b.id`; `a > b` is descending)) min() max()->Opt sorted_by(f) sorted_by_key(f) sort_by_key(f) (the same copy as `sort_by`; as a statement on a variable, `xs.sort_by(f)`, `xs.sorted()` and `xs.reversed()` change `xs` itself) sorted() reversed() unique() counts()->Map[T,Int] runs()->List[(T,Int)]
List[Str]: ints() concat()
```
`xs.sort()` sorts in place, `sorted()` returns a copy. `sort()` and `reverse()` of a variable (or a field) give `()`: `let s=xs.sort()` is E0400 (use `sorted()`); of a temporary (`m.keys().sort()`) they give the copy. `a..b` and `a..=b` are lists too. A method has the bound of its `impl` (`E0428`): `contains`, `index_of`, `runs` need `Eq` of `T`; `min`, `max`, `sorted`, `sort`, `unique`, `counts` need `Ord`, as a `Map` key does.

Map: `Map.new()` `len()` `m[k]` (panics if absent: it is not 0, only `m[k]+=d` starts the key; read with `m.get(k).unwrap_or(0)`) `m[k]=v` `m[k]+=d` (starts at 0, `""` or `[]`) `get(k)->Opt[V]` `contains(k)` `insert(k,v)->Opt[V]` `remove(k)->Opt[V]` `keys()` `values()` `entries()->List[(K,V)]`.
`Map.of([(k, v), ...])` builds a map from pairs (a later pair with the same key wins). Ordered access without the whole map: `m.range(lo, hi)` (keys `lo <= k < hi`), `m.entries_from(k, limit)` and `m.entries_after(k, limit)` (a page: pass the last key of a page to `entries_after` for the next one), `m.first_at_or_after(k)` and `m.last_at_or_before(k)` -> `Opt[(K,V)]`. All in key order; a map of fewer than 256 entries (16 for text keys) is searched in log time, a bigger one is walked once and only the answer is kept (memory in the page).
Keys that collide on purpose cannot make a `Map` or `Set` slow: hashes are the same on every run, and when an insert would sit more than 128 slots from its home slot the table becomes a balanced tree on the order of the keys (log n comparisons whatever the hashes are, also when `Eq` makes every hash 0). Order and printed form stay.
`OrdMap[K,V]`: a `Map` that iterates in insertion order (an overwritten key keeps its place): the same calls and `m[k]`, `m[k]=v`, `m[k]+=d`; `remove` is slower. `m[k]+=[x]` on a `Map[K,List[T]]` starts the key at `[]` for any `T`.
Traits of the three collections (5.12b): `Eq` (maps and sets by content whatever the fill order; an `OrdMap` also by order), `Show` (`{"a": 1}`, `{1, 2}`), `Hash`, `Clone` and `Json`, each when the parts have it, so `@derive(Eq, Show, Json, Clone)` works on a struct with such fields; `Json` is an object for `Str` keys and a list of `[key, value]` pairs otherwise, a `Set` an array.
Set: `Set.new()` `len()` `contains(x)` `insert(x)->Bool` `remove(x)->Bool` `to_list()`.

`Bytes`: `s.to_bytes()`, `Bytes.of([0,255])`, `b[i]` (an `Int`), `b[a..b]`, `len()`, `plus(c)`, `text()->Opt[Str]`, `comptime embed("f.png")`. `Buf[T]` (packed `U8`, `F32`, ...; mutable): `Buf.new(n)`, `b[i]=x`, `b[a..b]`, `fill(x)`, `to_bytes()` (a `Buf[U8]` shares its bytes; any other element type gives its little-endian byte image in new `Bytes`: `Buf[U32]` of `[258]` is `[2, 1, 0, 0]`, a float as its IEEE 754 bits).

`Array[T, N]`: exactly `N` values, a value that copies (a struct field too; `N` is a literal). `let a: Array[Float, 3] = [1.0, 2.0, 3.0]`, `let z: Array[Float, 16] = Array.fill(0.0)` (the length comes from the type), `a[i]` and `a[i] = x` (a constant index outside `0..N` is `E0487`, a variable one traps), `a.len()` `a.get(i)->Opt` `a.to_list()` `Array.from_list(xs)`, `for x in a`, `==` `<` `Show` `Default` `Hash`. In an `@layout(c)` struct it is the C array `T a[N]`.

`Shared[T]` and `Atomic[T]` hold one value across tasks (see `siq topic tasks`). To change a map's value in place, with no copy of a list or `Str` in it: `m.edit(k, default, |mut v| v.push(x))` (`Map` and `OrdMap`; the closure may not name `m`, E0510). A closure that takes its argument with `own` (`|own v| ...`, type `|own T| -> R`, called `f(own x)`) owns it: `v.push(x)` changes it in place, with no copy, and the closure gives it back (the last line of its block is `v`), where `|v|` copies a collection it changes: `m.update_owned(k, [], |own v| ...)` (`Map`, `OrdMap`), `s.update_owned(|own v| ...)` (`Shared`), `xs.map_owned(|own r| ...)` (consumes `xs`), `xs.fold_owned(init, |own acc, x| ...)`, `opt.map_owned(f)`. A `_` closure takes the mode of the type it is given to (`s.lock(_.push(x))`).

Reflection: `comptime for f in type_info[T].fields { s+="{f.name}={f.get(x)}" }` unrolls per field (`.variants`: `v.name`, `v.get(x)`). `type_info[T].variants` gives `v.name`, `v.get(x)` and `v.make(fields)`.

`comptime e` computes `e` while compiling and puts the value (number, boolean, character or text) into the program: `const FIB_20=comptime fib(20)`. It must be pure and cannot use locals.

## Deque (`use std.deque`)

`deque.Deque[T]` is a ring buffer: `push_back`, `push_front`, `pop_back`, `pop_front` are O(1) (amortized), `d.get(i)` and `d[i]` are O(1). A queue is `push_back` + `pop_front`, a stack `push_back` + `pop_back`, a sliding window both.

```siqod run
use std.deque

fn main() {
    var d: deque.Deque[Int] = deque.Deque.new()
    d.push_back(2)
    d.push_back(3)
    d.push_front(1)
    print(d)
    print("{d.pop_front().show()} {d.pop_back().show()} {d[0]} {d.len()}")
}
```

```output
Deque[1, 2, 3]
some(1) some(3) 2 1
```

```
new() with_capacity(n) from_list(xs) len() is_empty() capacity() push_back(x) push_front(x) pop_back()->Opt pop_front()->Opt front()->Opt back()->Opt
get(i)->Opt get_or(i, d) set(i, x)->Bool insert(i, x)->Bool remove(i)->Opt (O(len)) truncate(n) clear() extend(xs) retain(|x| keep) for_each(|x| ..) to_list() contains(x) d[i]
```
`==`, `Hash` and `Show` go by the values front to back (not by where the ring starts); `clone()` copies. A position out of range is `none` or `false`; only `d[i]` traps.

## Heap (`use std.heap`)

`heap.Heap[T]` is a priority queue on a binary heap: `push` and `pop` are O(log n), `peek` O(1), `from_list` O(n). `Heap.new()` pops the greatest value first, `Heap.new_min()` the smallest first, by the `Ord` of `T` (floats in the total order: a NaN last). A key goes first in a tuple (`(priority, seq, item)`; the counter `seq` keeps equal priorities in the order they went in, which a heap does not promise by itself), and `heap.Reverse[T]` turns an order round.

```siqod run
use std.heap

fn main() {
    var h: heap.Heap[(Int, Str)] = heap.Heap.new_min()
    h.push((3, "c"))
    h.push((1, "a"))
    h.push((2, "b"))
    print(h)
    print("{h.pop().show()} {h.peek().show()} {h.len()}")
    var r: heap.Heap[heap.Reverse[Int]] = heap.Heap.new()
    r.extend([heap.Reverse { value: 5 }, heap.Reverse { value: 2 }])
    print(r.pop().unwrap().value)
}
```

```output
Heap[(1, "a"), (2, "b"), (3, "c")]
some((1, "a")) some((2, "b")) 2
2
```

```
Heap: new() new_min() with_capacity(n) from_list(xs) from_list_min(xs) len() is_empty() is_min() push(x) extend(xs) peek()->Opt pop()->Opt
  push_pop(x)->T (push then pop in one step) replace(x)->Opt (pop then push) clear() drain()->List (pop order, empties the heap)
  into_sorted()->List (ascending, either direction) to_ordered()->List (pop order, the heap stays) to_list() (the list inside) is_valid()
Reverse: heap.Reverse { value: x }  (Ord reversed)
```
`==`, `Hash` and `Show` go by the values and the direction, not the layout; `Show` is `Heap[9, 5, 3]` in pop order. Equal values come out in an unspecified (but fixed) order.
