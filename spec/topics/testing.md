# Topic: testing and contracts

`siq test file.sq` runs `test` and `prop` blocks; `siq test` in a package runs them all. Tests sit next to the code and see its private items.

```siqod run
fn isqrt(n:Int)->Int
requires n>=0
ensures|r|r*r<=n
{
var r=0
while(r+1)*(r+1)<=n{
r+=1
}
r
}
struct Span{
lo:Int
hi:Int
invariant lo<=hi
}
test"isqrt rounds down"{
assert isqrt(10)==3
assert isqrt(0)==0
}
prop"isqrt is the floor"(n:Int){
if n>=0 and n<1000000{
let r=isqrt(n)
assert r*r<=n and(r+1)*(r+1)>n
}
}
print(isqrt(99))
```

```output
9
```

- `test "name" { }`; `prop "name" (x: T) { }` gets 100 generated inputs seeded by the name (every run is the same); a failing input is shrunk and reported (`falsified by xs = [0, 0, 0]`).
- `assert cond` may panic (`!panic` is inferred).
- `requires` / `ensures` / `invariant` are checked at compile time for constant inputs and at run time otherwise. Contracts must be pure.
- Replace effects in a test: `with fs=fs.memory(){...}`, `net.fake(routes)`, `time.fixed(ms)`, `web.fake()` (a page in memory for `std.web`: `siq topic web`).
- `siq test --filter NAME` runs the tests whose name has the text (or matches a glob with `*` and `?` over the whole name); repeat it to keep what any filter keeps. `siq test --list` prints each test and property (`file:line: test "name"`, none run; `--json`: `{"tests":[{"file","line","col","kind","name"}]}`). Both work for a file and for a package or directory (a directory runs the tests of every module in `src/`, imported by `main` or not).
- `siq test --jobs N` runs the tests on N threads (`-j N`, `--jobs=N`): each thread builds the program and takes the next test, so tests that write the same file or directory need `--jobs 1`. The report keeps the order of the program, the same lines as one thread. `siq test --changed` runs only the tests of the files that changed since the last green run: a file is as before when it, the modules of the package it imports (transitively), the dependencies, `siq.toml`, the library modules it imports and the optimizer flags are; the files whose tests all passed are written to `target/test-cache` (not by a run with `--filter`), a file with a failure runs again, and when nothing changed nothing is compiled (`0 passed, 0 failed, nothing changed since the last green run (N files)`; with `--json` a `skipped` count). It needs a package; a change of the compiler itself is not seen, run `siq test` without it then.
- A failing `assert` says what was compared and where: `assert a == [1, 3]` prints `assertion failed: a == [1, 3]`, then `left: [1, 2]`, `right: [1, 3]` and `at file.sq:12:5`; the same for `!=`, `<`, `<=`, `>`, `>=` (the operands are shown as the program writes values: text and characters quoted); `m.is_some()`, `is_none`, `is_ok`, `is_err`, `is_empty` on a name or field show `value:`; any other condition shows the expression and the place. `assert cond, "why"` puts the text first (`assertion failed: why`, then `expression: cond` and the rest). The same message is the trap of a program on the interpreter, natively and in wasm.
- `siq test --json` reports each test as data; `siq test std.net` runs a library module's tests.
- Code blocks in `///` comments run as tests.
- A `test` or `prop` is a keyword only before a string at the start of an item.
