# Siqod reference for code generation

Everything needed to write correct Siqod. Every `siqod` block below compiles.
When the compiler reports an error, its fix is usually exact: apply it.

## Program

```siqod
/// Prints the arguments, numbered.
var i=1
for arg in args(){
print("{i}: {arg}")
i+=1
}
```

Top-level statements are the body of `main` (the file then cannot define `fn main`); items may come before or after them. Effects are inferred.

- A file is a module. `main` is the entry point; it needs no `pub` and no effect list. `siq run file.sq -- args`, `siq build file.sq`.
- Always in scope: `print(value)` (any `Show` value), `args()`, `arg(i)` (the i-th argument, `""` when absent), `min(a,b)`, `max(a,b)`, `abs(n)`, `gcd(a,b)`, `pow(n,e)`; `io.` and `env.` members need no `use`. A local may take these names. `s.int()` is `s.parse_int().unwrap_or(0)`, `s.int_or(d)` uses `d`; `s.float_or(0.0)` likewise.
- `use std.<module>` imports a library module; members are reached as `module.name`. In a package, `use pkg.net.http` imports `src/net/http.sq`; only its `pub` items are visible.
- No semicolons: a newline ends a statement. Braces delimit blocks. Write code in the compact layout shown in every block (it costs the fewest tokens, and `siq fmt` produces it): no indentation, no blank lines, a space only where two tokens would otherwise merge (`a+b==c`, `f(x,y)`, `if x{`, `}else{`, but `let x`).
- Comments: `//` and `///` (documentation). No block comments.
- A line continues when it ends with an operator, `,`, `=`, `->` or `=>`, or when the next line starts with `.`.

## Names

Enforced: types, traits and variants are `PascalCase`; functions, values, fields and modules `snake_case`; constants `SCREAMING_CASE`.
No shadowing: a name has one meaning per function (`let x` twice is an error). Unused bindings warn; prefix them with `_`.

## Values and types

| Type | Notes |
|---|---|
| `Int` | 64-bit signed; the default integer and index type |
| `I8 I16 I32 U8 U16 U32 U64` | fixed width |
| `Float` (`F64`), `F32` | floating point |
| `Bool`, `Char` | `true`, `'a'` |
| `Str` | UTF-8 text, immutable |
| `List[T]` | `[1, 2, 3]` |
| `Map[K, V]`, `Set[T]` | ordered by key; `K` and `T` need `Ord` |
| `Opt[T]` | `some(x)` or `none` |
| `Res[T, E]` | `ok(x)` or `err(e)` |
| `(A, B)` | tuples; `()` is unit |

- No implicit conversions. Convert numbers with `x.to[Float]()`, `n.to[I32]()`: floats truncate toward zero; a value that does not fit panics.
- Integer literals never become floats (`2.0`, not `2`). Overflow, division by zero and out-of-bounds indexing panic.
- As in Python: `a + b` joins two `Str` or two lists (also `s += t`), `s * n` and `n * xs` repeat (`[0] * n`), `a ** n` is the power (`Int ** Int`, `Float ** Int`; right-associative, binds tighter than a unary minus: `-2 ** 2` is `-4`; a negative `Int` exponent and overflow panic).
- Floats print in the shortest exact form: `0.1`, `1.0`, `1e16`, `1.5e-5`.
- Strings interpolate with braces: `"total: {a + b}"`. Write `\{` for a literal brace. Strings inside braces need no escaping: `"{xs.join(", ")}"`.
- `let` binds once; `var` can be reassigned (`=`, `+=`, `-=`, `*=`, `/=`, `%=`).
- Tuple assignment changes several places at once, the right side first: `(a, b) = (b, a + b)`, `(xs[i], xs[j]) = (xs[j], xs[i])`.
- `var xs = []`, `Map.new()` and `Set.new()` take their types from later use.

## Control flow

