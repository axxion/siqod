# Topic: constgen

Types that take a whole number: `Bits[24]`, `Qty[1, -1, 0]`, `Matrix[3, 4]`. A width, a shape or a unit exponent is part of the type, so `Bits[4]` is not `Bits[24]`, and the relations between them (`zext` to a wider type, `cat` adding widths) are checked when the program is compiled, with no run-time cost. Every instance is made once, as for any generic.

```siqod run
struct Bits[const W: Int] {
    v: Int
}

impl[const W: Int] Bits[W] {
    fn of(x: Int) -> Bits[W] where W >= 1, W <= 62 {
        Bits { v: x & ((1 << W) - 1) }
    }
    fn width(self) -> Int {
        W
    }
    fn zext[const V: Int](self) -> Bits[V] where V >= W {
        Bits { v: self.v }
    }
    fn cat[const M: Int](self, lo: Bits[M]) -> Bits[W + M] {
        Bits { v: (self.v << M) | lo.v }
    }
}

fn main() {
    let a: Bits[4] = Bits.of(11)
    let b: Bits[8] = Bits.of(200)
    let c = a.cat(b)
    let d: Bits[24] = a.zext[24]()
    print("{c.width()} {c.v} {d.width()}")
}
```

```output
12 3016 24
```

## Declaring

- `const N: Int` in the brackets of a `struct`, `enum`, `impl` or `fn`, next to ordinary parameters (`[T, const N: Int]`). The type is always `Int`, and no trait bound is allowed. A `trait` or a `type` alias cannot take one yet (`E0520`).
- In the body, `N` is an `Int` constant, the number this instance was made for: `fn width(self) -> Int { W }`. It is not assignable. It may be used in `requires`.
- `impl[const W: Int] Bits[W]` names the parameter again, like any `impl` of a generic type; a method adds its own: `fn zext[const V: Int](self)`.

## Arguments

At the place of an integer parameter a type takes a number, an integer parameter in scope, or a sum, a difference or a multiple by a number of them: `Bits[24]`, `Bits[W]`, `Bits[W + 1]`, `Bits[2 * W]`, `Qty[1, -1, 0]`, `Bits[HI - LO + 1]`. Two such arguments are equal when they are the same sum: `W + M` and `M + W` are one type, `Bits[2 + 22]` is `Bits[24]`. A product of two parameters (`N * M`), a division and a parameter of another kind are `E0520`. A number is at most 2^40.

In an expression the same arguments follow the name of a function or a method: `a.zext[24]()`, `a.slice[7, 4]()`, `zeros[4]()`, `Bits[8].of(5)`.

## Inference

- An integer argument is solved from a bare parameter: a parameter of type `Bits[W]`, the receiver, the type that is wanted (`let d: Bits[24] = a.zext()` also works) or an explicit argument.
- It is never solved from a sum: for `fn f[const N: Int](v: V[N + 1])` the call `f(x)` with `x: V[3]` is `E0523` (write `f[2](x)`). An argument nothing determines is an error, never a default.
- An integer parameter does not unify with an `Int`, a `List` or any type.

## Bounds

```
fn zext[const V: Int](self) -> Bits[V] where V >= W, V <= 62
```

`where` follows the return type (before `requires`): comparisons (`<` `<=` `==` `>=` `>`) of two sums, separated by commas. `where` is not a keyword; a variable may still be called `where`.

- At a call the bound is checked after the arguments are known: with numbers it is evaluated (`a.zext[2]()` of a `Bits[4]` is `E0521`: the bound `2 >= 4` does not hold); with parameters of the caller it must follow from the caller's own `where` bounds (a small prover for sums and differences); otherwise `E0521` asks you to add it to the caller's signature.
- Inside the function the bounds are assumed. An `==` bound does not rewrite types: `where N == M` does not make `Bits[N]` and `Bits[M]` the same type.
- A bound is a rule about the arguments, not a test of values: `if w >= 4 { .. }` tells the checker nothing.

## Units and shapes

A dimension is a few exponents: `Qty[B, S, U]` is bytes^B times seconds^S in the unit `U`. `fn times[const B2: Int, const S2: Int, const U2: Int](self, o: Qty[B2, S2, U2]) -> Qty[B + B2, S + S2, 0]` adds the exponents in the type, `plus(self, o: Qty[B, S, U])` accepts one type only, so GB plus GiB does not compile until one is converted by a written `to_unit[1]()`. A shape is the same: `fn matmul[const R: Int, const K: Int, const C: Int](a: Matrix[R, K], b: Matrix[K, C]) -> Matrix[R, C]`: a wrong inner size is a type error that names `K`.

## Errors

| Code | Meaning |
|---|---|
| `E0400` | the types differ; when only an integer argument differs the note names both numbers: `the integer arguments differ: 24 and 4` |
| `E0520` | an integer argument or parameter that is not allowed (see above) |
| `E0521` | a `where` bound that is false or cannot be proved at a call |
| `E0522` | more than 1000 instances of one function, or a number beyond 2^40: `f[N + 1]` inside `f[N]` |
| `E0523` | an argument that nothing determines (an equation with an open parameter) |

The compiler knows no library: a width mismatch says the numbers differ, and the library's own functions (`zext`, `to_unit`) are the way out, named in its docs.

## Not supported

Products and divisions in types; named constants (`const WIDTH`) and `comptime` values as arguments; integer parameters of traits and type aliases and of closures; types other than `Int` (`Bool`, enums); solving from a sum; defaults; `dyn` of a trait with integer parameters; a specialisation (`impl Bits[8]` next to `impl[const W: Int] Bits[W]` overlap); `x[7:4]` as syntax (8.1a). Operators work through the operator traits: `impl[const A: Int, const B: Int] Mul[Vecn[B], Vecn[A + B]] for Vecn[A]`.
