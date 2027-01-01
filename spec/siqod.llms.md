# Siqod reference for code generation

Each `siqod` block compiles. An error's fix is usually exact. `siq topic` prints the core, `siq topic NAME` a sheet (`list`: all), `siq topic full` this; `siq api std.fs.copy` one item with its docs, `siq api std.fs`, `siq api std.Str` a module (a long one: signatures alone), a type.

## Program

Top-level statements are the body of `main` (then no `fn main`); items may come before or after. A `fn` does not see the `let`s of `main`: pass them, or write a `const`.

- A file is a module. `main` needs no `pub` or effect list. `siq run f.sq -- args`, `siq build f.sq` (wasm, devices: `siq topic targets`).
- In scope: `print(x)` (any `Show`), `dbg(x)` (trace, gives `x`; `siq topic dbg`), `args()`, `arg(i)` (`""` if absent), `min(a,b)`, `max`, `abs(n)`, `gcd`, `pow(n,e)`; locals may reuse these names. Modules need no `use` (`fs.read_text(p)`); where one does, `E0200` adds it. Packages: `siq topic packages`.
- A newline ends a statement; a line continues after an operator, `,`, `=`, `->` or `=>`, or before a `.`. No indentation or blank lines, a space only where two tokens would merge (`a+b==c`, `}else{`).
- A comment runs from `//` to the end of the line (a space before it), `///` before an item documents it; no block comments. `//` never divides: `7//2` is E0115, write `7/2`.

## Names

Types, traits, variants `PascalCase`; functions, values, fields, modules `snake_case`; constants `SCREAMING_CASE`.
A new `let x` shadows the old one. Unused bindings warn; prefix `_`. A capital `let`/`for` name is a variable (warning W0009), in a `match` arm a variant.
Not usable as names: `fn let var const type struct enum trait impl pub use as if else match for in while loop break continue return mut own requires ensures invariant comptime unsafe extern defer self Self assert with dyn and or not true false none panic` (`test prop bench fuzz asm` only where an item starts).

## Values and types

- `Int` (64-bit signed, the default), `I8 I16 I32 U8 U16 U32 U64`, `Float` (`F64`), `F32`, `Bool`, `Char` (`'a'`)
- `Str` (immutable UTF-8), `Bytes` (`s.to_bytes()`, `Bytes.of([0,255])`, `b[i]` an `Int`, `text()->Opt[Str]`), `Buf[T]` (packed mutable numbers: `siq topic collections`)
- `List[T]` (`[1,2,3]`), `Map[K,V]`, `Set[T]` (ordered by key: `K`, `T` need `Ord`), `Opt[T]` (`some(x)`, `none`), `Res[T,E]` (`ok(x)`, `err(e)`), tuples `(A,B)`, unit `()` (`Unit`)
- `Shared[T]`, `Atomic[T]`: one value across tasks (`siq topic tasks`)

- No implicit conversions: `x.to[Float]()` (floats truncate; a value that does not fit panics). `2.0`, not `2`, for a float. Overflow, division by zero and bad indexes panic; `/` and `%` truncate (`-7%3` is `-1`; `div_euclid`, `rem_euclid` round down); `a.wrap_add(b)`, `wrap_sub`, `wrap_mul` wrap.
- `a+b` joins two `Str` or two lists, `s*n` and `n*xs` repeat, `a**n` is the power (`-2**2` is `-4`; `siq topic errors`).
- Strings interpolate: `"total: {a+b}"`; `\{` is a literal brace (`"a\{2,5}"`). Strings inside braces need no escaping: `"{xs.join(", ")}"`. Escapes `\n \r \t \0 \\ \" \'`; `"\\n"` is a backslash and an `n`.
- `let` binds; `var` can be reassigned (`=`, `+=`, `-=`, `*=`, `/=`, `%=`; indexes run once, then the right side). A plain `let x=..` that its own function changes (`x+=1`, `x.push(y)`, `f(mut x)`) is a `var`, no error; a parameter needs `mut`, a `for`, `match` or `let (a,b)` name cannot change.
- Values copy: `let o=xs[0]` then `o.n=1` changes `o` alone, `m.get(k).unwrap().push(x)` nothing (W0024); write `xs[0].n=1`, `m[k].push(x)`.
- Tuple assignment changes several places at once: `(a,b)=(b,a+b)`, `(xs[i],xs[j])=(xs[j],xs[i])`.
- `var xs=[]`, `Map.new()`, `Set.new()` take their types from later use.