```siqod
fn classify(n:Int)->Str{
if n<0{
"negative"
}else if n==0{
"zero"
}else{
"positive"
}
}
fn sum_to(n:Int)->Int{
var total=0
for i in 0..n+1{
total+=i
}
total
}
fn first_negative(xs:List[Int])->Opt[Int]{
for x in xs{
if x<0{
return some(x)
}
}
none
}
```

- Everything is an expression; the last expression of a block is its value.
- `for x in list`, `for i in 0..n` (excludes `n`), `for i in 0..=n`, `while cond { }`, `loop { }`, `break`, `continue`, `return`.
- Logic is `and`, `or`, `not`. Comparisons do not chain: `a < b and b < c`.
- A struct literal in the head of `if`/`while`/`for`/`match` needs parentheses.

## Functions and closures

```siqod
fn add(a:Int,b:Int)->Int{
a+b
}
fn bump(mut counter:Int){
counter+=1
}
fn twice(f:|Int|->Int,x:Int)->Int{
f(f(x))
}
fn demo()->Int{
var c=0
bump(mut c)
let inc=|x|x+1
twice(inc,c)+add(1,2)
}
```

- Parameters are read-only by default. `mut p: T` lets the function change the caller's variable; the call says `f(mut x)` and `x` must be a `var`. `own p: T` takes ownership; the call says `f(own x)`.
- Closures: `|x| x + 1`, `|a, b| { ... }`, `|| 0`. Their type is written `|Int| -> Int`.
- `_` inside a call argument makes the argument a closure: `xs.map(_ * 2)`, `xs.filter(_ > 3)`, `xs.sort_by(_.len())`, `xs.fold(0, _ + _)` (each `_` is the next parameter; one `_` per use). `xs.map(add(_, 1))` is `xs.map(|x| add(x, 1))`. `_` anywhere else, or inside a written closure `|x| ...`, is an error (E0113); in patterns `_` still ignores a value.
- A closure parameter may destructure a tuple: `pairs.map(|(i, x)| i * x)`, `fold(0, |acc, (a, b)| acc + a * b)`. `for (i, x) in xs.enumerate()` does the same in loops.
- Public functions spell out parameter and return types and effects.

## Structs, enums, matching

```siqod
@derive(Eq,Show)
struct Point{
x:Float
y:Float
}
enum Shape{
Circle(Float)
Rect{w:Float,h:Float}
Empty
}
fn area(s:Shape)->Float{
match s{
Circle(r)=>3.14159*r*r
Rect{w,h}=>w*h
Empty=>0.0
}
}
fn origin_distance(p:Point)->Float{
p.x*p.x+p.y*p.y
}
fn shapes()->Float{
let p=Point{x:3.0,y:4.0}
let total=area(Shape.Circle(1.0))+area(Shape.Rect{w:2.0,h:3.0})
total+origin_distance(p)
}
```

- Construct variants qualified: `Shape.Circle(1.0)`. Inside `match`, variants may be unqualified.
- `match` must cover every case; the compiler names missing patterns. Guards: `x if x > 0 => ...`. `_` matches anything.
- Update a field of a `var`: `p.x = 1.0`.
- `@derive(Eq, Ord, Hash, Show, Clone, Default, Json)` implements standard traits.

## Traits and generics

```siqod
trait Describe{
fn describe(self)->Str
}
struct Dog{
name:Str
}
impl Describe for Dog{
fn describe(self)->Str{
"dog {self.name}"
}
}
impl Dog{
fn new(name:Str)->Dog{
Dog{name:name}
}
}
fn largest[T:Ord](a:T,b:T)->T{
if a>b{a}else{b}
}
fn describe_all[T:Describe](xs:List[T])->List[Str]{
xs.map(|x|x.describe())
}
```

- Generics use square brackets. Bounds: `[T: Ord]`, `[T: Eq + Show]`.
- Associated functions are called on the type: `Dog.new("rex")`, `Map.new()`.
- Methods with `mut self` need a `var` receiver.
- Standard traits: `Eq`, `Ord`, `Hash`, `Show`, `Clone`, `Default`, `Add`, `Sub`, `Mul`, `Div`, `Rem`, `Neg`.

