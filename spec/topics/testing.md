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

- `test "name" { }`; `prop "name" (x: T) { }` gets 100 generated inputs seeded by the name (every run is the same); a failing input is shrunk and reported (`falsified by xs = [0, 0, 0]`).
- `assert cond` may panic (`!panic` is inferred).
- `requires` / `ensures` / `invariant` are checked at compile time for constant inputs and at run time otherwise. Contracts must be pure.
- There is no `std.testing` module: a test is the block above plus `with`. `siq test` in a package runs its own tests only (`--deps` adds those of its dependencies). Password hashes in a test take `crypto.password_params_for_tests()` (Argon2id, 32 KiB, 1 pass: milliseconds); `password_defaults()` costs minutes on the interpreter.
- Replace effects in a test: `with fs=fs.memory(){...}`, `net.fake(routes)`, `time.fixed(ms)`, `with io=io.input(text){...}` (standard input), `web.fake()` (a page in memory for `std.web`: `siq topic web`).
- `siq test --filter NAME` runs the tests whose name has the text (or matches a glob with `*` and `?` over the whole name); repeat it to keep what any filter keeps. `siq test --list` prints each test and property (`file:line: test "name"`, none run; `--json`: `{"tests":[{"file","line","col","kind","name"}]}`). Both work for a file and for a package or directory (a directory runs the tests of every module in `src/`, imported by `main` or not).
- `siq test --jobs N` runs the tests on N threads (`-j N`, `--jobs=N`): each thread builds the program and takes the next test, so tests that write the same file or directory need `--jobs 1`. The report keeps the program's order. `siq test --changed` runs only the tests of the files that changed since the last green run: a file is as before when it, the modules of the package it imports (transitively), the dependencies, `siq.toml`, the library modules it imports and the optimizer flags are; the files whose tests all passed are written to `target/test-cache` (not by a run with `--filter`), a file with a failure runs again, and when nothing changed nothing is compiled (`0 passed, 0 failed, nothing changed since the last green run (N files)`; with `--json` a `skipped` count). It needs a package; a change of the compiler itself is not seen, run `siq test` without it then.
- `siq test --coverage` ends the report with the lines and branches of the program's own files that the tests ran: per file `lines 7/11 (63.6%), branches 6/8 (75.0%)`, the lines not run (`6, 11, 22`) and the lines with a branch side not taken, then a total (with `--json` a `coverage` object: `files[]` with `file`, `lines` and `branches` as `total`, `covered`, `percent`, `missed`; and `total`). The program runs unoptimized (`--jobs N`: N interpreters, counts added up); test blocks, library code and the files of dependencies are not part of it, and `--changed` does not go with it. Several test files that use one module are merged (a side any of them took is taken). `--native` runs the plain `test` blocks in a native program that counts the same blocks and sides (a child process each, `--jobs` at a time; `prop` and `fuzz` blocks, and a test that fails there, run on the interpreter, which says why): the numbers are the interpreter's. `--lcov FILE` also writes an LCOV tracefile (`SF`, `DA`, `LF`, `LH`, `BRDA`, `BRF`, `BRH`) for `lcov`, `genhtml` and CI services. Percentages are cut, not rounded. A line is a line with an instruction (a function or method nothing calls shows as not run unless its body has no instruction, a generic one only once instantiated, each instance for itself); a branch side is an `if`/`while` outcome or a `match` arm (`and`/`or` too; not a trap such as a bounds check or `panic`). `--coverage-min N` also sets status 1 when line coverage is below N percent. The `siq mcp` `test` tool takes `coverage`.
- `siq test --sim [--seed N] [--verify] [--sim-allow EFFECTS]` runs each `test` with a seed that decides the scheduler, the clock and the faults of `fs.memory()`, `net.fake`; a failure prints its seed and trace hash: `siq topic sim`.
- A failing `assert` says what was compared and where: `assert a == [1, 3]` prints `assertion failed: a == [1, 3]`, then `left: [1, 2]`, `right: [1, 3]` and `at file.sq:12:5`; the same for `!=`, `<`, `<=`, `>`, `>=` (the operands are shown as the program writes values: text and characters quoted); `m.is_some()`, `is_none`, `is_ok`, `is_err`, `is_empty` on a name or field show `value:`; any other condition shows the expression and the place. `assert cond, "why"` puts the text first (`assertion failed: why`, then `expression: cond` and the rest). The same message is the trap of a program on the interpreter, natively and in wasm.
- A failed test shows what it printed (`print`, `io.eprint`, in helpers too) under its message; `--show-output` also for passing tests; `--json` has `output`. `siq test --json` reports each test as data; `siq test std.net` runs a library module's tests.
- Code blocks in `///` comments run as tests.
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

