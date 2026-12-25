# Topic: testing and contracts

`siq test file.sq` runs `test`, `prop` and `fuzz` blocks; `siq test` in a package runs them all. Tests sit next to the code and see its private items.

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

- `test "name" { }`; `prop "name" (x: T) { }` gets 100 generated inputs seeded by the name (same every run); a failing input is shrunk (`falsified by xs = [0, 0, 0]`). Saved inputs, `@snapshot`: `siq topic snapshots`.
- `assert cond` may panic (`!panic` is inferred).
- `requires` / `ensures` / `invariant` are checked at compile time for constant inputs, else at run time. Contracts must be pure.
- There is no `std.testing` module: a test is the block above plus `with`. `siq test` in a package runs its own tests only (`--deps` adds those of its dependencies). Password hashes in a test take `crypto.password_params_for_tests()` (32 KiB, 1 pass); `password_defaults()` costs minutes on the interpreter.
- Replace effects: `with fs=fs.memory(){...}`, `net.fake(routes)`, `time.fixed(ms)`, `with io=io.input(text){...}` (standard input), `web.fake()` (`siq topic web`). The name is the library module as imported (`use std.fs as files`, `with files=files.memory()`); a variable of that spelling replaces nothing. A closure is covered only where the callee just calls it; one a function keeps or defers (thread, task, field) is the function's own effect (`E0474`, `W0019`).
- `siq test --filter NAME` runs the tests whose name has the text (or matches a glob with `*` and `?` over the whole name); several keep the union. `siq test --list` prints each test and property (`file:line: test "name"`, none run; `--json`: `{"tests":[{"file","line","col","kind","name"}]}`). Both take a file, package or directory (a directory: every module in `src/`).
- `siq test --jobs N` runs the tests on N threads (`-j N`, `--jobs=N`): each builds the program, then takes tests. Tests run in a new empty directory each (also `--native`); the package is at `env.get("SIQ_PACKAGE_DIR")`. The report keeps their order. `--timeout S` fails a longer test (1800; 0: none), naming where tasks wait; `siq run` has it too. `siq test --changed` runs only tests of files changed since the last green run (the cache: `siq topic packages`).
- `siq test --coverage` ends the report with the lines and branches of the program's own files that the tests ran: per file `lines 7/11 (63.6%), branches 6/8 (75.0%)`, the lines not run (`6, 11, 22`) and those with a branch side not taken, then a total (`--json`: a `coverage` object). The program runs unoptimized (`--jobs N`: N interpreters, counts added up); test blocks, library code and dependencies are not part of it; no `--changed`. `--native` counts in native code (below), with the same numbers. `--lcov FILE` also writes an LCOV tracefile. A line is a line with an instruction (a function nothing calls is not run; a generic one counts each instance); a branch side is an `if`/`while` outcome or a `match` arm (`and`/`or` too; not a trap such as a bounds check). `--coverage-min N` sets status 1 below N percent. The `siq mcp` `test` tool takes `coverage`.
- `siq test --native` runs the plain `test` blocks as native programs, a child process each (`--jobs N` at a time), 100 to 500 times faster on long loops. The report is the same with `, native` after the time (`--json`: `"native":true`). A `prop`, a `fuzz`, a refused build and a test that fails there run on the interpreter (`"native":false,"why"`), which gives the message. The program is kept in your cache while the sources stay the same. It pays for a test the interpreter needs over 0.3 s; it is no default, and not with `--sim` (no seeded scheduler or clock in a built program) or `--changed`.
- `siq test --sim [--seed N] [--verify] [--sim-allow EFFECTS]` runs each `test` on many seeds that decide the scheduler, the clock and the faults of `fs.memory()`, `net.fake`; a failure prints its seed and trace hash. `@sim(once|clean|off)` before a `test` (one seed, no faults, skipped): `siq topic sim`.
- Heavy crypto tests: the interpreter runs those kernels natively (`crypto.use_hardware(false)`: the portable code), yet each seed repeats the work: a known-answer test is `@sim(once)` (not `if sim.active(){return}`); keygen and signing stay out of many-seed tests.
- A failing `assert` says what was compared and where: `assert a == [1, 3]` prints `assertion failed: a == [1, 3]`, then `left: [1, 2]`, `right: [1, 3]` and `at file.sq:12:5`; the same for `!=`, `<`, `<=`, `>`, `>=`; `m.is_some()`, `is_none`, `is_ok`, `is_err`, `is_empty` on a name or field show `value:`; any other condition shows the expression and the place. `assert cond, "why"` puts the text first (`assertion failed: why`, then `expression: cond` and the rest). The same message is the trap on every target.
- A failed test shows what it printed (`print`, `io.eprint`, helpers too) under its message; `--show-output` also for passing; `--json` has `output`. `--json` gives data; `siq test std.net` runs a library module's tests.
- For a program: a filter that keeps no test is no pass (`no test matched NAME`, status 1; `--allow-empty` for scripts); `--json` has no run times (`--times` adds `micros`), so two runs are the same bytes; the findings of a program that does not compile are `build` records as in `check --json`; `--quiet` prints the failures only (first and last 20 lines of their output) and counts the rest (the `test` tool's default).
- A `test`, `prop`, `bench` or `fuzz` is a keyword only before a string at the start of an item.

## Fuzzing: `fuzz` blocks and `siq fuzz`

```siqod run
fn parse(data:Bytes)->Int{
if data.len()>=3 and data.byte_at(0)==70 and data.byte_at(1)==85 and data.byte_at(2)==90{
panic("bad magic")
}
data.len()
}
fuzz"parse never traps"(data:Bytes){
let _n=parse(data)
}
print(parse("FU".to_bytes()))
```

```output
2
```

- `fuzz "name" (data: Bytes) { ... }` is fuzzed by `siq fuzz`, not run by `siq run`. The parameters are the input: `Bytes` is the input (the rest of it when more parameters follow, a length byte first), `Str` the same as text (UTF-8 when valid, else a character per byte), any other type is made from the next bytes as a `prop` makes it (numbers over their whole range, the code's constants too; empty input: smallest). A trap (`panic`, `assert`, index, overflow, contract) or a run of over 4,000,000 instructions (`--fuel N`) is a crash; a block may return any way it likes. Check results inside it: `assert decode(encode(x)) == x`.
- `siq fuzz [FILE|DIR] [NAME] [--time S] [--runs N] [--seed N] [--jobs N] [--blind] [--no-dict] [--no-save] [--max-len N] [--fuel N] [--native] [--check-leaks] [--batch N]` fuzzes the blocks whose name has NAME (or matches the glob), 10,000 inputs each unless `--time` or `--runs`; status 1 on a crash. It prints the execs, edges and corpus, or `CRASH at exec N` with the trap and the input as hex and text.
- Coverage: the interpreter counts the edges between blocks (hashed, with how often, as AFL does); an input that reaches a new edge or count joins the corpus and is mutated further, together with the constants the code compares against (a dictionary taken from the comparisons and text in the functions the block reaches). A three-byte magic: 745 to 3,400 inputs; 3,500 to 22,000 with `--no-dict`; over 38,000 with `--blind` (no feedback).
- Deterministic: the same seed, program and corpus give the same inputs and report; `--jobs N` splits the inputs over N workers (own seed and interpreter each). `--seed` defaults to 1.
- A crash is cut down (pieces removed, bytes zeroed, the same trap) and saved as `testdata/fuzz/NAME/crash-HASH` beside the file; inputs that reached new code are saved there too (`--no-save` keeps nothing) and start the next run. Put a file there to seed a block (a valid PNG for a decoder).
- `siq test` runs each `fuzz` block on the empty input and every file of its directory, so a saved crash fails until the bug is fixed and stays as a regression test. `--list` says `fuzz`.
- `examples/fuzz/parsers.sq` fuzzes `std.json`, `csv`, `png`, `url`, `regex`, `tz`, `base64`, `date` and `template`. - `--native` builds the program with the same counters in native code and runs a round of inputs (64, doubling to `--batch`, default 4,096) in a child process: 6 to 10 times faster on heavy blocks (`png`, `regex`), the same edges, corpus and report as the interpreter with the same `--batch` and seed; a crash is run again on the interpreter for the message and the cut-down input. It feeds blocks of one to three `Bytes`/`Str` parameters (others run on the interpreter). `--check-leaks` (native) makes an input that leaves objects alive a crash, saved like the others.