## Compile-time values

`comptime e` computes `e` while compiling and puts the value (a number, boolean, character or text) into the program: `const FIB_20=comptime fib(20)`. It must be pure and cannot use the locals around it.

Reflection: `comptime for f in type_info[T].fields { s+="{f.name}={f.get(x)}" }` is unrolled per field (`f.index`, `f.ty.name`); `.variants` gives `v.name`, `v.get(x) -> Opt[fields]`, `v.make(fields)`. A body of the field's type builds a `T`.

## Errors

```siqod
use std.fs
enum LoadErr{
Io(fs.Err)
Empty
}
fn first_line(path:Str)->Res[Str,LoadErr]!fs{
let text=fs.read_text(path)?
let lines=text.split("\n")
if lines.is_empty()or lines[0].is_empty(){
return err(LoadErr.Empty)
}
ok(lines[0])
}
```

- Recoverable failure is `Res[T, E]` or `Opt[T]`; there are no exceptions.
- `?` returns early with the error (in a function returning `Res`) or `none` (returning `Opt`). An `fs.Err` converts automatically into an enum with exactly one variant holding it, like `Io(fs.Err)`.
- `x.unwrap()`, `x.expect("why")` panic on failure and need `!panic`; `x.unwrap_or(default)` does not.
- An unused `Res` is an error: handle it, propagate it with `?`, or write `let _ = f()`.

## Effects

A function lists what it may do after its return type: `fn f() -> Int !io !panic`.

| Effect | Needed for |
|---|---|
| `!io` | all of `!fs !net !env !proc !time !rand`; `io.print` |
| `!fs` | `std.fs` |
| `!env` | `std.env` |
| `!time` | `std.time` clocks and `sleep` |
| `!async` | starting and waiting for tasks (`std.task`) |
| `!panic` | `unwrap`, `expect`, `panic(...)`, `assert` |
| `!unsafe` | `unsafe { }` blocks, raw pointers |
| `!ffi` | calls to `extern` functions |

- A function with no effects is pure. Public functions declare their effects; private ones may omit them and have them inferred.
- Effect variables (lowercase generics) let one function serve pure and effectful callers: `fn apply[e](f: || -> Int !e) -> Int !e`.

## Contracts and tests

```siqod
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
```

- `requires` / `ensures` / `invariant` are checked at compile time for constant inputs and at run time otherwise. Contracts must be pure.
- `test "name" { }` and `prop "name" (x: T) { }` run with `siq test file.sq`; a property gets 100 generated inputs and failures are shrunk.

## Standard library

`core` (always available):

```
List[T]:  with_capacity(n)  len()  is_empty()  push(x)  pop() -> Opt[T]  get(i) -> Opt[T]
          contains(x)  insert(i, x)  remove(i) -> T  set(i, x)  reverse()  sort()  clear()
          map(f)  filter(f)  any(f)  all(f)  count(f)  fold(init, f)  sum()  join(sep) -> Str  xs[i]
          first() last() -> Opt[T]  reversed()  enumerate() -> List[(Int, T)]  zip(ys) -> List[(T, U)]  index_of(x)
          take(n)  drop(n)  windows(n)  chunks(n) -> List[List[T]]  flat_map(f)  max_by(f)  min_by(f) -> Opt[T]  sort_by(f) -> sorted copy
          (ordered T) min() max() -> Opt[T]  sorted()  unique()  counts() -> Map[T, Int]
          (equatable T) runs() -> List[(T, Int)]   (Int, Float) sum()  prod()   List[Str]: ints()  concat()
Str:      len()  is_empty()  contains(s)  upper()  lower()  trim()  split(sep) -> List[Str]
          chars() -> List[Char]  rev()  swapcase()  int()  parse_int() -> Opt[Int]  int_or(d)  parse_float()  float_or(d)
          starts_with(s)  ends_with(s)  replace(from, to)  repeat(n)  find(s) -> Opt[Int]
Char:     is_digit()  is_alpha()  is_space()  is_upper()  is_lower()  upper()  lower()  swapcase()  digit() -> Int  code() -> Int  Char.from_code(n) -> Opt[Char]
Map[K,V]: Map.new()  len()  m[k] (panics if absent)  m[k] = v  m[k] += d (starts at 0, "" or [])  get(k) -> Opt[V]  contains(k)  insert(k, v) -> Opt[V]
          remove(k) -> Opt[V]  keys()  values()  entries() -> List[(K, V)]
Set[T]:   Set.new()  len()  contains(x)  insert(x) -> Bool  remove(x) -> Bool  to_list()
Opt[T]:   unwrap()  expect(why)  unwrap_or(x)  is_some()  is_none()  ok_or(e)
Res[T,E]: unwrap()  expect(why)  unwrap_or(x)  is_ok()  is_err()  ok() -> Opt[T]
numbers:  x.to[T]()   Int: abs()  min(b)  max(b)  pow(e)  gcd(b)  digits() -> List[Int]  radix(base) -> Str  bin()  hex()
```