- `fuzz "name" (data: Bytes) { ... }` is fuzzed by `siq fuzz`, not run by `siq run`. The parameters are the input: `Bytes` is the input (the rest of it when more parameters follow, a length byte first), `Str` the same as text (UTF-8 when valid, else a character per byte), any other type is made from the next bytes as a `prop` makes it (`n: Int, flag: Bool, name: Str`; the empty input is the smallest value). A trap (`panic`, `assert`, index, overflow, contract) or a run of over 4,000,000 instructions (`--fuel N`) is a crash; a block may return any way it likes. Check results inside it: `assert decode(encode(x)) == x`.
- `siq fuzz [FILE|DIR] [NAME] [--time S] [--runs N] [--seed N] [--jobs N] [--blind] [--no-dict] [--no-save] [--max-len N] [--fuel N] [--native] [--check-leaks] [--batch N]` fuzzes the blocks whose name has NAME (or matches the glob), 10,000 inputs each unless `--time` or `--runs`; status 1 on a crash. It prints `fuzz "name": 1533 execs, 4 edges, corpus 6 (+6 saved), no crash (4 ms, ...)` or `CRASH at exec N`, the trap and the input as hex and text.
- Coverage: the interpreter counts the edges between blocks (hashed, with how often, as AFL does); an input that reaches a new edge or count joins the corpus and is mutated further, together with the constants the code compares against (a dictionary taken from the comparisons and text in the functions the block reaches). On a three-byte magic (six seeds): found in 745 to 3,400 inputs, 3,500 to 22,000 with `--no-dict`, 38,000 to over 300,000 with `--blind` (no feedback; 2 seeds miss), never in 300,000 with both off.
- Deterministic: the same seed, program and corpus give the same inputs and report; `--jobs N` splits the inputs over N workers (own seed and interpreter each). `--seed` defaults to 1.
- A crash is cut down (pieces removed, bytes zeroed, the same trap) and saved as `testdata/fuzz/NAME/crash-HASH` beside the file; inputs that reached new code are saved there too (`--no-save` keeps nothing) and start the next run. Put a file there to seed a block (a valid PNG for a decoder).
- `siq test` runs each `fuzz` block on the empty input and every file of its directory, so a saved crash fails until the bug is fixed and stays as a regression test. `siq test --list` says `fuzz`.
- `examples/fuzz/parsers.sq` fuzzes `std.json`, `csv`, `png`, `url`, `regex`, `tz`, `base64`, `date` and `template` (and found a trap in `tz.parse` on non-ASCII text, saved as `testdata/fuzz/tz/crash-*`). - `--native` builds the program with the same counters in native code and runs a round of inputs (64, doubling to `--batch`, default 4,096) in a child process: 6 to 10 times faster on heavy blocks (`png`, `regex`), the same edges, corpus and report as the interpreter with the same `--batch` and seed; a crash is run again on the interpreter for the message and the cut-down input. It feeds blocks of one to three `Bytes`/`Str` parameters (others run on the interpreter). `--check-leaks` (native) makes an input that leaves objects alive a crash, saved like the others. Not built: `siq test --coverage`.
