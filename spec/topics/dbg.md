# Topic: dbg

`dbg(x)` writes `file:line: x = value` to standard error and gives `x` back, so it goes around any expression. It takes a value of any type with `Show` and is no effect: add it to a pure function without changing a signature. A `Secret` is shown masked.

```text
fn total(prices:List[Int])->Int{
dbg(prices.sum())*2
}
```

- `siq run` and `siq test` print it (a failed test shows it under its output).
- `siq build` refuses a program that calls it outside its `test`, `prop`, `fuzz` and `bench` blocks. `siq build --allow-dbg` builds it: for a kernel or a device (`--target freestanding`, `uefi-x86_64`), which `siq run` cannot reach. The line then goes where standard error goes on that target. `siq pkg publish` refuses such a package and has no switch for it.
- `siq check` warns (W0029) and `siq fix` takes the call away, keeping the expression.
- It is called, not passed as a value: `xs.map(|x| dbg(x))`, not `xs.map(dbg)` (E0545).
