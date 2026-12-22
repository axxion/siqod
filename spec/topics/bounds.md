# Topic: bounds (no allocation, no panic: `!noalloc`, `!nopanic`)

For code that must not wait for the allocator or stop: an audio callback, a frame loop, an interrupt handler, the inner loop of a game. A function, or a function type, says `!noalloc` and `!nopanic` after its return type, like an effect, and the compiler checks it: the body, and every function the body calls. They are promises, not effects: nothing performs them, a caller declares nothing and needs no capability, and a bounded function can stand where an unbounded one is expected.

```siqod run
/// The buffers of a callback: one `mut` parameter, so nothing is built to give them back.
struct Io {
    out: Buf[F32]
    state: Buf[Float]
}

/// A sawtooth into `io.out`; the phase lives in `io.state[0]` between calls.
fn fill(io: mut Io, step: Float) !noalloc !nopanic {
    var p = io.state.at(0, 0.0)
    for i in 0..io.out.len() {
        p = p + step
        if p >= 1.0 {
            p = p - 1.0
        }
        io.out[i] = (p * 2.0 - 1.0).to[F32]()
    }
    io.state.put(0, p)
}

/// The shape of an interrupt handler: counters in a `Buf`.
fn on_timer(counters: mut Buf[Int], now: Int) !noalloc !nopanic {
    counters.put(0, counters.at(0, 0).wrap_add(1))
    counters.put(1, now)
}

fn main() {
    var io = Io { out: Buf.new(4), state: Buf.new(1) }
    fill(mut io, 0.25)
    var counters: Buf[Int] = Buf.new(2)
    on_timer(mut counters, 90)
    on_timer(mut counters, 95)
    print("{io.out[0]} {io.out[3]} {io.state[0]} {counters[0]} {counters[1]}")
}
```

```output
-0.5 -1.0 0.0 2 95
```

## Where it is written

`fn f() -> T !noalloc !nopanic` (either, or both; with effects: `!fs !noalloc`), and in a function type: `f: |Int| -> Int !noalloc`. A trait method that says it binds every `impl`; a call through `[T: Trait]` or `dyn Trait` takes the bound the trait's method declares. A closure written where a function type has a bound is checked as a bounded function; a function name or a variable given there must have the bound in its own signature or type (`E0514`): as an argument, a struct field, an annotated `let`, an assignment or a result. A bounded function that also declares the effect it forbids (`!alloc`, `!panic`) is `E0515`.

## A block

`noalloc { .. }`, `nopanic { .. }` and `noalloc nopanic { .. }` bound the code inside the braces in a function that is not bounded itself: a frame loop that also prints, a callback body. The block is checked like a bounded function (a proof outside, `for i in 0..xs.len()`, holds inside) and, for `noalloc`, so is the code the optimizer leaves of it and of what it calls. The code around it is free. `return`, `?`, `break` and `continue` leave it as any block; a `defer` inside is part of it. A function with a block is bounded only if its whole body is. The words are names where no `{` follows.

## Through a function type

A private or library function with an effect parameter (`fn fold[U, e](self, init: U, f: |U, T| -> U !e)`) is as bounded as the function values it is given: `xs.fold(0, |a, x| a.wrap_add(x))` is `!nopanic` when the closure is. Under `!noalloc` a function value given in costs nothing, a closure written there is built unless the callee is inlined (`E0511`). A `pub` function says the bound on the parameter's type.

## What a bounded function may call

- A private function, a method without `pub`, and every function of the library: **inferred** from the body, through recursion. Nothing to write.
- A `pub` function, a method of a trait, a function value and a method of the library that has no body (an intrinsic): only if the signature or type says it (`E0513`; a fix adds it). Calling a function value takes the bound of its type. `par_map`, tasks, `with` blocks, a `for` over a `Map` or a type of your own, `?` that converts the error through `From` or into text, `print`, text formatting and every `Str`, `List`, `Map` and `Set` method that builds or grows are not bounded.
- The library says it for the part that serves such code: `Buf` and `Array` (`len`, `get`, `at(i, fallback)`, `put(i, x)`, `fill`), `List.len/get/at`, `Bytes.len/get`, `Opt` and `Res` (`is_some`, `unwrap_or`), `Char` tests, integer and float arithmetic (`min`, `max`, `clamp`, `abs`, `wrap_add`, `wrap_sub`, `wrap_mul`, `to_int_or`, `sqrt_or`), `math` (`sin`, `exp`, `log`, ...) and the `Float`/`F32` methods that call it. `siq api std.core` lists them (`!noalloc !nopanic` after the signature).

