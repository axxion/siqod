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

`run.py` checks or compiles each solution, runs every case and reports:

| Metric | Meaning |
|---|---|
| compile rate | Solutions accepted by the compiler (`siq check`, `rustc`, `go build`, `py_compile`) |
| pass rate | Solutions passing every case |
| tokens per task | Solution size, counting identifiers, numbers and punctuation marks |

Siqod solutions run on the interpreter (`siq run`), which checks the same
semantics as native code.
