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
- Replace effects in a test: `with fs=fs.memory(){...}`, `net.fake(routes)`, `time.fixed(ms)`.
- `siq test --json` reports each test as data; `siq test std.net` runs a library module's tests.
- Code blocks in `///` comments run as tests.
- A `test` or `prop` is a keyword only before a string at the start of an item.
