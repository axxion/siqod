# Topic: snapshots and saved property inputs

What `siq test` keeps beside a source file. Commit the `testdata/` files with the code.

## `@snapshot`: compare what a test prints

```siqod run
fn report(xs:List[Int])->Str{
"items: {xs.len()}\nfirst: {xs.first().unwrap_or(0)}"
}
@snapshot
test"report"{
print(report([3,1,2]))
}
print(report([3,1,2]))
```

```output
items: 3
first: 3
```

- Before a plain `test`: everything it prints (`print`, `io.write`, `io.eprint`) must equal `testdata/snap/report.txt`. A hand-written or reference-model file there is a golden file.
- Only `siq test FILE --accept` writes (every `@snapshot` test that ran) or `--accept="NAME"` (one), and shows what changed. A test that prints nothing fails. A missing or different snapshot fails, shows the first difference (`-` saved, `+` this run) and the command.
- `\r\n` and `\n` are the same. Print no times, paths or addresses; `Map.keys()` order and float text are the same on every machine.
- A test that fails is never accepted. Not compared under `--sim`. `--native` runs these tests on the interpreter.

## `prop`: the failing input is kept

- A failing input is shrunk and written to `testdata/prop/NAME/fail-HASH`. Every later run tries those files first (`(saved input)` in the message), so it stays a regression test. Delete the file to forget it; `--no-save` writes none.
- When the parameters of the property change, the old file is reported: delete it.
- `--cases N` (default 100) runs more inputs; past 100 every second integer is any value of its type. Use `--cases 1000` to hunt an error in one bit.

## `fuzz`: crashes and the corpus

- A crash is cut down (pieces removed, bytes zeroed, the same trap) and saved as `testdata/fuzz/NAME/crash-HASH` beside the file; inputs that reached new code are saved there too (`--no-save` keeps nothing) and start the next run. Put a file there to seed a block (a valid PNG for a decoder).
- `siq test` runs each `fuzz` block on the empty input and every file of its directory, so a saved crash fails until the bug is fixed and stays as a regression test. `--list` says `fuzz`.
