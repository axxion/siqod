# Topic: contracts

`requires` and `ensures` on a function, `invariant` on a struct. A contract is a test that runs with the program; it must be pure (`E0442`). The compiler also tries to **prove** each one: a proved contract has no test in the code, a **disproved** one is an error with the values that break it, the rest stay run-time tests. What the program does never changes: only tests that cannot fail are taken out.

```siqod
fn clamp(x: Int, lo: Int, hi: Int) -> Int
requires lo <= hi
ensures |r| r >= lo and r <= hi
{
if x < lo {
return lo
}
if x > hi {
return hi
}
x
}
fn main() {
print(clamp(15, 0, 10))
}
```

```output
10
```

## Two versions

`siq semver --contracts OLD_DIR [NEW_DIR]` compares two packages' clauses (split at `and`; names, layout ignored). Exit 1: a clause removed or changed, a `requires` added, new `extern`/`!unsafe`/`!ffi`/`unsafe`, an `impl`, public function or `extern` gone or made private, or what a clause reads (dependencies too) changed or cannot be compared (not decided). Exit 2: unreadable.

## Where a contract holds

A written contract is tested or the program is refused. On a function or an `impl` method: in its body, however it is called. On a trait's method, with a body or not: in every implementation, so for direct, generic and `dyn` calls; an implementation may add an `ensures`, not a `requires` (E0541). On an `extern` function: around each call, never proved (variadic: E0542). A `@shader` function takes none, and builds or changes no struct with an `invariant` (E0496).

A contract that says nothing warns: W0005 a clause the types alone decide (`ensures true`, `x >= 0` of an unsigned `x`), W0014 a `requires` no input satisfies, W0017 an `ensures` of a function that never returns, W0018 an `ensures` without the result, of a function with no effect and no `mut` parameter. An unguarded `match` arm that binds a name of 3 letters or more, one letter or only the case from a variant or constant of the type, is the error E0543.

## The report

```text
siq check --contracts [FILE]     one line for each requires and ensures, and a count
siq check --json                 each file has "contracts": [{kind, index, fn, status, at, counterexample or reason}]
siq run|build|test --opt=LIST,keep_contracts    keep every test (the proved ones too)
```

`status` is `proved`, `disproved` or `runtime`; `runtime` has a `reason` (`it uses a value the prover does not follow`, `the facts do not decide it`, `the function is named where the prover cannot see the call`). A listing line:

```text
src/main.sq:14:11: disproved `ensures` 1 of `bad` for a = 1, b = 0
src/main.sq:3:10: proved `requires` 1 of `clamp`
```

A disproved `ensures` is the error E0518. So is a call that fails a `requires` whenever it is reached (`if x > 10 { at_most5(x) }`): the facts at the call allow no value that satisfies it, and integers show the call is reached. A call that only may break one keeps the test (constant arguments: E0435). Code after a call that never returns is judged as if it were reached.

## What is proved

The prover follows a function body as straight lines of integer arithmetic and boolean tests:

- `Int` and sized integers (not `U64`): `+ - *` (a product of two unknowns is one unknown, the same for the same two), `< <= > >= == !=`, `and or not`, `Bool` values, `xs.len()` and `s.len()` of a parameter that is never changed.
- `let`, `var`, assignment and `+= -= *= /= %=`, `if`/`else` and `match` as statement, as the tail and as the value of a `let` (the paths are followed one by one, at most 48), `return`, `assert` (a fact from there on), `?` (the path where the operand fails ends the function, and no integers are named for it).
- `match` on an integer or `Bool`, or on a tuple written out (`match (a, b)`, one pattern for each part): a literal, a range, `a | b`, a name and a guard without calls say exactly when an arm runs, and the arms before it did not; any other pattern (a variant, a tuple inside a tuple) runs for all the prover knows, its names are unknowns.
- `x / c` and `x % c` for a constant `c >= 1`: truncating, with `x == c * q + r`, `0 <= r < c` for `x >= 0` and `-c < r <= 0` below. The same `x / c` and `x % c` share `q` and `r`. For another divisor the result is an unknown that is exactly the quotient (the remainder), with bounds for a positive divisor; a divisor of 0 stops the program, and so does `/` of the least value by -1 (`%` is 0 there).
- `x.abs()`, `a.min(b)`, `a.max(b)`, `x.clamp(lo, hi)`, the prelude's and `math`'s `abs`, `min`, `max`, `clamp`, and `x.to[I32]()` between integer types (not `U64`): exact. A conversion stops the program where the value does not fit, `abs` for the least `Int`, `math.clamp` where `lo > hi`.
- The conditions of the `if`s on the way, the `requires` (each one is a fact for the next) and an earlier `ensures` are facts.
- `for i in a..b` (and `a..=b`): the body runs once from an unknown state in which `i` is in the range and what the body assigns is unknown; the loop leaves the rest as it was. `while cond`: the same, and `not cond` after it unless the body has a `break`. A `break` or `continue` ends that run of the body, a `return` in it ends the function with the facts of the run.
- A call of a function with contracts: its `requires` must hold there (a goal) and its `ensures` are facts about the result. When **every** place that names a function with `requires` is a call that proves it, its `requires` test goes (a use as a value, in a `test`, in a loop that is not followed, in another contract, or an attribute such as `@export` keeps it).

