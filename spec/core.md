# Siqod core

`siq run f.sq -- args`, `siq check f.sq` (fixes: `siq fix`). More: `siq topic list` (`collections tasks text regex recipes`), `siq api std.fs.read_text` (one item), `std.fs`, `std.Str`.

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
fn sign(n:Int)->Str{
if n<0{
"-"
}else if n==0{
"0"
}else{
"+"
}
}
var total=area(Shape.Rect{w:2,h:3})
for i in 0..=arg(0).int_or(10){
total+=i
}
print("{sign(total)} {total}")
```

- Statements at the top are the body of `main`; a `fn` does not see their `let`s: pass them, or `const N=9`.
- A newline ends a statement. No indentation or blank lines. A block's last expression is its value.
- `let` binds (a new `let` shadows), `var` changes. Parameters are read-only; for a local copy write `var n=n`. `mut p:T` changes the caller's `var`: `f(mut x)`.
- Names `snake_case`, types `PascalCase`, unused `_x`.
- Reserved: the syntax words here and `type trait as own requires ensures invariant comptime unsafe extern defer with dyn Self true false`.
- Types: `Int` (64-bit), `Float Bool Char Str`, `List[T]`, `Map[K,V]`, `Set[T]` (both in key order: keys need `Ord`), `Opt[T]` (`some(x)`, `none`), `Res[T,E]` (`ok(x)`, `err(e)`), `(A,B)`, `()`.
- No implicit conversions: `n.to[Float]()`, `2.0` not `2`. Text: `"n={n}"` (not `"n="+n`), `\{` is a brace.
- `and or not`; `**` is the power; `& | ^ << >> ~`; `a+b` joins `Str`s or lists. `-7%3` is `-1`. Overflow, division by zero, bad indexes panic.
- `var xs=[]`, `Map.new()` take types from use. `xs[i][j]=v`, `xs[i].push(x)`, `m[k]+=1` change in place; `let b=a` copies. Slices `s[a..b]`.
- `for x in xs`, `for (i,x) in xs.enumerate()`, `for i in 0..n` (`0..=n`; a list: `(1..=n).sum()`), `while`, `loop`, `break`, `continue`, `return`. `(a,b)=(b,a+b)`.
- Closures `|x| x+1`, `|k,v|` for a pair; `_` in an argument makes one: `xs.map(_*2)`, `xs.fold(0,_+_)`. `sort_by min_by max_by` take a key `|x| x.age` or a comparator `|a,b| a.age-b.age`. `xs.sort()`, `sort_by(f)`, `reverse()` change `xs` and give no value; copies: `sorted() sorted_by(f) reversed()`.
- `match` covers every case (`_`; lists `[]`, `[x,..r]`; guard `x if x>0=>`). `?` returns early on `none`/`err` (a `Str` error takes any error's text; `main` may return a `Res`). A `Res` must be used: `?`, `unwrap()` or `let _=f()`. `impl Point{ fn len(self)->Int{..} }`.
- A `pub fn` lists its effects: `pub fn f()->Str!fs` (`!io`: all `!stdio !fs !net !env !proc !time !rand`; apart: `!async`). `test"name"{ assert f(1)==2 }`: `siq test f.sq`.

Library (methods take `()`):

```
args() arg(i) ("" if none) print(x) min(a,b) max abs(n) gcd pow(n,e)
List: len is_empty push pop get contains insert remove unique counts runs map filter any all count fold sum prod join(sep) first last enumerate zip take drop chunks flat_map min max
Str: len chars split(sep) ("": whitespace) lines(drops `\r`) trim trim_start trim_end upper lower rev swapcase int (0 if no number) int_or(d) parse_int parse_float (->Opt) starts_with ends_with strip_prefix strip_suffix(->Opt) replace repeat find(->Opt) contains pad_left(w) pad_right(w); List[Str]: ints
Char: is_digit is_alpha is_upper is_lower upper lower digit->Int code Char.from_code(n)
Int: digits radix(b<=36) bin hex rem_euclid Float: abs fixed(n) floor ceil round powf(y)
Map: get insert remove contains keys values entries m[k] Set: insert contains remove to_list
Opt/Res (pop get first last find min max give Opt; `print` needs `.show()`): unwrap unwrap_or is_some is_none ok_or ok map and_then or_else unwrap_or_else map_err
io.read_line()->Opt[Str] io.read_all() io.lines() io.write(s) proc.exit(n)
fs.read_text(p) json.parse(s) json.decode[T](s) date.parse(s) (->Res) fs.exists(p) json.print(v) json.encode(x)
```

Modules need no `use`: `fs env time math json task net http regex csv date cli`.

`fs.Err`: `NotFound Denied Exists NotUtf8` (path), `Other(path,why)`; `e.kind()` has more. A scope waits for its tasks; `h.join()` gives one's result. Tasks copy outer `var`s: share with `Shared` (`get set update`) or `task.channel()` (`send recv->Opt close`).

```siqod
let hits=Shared.new(0)
task.scope(|s|{
for i in 1..=3{
s.spawn(||hits.update(_+i))
}
})
match fs.read_text("in.txt"){
ok(t)=>print("{t} {hits.get()}")
err(NotFound(_))=>print("none")
err(e)=>print("{e}")
}
```
