# Siqod reference for code generation

Each `siqod` block compiles. An error's fix is usually exact. `siq topic` prints the core, `siq topic NAME` a sheet, `siq topic full` this document.

## Program

```siqod
/// Prints the arguments.
for a in args(){
print(a)
}
```

Top-level statements are the body of `main` (then no `fn main`); items may come before or after.

- A file is a module. `main` is the entry point; it needs no `pub` or effect list. `siq run f.sq -- args`, `siq build f.sq` (`--target wasm`: `siq topic targets`).
- Always in scope: `print(value)` (any `Show` value), `args()`, `arg(i)` (`""` when absent), `min(a,b)`, `max`, `abs(n)`, `gcd`, `pow(n,e)`; a local may take these names. Modules need no `use` (`fs.read_text(p)`, `module.name`); where one does, `E0200` inserts `use std.<module>`. Packages: `siq topic packages`.
- No semicolons: a newline ends a statement; a line continues when it ends with an operator, `,`, `=`, `->` or `=>`, or the next starts with `.`. Braces delimit blocks. Write every block compact (`siq fmt` makes it): no indentation, no blank lines, a space only where two tokens would merge (`a+b==c`, `}else{`).

## Names

Types, traits and variants are `PascalCase`; functions, values, fields and modules `snake_case`; constants `SCREAMING_CASE`.
Shadowing: a new `let x` hides the old one in its block. Unused bindings warn; prefix with `_`.
A capital name in `let` or `for` (`let W = 5`) is a variable with the warning W0009 (write `w`), unless the file declares that name as a variant, constant or type; in a `match` arm it is a variant (E0409 when no enum has it).
Not usable as names: `fn let var const type struct enum trait impl pub use as if else match for in while loop break continue return mut own requires ensures invariant comptime unsafe extern defer self Self assert with dyn and or not true false`. (`test prop bench fuzz asm` are words only where an item starts.)

## Values and types

| Type | Notes |
|---|---|
| `Int` | 64-bit signed; the default integer |
| `I8 I16 I32 U8 U16 U32 U64` | fixed width |
| `Float` (`F64`), `F32` | floating point |
| `Bool`, `Char` | `true`, `'a'` |
| `Str` | UTF-8 text, immutable |
| `Bytes` | raw bytes: `s.to_bytes()`, `Bytes.of([0, 255])`, `b[i]` (an `Int`), `text() -> Opt[Str]` |
| `Buf[T]` | packed mutable numbers (`U8`, `F32`): `siq topic collections` |
| `List[T]` | `[1, 2, 3]` |
| `Map[K, V]`, `Set[T]` | ordered by key; `K` and `T` need `Ord` |
| `Opt[T]` | `some(x)` or `none` |
| `Res[T, E]` | `ok(x)` or `err(e)` |
| `(A, B)` | tuples; `()` is unit (also `Unit`) |
| `Shared[T]`, `Atomic[T]` | one value across tasks: `siq topic tasks` |

- No implicit conversions: `x.to[Float]()` (floats truncate; a value that does not fit panics). Integer literals never become floats (`2.0`, not `2`). Overflow, division by zero and out-of-bounds indexing panic; `/` and `%` truncate (`-7%3` is `-1`; `div_euclid`, `rem_euclid` round down); `a.wrap_add(b)`, `wrap_sub`, `wrap_mul` wrap instead.
- `a + b` joins two `Str` or two lists, `s * n` and `n * xs` repeat, `a ** n` is the power (`-2 ** 2` is `-4`; `siq topic errors`).
- Strings interpolate: `"total: {a + b}"`; `\{` is a literal brace (`"a\{2,5}"`). Strings inside braces need no escaping: `"{xs.join(", ")}"`. Escapes `\n \r \t \0 \\ \" \'`; `"\\n"` is a backslash and an `n`.
- `let` binds; `var` can be reassigned (`=`, `+=`, `-=`, `*=`, `/=`, `%=`; indexes run once, then the right side). A changed `let` is a `var`.
- Tuple assignment changes several places at once: `(a, b) = (b, a + b)`, `(xs[i], xs[j]) = (xs[j], xs[i])`.
- `var xs = []`, `Map.new()`, `Set.new()` take their types from later use.

## Control flow

