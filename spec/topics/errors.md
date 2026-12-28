# Topic: errors and effects

Failure is `Res[T,E]` or `Opt[T]`; there are no exceptions.

```siqod
use std.fs
enum LoadErr{
Io(fs.Err)
Empty
}
fn first_line(path:Str)->Res[Str,LoadErr]!fs{
let text=fs.read_text(path)?
let lines=text.split("\n")
if lines.is_empty()or lines[0].is_empty(){
return err(LoadErr.Empty)
}
ok(lines[0])
}
```

- `?` returns early with the error (in a function returning `Res`) or `none` (returning `Opt`). An `fs.Err` converts automatically into an enum with exactly one variant holding it (`Io(fs.Err)`).
- `x.unwrap()`, `x.expect("why")` panic on failure (`!panic` is inferred and never written in a signature); `unwrap_or(d)` does not.
- `main` may return `Res[(), E]` (`E` has `Show`; every error of the library does: `fs.Err`, `net.Err`, `http.Err`, `json.Err`, `tls.Err`, `png.Err`, `compress.Err`, `template.Err`; each also has `e.text()`, one line of text, the same as `"{e}"` unless a sentence says more: `match fs.read_text(p) { err(e) => print(e.text()) ... }`): an `err(e)` ends the program with `error: {e}` on standard error and status 1. `proc.exit(code)` (`use std.proc`, `!proc`) ends the program at once from anywhere, without releasing what is alive.
- A discarded `Res` is an error, also inside a list or struct: handle it or use `?`; `let _ =` ignores it. A bare `f().ok()` warns (W0020).
- `var o = m[k]; o.n = 1` with no later use of `o` warns (W0024): a value was copied, store it back.
- `Opt`: `unwrap expect unwrap_or is_some is_none ok_or(e) ok_or_else(f) map(f) and_then(f) or_else(f) unwrap_or_else(f) filter(f) is_some_and(f) is_none_or(f) map_or(d,f) map_or_else(g,f) unwrap_or_default() zip(o)`. `Res`: `unwrap expect unwrap_err expect_err unwrap_or is_ok is_err ok() err() map(f) map_err(f) and_then(f) or_else(f) unwrap_or_else(f) is_ok_and(f) is_err_and(f) map_or(d,f) map_or_else(g,f) unwrap_or_default()` (there is no `or` or `and` method: they are keywords; `unwrap_or_default` needs a type with `Default`). The combinators carry their closures' effects; `unwrap_or_else` runs its closure only on failure.
- A struct of the program is `Json`, `Eq`, `Hash`, `Show`... only when it says so: `@derive(Json)` (E0428 `does not implement` otherwise; `siq fix` writes the derive). A program may name its own struct, enum or function `Ord`, `Show`, `Order`, `Map`, `asm`; `Int`, `Str`, `List` and the names `some none ok err panic` stay reserved (E0201).
- An `Opt` or `Res` is not put into text or `print`ed (E0482, safe fix `.unwrap()`): `"{xs.max().unwrap_or(0)}"`, or `"{x.show()}"` to write `some(3)`, `ok(7)`, `err("bad")`. A method or field of the `T` inside (`xs.first().name`) is E0425 with the same fix; if the function returns an `Opt` (a `Res` for a `Res`), `xs.first()?.name` passes the `none` on instead.
- Overflow, division by zero and bad indexes panic. `a.wrap_add(b)`, `wrap_sub`, `wrap_mul` wrap.
- `a ** n` is the power (`Int ** Int`, `Float ** Int` or `Float`; `-2 ** 2` is `-4`; an `Int` exponent below 0 panics). A method call binds tighter than prefix `-`: `-7.rem_euclid(3)` is `-(7.rem_euclid(3))`, so -1, and `(-7).rem_euclid(3)` is 2.
- The edges are the same on the interpreter, native code and wasm: `Int.min_value() / -1` panics (overflow) and `Int.min_value() % -1` is 0; `x.to[Int]()` of a float truncates and panics when the result does not fit (`2^63` as a float, NaN); recursion is limited, tail calls too (none is promised to become a loop): 10,000 calls run everywhere, `siq run` stops at 12,000 (fewer when each call does a lot), native code (8 MiB stack) and wasm later, with the panic `stack overflow: recursion too deep`. Deeper work is a loop or a list used as a stack.

## Effects

A function lists its effects after its return type: `fn f() -> Int !io !panic`. A `pub` function declares all of them; private ones without a list and `main` infer theirs, and a written list binds like `pub` (`E0440`). Methods of a trait `impl` are checked as written. No effects: pure. A function that returns a closure is not charged for the closure when its return type lists the effects (`-> (|Int| -> Int !io)`): the type carries them, the closure stays inside the list (`E0488`), the function lists only what it performs itself. A closure's effects are charged to the function that writes it (`E0440` there when it is `pub` without them), not to the one that calls it. A listed type holds every value put into it, closure or not (`E0488`); one put into a type with no list charges the function that puts it there.