Use these, not loops: `xs.sum()`, `xs.prod()`, `xs.min().unwrap()`, `xs.max().unwrap()`, `xs.max_by(_.len())` (the element with the largest key; `min_by` likewise), `xs.sort_by(_.1)`, `abs(n)`, `xs.zip(ys)`, `xs.chunks(3)`, `for (i, x) in xs.enumerate()`, `s.swapcase()`. A `Set` or `Map` may have tuple keys (grids): `seen.insert((y, x))`, `seen.contains((y, x))`, `for (dy, dx) in [(-1, 0), (1, 0), (0, -1), (0, 1)]`.

`split("")` splits on runs of whitespace; `trim`, `upper`, `lower` act on ASCII. Slices `s[a..b]`, `xs[a..b]` count characters and elements and panic when out of bounds. `sort` orders ascending. `Map` and `Set` iterate in key order.
Mutating methods (`push`, `sort`, `insert`, ...) need a `var`.
`a..b` and `a..=b` are also lists of the values: `(1..=n).filter(..).sum()`. The last line of a loop body or of an `if` without `else` may have any type; it is dropped.

| Module | Members |
|---|---|
| `std.io` | `print(text: Str) !io` |
| `std.env` | `args() -> List[Str]` (without the program name), `get(name) -> Opt[Str]` |
| `std.fs` | `read_text`, `write_text`, `append_text`, `remove`, `create_dir`, `list_dir` (all return `Res[_, fs.Err]`), `exists(path) -> Bool`; `fs.Err` is `NotFound(path)`, `Denied(path)`, `Exists(path)`, `Other(path, message)` |
| `std.time` | `now() -> time.Instant`, `elapsed(start) -> time.Duration`, `unix_millis()`, `sleep(d)` (all `!time`); `time.Duration.from_secs(n)` / `from_millis` / `from_nanos`, `d.secs()`, `d.millis()`, `d.nanos()`, `plus`, `minus`; `later.since(earlier)` |
| `std.json` | `parse(text) -> Res[json.Value, json.Err]`, `print(v) -> Str`; `encode(x) -> Str`, `decode[T](text) -> Res[T, json.Err]` for types with `@derive(Json)`, numbers, `Bool`, `Str`, lists, `Opt`; `json.Value` is `Null`, `Boolean(b)`, `Number(x)`, `Text(s)`, `Items(xs)`, `Fields(members)` with `get(key)`, `at(i)`, `as_int()`, `as_float()`, `as_text()`, `as_bool()`; `json.Err` is `Syntax(offset, expected)` or `Shape(path, expected)` |
| `std.task` | `task.scope(\|s\| ...)` runs a body and waits for its tasks; `s.spawn(\|\| ...) -> task.Handle[T]`, `h.join() -> T`; `task.channel() -> task.Channel[T]` with `send(x)`, `recv() -> Opt[T]` (`none` once closed and empty), `close()`; `task.yield_now()`; `task.select(channels) -> Opt[(Int, T)]` (first ready channel of one type; `none` when all are closed and empty); `task.par_map(xs, f)` runs `f` on every element in its own task, keeping order. Waiting needs `!async` |
| `std.math` | `PI`, `E`, `clamp`, `abs_float`, `sqrt` (`min`, `max`, `abs`, `gcd`, `pow` are always in scope) |
| `std.net` | `connect(host, port)`, `listen(host, port)` (port 0: any) -> `Res[_, net.Err]`; `c.read()` (`""` at the end), `read_all()`, `write(s)`, `close()`; `l.accept()`, `l.port()` (`!net`) |
| `std.http` | `get(url)`, `post(url, body)`, `send(method, url, headers, body)` -> `Res[http.Response, _]` (`status`, `body`, `header(name)`); `s=http.listen(host, port)?`, `s.serve(\|req\| http.reply(200, text))`; `req.method`, `path`, `query`, `body` |