```siqod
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
- `for x in list` (a `Set`, or `for (k, v) in map`: key order), `for i in 0..n` (excludes `n`), `for i in 0..=n`, `while cond { }`, `loop { }`, `break`, `continue`, `return`.
- `if a { } else if b { } else { }`. Logic is `and`, `or`, `not`. Comparisons do not chain: `a < b and b < c`.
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

- Parameters are read-only, except `mut p: T` (changes the caller's variable; the call says `f(mut x)`, `x` a `var`; not a local copy: that is `var y=p`) and `own p: T` (takes ownership and may change it: `f(own x)`).
- Closures: `|x| x + 1`, `|a, b| { ... }`, `|| 0`. Type `|Int| -> Int`; `|mut v| v.push(1)`, type `|mut T| -> R`, changes its argument in place (`s.lock`, `m.edit`); `|own v|`, `|own T| -> R`, owns it (`f(own x)`).
- `_` inside a call argument makes the argument a closure: `xs.map(_ * 2)`, `xs.filter(_ > 3)`, `xs.sort_by(_.len())`, `xs.fold(0, _ + _)` (each `_` is the next parameter). Elsewhere `_` is an error (E0113).
- A closure may take a tuple apart: `pairs.map(|(i, x)| i * x)`, or `|i, x|` for one pair (`m.entries().map(|k, v| ..)`).
- A method with no parameters and no effects that only reads `self` may be written without `()` (`s.len`, `c.code`), unless a function is expected.
- A closure given directly as an argument may change an outer `var` while the call runs (`xs.for_each(|x| total += x)`, `task.scope`); a kept closure (stored, returned, `s.spawn`, in a `let`) copies it: E0483 (`Shared`). The rest (E0484, `serve` handlers, E0485): `siq topic tasks`.
- A `mut self` receiver and `mut` arguments are read after the others: `m.f(m.g())` sees `g`'s change.
- As statements `xs.sort()`, `xs.sort_by(f)`, `xs.reverse()` change `xs`; copies: `sorted()`, `sorted_by(f)`, `reversed()`. `sort()`, `reverse()` of a variable give `()` (a `let` of it is E0400).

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

- Variants are written qualified, `Shape.Circle(1.0)`; bare where the expected type is that enum (`return Empty`) and in `match`.
- `match` must cover every case; the compiler names missing patterns. Guards: `x if x > 0 => ...`. `_` matches anything.
- Update a field of a `var`: `p.x = 1.0`. A field is public unless written `priv name: T` (private to its module).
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

- Generic bounds: `[T: Ord]`, `[T: Eq + Show]`.
- Associated functions are called on the type: `Dog.new("rex")`, `Map.new()`.
- `x.to[dyn Describe]()`: different types in one `List[dyn Describe]`, calls through the trait (`siq topic dyn`).

## Compile-time values

`comptime e` computes `e` while compiling and puts the value (number, boolean, character or text) into the program: `const FIB_20=comptime fib(20)`. It must be pure and cannot use locals. Reflection (`comptime for` over `type_info[T].fields`): `siq topic collections`.

## Errors

```siqod
use std.fs
enum LoadErr{
Io(fs.Err)
Empty
}
fn first_line(path:Str)->Res[Str,LoadErr]!fs{
let text=fs.read_text(path)?
let lines=text.lines()
if lines.is_empty()or lines[0].is_empty(){
return err(LoadErr.Empty)
}
ok(lines[0])
}
```

- Failure is `Res[T, E]` or `Opt[T]`; there are no exceptions.
- `?` returns early with the error (in a function returning `Res`) or `none` (returning `Opt`); where the error type is `Str`, any error that can be shown becomes its text.
- `x.unwrap()`, `x.expect("why")` panic on failure; `unwrap_or(d)` does not.
- An `Opt` or `Res` is not put into text or `print`ed (E0482): write `"{x.unwrap_or(0)}"` or `"{x.show()}"` (`some(3)`). A method of the `T` inside needs `.unwrap()` or `?` first.
- An unused `Res` is an error: handle it, use `?`, or write `let _ = f()`.

## Effects

| Effect | Needed for |
|---|---|
| `!stdio` | `print`, `io.read_line` |
| `!io` | `!stdio` and `!fs !net !env !proc !time !rand` |
| `!fs` `!env` `!time` | `std.fs`, `std.env`, `std.time` |
| `!env:args` | `args()`, `arg(i)` only (`!env` covers it and the variables) |
| `!async` | waiting for tasks (`std.task`) |
| `!unsafe` `!ffi` | `unsafe { }`, raw pointers; calls to `extern` functions |
| `!panic` | `unwrap`, `expect`, `panic(...)`, `assert` (inferred, never written); `!nopanic`, `!noalloc` forbid it and heap growth: `siq topic bounds` |

- Tests replace effects: `with fs=fs.memory(){...}`, `io.input(s)` (`siq topic testing`).
- A function with no effects is pure. A `pub` function declares all its effects; private functions and `main` have them inferred (a list there is a minimum).
- `with v{...}` (trait `Scope`), effect variables (`fn apply[e](f: || -> Int !e) -> Int !e`; never named like an effect: `E0525`), `[caps]`: `siq topic errors`.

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

- `requires` / `ensures` / `invariant` (pure) are checked at compile time for constant inputs, else at run time.
- `siq test file.sq` runs `test "name" { }`, `prop "name" (x: T) { }` (100 shrunk inputs) and `fuzz "name" (d: Bytes) { }` (`siq fuzz`) (`--filter`, `--list`: `siq topic testing`; `@snapshot`: topic `snapshots`). `siq bench`, `siq profile`: `siq topic profile`.

## Standard library

`core` (always available):

```
List[T]:  with_capacity(n)  len()  is_empty()  push(x)  pop() -> Opt[T]  get(i) -> Opt[T]
    contains(x)  insert(i, x)  remove(i) -> T  set(i, x)  reverse()  sort()  clear()
    map(f)  filter(f)  any(f)  all(f)  count(f)  fold(init, f)  sum()  join(sep) -> Str  xs[i]
    first() last() -> Opt[T]  reversed()  enumerate() -> List[(Int, T)]  zip(ys) -> List[(T, U)]  index_of(x)
    take(n)  drop(n)  chunks(n) -> List[List[T]]  flat_map(f)  for_each(f)  max_by(f)  min_by(f) -> Opt[T]  sort_by(f) = sorted_by(f) -> sorted copy (f: a key `|x| x.age` or a comparator `|a, b| a.age - b.age`)
    (ordered T) min() max() -> Opt[T]  sorted()  unique()  counts() -> Map[T, Int]
    (equatable T) runs() -> List[(T, Int)]   (Int, Float) sum()  prod()   List[Str]: ints()  concat()
