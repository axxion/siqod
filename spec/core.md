# Siqod core

Typed, expression-based. `siq run f.sq -- args`, `siq check f.sq` (errors carry fixes: `siq fix`). More: `siq topic list`.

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

- No semicolons; braces make blocks. Layout (`siq fmt`): no indentation, no blank lines.
- `let` binds (a new `let` shadows; one the function changes becomes a `var`), `var` can be reassigned.
- In scope: `args()`, `arg(i)` (`""` if absent), `print(x)`, `min(a,b)`, `max(a,b)`, `abs(n)`, `gcd(a,b)`, `pow(n,e)`. Modules need no `use` (`json.parse(s)`, `fs.read_text(p)`; `fs env time math json task net http regex csv date cli log url base64 hash compress crypto tls png template`).
- Types: `Int` (64-bit), `Float`, `Bool`, `Char`, `Str`, `List[T]`, `Map[K,V]`, `Set[T]` (ordered), `Opt[T]` (`some(x)`, `none`), `Res[T,E]` (`ok(x)`, `err(e)`), tuples `(A,B)`, unit `()`.
- No implicit conversions: `n.to[Float]()`; write `2.0`, not `2`. `"n={n}"` interpolates (not `"n="+n`); escapes `\n \t \\ \"`; `\{` is a brace. `**` is the power; `a+b` joins two `Str` or lists.
- Overflow, division by zero and bad indexes panic. `var xs=[]`, `Map.new()` take their types from use.
- A block's last expression is its value. `for x in xs`, `for i in 0..n` (`0..=n` inclusive), `while`, `loop`, `break`, `continue`, `return`.
- Tuples: `(a,b)=(b,a+b)`, `for (i,x) in xs.enumerate()`; `|k,v|` or `|(k,v)|` takes a pair apart. Slices `s[a..b]`.
- Closures `|x| x+1`; `_` in an argument makes one: `xs.map(_*2)`, `xs.fold(0,_+_)`. `sort_by`, `min_by`, `max_by` take a key `|x| x.age` or a comparator `|a,b| a.age-b.age`. As statements `xs.sort()`, `xs.sort_by(f)`, `xs.reverse()` change `xs`; in an expression (`m.keys().sort()`) they give the copy.
- `mut p:T` parameters change the caller's `var`: `f(mut x)`; a closure's too: `|mut v| v.push(1)`, type `|mut T|->R`. A closure passed as an argument may change an outer `var` (`xs.for_each(|x| n+=x)`); a kept one (stored, spawned) copies it (E0483). A `mut self` receiver and `mut` arguments are read after the others: `m.f(m.g())` sees `g`'s change.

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
area(Shape.Rect{w:p.x,h:2})+half("8").unwrap_or(0)
}
```

- `match` covers every case (`_` matches the rest; guards `x if x>0=>`). `?` returns early on `none`/`err` (a `Str` error takes any error's text). `impl Point{ fn len(self)->Int{..} }` adds methods.
- A `pub` function lists all its effects after the return type: `fn f()->Str!fs` (`!stdio !fs !net !env !time !async`; `!io` is the first six; `!panic` is inferred).
- `test"name"{ assert f(1)==2 }` (`siq test f.sq`).

Library (more: `siq api std.x`, `siq topic collections|text`):

```
List: len is_empty push pop get contains insert remove reverse sort sorted reversed unique counts runs map filter any all count fold sum prod join(sep) first last enumerate zip index_of take drop chunks flat_map max_by min_by sort_by min max xs[i]
Str: len chars split(sep) (""=whitespace) lines(drops `\r`) trim trim_start trim_end upper lower rev swapcase int int_or(d) parse_int parse_float starts_with ends_with strip_prefix strip_suffix(->Opt) replace repeat find contains pad_left(w) pad_right(w) zfill(w)
Char: is_digit is_alpha is_upper is_lower upper lower digit->Int code to_str Char.from_code(n)->Char try_from_code(n)->Opt[Char]
Int: digits radix(b<=36) bin hex Float: fixed(n) floor ceil round powf(y) Map: get insert remove contains keys values entries m[k] m[k]+=1 Set: insert contains remove to_list
IO: io.write(s) io.read_line()->Opt[Str] io.read_all() io.lines() proc.exit(n); `main` may return Res (an err is printed, status 1)
Opt/Res: unwrap unwrap_or is_some is_none ok_or ok map map_or and_then or_else unwrap_or_else map_err filter(Opt) List[Str]: ints concat `a..b` is a list: (1..=n).filter(..).sum()
```

| Wrong | Right |
|---|---|
| `a && b`, `!a` | `a and b`, `not a` |
| `a, b = b, a`, `for i, x in xs` | `(a,b)=(b,a)`, `for (i,x) in xs.enumerate()` |
| `x.to_string()` | `"{x}"` |
| `"{xs.max()}"` | `"{xs.max().unwrap()}"` |