Also `std.url` (`parse`, `query`), `base64`, `hash` (`sha256`), `csv` (`parse`, `write`), `regex` (`compile`, then `find`, `replace`), `date` (`parse`, `from_unix`, `iso()`), `cli` (`parse(spec, args())`), `log` (`info`); `siq api std.regex` lists one.

## Low level

```siqod
@link("m")
extern"c"{
fn cbrt(x:Float)->Float
}
@layout(c)
struct Pair{
a:I32
b:I32
}
fn foreign(x:Float)->Float!ffi!unsafe{
unsafe{
let p:Ptr[Pair]=Ptr.alloc(1)
p.write(Pair{a:1,b:2})
let sum=p.read().a+p.read().b
p.free()
cbrt(x)+sum.to[Float]()
}
}
```

- `extern "c" { }` declares C functions; `@link("name")` picks the library (default: the C runtime). Calls go inside `unsafe { }` in a function declaring `!ffi !unsafe`.
- `Ptr[T]`: `Ptr.null()`, `Ptr.alloc(n)`, `p.read()`, `p.write(v)`, `p.offset(n)`, `p.free()`, `p.is_null()`, `p.addr()`; `"text".to_c()` and `Str.from_c(p)` convert strings. `T` is a number, `Bool`, `Char`, `Ptr` or a `@layout(c)` struct.

## Common mistakes

| Wrong | Right |
|---|---|
| `a && b`, `a \|\| b`, `!a` | `a and b`, `a or b`, `not a` |
| `a, b = b, a`, `for i, x in xs` | `(a, b) = (b, a)`, `for (i, x) in xs.enumerate()` |
| `let x = 1` then `let x = 2` | `var x = 1` then `x = 2`, or a new name |
| `let f: Float = n` with `n: Int` | `let f = n.to[Float]()` |
| `"n=" + n` with `n: Int` | `"n={n}"` (`+` joins only two `Str`) |
| `a ** 0.5`, `2.0 ** x` with `x: Float` | `**` takes an `Int` exponent; there is no float power |
| `xs.push(1)` on a `let` | declare `var xs` |
| `x.to_string()`, `s.parse::<Int>()`, `n.digits(2)` | `"{x}"`, `s.int()`, `n.radix(2)` (`digits()` lists the decimal digits) |
| `args()[0]` when it may be missing | `arg(0)` is `""` then |
| `x.unwrap()` without `!panic` | add `!panic`, or `x.unwrap_or(default)` |
| `Circle(1.0)` outside a match | `Shape.Circle(1.0)` |
| `var ok = true` | another name: `some`, `none`, `ok`, `err`, `panic`, `todo` are built in |
| `f(x)` where the parameter is `mut` | `f(mut x)` |
| `if p == Point { x: 0.0, y: 0.0 } { }` | `if p == (Point { x: 0.0, y: 0.0 }) { }` |