Str:      len()  is_empty()  contains(s)  upper()  lower()  trim()  trim_start()  trim_end()  strip_prefix(p)  strip_suffix(s) -> Opt[Str]  split(sep) -> List[Str]  lines() (no `\r`, no empty last one)
    chars() -> List[Char]  rev()  int() (0 for no number)  parse_int() -> Opt[Int]  int_or(d)  parse_float()  float_or(d)  pad_left(w)  pad_right(w)  zfill(w)
    starts_with(s)  ends_with(s)  replace(from, to)  repeat(n)  find(s) -> Opt[Int]
Char:     is_digit() is_alpha() is_space() is_whitespace() is_upper() is_lower() upper() lower() swapcase() digit() -> Int code() -> Int Char.from_code(n) -> Char Char.try_from_code(n) -> Opt[Char]
Map[K,V]: Map.new()  len()  m[k] read (panics if absent, not 0: `get(k).unwrap_or(0)`)  m[k] = v  m[k] += d (starts at 0, "" or [])  get(k) -> Opt[V]  contains(k)  insert(k, v) -> Opt[V]
    remove(k) -> Opt[V]  keys()  values()  entries() -> List[(K, V)]
Set[T]:   Set.new()  len()  contains(x)  insert(x) -> Bool  remove(x) -> Bool  to_list()
Opt[T]:   unwrap()  expect(why)  unwrap_or(x)  unwrap_or_default()  is_some()  is_none()  ok_or(e)  map(f)  map_or(d, f)  and_then(f)  unwrap_or_else(f)  filter(f)
Res[T,E]: unwrap()  expect(why)  unwrap_or(x)  unwrap_err()  is_ok()  is_err()  ok() -> Opt[T]  err()  map(f)  map_or(d, f)  map_err(f)  and_then(f)  unwrap_or_else(f)
numbers:  x.to[T]()   Int: abs()  min(b)  max(b)  pow(e)  gcd(b)  digits() -> List[Int]  radix(base) -> Str  bin()  hex()
    Float: abs()  bits()  fixed(n) -> Str  floor()  ceil()  round()  ln()  exp()  powf(y)
