# Siqod core

`siq run f.sq -- args`, `siq check f.sq` (errors carry fixes: `siq fix`), `siq topic list`.

```siqod
/// Top level is `main`.
fn fib(n:Int)->Int{
if n<2{
n
}else{
fib(n-1)+fib(n-2)
}
}
var total=0
for i in 0..=arg(0).int_or(10){
total+=fib(i)
}
print("total: {total}")
```

- No semicolons; braces make blocks. `siq fmt` layout: no indentation or blank lines.
- `let` binds (a new `let` shadows; a changed one is a `var`).
- In scope: `args()`, `arg(i)` (`""` if none), `print(x)`, `min(a,b)`, `max`, `abs(n)`, `gcd`, `pow(n,e)`. A call `mod.f(..)` needs no `use std.mod` (`E0200` adds it where one does): `fs env time math json task net http csv date`, etc. `fs.read_text(p)`, `json.parse(s)`, `json.decode[T](s)`, `date.parse(s)` give a `Res`; `fs.exists(p)`, `json.print(v)`, `json.encode(x)`, `d.iso()` (+time).
- `cli.parse(["--n N  help"],args())?.get("n")` (`.flag`). `regex.compile(p)?.find(s)` is an `Opt`; `m.group(1)`. `task.select`: `Opt`; `with_deadline`, `scope_fail_fast`: `Res`.
- Names: `snake_case`, types `PascalCase`, unused `_x`.
- Reserved: the syntax words here and `const type trait as own requires ensures invariant comptime unsafe extern defer with dyn Self true false`.
- Types: `Int` (64-bit), `Float`, `Bool`, `Char`, `Str`, `List[T]`, `Map[K,V]`, `Set[T]` (both ordered: keys need `Ord`), `Opt[T]` (`some(x)`, `none`), `Res[T,E]` (`ok(x)`, `err(e)`), tuples `(A,B)`, unit `()`.
- No implicit conversions: `n.to[Float]()`, `2.0` not `2`. `"n={n}"` interpolates (not `"n="+n`); `\{` is a brace. `**` is the power; bit ops `& | ^ << >> ~`; `a+b` joins two `Str` or lists; logic is `and or not`.
- Overflow, division by zero, bad indexes panic; `-7%3` is `-1`. `var xs=[]`, `Map.new()` take types from use. `xs[i][j]=v`, `xs[i].push(x)` change `xs`; `let b=a` copies.
- A block's last expression is its value. `for x in xs`, `for i in 0..n` (`0..=n` inclusive), `while`, `loop`, `break`, `continue`, `return`.
- Tuples: `(a,b)=(b,a+b)`, `for (i,x) in xs.enumerate()`; `|k,v|` splits a pair. Slices `s[a..b]`.
- Closures `|x| x+1`; `_` in an argument makes one: `xs.map(_*2)`, `xs.fold(0,_+_)`. `sort_by`, `min_by`, `max_by` take a key `|x| x.age` or a comparator `|a,b| a.age-b.age`. As statements `xs.sort()`, `xs.sort_by(f)`, `xs.reverse()` change `xs`; copies are `sorted() sorted_by(f) reversed()`.
- `mut p:T` parameters change the caller's `var`: `f(mut x)`.

```siqod
@derive(Eq,Show)
struct Point{
x:Int
y:Int
}
enum Shape{
Circle(Int)
Rect{w:Int,h:Int}
}
fn area(s:Shape)->Int{
match s{
Circle(r)=>3*r*r
Rect{w,h}=>w*h
}
}
print(area(Shape.Rect{w:2,h:3}))
```

- `match` covers every case (`_` the rest; guard `x if x>0=>`). `?` returns early on `none`/`err` (a `Str` error takes any error's text). `impl Point{ fn len(self)->Int{..} }`: methods.
- A `pub` function lists all its effects after the return type: `fn f()->Str!fs` (`!io` is `!stdio !fs !net !env !proc !time !rand`; apart: `!async`; `!panic` inferred).
- `test"name"{ assert f(1)==2 }` (`siq test f.sq`). Fixed fixtures: put `@sim(clean)` first (`--sim` injects faults).

Library (`siq api std.x`, `siq topic collections|text|regex|recipes`); call with `()`:

```
List: len is_empty push pop get contains insert remove unique counts runs map filter any all count fold sum prod join(sep) first last enumerate zip take drop chunks flat_map min max xs[i]
Str: len chars split(sep) (""=whitespace) lines(drops `\r`) trim trim_start trim_end upper lower rev swapcase int(0 if no number) int_or(d) parse_int(no spaces) parse_float(both ->Opt) starts_with ends_with strip_prefix strip_suffix(->Opt) replace repeat find(->Opt) contains pad_left(w) pad_right(w)
Char: is_digit is_alpha is_upper is_lower upper lower digit->Int code Char.from_code(n)->Char
Int: digits radix(b<=36) bin hex rem_euclid Float: abs fixed(n) floor ceil round powf(y) Map: get insert remove contains keys values entries m[k] m[k]+=1 Set: insert contains remove to_list
IO: io.write(s) io.read_line()->Opt[Str] io.read_all() proc.exit(n); `main` may return Res (err: status 1); a failed print traps (closed pipe: quiet status 141)
Opt/Res (`pop get first last find min max` give `Opt`; `print` needs `.show()`): unwrap unwrap_or is_some is_none ok_or ok map and_then or_else unwrap_or_else map_err filter(Opt) List[Str]: ints `a..b` is a list: (1..=n).filter(..).sum()
```
