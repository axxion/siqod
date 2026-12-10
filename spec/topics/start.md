# Topic: start (first contact: what comes from Rust, Go, Python or TypeScript and fails)

Two lookups are exact: `siq api std.MODULE` (every function and the methods of every public type, with signatures and effects; `siq api FILE` for your own code) and `siq topic NAME` (`siq topic list`). Then `siq check --json FILE` and `siq fix`: most of what follows has a patch.

```siqod
struct Lru[K: Ord, V] {
    keys: List[K]
    vals: Map[K, V]
}
impl[K: Ord, V] Lru[K, V] {
    fn len(self) -> Int { self.keys.len() }
}
@derive(Eq, Show)
enum Color { Red, Green }
fn parse(s: Str) -> Res[Color, Str] {
    match s {
        "red" => ok(Color.Red)
        _ => err("no colour `{s}`")
    }
}
fn main() {
    let c: Lru[Int, Str] = Lru { keys: [1, 2], vals: Map.new() }
    print("{c.len()} {parse("red") == ok(Color.Red)} {(1..=3).len()}")
}
```

- Generic arguments and parameters use square brackets, always: `Res[Int, Str]`, `Opt[T]`, `Map[Str, Int]`, `fn f[T](x: T)`. `Res<Int, Str>` is `E0110`; `siq fix` rewrites it.
- An `impl` of a generic type repeats its parameters, with their bounds, after `impl`: `impl[T] Queue[T] { ... }`, `impl[K: Ord, V] Lru[K, V]`. `impl Queue[T]` is `E0202` (the fix inserts `[T]`).
- `{` in a text starts an interpolation; a literal brace is `\{` (a `{` that no `}` closes on its line is the character with the warning `W0012`). `"{n}"` is the value of `n`, `"n"` is the letter: an unused binding `n` next to a text `"n"` is `W0001`, whose fix is `"{n}"`. `siq fmt` formats a file that only has warnings.
- Struct fields, enum variants and match arms: one per line (or separated by `,`); two on one line with no comma is `E0100` "one arm per line", and its patch breaks the line. Standard error is `io.eprint(x)`; a bare `eprint` is `E0200`.
- A range `0..n` or `0..=n` is a `List[Int]` already: `for`, `map`, `len()` and indexing work on it; there is no `to_list()` on it.
- `m[k]` on a missing key panics (it is not 0); `m.get(k)` is an `Opt`, `m.get(k).unwrap_or(0)` the safe read, `m[k] += 1` starts the key. A `Map` iterates in key order (`keys()`, `for`), an `OrdMap` in insertion order, so output is the same on every run. No map literal: `Map.new()`, then `m[k] = v`.
- `s.len()` counts characters, `s.byte_len()` bytes; `s[a..b]`, `find` and `chars()` count characters. `Int` arithmetic traps on overflow, it does not wrap: check before `*`.
- `siq fmt` keeps no indentation and no blank lines (the examples are indented for reading only); it is not a style choice you can set.
- Effects are in signatures: `fn f() -> Str !fs !net`; a caller needs the effects of what it calls, `main` needs none. `siq api` shows them.
- Your own types need `@derive(Eq, Show)` (or `Ord`, `Hash`, `Json`, `Clone`) above the `struct` or `enum` for `==`, interpolation, `Map` keys, even inside a `Res` or `List` (`E0428`; the fix adds the line).
- A function named `print` replaces the built-in in the whole file (no overloading): call yours `render` or `to_json`. `xs.remove(i)` gives back the removed element; `proc.run(program, args)` gives the exit status and nothing it printed.
