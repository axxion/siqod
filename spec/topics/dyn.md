# Topic: dyn (dynamic dispatch: `dyn Trait`)

One value type for values of different types that share a trait: `List[dyn Shape]`, a registry of plugins, the components of an entity. Use a generic `[T: Shape]` when one call site has one type (static dispatch, no cost); use `dyn Shape` when a collection, a field or a result holds several.

```siqod
trait Shape: Show {
    fn area(self) -> Float
    fn scale(mut self, k: Float)
    fn label(self) -> Str { "shape" }
}
struct Circle { r: Float }
struct Rect { w: Float, h: Float }
impl Show for Circle { fn show(self) -> Str { "circle {self.r}" } }
impl Show for Rect { fn show(self) -> Str { "rect {self.w}x{self.h}" } }
impl Shape for Circle {
    fn area(self) -> Float { 3.0 * self.r * self.r }
    fn scale(mut self, k: Float) { self.r = self.r * k }
}
impl Shape for Rect {
    fn area(self) -> Float { self.w * self.h }
    fn scale(mut self, k: Float) {
        self.w = self.w * k
        self.h = self.h * k
    }
    fn label(self) -> Str { "rect" }
}

fn main() {
    var shapes: List[dyn Shape] = [Circle { r: 1.0 }.to[dyn Shape](), Rect { w: 2.0, h: 3.0 }.to[dyn Shape]()]
    shapes[0].scale(2.0)
    for s in shapes {
        print("{s}: {s.label()} {s.area()}")
    }
}
```

## Making one

- `x.to[dyn Shape]()` is the only way: written where the value is made, never implied. `let s: dyn Shape = Circle { r: 1.0 }` and `f(Circle { r: 1.0 })` for a `dyn Shape` parameter are `E0400`; the fix inserts `.to[dyn Shape]()` and `siq fix --all` applies it (also after the `E0301` fix that turns a trait written as a type, `s: Shape`, into `s: dyn Shape`).
- `x` must implement the trait (`E0506`) and be `Send` (`E0509`: a generic `[T: Shape]` needs `[T: Shape + Send]` to be converted). A `dyn Child` converts to `dyn Base` when `trait Child: Base` (`E0507` otherwise); a `dyn` of the same trait stays as it is.
- Another module's trait: `x.to[dyn shapes.Shape]()`, `List[dyn shapes.Shape]`.
- Two traits: `dyn Walk + Swim` has the methods of both (`dyn B + A` is the same type) and becomes a `dyn Walk` or a `dyn Swim`; `x.to[dyn Walk + Swim]()` needs both impls.
- A trait with parameters, with its arguments written: `dyn Get[Int]`, `dyn Iter[Int]` (also in `for x in it`), `dyn Conv[Int, Str]`. The arguments are concrete types (`dyn Get[T]` with a parameter `T` is `E0502`); `Y` with `impl Get[Str] for Y` is not a `dyn Get[Int]` (`E0506`), and `dyn Get[Int]` does not become `dyn Get[Str]` (`E0507`).

## What it is

- A value, like every value: copying `let b = a` copies the reference, `b.scale(2.0)` never changes `a`. Nothing to free, no lifetimes, no `Box`, no `&`.
- It implements the trait and its supertraits: call the methods, pass it to `[T: Shape]` generics, use `{s}` in text when `Shape: Show`. Default methods run, and the type's own override wins. It is `Send` (a task may return it, a channel may carry it, a `Shared` may hold it) and `Clone`.
- Effects are the trait's: `fn put(self, s: Str) !io` makes `x.put(..)` perform `!io` in the caller. A method that waits (`!async`) waits like any other.
- `mut self` changes the value it is called on (`shapes[i].scale(2.0)`, a `var`, a field, a `mut` parameter); `own self` takes it.
- It is `Eq`, `Ord` or `Hash` when the trait says so (`trait Item: Ord + Hash`): `a == b` is true for the same type and equal values, `a < b` and `sort` order by the type first (the order the program first made each type a `dyn`; do not rely on it) and then by value, and `Set[dyn Item]`, `Map[dyn Item, V]`, `contains` work. Without it `a == b`, `a < b`, a derive and a `Set` or `Map` key are `E0428`. It is never `Json` or `Default` (nothing says which type to decode or build): give the trait a method (`fn id(self) -> Int`, `fn to_json(self) -> Str`).