```

Use these, not loops: `xs.sum()`, `xs.prod()`, `xs.max_by(_.len())`, `abs(n)`. A `Set` or `Map` may have tuple keys (grids): `seen.insert((y, x))`.

`split("")` splits on runs of whitespace; `trim`, `upper`, `lower` act on ASCII. Slices `s[a..b]`, `xs[a..b]` count characters and elements and panic when out of bounds.
`a..b` and `a..=b` are also lists of the values: `(1..=n).filter(..).sum()`. The last line of a loop body or of an `if` without `else` may have any type; it is dropped.

| Module | Members |
|---|---|
| `std.io` | `print(text)`, `eprint(text)`, `write(text)`, `read_line() -> Opt[Str]`, `read_all()`, `lines()`; `!stdio` |
| `std.proc` | `exit(code)`; `main` may return an `Int` (the status) or a `Res` (1 on `err`) |
| `std.env` | `args() -> List[Str]`, `get(name) -> Opt[Str]` |
| `std.fs` | `read_text`, `write_text`, `append_text`, `read_bytes`, `write_bytes`, `remove`, `create_dir`, `list_dir` (all `Res[_, fs.Err]`), `exists(path) -> Bool`; `rename`, `copy`, `metadata`, `fs.Err`, `env.data_dir(app)`: `siq topic files` |
| `std.time` | `now() -> time.Instant`, `elapsed(start) -> time.Duration`, `unix_millis()`, `sleep(d)` (`!time`); `time.Duration.from_secs(n)`, `d.millis()` |
| `std.json` | `parse(text) -> Res[json.Value, json.Err]`, `print(v) -> Str`; `encode(x) -> Str`, `decode[T](text) -> Res[T, json.Err]` for types with `@derive(Json)`; `json.Value`: `siq topic text` |
| `std.task` | `task.scope(\|s\| ...)`, `s.spawn(\|\| ...)`, `h.join()`, `task.channel()`, `xs.par_map(f)`; waiting needs `!async`: `siq topic tasks` |
| `std.math` | `PI`, `E`, `clamp`, `sqrt`; `sin`, `vec`, `noise`: `siq topic math`; `sdf`, `surf`, `art`, `asset`, `sprite`, `light`, `plane` (with `atlas`): `siq topic NAME` |
| `std.net` | `connect(host, port)`, `listen(host, port)`, `l.accept()`, `c.read_line()`: `siq topic net`/`netplay` |
| `std.http` | `get(url)`, `post(url, text)` -> `Res[http.Response, _]` (`status`, `text()`); `http.listen(host, port)?.serve(\|req\| http.reply(200, text))` |

A window (`!ui`): `std.window`, `std.ui`, `siq topic window`. Sound (`!audio`): `siq topic audio`; gamepads: `siq topic input`. Also `std.url`, `base64`, `hash`, `csv`, `date`, `cli`, `log`, `compress`, `png`, `template`, `crypto`, `tls` (`siq topic text`), `regex` (`siq topic regex`), `tensor`, `des` (`siq topic NAME`); `siq api std.x` lists a module.

## Low level

```siqod
@link("m")
extern"c"{
fn cbrt(x:Float)->Float
}
fn foreign(x:Float)->Float!ffi!unsafe{
unsafe{
cbrt(x)
}
}
```

- C functions `extern "c" { }` (`@link("name")`), `Ptr[T]`, `@layout(c)`; calls need `unsafe { }`, `!ffi !unsafe`: `siq topic ffi`. `asm("...")` (x86-64), the SIMD types `U8x16 F32x4 ...`: `siq topic simd`.

## Common mistakes

| Wrong | Right |
|---|---|
| `a && b`, `a \|\| b`, `!a` | `a and b`, `a or b`, `not a` |
| `a, b = b, a`, `for i, x in xs` | `(a, b) = (b, a)`, `for (i, x) in xs.enumerate()` |
| `let x = 1` then `let x = 2` | `var x = 1` then `x = 2`, or a new name |
| `let f: Float = n` with `n: Int` | `let f = n.to[Float]()` |
| `"n=" + n` with `n: Int` | `"n={n}"` (`+` joins only two `Str`) |
| `x.to_string()`, `s.parse::<Int>()`, `n.digits(2)` | `"{x}"`, `s.parse_int()`, `n.radix(2)` |
| `"{xs.max()}"` | `"{xs.max().unwrap()}"` |
| `var none = true` | another name: `none`, `panic`, `todo` are built in |