## Control flow

```siqod
fn first_negative(xs:List[Int])->Opt[Int]{
for x in xs{
if x<0{
return some(x)
}
}
none
}
```

- The last expression of a block is its value.
- `for x in list` (a `Set`; `for (k,v) in map`: key order), `for (i,x) in xs.enumerate()`, `for i in 0..n` (excludes `n`), `0..=n`, `while c{}`, `loop{}`, `break`, `continue`, `return`.
- `if a{}else if b{}else{}`. Logic is `and`, `or`, `not`. Comparisons do not chain: `a<b and b<c`.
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

- Parameters are read-only, except `mut p:T` (changes the caller's variable; the call says `f(mut x)`, `x` a `var`; for a local copy write `var p=p`) and `own p:T` (takes ownership and may change it: `f(own x)`).
- Closures: `|x| x+1`, `|a,b|{..}`, `||0`. Type `|Int|->Int`; `|mut v| v.push(1)`, type `|mut T|->R`, changes its argument in place (`s.lock`, `m.edit`); `|own v|`, `|own T|->R`, owns it.
- `_` in a call argument makes it a closure: `xs.map(_*2)`, `xs.filter(_>3)`, `xs.sort_by(_.len())`, `xs.fold(0,_+_)` (each `_` is the next parameter). Elsewhere `_` is E0113.
- A closure may split a tuple: `pairs.map(|(i,x)| i*x)`, or `|k,v|` for one pair (`m.entries().map(|k,v| ..)`).
- A method with no parameters and no effects that only reads `self` may drop `()` (`s.len`, `c.code`), unless a function is expected.
- A closure given directly as an argument may change an outer `var` while the call runs (`xs.for_each(|x| total+=x)`, `task.scope`); a kept one (stored, returned, `s.spawn`, in a `let`) copies it: E0483 (use `Shared`). E0484, E0485 (`serve` handlers): `siq topic tasks`.
- A `mut self` receiver and `mut` arguments are read after the others: `m.f(m.g())` sees `g`'s change.
- As statements `xs.sort()`, `xs.sort_by(f)`, `xs.reverse()` change `xs`; copies: `sorted()`, `sorted_by(f)`, `reversed()`. A `let` of `sort()` or `reverse()` is E0400.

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
fn box(p:Point)->Float{
area(Shape.Rect{w:p.x,h:p.y})
}
```

- Variants are written qualified, `Shape.Circle(1.0)`; bare where the expected type is that enum (`return Empty`) and in `match`.
- An enum may name itself (`Node(T,Int,T)`). `match` covers every case (missing patterns are named). Guards: `x if x>0=>`. `_` matches anything. A `List` matches `[]`, `["off",n]`, `[a,..,z]`, `[x,..rest]` (`rest` a copy).
- Update a field of a `var`: `p.x=1.0`. Fields are public unless `priv name:T` (module only).
- A struct with a `priv` field of another package has no `Json` or `Default` form and `Array.zeroed` builds none (`E0428`), unless that package derives or implements the trait: use its functions.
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
```

- Bounds: `[T:Ord]`, `[T:Eq+Show]`. Associated functions are called on the type: `Dog.new("rex")`, `Map.new()`.
- An `impl` needs a trait or a type of your own package (`E0423`). For a type of the library or a dependency: your own trait, a function, or a struct around it.
- `x.to[dyn Describe]()`: different types in one `List[dyn Describe]` (`siq topic dyn`).

## Compile-time values

`const F=comptime fib(20)`: computed while compiling; pure, no locals; numbers, booleans, characters, text. A `const` that panics is `E0444`. Its type comes from its own line, not from its readers: `const XS=[1,2]` is a `List[Int]`; write `const XS: List[Float]=[1,2]`, `const E: List[Str]=[]` (`[]`, `none` alone: `E0489`). Reflection (`comptime for` over `type_info[T]`): `siq topic collections`.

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

- Failure is `Res[T,E]` or `Opt[T]`; there are no exceptions.
- `?` returns early with the error (in a `Res` function) or `none` (in an `Opt` one); where the error type is `Str`, any showable error becomes its text.
- `x.unwrap()`, `x.expect("why")` panic on failure; `unwrap_or(d)` does not.
- An `Opt` or `Res` is not put into text or `print`ed (E0482): write `"{x.unwrap_or(0)}"` or `"{x.show()}"` (`some(3)`). A method of the `T` inside needs `.unwrap()` or `?` first.
- An unused `Res` is an error: handle it, use `?`, or write `let _=f()`.

## Effects

- `!stdio` (`print`, `io.read_line`); `!fs` `!env` `!time` (`std.fs`, `std.env`, `std.time`); `!env:args` (`args()`, `arg(i)` only); `!net`; `!io` is `!stdio !fs !net !env !proc !time !rand`
- `!async` (waiting for tasks, `std.task`); `!unsafe` `!ffi` (`unsafe{}`, raw pointers, `extern` calls)
- `!panic` (`unwrap`, `expect`, `panic(..)`, `assert`; inferred, never written); `!nopanic`, `!noalloc` forbid it and heap growth: `siq topic bounds`

A function with no effects is pure. A `pub` function declares all its effects; private ones without an effect list and `main` have them inferred (a written list binds the function like `pub`). Tests replace effects: `with fs=fs.memory(){..}`, `io.input(s)` (`siq topic testing`). `with v{..}` (trait `Scope`; std types: `siq topic scope`), effect variables `!e`, package `[caps]`: `siq topic errors`.

## Contracts and tests

- `requires n>=0` and `ensures|r|r*r<=n` stand between the signature and the `{` (on a line of its own), `invariant lo<=hi` after the fields of a struct `Span`. Pure; checked at compile time for constant inputs, else at run time. `Span.checked{lo:a,hi:b}` gives `Res[Span,Str]` instead of trapping.
- To change a name, `siq rename old new` (`--dry-run`; `Type.member`, `module.item`, `fn.local`); `siq query refs name` lists its uses.
- `siq test f.sq` runs `test"isqrt rounds down"{assert isqrt(10)==3}`, `prop"name"(x:T){}` (100 shrunk inputs) and `fuzz"name"(d:Bytes){}` (`siq fuzz`). `--filter`, `--list`: `siq topic testing`; `@snapshot`: `siq topic snapshots`; `siq bench`, `siq profile`: `siq topic profile`.
- A test with fixed fixtures needs `@sim(clean)` before it, else `siq test --sim` injects file and network faults:

```siqod
@sim(clean)
test"reads the fixture"{
with fs=fs.memory(){
fs.write_text("in.csv","a,1").unwrap()
assert fs.read_text("in.csv").unwrap()=="a,1"
}
}
```

## Standard library

`core` (always available):

```
List[T]: with_capacity(n) len() is_empty() push(x) pop()->Opt[T] get(i)->Opt[T]
 contains(x) insert(i, x) remove(i)->T set(i, x) reverse() sort() clear()
 map(f) filter(f) any(f) all(f) count(f) fold(init, f) sum() join(sep)->Str xs[i]
 first() last()->Opt[T] reversed() enumerate()->List[(Int, T)] zip(ys)->List[(T, U)] index_of(x)
 take(n) drop(n) chunks(n)->List[List[T]] flat_map(f) for_each(f) max_by(f) min_by(f)->Opt[T] sort_by(f) = sorted_by(f)->sorted copy (f: a key `|x| x.age` or a comparator `|a, b| a.age - b.age`)
 (ordered T) min() max()->Opt[T] sorted() unique() counts()->Map[T, Int]
 (equatable T) runs()->List[(T, Int)] (Int, Float) sum() prod() List[Str]: ints() concat()
Str: len() is_empty() contains(s) upper() lower() trim() trim_start() trim_end() strip_prefix(p) strip_suffix(s)->Opt[Str] split(sep)->List[Str] lines() (no `\r`, no empty last one)
 chars()->List[Char] rev() swapcase() int() (0 for no number) parse_int()->Opt[Int] (sign ok, no spaces) int_or(d) parse_float() float_or(d) pad_left(w) pad_right(w) zfill(w)
 starts_with(s) ends_with(s) replace(from, to) repeat(n) find(s)->Opt[Int]
Char: is_digit() is_alpha() is_space() is_whitespace() is_upper() is_lower() upper() lower() swapcase() digit()->Int code()->Int to_str() Char.from_code(n)->Char Char.try_from_code(n)->Opt[Char]
Map[K,V]: Map.new() len() m[k] read (panics if absent, not 0: `get(k).unwrap_or(0)`) m[k]=v m[k]+=d (starts at 0, "" or []) get(k)->Opt[V] contains(k) insert(k, v)->Opt[V]
 remove(k)->Opt[V] keys() values() entries()->List[(K, V)]
Set[T]: Set.new() len() contains(x) insert(x)->Bool remove(x)->Bool to_list()
Opt[T]: unwrap() expect(why) unwrap_or(x) unwrap_or_default() is_some() is_none() ok_or(e) map(f) map_or(d, f) and_then(f) unwrap_or_else(f) filter(f)
Res[T,E]: unwrap() expect(why) unwrap_or(x) unwrap_err() is_ok() is_err() ok()->Opt[T] err() map(f) map_or(d, f) map_err(f) and_then(f) unwrap_or_else(f)
numbers: x.to[T]() Int.min_value() max_value() Int: abs() min(b) max(b) pow(e) gcd(b) digits()->List[Int] radix(base)->Str bin() hex()
 Float: abs() bits() fixed(n)->Str floor() ceil() round() ln() exp() powf(y)
```

Use these, not loops: `xs.sum()`, `xs.prod()`, `xs.max_by(_.len())`, `abs(n)`. A `Set` or `Map` may have tuple keys (grids): `seen.insert((y, x))`.

`split("")` splits on runs of whitespace; `trim`, `upper`, `lower` act on ASCII. Slices `s[a..b]`, `xs[a..b]` count characters and elements and panic when out of bounds.
`a..b`, `a..=b` are lists: `(1..=n).filter(..).sum()`. The last value of a loop body or of an `if` without `else` is dropped.

Modules:

- `std.io`: `eprint(text)`, `write(text)`, `read_line()->Opt[Str]`, `read_all()`, `lines()`; `!stdio`. A failed print traps (closed pipe: quiet status 141)
- `std.proc`: `exit(code)`; `std.env`: `get(name)->Opt[Str]`; `main` may return an `Int` (the status) or a `Res` (1 on `err`)
- `std.fs`: `read_text`, `write_text`, `append_text`, `read_bytes`, `write_bytes`, `remove`, `create_dir`, `list_dir` (all `Res[_,fs.Err]`), `exists(path)->Bool`; `rename`, `copy`, `metadata`, `env.data_dir(app)`: `siq topic files`
- `std.time`: `now()->time.Instant`, `elapsed(start)->time.Duration`, `unix_millis()`, `sleep(d)` (`!time`); `time.Duration.from_secs(n)`, `d.millis()`. `std.date` (UTC, ISO 8601): `siq topic time`
- `std.json`: `parse(text)->Res[json.Value,json.Err]`, `print(v)->Str`; `encode(x)->Str`, `decode[T](text)->Res[T,json.Err]` for `@derive(Json)` types; `json.Value`: `siq topic text`
- `std.task`: `task.scope(|s|..)`, `s.spawn(||..)`, `h.join()`, `task.channel()`, `xs.par_map(f)`; waiting needs `!async`: `siq topic tasks`
- `std.math`: `PI`, `E`, `clamp`, `sqrt`; `sin`, `vec`, `noise`: `siq topic math`
- `std.http`: `get(url)`, `post(url,text)`->`Res[http.Response,_]` (`status`, `text()`); `http.listen(host,port)?.serve(|req| http.reply(200,text))`

Window `std.window`, `std.ui` (`!ui`): `siq topic window`; sound (`!audio`): `siq topic audio`; gamepads: `siq topic input`; TCP: `siq topic net`, `netplay`; `sdf surf art asset sprite light plane` (with `atlas`), `tensor`, `des`: `siq topic NAME`. `url base64 hash csv date cli log compress png template crypto tls`: `siq topic text`; `regex`: `siq topic regex`; `siq api std.x` lists any module (`std.x.NAME`: one item with docs).
Whole examples: `siq topic recipes`.

## Low level

C (`extern "c"{}`, `@link`, `Ptr[T]`, `@layout(c)`, `unsafe{}`, effects `!ffi !unsafe`): `siq topic ffi`. Inline `asm` (x86-64), SIMD `U8x16 F32x4 ..`: `siq topic simd`.

## Not Siqod

`x.to_string()` is `"{x}"`; `s.parse::<Int>()` is `s.parse_int()`; `n.digits(2)` is `n.radix(2)`; `for i,x in xs` is `for (i,x) in xs.enumerate()`. `a&&b||!c`, `elif` and a `;` between statements are read as `a and b or not c`, `else if` and a line break, with the warning W0030.