| Effect | Needed for |
|---|---|
| `!stdio` | the console: `print`, `eprint`, `io.write`, `io.read_line`, `io.read_all`, `io.lines` |
| `!io` | `!stdio` and `!fs !net !env !proc !time !rand` (a grant of `io` in `[caps]` covers each of them, one of them does not cover `io`; a dependency gets `stdio` only if granted) |
| `!fs` | `std.fs` |
| `!net` | `std.net`, `std.http`, `std.tls` |
| `!env` | `std.env` |
| `!time` | `std.time` |
| `!async` | waiting for tasks (`std.task`) |
| `!panic` | inferred, never required: `unwrap`, `expect`, `panic(...)`, `assert` |
| `!unsafe` | `unsafe { }` blocks, raw pointers |
| `!ffi` | calls to `extern` functions |
| `!ui` | `std.ui` |

What common calls need (a test checks each row against the signatures of the library; a call is often another effect than its name suggests, `task.sleep` is `!async` and `time.sleep` is `!time`; `W0006` names what a function performs instead):

| Calls | Effect |
|---|---|
| `print` `io.print` `io.eprint` `io.write` `io.read_line` | `!stdio` |
| `task.sleep` (waiting in a task) | `!async` |
| `time.now` `time.elapsed` `time.unix_millis` `time.sleep` | `!time` |
| `fs.read_text` `fs.write_text` `fs.exists` | `!fs` |
| `net.listen` `net.read_line` `http.get` `http.post` `ws.recv` (sockets) | `!net` |
| `rand.int` `rand.float` | `!rand` |
| `env.get` | `!env` |
| `env.args` (`args()`) | `!env:args` |
| `proc.run` `proc.exit` | `!proc` |

- `main` needs no `pub` or effect list.
- `with v{...}` runs the block, then `v.exit()` (trait `Scope`) on any way out. `with t = v{...}` does the same and names the value `t` in the block (`with t = fs.temp_file().unwrap() { t.file.write(..) }`); the name of a handler module (`fs`, `net`, `time`, `rand`, `web`, `io`) replaces that effect instead.
- Tests replace effects: `with fs=fs.memory(){...}`, `net.fake(routes)`, `time.fixed(ms)`.
- Effect variables (lowercase generics, never named like an effect: `E0525`) serve pure and effectful callers:

```siqod
fn apply[e](f:||->Int!e)->Int!e{
f()
}
```

- `siq.toml` `[caps]` states the effects a package may use, a `with` outside tests included; a dependency needing more fails (`E0214`).
- A reserved word used as a name (`let loop = 3`, `fn f(and: Int)`) is one error, not a cascade: the uses that cannot mean the keyword (`print(loop)`, `loop + 1`, `"{loop}"`) are read as the name, and the patch renames the declaration and all of them (`loop_`) only when every `loop` after it is that name. `x, y = y, x` is one error with the patch `(x, y) = (y, x)`. `check --json --max N --offset K --max-chars C` keeps whole findings, errors first.
- `siq explain E0430` explains a code; `check --json` gives each finding its patch.
- A patch has three levels, `"applicability"`: `machine` (`"safe": true`, `siq fix` applies it), `guess`, `placeholders`; `fix --only CODE[,CODE]` (tool: `only`) applies those codes only. A guess (`fix --all`: it may hide an error or change meaning) or placeholders: `"safe": false`. Placeholders (E0402 missing fields, E0430 missing arms, E0420 missing trait methods, E0404 too few arguments) writes `todo()` where the right text is unknown, and `check --json` adds `"holes"`: `[{"name":"y","ty":"Int","fix":0,"at":5,"len":6}]`, one per `todo()`: what it stands for, the type (`_`: any), the fix index, the byte offset and length in its `with` text. Apply the patch (`siq fix --all`, or the `with` text), then replace each `todo()` by a real expression: `todo()` type checks anywhere and stops the program when reached, so a hole left open is never a silent default. Human output says `= fill: ...`; `--brief` ends the line with `| fill name: ty`; an LSP diagnostic carries `holes` in `data`.
- Panic-free growth (`!nopanic`): `List.try_with_capacity(n)`, `xs.try_push(own x)` and `xs.try_extend(other)` return `Res[_, AllocErr]`: `err(AllocErr.CapacityOverflow)` for a negative count or 2^40 and above. Below 2^40 the allocator can still trap on a real out-of-memory (`OutOfMemory` waits for a fallible allocator).
- In a test, `with testing.alloc_limit(bytes) { }` (`use std.testing`, only in test blocks: E0538) makes those three calls, and nothing else, return `err(AllocErr.OutOfMemory)` once `bytes` are spent (8 an element, 24 more for a capacity). Tasks share the budget.
- `n.try_to[T]()` (`U8 U16 U32 I8 I16 I32`) is `none` when `n` does not fit; `U8.to_int()` and widening `.to[T]()` never trap.
- `b.try_text()` is `Res[Str, Utf8Err]`: `e.valid_up_to` is the first bad offset.