## `!noalloc`: what counts

Two checks, both in `siq check` and every build. The typed tree: a list literal, text with `{value}`, `+` and `*` on a `Str` or a `List`, a slice, a write into a `List`, `Buf.new`, `push`, `insert`, anything that builds or grows a collection or text. Then the code the optimizer leaves (7.9b), in the function and in every function it still calls: each object that code builds is `E0511`, with its place. Those objects are a closure made inside (one given in costs nothing), an `Array` made inside, a struct, a tuple, an `Opt` or `Res` with a value in it, a field updated in a struct the caller still holds (the update copies it), and the values a function gives back with `mut` parameters. They cost nothing where the optimizer removes them: the function that makes them is inlined and they do not cross a call or a loop (a small helper that returns a struct, `xs.get(i)` matched in a loop, a tuple in locals); an `Opt` given back, or a struct returned by a helper too large to inline, stays and costs one block of the allocator each time (**measured**: `siq bench`, allocs/op).

Giving values back: one (a result, or one `mut` parameter) is free. Two values in all (a result and a `mut` parameter, or two `mut` parameters and no result) go in two registers when both are integers, `Buf`s or structs and every call takes them apart; a `Float` part, or three values (a result and two `mut` parameters), travel in a tuple built at each call: take one `mut` struct that holds them, and keep results in a `Buf`.

The count is for the native targets (x86-64, AArch64, RISC-V) and the optimizer on, in any build (`siq run`, `siq bench`, `siq test`: what is inlined into a bounded function does not depend on who else calls the callee). `--target wasm` has no register pair and `--no-opt` removes nothing: both allocate more than the check says. Not counted: a struct that another variable of the caller holds when a `mut` parameter is updated (one copy), a generic function nobody instantiates, a closure given in, out of memory and stack depth.

## `!nopanic`: what counts

`panic`, `todo`, `unreachable`, `assert`, a contract or `invariant` not proved (`siq topic contracts`), `unwrap`, an index that may be out of range, integer `+ - *` and unary `-` that may overflow (also `+=`, `-=`, `*=`, on integer lanes and through an operator of the program; two literals are computed in their type, so `200 + 100` on a `U8` overflows), `/` and `%` by a value that may be zero or `-1`, `**`, a shift by a computed amount or by the width of the number or more (`x << 8` on a `U8`). Floats never panic. How to write them:

| Instead of | Write |
|---|---|
| `xs[i]` | `xs.at(i, d)`, `xs.get(i)`, or a proof: `for i in 0..xs.len()`, `for i in 0..N` over an `Array`, `if i >= 0 and i < xs.len() { xs[i] }`, `if i < 0 or i >= xs.len() { return .. }` (a `Buf`, an `Array`, `Bytes`, or a `List` that cannot change); a constant index of an `Array` |
| `xs[i] = x` | `xs.put(i, x)` or the same proofs |
| `a + b`, `a - b`, `a * b`, `-a` | `a.wrap_add(b)`, `wrap_sub`, `wrap_mul`, `0.wrap_sub(a)`, or a float |
| `a / b`, `a % b` | a literal divisor, `if b != 0 and b != -1 { a / b }`, `a.checked_div(b)` (an `Opt`) |
| `o.unwrap()` | `o.unwrap_or(d)`, `match` |

A proof holds while the variables in it are not assigned in the function. A library function that guards its own index (`List.get`) is declared, not re-proved: `siq bounds-audit` re-checks every library function that says a bound and lists what it cannot prove (integer arithmetic inside `math` that cannot overflow, `to[Int]` behind a range test); `tests/expect/bounds_audit.txt` records the list.

## Errors

| Code | Meaning | Fix |
|---|---|---|
| `E0511` | the body allocates, or the optimized code builds a closure, struct, tuple or `Opt` | build outside and pass it in; keep state in a `Buf`; give back at most two integer-class values |
| `E0512` | the body can panic | the table above |
| `E0513` | a callee is not bounded | add the bound to a `pub` callee (a fix is offered), or call something else |
| `E0514` | a function value without the bound where one is wanted | give its signature or type the bound |
| `E0515` | a bound and the effect it forbids | remove one |

There is no escape hatch: `unsafe` does not switch the check off. Not covered: recursion depth, a closure body passed somewhere that is not a bounded type, an `extern` call (`E0513`). A closure written where a bounded type is expected is proved as a function of its own.

On `freestanding` targets (4.1g) every allocation comes from the arena; `!noalloc` is the part of that the compiler can already promise before the build. `!alloc` as a positive effect is still not enforced.
