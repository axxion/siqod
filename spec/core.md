# Siqod core

Statically typed, expression-based. `siq run f.sq -- args`, `siq check f.sq` (errors carry exact fixes: `siq check --json`, `siq fix`). Reference in layers: `siq topic list`.

```siqod
/// Top-level statements are `main`.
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

- No semicolons; braces make blocks. Compact layout (`siq fmt`): no indentation, no blank lines.
- `let` binds once, `var` can be reassigned; no shadowing of locals. Types `PascalCase`, values and functions `snake_case`.
- `args()`, `arg(i)` (`""` if absent), `print(x)`, `min(a,b)`, `max(a,b)`, `abs(n)`, `gcd(a,b)`, `pow(n,e)` are always in scope. Modules need no `use`: `json.parse(s)`, `fs.read_text(p)` (`fs env time math json task net http regex csv date cli log url base64 hash compress crypto tls png template`; `siq api std.NAME` lists one).
- Types: `Int` (64-bit), `Float`, `Bool`, `Char`, `Str`, `List[T]`, `Map[K,V]`, `Set[T]` (ordered), `Opt[T]` (`some(x)`, `none`), `Res[T,E]` (`ok(x)`, `err(e)`), tuples `(A,B)`.
- No implicit conversions: `n.to[Float]()`; write `2.0`, not `2`. `"n={n}"` interpolates; `\{` is a literal brace. `**` is the power; `a+b` joins two `Str` or two lists.
- Overflow, division by zero and bad indexes panic. `var xs=[]`, `Map.new()` take their types from use.
- Everything is an expression; a block's last expression is its value. `for x in xs`, `for i in 0..n` (`0..=n` includes `n`), `while`, `loop`, `break`, `continue`, `return`. Comparisons do not chain.
- Tuples: `(a,b)=(b,a+b)`, `for (i,x) in xs.enumerate()`. Slices `s[a..b]`, `xs[a..b]`.
- Closures `|x| x+1`; `_` in a call argument makes one: `xs.map(_*2)`, `xs.filter(_>3)`, `xs.fold(0,_+_)`.
- `mut p:T` parameters change the caller's `var`; the call says `f(mut x)`. A closure given as an argument may change an outer `var` (`xs.for_each(|x| n+=x)`); a kept one (stored, returned, spawned) copies it: E0483.

```siqod
@derive(Eq,Show)
struct Point{
x:Int
y:Int
}
enum Shape{
Circle(Int)
Rect{w:Int,h:Int}
Empty
}
fn area(s:Shape)->Int{
match s{
Circle(r)=>3*r*r
Rect{w,h}=>w*h
Empty=>0
}
}
fn half(s:Str)->Opt[Int]{
let n=s.parse_int()?
if n%2==0{some(n/2)}else{none}
}
fn use_it(p:Point)->Int{
let q=Point{x:p.x+1,y:2}
area(Shape.Rect{w:q.x,h:q.y})+half("8").unwrap_or(0)
}
```

- `match` covers every case (`_` matches the rest; guards `x if x>0=>`). `?` returns early on `none` or `err`. `impl Point{ fn len(self)->Int{..} }` adds methods.
- A `pub` function lists its effects after the return type: `fn f()->Str!fs` (`!stdio !fs !net !env !time !async`; `!io` is the first six; `print` is `!stdio`; `!panic` is inferred). A `pub` list must be complete; private functions and `main` are inferred (a list there is a minimum).
- `test"name"{ assert f(1)==2 }` blocks run with `siq test f.sq`. `siq topic list`.

Library (`siq api std.x` and `siq topic collections|text` list the rest):

```
List: len is_empty push pop get contains insert remove reverse sort sorted reversed unique counts runs map filter any all count fold sum prod join(sep) first last enumerate zip index_of take drop windows chunks flat_map max_by min_by sort_by min max xs[i]
Str:  len chars split(sep) (""=whitespace) trim trim_start trim_end upper lower rev swapcase int int_or(d) parse_int parse_float starts_with ends_with strip_prefix strip_suffix(->Opt) replace repeat find contains pad_left(w) pad_right(w) zfill(w)
Char: is_digit is_alpha is_upper is_lower upper lower digit->Int code to_str Char.from_code(n)->Char try_from_code(n)->Opt[Char]
Int:  abs min max pow gcd digits radix(b<=36) bin hex   Float: fixed(n) floor ceil round abs powf(y)   Map: get insert remove contains keys values entries m[k] m[k]+=1   Set: insert contains remove to_list
IO:   print(x) io.write(s) io.read_line()->Opt[Str] io.read_all() io.lines() proc.exit(n); `main` may return Res (an err is printed, status 1)
Opt/Res: unwrap unwrap_or is_some is_none ok_or ok map and_then or_else unwrap_or_else map_err filter(Opt)   List[Str]: ints concat   ranges `a..b` are lists: (1..=n).filter(..).sum()
```

| Wrong | Right |
|---|---|
| `a && b`, `!a` | `a and b`, `not a` |
| `a, b = b, a` | `(a,b)=(b,a)` |
| `"n=" + n` | `"n={n}"` |
| `x.to_string()` | `"{x}"` |
| `"{xs.max()}"` | `"{xs.max().unwrap()}"` |
| `let x=1` twice | `var x=1` then `x=2` |