## Rules for the trait

The trait of a `dyn` must be one whose methods can be called without knowing the type. Every `dyn Trait` written is checked; the error names the method.

| Code | A method or the trait ... | Way out |
|---|---|---|
| `E0502` | has generic parameters of its own (`fn map[U](self, f: ...)`, an effect variable), is a generic trait given a parameter (`dyn Get[T]`) or is the supertrait of the trait (`trait Sub: Get[Int]`) | make them concrete; write the trait in the `dyn` (`dyn Sub + Get[Int]`); a generic function `[T: Get[Int]]` for static dispatch |
| `E0503` | has a function without `self` (`fn new() -> Int`) | take `self`, or move it to another trait |
| `E0504` | mentions `Self` besides the receiver (`other: Self`, `-> Self`) | take `dyn Trait` or a plain type there |
| `E0505` | has a supertrait other than `Show`, `Send`, `Eq`, `Ord`, `Hash` (`Clone`, `Default`, `Json`, operators, `Index`, `From`; `Iter` only as `dyn Iter[T]`) | a method that does the job |

A trait with a supertrait that is a user trait is fine when that one follows the rules too.

## How it works (for the cost)

The program is compiled whole with every generic instantiated, so the types that are made a `dyn Shape` are known at the end: `dyn Shape` is the enum with one variant per type, and each method is a function that switches on the variant and calls that type's method. There is no vtable and no pointer to follow, so it behaves the same on the interpreter, natively on every target, on wasm, at compile time (`comptime`) and on 1 or 8 threads, and `--check-leaks` sees nothing special. A call costs a switch: about 6 ns against 1 ns for an inlined static call and 11 ns for a closure (`bench/perf/dyn_calls.sq`). The code grows by one function per method of each trait used as `dyn`, with one arm per type; a trait that nothing converts costs nothing.

## Whose `impl`, and the same name twice

An `impl` needs a trait or a type of its own package (an operator trait: or an operand): `impl Show for dep.T`, `impl dep.Tr for Int` and `impl dep.T { .. }` are `E0423` in every package, the program's too. Write a trait of your own, a function, or a struct around the value.

A call takes the method of the code's own view: an `impl` of the root package is not seen by the code of a dependency, so it cannot change what that code calls. Where the code at the use sees two methods of one name (`impl X` and a trait, or two traits, supertraits and `dyn A + B` included), `x.name()` is `E0429`; neither `use` lines nor the order of declarations picks one. Say which: `A.name(x)` (or `shapes.A.name(x)`) for the trait's, `X.name(x)` for the one of `impl X`; more arguments follow the value (`A.add(x, 2)`). A library type counts too: with a trait of the program that gives `List` a `len`, write `List.len(xs)` or `A.len(xs)`.

## Generic types

An `impl` of a generic type declares the parameters again, with their bounds: `impl[T] Stack[T] { ... }`, `impl[K: Ord, V] Lru[K, V] { ... }` (the struct says `struct Lru[K: Ord, V]`); `impl Stack[T]` alone is `E0202`, and a trait implemented for it is `impl[T: Show] Show for Stack[T]`.

- A type implements a trait once, whatever the trait's arguments: `impl Get[Int] for Num` and `impl Get[Str] for Num` is `E0424` (an operator trait such as `Add[T]` may repeat for another right operand, never for another result alone). Use a second trait, or a method that is generic in the argument.

## Not yet

`Json` of a `dyn`, and a generic trait with a type parameter as argument (`dyn Get[T]`), are errors with a way out, not crashes; `docs/tasks.md` 6.3b4a lists them.
