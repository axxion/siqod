# Generation benchmark

Does a language model write correct Siqod on the first try, and with how many
tokens, compared with Python, Rust and Go?

## Tasks

`tasks/<id>/task.md` states a small program in plain language; `cases.txt`
holds its test cases, one per line:

```
1 2 3 => 6
```

The program receives the words before `=>` as command-line arguments and must
print the text after it as a single line. Tasks avoid I/O beyond arguments and
one line of output, so every language is judged by the same cases.
`make_tasks.py` generates both files from reference implementations; expected
outputs are never written by hand.

`reference/siqod/` has a solution for every task. The compiler's test suite
runs them against all cases, so a task that Siqod cannot express, or a wrong
case, fails the build.

## Protocol

For each task and language, a model receives `prompt.md` with the task text
substituted. For Siqod the prompt also includes `spec/siqod.llms.md`, the
language reference written for models; the other languages need none. The
first answer is saved as `solutions/<model>/<language>/<id>.<ext>` without
edits.

```
python run.py siqod solutions/<model>/siqod --json results.json
```

`run.py` compiles each solution (for Siqod: runs it with `siq run`, so a
program the compiler accepts but that does not start does not count), runs every
case and reports:

| Metric | Meaning |
|---|---|
| compile rate | Solutions accepted by the compiler (`siq run`, `rustc`, `go build`, `py_compile`) |
| pass rate | Solutions passing every case |
| first try / repairs | With repair files `<id>.r1.sq` .. `<id>.r3.sq` beside the first answer: first-try compile and pass counts, tasks rescued by repairs, repairs used |
| tokens per task | Solution size in tiktoken `cl100k_base` tokens (a crude model when `tiktoken` is not installed); also the total over all attempts |
| failed codes | Compiler codes of the attempts that did not compile |

Siqod solutions run on the interpreter (`siq run`), which checks the same
semantics as native code. `eval.md` is the protocol for running real models.

## 6.1 harness

`eval61/` is the harness of the big measurement (100 tasks, five languages, up to four checks per run, scored mechanically); `eval61/PROTOCOL.md` is its protocol and `eval61/COST.md` its cost. This directory keeps the pilot.