A contract is proved when the facts together with its negation have no solution in the integers (Fourier-Motzkin elimination with integer tightening, capped at 300 constraints, 64 cases, 48 paths). **Overflow stops the program**, so a value is known where it was made; the contract's own `+ - *` must be shown not to overflow as well, else removing its test would turn a panic into a result: `ensures |r| r * 2 - x == x` stays a test.

- `invariant` at a struct literal, with the values given, in the functions the prover follows. A literal it proves has no test there; any other keeps it, as does one in a generic function or a closure, which the prover does not look at.
- `invariant` after a change through a field: `p.a = v`, `p.a += v`, `p.a.b = v`, `xs[i].a = v`, `p.xs.push(v)`, `f(mut p.a)` test every struct on the path, innermost first, once the whole statement or call is done; `(p.lo, p.hi) = (a, b)` is one change. A `mut` parameter of the struct's own type (`mut self`) may be inconsistent inside the function: it is tested when the function returns (`return`, `?`) and before it is used as a whole (copied, passed, a method called on it, captured). A test goes when one assignment writes every field the invariant reads with values that prove it.
- A struct made without a literal keeps them: `prop` and `fuzz` inputs are generated and shrunk among valid values only (none found: an error), a saved input that breaks one is refused, `json.decode` and `toml.decode` return an error, `T.default()` and `Array.zeroed` are tested, and a `@layout(c)` struct takes no `invariant` (E0539).
- So a struct parameter that is not `mut` keeps them: they are facts about its integer fields (`p.lo`).
- `!nopanic` (`siq topic bounds`) takes a function whose contracts are all proved, and a literal or an assignment whose invariants are proved there, as no panic. A `requires` counts as proved only when every place that names the function proves it (or no input breaks it).

Anything else is an unknown of its type (a call without contracts, a field, a shift, a `Float`). A function with a closure, `loop`, `defer`, a `match` in the middle of an expression, a `break` outside a `for` or `while`, or generic parameters is not followed at all. The right side of `and` and `or` runs only where the left one lets it: what its calls show is a fact only there.

## Counterexamples

A contract is disproved only with inputs (and lengths) that make the facts true and it false; an unknown (a call, a loop variable), a `?`, a `match` on a variant (its tag is no input), or a `requires` the prover cannot write down in the way makes it `runtime`. `*`, `/`, `%`, `abs`, `min`, `max` and `clamp` are computed from them. The error says the contract is wrong for inputs its `requires` allows, called so or not: fix the `requires` or the code.

## Making it provable

- Say what the caller must give in a `requires`; the callers' `requires` and `if` conditions prove it at the call.
- Keep the contract linear: `r >= a + b`, not `r >= a * b`; a `let` of the body is not in scope there (`E0200`).
- A loop that must have a proved `ensures` leaves the facts about what it assigns to the code after it: write the contract about the inputs, or compute with `a..b` ranges and `xs.len()`.
- A function that tests call directly keeps its `requires` tests.

## Soundness

Each step of the prover says what the code does, or less.
