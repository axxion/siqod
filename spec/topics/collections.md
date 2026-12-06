# Topic: collections

`List[T]`, `Map[K,V]`, `Set[T]`, `Bytes`, `Buf[T]`. Maps and sets are ordered by key (`K`, `T` need `Ord`); tuple keys work (grids: `seen.insert((y,x))`).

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
with_capacity(n) len() is_empty() push(x) pop()->Opt get(i)->Opt contains(x) insert(i,x) remove(i)->T set(i,x) reverse() sort() clear()
map(f) filter(f) any(f) all(f) count(f) fold(init,f) sum() prod() join(sep)->Str xs[i] xs[a..b]
first() last()->Opt reversed() enumerate()->List[(Int,T)] zip(ys) index_of(x) take(n) drop(n) windows(n) chunks(n) flat_map(f)
max_by(f) min_by(f)->Opt sort_by(f) (a sorted copy; stable: equal keys keep their order, as in `sort()`; f is a key `|x| x.age` or a comparator `|a, b| a.age - b.age` or `|a, b| b.age.cmp(a.age)` returning a number (negative, zero, positive) an `Order`, or a `Bool` that says a comes first (`|a, b| a.id < b.id`; `a > b` is descending), chosen by its two parameters) min() max()->Opt sorted_by(f) sorted_by_key(f) sort_by_key(f) (the same copy as `sort_by`; written as a statement on a variable, `xs.sort_by(f)`, `xs.sorted()` and `xs.reversed()` change `xs` itself, as `sort()` and `reverse()` do; `sort()` and `reverse()` of a call result, `m.keys().sort()`, give the copy) sorted() reversed() unique() counts()->Map[T,Int] runs()->List[(T,Int)]
List[Str]: ints() concat()
```
`xs.sort()` sorts in place, `sorted()` returns a copy. `a..b` and `a..=b` are lists too.

Map: `Map.new()` `len()` `m[k]` (panics if absent: it is not 0, only `m[k]+=d` starts the key; read with `m.get(k).unwrap_or(0)`) `m[k]=v` `m[k]+=d` (starts at 0, `""` or `[]`) `get(k)->Opt[V]` `contains(k)` `insert(k,v)->Opt[V]` `remove(k)->Opt[V]` `keys()` `values()` `entries()->List[(K,V)]`.
`OrdMap[K,V]`: a `Map` that iterates in insertion order (an overwritten key keeps its place): the same calls and `m[k]`, `m[k]=v`, `m[k]+=d`; `remove` is slower. `m[k]+=[x]` on a `Map[K,List[T]]` starts the key at `[]` for any `T`.
Traits of the three collections (5.12b): `Eq` (maps and sets by content whatever the fill order; an `OrdMap` also by order), `Show` (`{"a": 1}`, `{1, 2}`), `Hash`, `Clone` and `Json`, each when the parts have it, so `@derive(Eq, Show, Json, Clone)` works on a struct with such fields; `Json` is an object for `Str` keys and a list of `[key, value]` pairs otherwise, a `Set` an array.
Set: `Set.new()` `len()` `contains(x)` `insert(x)->Bool` `remove(x)->Bool` `to_list()`.

`Bytes`: `s.to_bytes()`, `Bytes.of([0,255])`, `b[i]` (an `Int`), `b[a..b]`, `len()`, `plus(c)`, `text()->Opt[Str]`, `comptime embed("f.png")`. `Buf[T]` (packed `U8`, `F32`, ...; mutable): `Buf.new(n)`, `b[i]=x`, `b[a..b]`, `fill(x)`, `to_bytes()`.

`Array[T, N]`: exactly `N` values, a value that copies (a struct field too; `N` is a literal). `let a: Array[Float, 3] = [1.0, 2.0, 3.0]`, `let z: Array[Float, 16] = Array.fill(0.0)` (the length comes from the type), `a[i]` and `a[i] = x` (a constant index outside `0..N` is `E0487`, a variable one traps), `a.len()` `a.get(i)->Opt` `a.to_list()` `Array.from_list(xs)`, `for x in a`, `==` `<` `Show` `Default` `Hash`. In an `@layout(c)` struct it is the C array `T a[N]`.

`Shared[T]` and `Atomic[T]` hold one value across tasks (see `siq topic tasks`). To change a map's value in place, with no copy of a list or `Str` in it: `m.edit(k, default, |mut v| v.push(x))` (`Map` and `OrdMap`; the closure may not name `m`, E0510).

Reflection: `type_info[T].variants` gives `v.name`, `v.get(x)` and `v.make(fields)`.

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
