# Siqod core

Typed. `siq run f.sq -- args`, `siq check f.sq` (errors carry fixes: `siq fix`). More: `siq topic list`.

```siqod
/// Top level is `main`.
fn fib(n:Int)->Int{
if n<0{
0
}else if n<2{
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
- In scope: `args()`, `arg(i)` (`""` if absent), `print(x)`, `min(a,b)`, `max`, `abs(n)`, `gcd`, `pow(n,e)`. Modules need no `use`: `fs env time math json task net http regex csv date cli log url base64 hash compress crypto tls png template`. `fs.read_text(p)`, `json.parse(s)`, `json.decode[T](s)`, `date.parse(s)` give a `Res`; `fs.exists(p)`, `json.print(v)`, `json.encode(x)`, `d.iso()`.
- Reserved: the syntax words here and `const type trait as own requires ensures invariant comptime unsafe extern defer with dyn Self true false`.
- Types: `Int` (64-bit), `Float`, `Bool`, `Char`, `Str`, `List[T]`, `Map[K,V]`, `Set[T]` (ordered), `Opt[T]` (`some(x)`, `none`), `Res[T,E]` (`ok(x)`, `err(e)`), tuples `(A,B)`, unit `()`.
- No implicit conversions: `n.to[Float]()`; write `2.0`, not `2`. `"n={n}"` interpolates (not `"n="+n`); `\{` is a brace. `**` is the power; bit operators `& | ^ << >> ~`; `a+b` joins two `Str` or lists; logic is `and or not`.
- Overflow, division by zero and bad indexes panic; `-7%3` is `-1`. `var xs=[]`, `Map.new()` take their types from use. `xs[i][j]=v`, `xs[i].push(x)` change `xs`; `let b=a` copies.
- A block's last expression is its value. `for x in xs`, `for i in 0..n` (`0..=n` inclusive), `while`, `loop`, `break`, `continue`, `return`.
- Tuples: `(a,b)=(b,a+b)`, `for (i,x) in xs.enumerate()`; `|k,v|` or `|(k,v)|` takes a pair apart. Slices `s[a..b]`.
- Closures `|x| x+1`; `_` in an argument makes one: `xs.map(_*2)`, `xs.fold(0,_+_)`. `sort_by`, `min_by`, `max_by` take a key `|x| x.age` or a comparator `|a,b| a.age-b.age`. As statements `xs.sort()`, `xs.sort_by(f)`, `xs.reverse()` change `xs`; copies are `sorted() sorted_by(f) reversed()`.
- `mut p:T` parameters change the caller's `var`: `f(mut x)` (not a local copy); a closure's too: `|mut v| v.push(1)`, type `|mut T|->R`.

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
fn use_it(p:Point)->Int{
area(Shape.Rect{w:p.x,h:2})
}
```

- `match` covers every case (`_` matches the rest; guards `x if x>0=>`). `?` returns early on `none`/`err` (a `Str` error takes any error's text). `impl Point{ fn len(self)->Int{..} }` adds methods. An enum may name itself: `Node(T,Int,T)`.
- A `pub` function lists all its effects after the return type: `fn f()->Str!fs` (`!stdio !fs !net !env !time !async`; `!io` is the first six; `!panic` is inferred).
- `test"name"{ assert f(1)==2 }` (`siq test f.sq`).

Library (more: `siq api std.x`, `siq topic collections|text`); methods keep `()`, the lists omit it:

```
List: len is_empty push pop get contains insert remove sort sorted reversed unique counts runs map filter any all count fold sum prod join(sep) first last enumerate zip index_of take drop chunks flat_map max_by min_by sort_by min max xs[i]
Str: len chars split(sep) (""=whitespace) lines(drops `\r`) trim trim_start trim_end upper lower rev swapcase int(0 if no number) int_or(d) parse_int (reads a sign, not spaces) parse_float starts_with ends_with strip_prefix strip_suffix(->Opt) replace repeat find(->Opt) contains pad_left(w) pad_right(w) zfill(w)
Char: is_digit is_alpha is_upper is_lower upper lower digit->Int code to_str Char.from_code(n)->Char try_from_code(n)->Opt[Char]
Int: digits radix(b<=36) bin hex rem_euclid Int.min_value() max_value() Float: abs bits fixed(n) floor ceil round powf(y) Map: get insert remove contains keys values entries m[k] m[k]+=1 Set: insert contains remove to_list
IO: io.write(s) io.read_line()->Opt[Str] io.read_all() io.lines() proc.exit(n); `main` may return Res (an err is printed, status 1)
Opt/Res (`pop get first last find min max` give `Opt`): unwrap unwrap_or is_some is_none ok_or ok map and_then or_else unwrap_or_else map_err filter(Opt) List[Str]: ints `a..b` is a list: (1..=n).filter(..).sum()
```
