# Siqod Language Design

Version 0.3. This document is the specification the compiler is built against. Every rule states its reason.

Siqod is written primarily by machines. The design optimizes, in order, for: correctness of generated code, local reasoning (a function is understood from its signature), predictable performance, and token economy. Human readability matters, but it is not the tiebreaker.

Markers: **[open]** not yet decided, **[measure]** to be validated by benchmarks.

---

## 1. Compilation model

**One binary, no external tools.** `siq` contains the parser, checker, optimizer, a native code generator and a linker. No C compiler, no LLVM, no system linker.

**No runtime layer.** Output is plain machine code: no interpreter, no VM, no garbage collector. The `freestanding` target needs no operating system at all.

**Backend.** SIR (Siqod IR, SSA form) → machine IR → instruction selection → register allocation → encoding.
- Targets: x86-64 first, then ARM64, RISC-V, WASM (emitted directly as binary; `--target wasm`, §11).
- Linker writes PE/COFF, ELF and Mach-O. Cross-compilation works out of the box: `siq build --target linux-x64` on Windows.
- Two optimization levels from the same backend: `dev` (fast compile) and `release`.
- Inline `asm` for code that must talk to the CPU directly.
- A SIR interpreter exists only to run `comptime` code.
- Debug information: every SIR value keeps the source position it was lowered from, and the backend writes a table of call sites (return address, function, file, line, stack bytes) with each function's frame depth. A native trap walks it and prints the call trace the interpreter prints, with lines: `  in pick at main.sq:2`. Code inlined into a caller keeps its own lines under the caller's name. DWARF line tables for ELF and CodeView/PDB for PE are not written yet.

**Performance strategy.** The language gives the optimizer facts C cannot:
- No shared mutable memory, so two accesses never alias.
- Purity is visible in the signature, so pure calls can be moved, merged, cached and parallelized.
- Exact types, monomorphization and ownership information remove most reference-count operations and bounds checks.

Target: 70–85% of C at first release, 90–100% as the optimizer matures. **[measure]**

**Bootstrap.** The compiler was first written in Rust, then rewritten in Siqod once the language could carry it. The compiler in Siqod (`selfhost/`) is the compiler of record and builds itself; new features go into it alone. The Rust compiler is frozen in `bootstrap/rust/`: no longer developed, it stays only as a from-scratch seed and for a final verification. Day to day the bootstrap starts from a published seed executable of the Siqod compiler, pinned by its SHA-256 in `bootstrap/seeds.sha256`.

---

## 2. Syntax

### 2.1 Basics
- Source files: `.sq`, UTF-8. Identifiers and operators are ASCII.
- Braces delimit blocks; indentation is not significant. Generated patches routinely break indentation; braces survive.
- One layout, produced by `siq fmt`: no indentation, line breaks as written, no blank lines, a space only where two tokens would otherwise lex differently (`docs/token-economy.md`). Formatting never changes the token sequence.
- No semicolons. A newline ends a statement.
- Everything is an expression. The last expression of a block is its value.
- Comments: `//` and `///` (documentation). No block comments.
- Strings interpolate `{expr}`; `\{` is a literal brace. There are no raw strings (one more string form to choose between): a regular expression writes its counts `"a\{2,5}"`, and a string whose braces hold only a count is caught, `{2,5}`, `{2,}` and `{,5}` as an error (E0006) and a lone number `{2}` as a warning (W0007), both fixed by `\{`.
- Naming is enforced by the compiler: types `PascalCase`, values, functions and modules `snake_case`, constants `SCREAMING_CASE`. A name's kind is visible without looking it up. A camelCase local or parameter is only the warning W0009 (6.1n).

### 2.2 Keywords (43)
```
fn let var const type struct enum trait impl pub use as
if else match for in while loop break continue return
mut own test prop requires ensures invariant assert
comptime unsafe extern defer with dyn self Self
and or not true false
```
`print` and `args` are prelude functions, every library module is reachable by its name with no `use` (`io.write`, `fs.read_text`, `json.parse`, `time.now`: the compiler adds the `use std.X` the file left out, §2.5), and `main` is a function with inferred effects, `pub` or not. `some`, `none`, `ok`, `err` are prelude names, not keywords. `asm(...)` is a built-in function. All keywords are common English words that tokenize as a single token.

### 2.3 Line rules
- Newlines inside `( )` and `[ ]` are ignored.
- A line ending in an operator, `,`, `=`, `->` or `=>` continues on the next line, as does a line followed by one starting with `.` (method chains).
- Fields, variants, match arms and struct literal fields are separated by a comma or a newline.
- A struct literal in the head of `if`, `while`, `for` or `match` must be parenthesized: `if p == (Point { x: 0, y: 0 }) { }`.
- `else` may start a new line.

### 2.4 Operators
```
+ - * / %          arithmetic (overflow panics, see 3.2)
**                 power: `Int ** Int` (exponent not negative) and `Float ** Int`
== != < <= > >=    comparison (cannot be chained)
and or not         logic
& | ^ << >> ~      bits
.. ..=             ranges
?                  error propagation
=> ->              match arm, return type
|x| expr           closure
```
Operators dispatch to standard traits (`Add`, `Eq`, `Ord`, `Index`, ...). New operators cannot be defined. `+ - * / %` take the type of the right operand and of the result as trait arguments, `Mul[Rhs, Out]` (5.11a2): `impl Mul for V` is `Mul[V, V]`, `impl Mul[Float] for V` (`v * 2.0`) is `Mul[Float, V]`, `impl Mul[V, V] for Float` (`2.0 * v`) and `impl Mul[Vec4, Vec4] for Mat4` (`m * v`) name both; a type may have several impls of one operator for different right operands (the right operand picks the impl, an integer literal for a `Float` is the fix `.0`), and a numeric left operand may be implemented by the library or the program that owns the right type (the orphan rule looks at the trait arguments too). A prefix `-` calls `Neg` (`fn neg(self) -> Self`), `+=`, `-=`, `*=`, `/=` and `%=` call the operator and need its result to be the type of the place (`pos += vel * dt`). The bound `[T: Mul]` means the form of a type with itself, so generic code never meets a mixed impl.

Library types use the operators of Python where they read the same: `Str + Str` and `List[T] + List[T]` join (also `+=`), `Str * n`, `n * Str`, `List[T] * n` and `n * List[T]` repeat (also `*=`), and `a ** n` is the power. They are not trait impls but fixed rules of the checker, lowered to the library functions `Str.repeat`, `List.plus`, `List.times`, `Int.pow` and `Float.powi` (strings join by the `concat` operation interpolation uses), so no backend knows them. `**` binds tighter than a prefix operator on its left and associates to the right: `-2 ** 2` is `-4`, `2 ** 3 ** 2` is `512`, `2 ** -1` parses (and traps: the exponent of an `Int` power must not be negative). `Int ** Int` overflow traps like multiplication. There is no `Float ** Float` (the runtime has no `pow`), no `**=`, and `Str + Int` is an error that points to interpolation (`"n={n}"`).

Closures have two shorthands, both expanded by the parser (the formatter works on tokens, so the written form is kept; tools that read the syntax tree see the expansion):

- **Destructuring parameters**: `|(a, b), c| body` is `|_p1, c| { let (a, b) = _p1; body }`, the hidden name taken from the offset of the pattern. A tuple of places is also an assignment target, `(a, b) = (b, a + b)`: the right side is computed completely, then each element is stored (`(xs[i], xs[j]) = (xs[j], xs[i])` swaps).
- **`_` in a call argument**: an argument that contains `_` (as an expression, not a pattern) is the body of a closure whose parameters are its `_`s, in order of appearance, one parameter per `_` (hidden names `_u<offset>`): `xs.map(_ * 2)`, `xs.fold(0, _ + _)`, `xs.sort_by(_.len())`. The closure belongs to the innermost call whose argument contains the `_` with something around it (`xs.map("{_}!")`, `xs.map(f(_ + 1))` gives `f` the closure); an argument that is just `_` belongs to the expression around the call, so `xs.map(add(_, 1))` is `xs.map(|x| add(x, 1))` and a statement `let inc = add(_, 1)` makes `inc` a function (Scala's rule). A `_` inside an explicit closure body, in a list literal or anywhere outside call arguments is E0113.

Writing `&&`, `||`, `!`, `;` or `a < b < c` is an error that carries the correct spelling as a machine-applicable fix.

### 2.5 Further rules
- No numeric suffixes: `let x: U8 = 10`, not `10u8`.
- Shadowing of locals is allowed (6.1o, it was an error before): a new `let`, parameter, closure parameter or pattern variable hides an earlier local of the name for the rest of its scope; a parameter or local may also have the name of a module-level item, which it hides inside that function (the item is reached with its module name).
- A local may be named `ok`, `err` or `some` (`let ok = x > 0`, a parameter `err: Str`, a binding `some(ok) => ...`): models name booleans and messages that way all the time (6.1f). The prelude constructors keep their meaning wherever they are written with an argument list (`ok(v)`, `err(e)`, `some(v)` are the constructors even beside a local of that name, in expressions and in patterns; `?` is unaffected), and a plain `ok` is the local. `none` is also a pattern and cannot be a local; the other built-in names (`panic`, `todo`, `unreachable`, `asm`, `type_info`, `embed`, `size_of`) stay E0201. A generic parameter is the innermost name: `T.from(x)` in a library function is its `T`, never an item of the program that happens to be called `T`.
- A statement throws its value away (6.1f). The branches of an `if`/`else` and the arms of a `match` used as a statement (not the last line of a block that is a value) need not agree on a type, so `if c { m[k] += 1 } else { m.insert(k, 1) }` is fine though `insert` returns the old value. A block that must be `()` (the body of a function with no result type, a loop body, a branch of such a statement) may end in a call whatever it returns; any other value there is E0400 with the fix `let _ = value`, and a `Res` that is dropped stays E0437 (`?` or `let _ =`), reported at the branch that drops it. The last expression of a function with a result type is its value, as before.
- A method called on a value whose type is decided further down (a closure parameter that the call fills in, the key type of a `Map.new()` that is filled later) is looked up when the function is done, not guessed: the checker records the target for the backends, and a receiver that is still unknown then is E0480 (annotate it). A backend that cannot compile something the interpreter runs says so with `error[E0481]`, never with an internal message (6.1g).
- An `Opt` or `Res` is never turned into text by accident (6.1g, the last two first-try failures of the re-run: `print("{xs.min()} {xs.max()}")` printed `some(1) some(3)`, and `c.to_str()` on an `Opt[Char]` was an unknown method with no hint). Rule: a value of type `Opt[T]` or `Res[T, E]` put into text, by interpolation `"{x}"` or as the argument of `print`, is E0482 with the safe fix `.unwrap()` inserted after it (not offered where the expression is not a call, a name, a field, an index or a `?`, which would need parentheses). Not an error: a nested one (`List[Opt[Int]]`, a field of a derived `Show`), a value whose type is still unknown (`print(none)`), and the explicit form `x.show()` (`Show.show`, an ordinary `Str`: `"{x.show()}"` writes `some(3)`, `ok(7)`, `err("bad")`), also `unwrap_or(d)`, `map(f)`, `match`. There is no format specifier and no new syntax (`{x?}` would read as the `?` operator). A method or a field that `Opt[T]` or `Res[T, E]` lacks and `T` has (`c.to_str()` with `c: Opt[Char]`, `xs.first().name`) is E0425 as before, but the message says the `T` in it has the method, the safe fix inserts `.unwrap()` after the receiver, and the note names `unwrap_or`, `map` and `match`, and `?` when the enclosing function returns an `Opt` (for an `Opt`) or a `Res` (for a `Res`). Library, tests and corpus that printed an `Opt` for debugging write `.show()` now.
- E0216 (a field private to the module of its struct) is reported once per struct, with one patch that removes `priv` from every private field of the struct (the patch may lie in another file of the package: `check --brief` names the file).
- Unused local bindings warn; prefix with `_` to silence.
- **The natural first guesses are valid (6.1j).** A fix-patch does not raise the first-try rate, only accepting the guess does, so these are accepted without weakening a check:
  - *Library modules need no `use`.* Written `fs.read_text(p)`, `json.parse(s)` or `time.now()` with no import, a module of the library (every name of `std.*`, `core` and `prelude` aside) gets its `use std.X` from the compiler (`stdlink.link_text`), as `io`, `env` and `math` always had. The prefix stays written at every call; there is no import of a single name. Not added when the file already imports the module (any alias), or the package has an item, an import alias or a module of that name; a local, a parameter or a pattern binding of that name still wins where it is in scope (the module is linked and unused). Caps and effects are checked as before: `fs.read_text` still performs `!fs`. A module of a package that mentions a library module without importing it still gets `E0200` with the fix `use std.X` (the injected import belongs to the root file).
  - *A bare variant where the enum is known.* `v == Null` with `v: json.Value`, `return Empty` in a function that returns the enum, `let m: Mode = Fast`, an argument of a parameter of the enum's type, and with a payload `Num(3)` where the enum is wanted. Only where the expected type is a known enum with a variant of that name (`ident_or_variant` in `typeck.sq`; the lowering reads the choice from `Ck.bare_ok`): no guess from the enums in scope, no unique-variant search. Anywhere else (`Null == v`, `let x = Null`) the unknown name is `E0200` with the guessed fix `Enum.Variant`, as before (the resolver keeps the report and the type checker drops it when it accepted the name, `Ck.bare`).
  - *`x.to_str()` on anything that has `Show`* (`Int`, `Float`, `Bool`, `Char`, `Str`, derived or written `Show`): the text `"{x}"` writes (a default method of the prelude's `Show`, lowered like `show`). On an `Opt` or a `Res` it is E0482 as in text.
  - *`text.bytes()` where `Bytes` is expected* (`http.reply_bytes(200, k, s.bytes())`) is `text.to_bytes()`; elsewhere `bytes()` is still the `List[Int]` of the UTF-8 bytes.
  - *A package with `main.sq` at its root* (a `siq.toml` next to it and no `src/main.sq`) starts there (`front.main_file`).
  - Effects: see §6 (a written effect list on a private function is a lower bound; `main` and private inherent methods are inferred; `!stdio`).
  - `check --brief` lists errors before warnings (the first line is what stops the build; a warning alone never does).
- **A closure may change an outer `var` while the call it is given to runs (6.1k).** A closure literal written directly as an argument to a parameter the callee does not keep captures the outer `var`s it assigns to, or calls a changing method on (`push`, `insert`, `m[k] += 1`), as a borrow for the length of the call: `xs.for_each(|x| total += x)`, `xs.sort_by(...)`, `task.scope(|s| ...)`, `apply(|x| ...)` where `apply` is the program's own. A closure body may also be an assignment (`|x| total += x`), parsed as a block holding it. A parameter is *not kept* when its function type is written (`|T| -> U`), it is not `own`, and the callee's body only calls it or passes it on to another such parameter or as a literal closure argument (inferred from the body and its calls, by `typeck.param_not_kept`, optimistic over recursion; a function with no body, a generic `F`, a trait method, a field, a `let` that holds the closure, a return, a list, a `spawn`, `task.start`, `Shared.update/read/modify` and every handler is *kept*). Implementation: no new type; the closure gets a cell (`Shared.new`) per such variable, takes the value out when it starts (`Shared.sys_take`, a plain local from then on, so a push mutates in place) and puts it back at every return (`ret`); the caller reads the variable back from the cell once the call is done (`Lw.call`), so nested closures compose (each level copies in and out). Exclusivity: the receiver and the other arguments of the call must not mention the variable (`xs.map(|x| xs.push(x))` is E0484); two closures of one call changing the same variable are E0484 too. A closure that is kept (stored, returned, spawned, held in a `let`) still holds a copy, and changing an outer `var` in it is E0483 (the note points to `Shared`). `List.for_each(f)` exists for the guess.
- **A value that is thrown away is dropped (6.1k).** The last expression of a block that must be `()` (a function that returns nothing, a closure whose expected type gives `()`, a branch or arm used as a statement) may be any value: `0`, `x + 1`, a call. It is dropped; `fn f() { x + 1 }` is not an error (a model that forgets `-> Int` gets a type error at the caller instead). Only a `Res` is reported (E0437, §5), because an error would go unnoticed.

- **More natural first guesses are valid (6.1l, from the 3-sample large run).**
  - *`Unit` is `()`* wherever a type is written (`fn f() -> Unit`, `Res[Unit, Str]`), unless the program declares a type of that name (`tyctx.lower_path`, after the program's own types; the resolver lets the name through).
  - *A closure with one parameter per part of a tuple* (`m.entries().map(|k, v| ...)`, `sort_by(|k, v| v)`) where a function of one tuple `(K, V)` is expected: `typeck.closure` types it as taking the tuple, and `lower.closure` binds the names to the parts (`ITupleGet`). The arity must equal the tuple's; any other count is E0400 as before. `|(k, v)|` already worked. A two-parameter closure given to `sort_by` on a list of pairs is a comparator when its body uses both parameters (`sort_by(|a, b| a.1 - b.1)`, 6.1m) and takes the pair apart when it does not (`|_k, v| v`).
  - *Comparators (6.1m).* `sort_by`, `min_by` and `max_by` of a `List` accept a key function of one parameter (unchanged: keys are computed once, stable merge sort) or a comparator of two, `xs.sort_by(|a, b| a.1 - b.1)`, `xs.sort_by(|a, b| b.score.cmp(a.score))`, `xs.max_by(|a, b| a.age - b.age)` (the guess of d02#1 and d03#1 to #3). The form is chosen when the call is checked, by the arity of the argument: a closure literal's parameter count, a function of the program or a local of function type by its type (`typeck.field` renames the method to `sort_cmp`, `min_cmp` or `max_cmp`). The comparator returns an `Order` or a number of `Int`, `I8`, `I16`, `I32`, `Float` or `F32` (negative: first is smaller, zero: equal, positive: first is larger; the trait `CmpResult` with `rank`, implemented for those types); anything else is E0428 with a note. `sort_cmp` is a stable merge sort over indices (an element moves ahead of an equal one never), `min_cmp` and `max_cmp` keep the first of equal elements as `min_by` and `max_by` do. For a list of pairs a closure of two parameters that does not mention both is the key function of 6.1l.
  - *A method with no parameters written without `()`* (`c.code`, `s.len`, `xs.first`) is called when there is no field of that name, the method takes `self` read-only, has no effects, and no function type is expected there (`typeck.field` records it in `prop_calls`; `lower` lowers it as the call). Methods that change the receiver, have effects or take arguments are never called this way, so the old reports stay (E0428 on a comparison, E0400). A method value of no parameters was of no use.
  - *`test` and `prop` are keywords only where a test starts*: the lexer makes them names unless a string literal follows (`test "adds" {`). `type`, `match`, `use`, `mut`, `own`, `with`, `dyn`, `in` and the rest stay reserved words (`requires`, `ensures`, `invariant`, `comptime`, `defer`, `extern`, `unsafe` too): only `test` and `prop` were guessed as names.
  - *A `let` the function changes is a `var`* (assignment, `m[k] += 1`, a changing method such as `push` or `insert`, `f(mut x)`): the checker makes the local mutable when its declaration is a plain `let name = ...` and the change is in the same function, not in a closure written inside it (`typeck.promote_let`, also for `f(mut x)` in `note_mut_arg`); no fix and no warning, since the program is valid as written. E0426, E0408 and E0451 remain for parameters (they need `mut`; E0408 and E0426 carry the fix `mut `), for variables a closure written inside the function changes from outside it (whichever change comes first: `let_in_closure`), and for `let` with a pattern (`let (a, b) = ...`). A closure that passes an outer `var` on as `mut` (`xs.for_each(|x| fill(mut ys))`) now changes it for real: it was a silent copy before (the cell rules of 6.1k apply, `note_mut_arg`).
  - *The handler of an HTTP server may change the variables of the function around it* (`http.listen(...)?.serve(|req| ...)` with a `Map` store or counters, the b01 and b05 programs). `serve` answers each connection in a task of a `task.scope` and hands the handler to those tasks, so it was a kept parameter (E0483). The rule is now: a parameter that the callee passes only into closures given to `s.spawn` of a `task.Scope` (the library type, not a type of the program that has a `spawn`; the scope ends before the function does) or on to such parameters is *scoped* (`typeck.arg_scoped`), and a closure literal given to it may change outer `var`s with the cells of 6.1k. Since tasks are cooperative, a handler that does not wait runs to its end before another request is served, so the one cell is taken and put back each time; a handler that waits while it holds a variable would find it taken by the next request, so it is E0485 (`effects.sq`: no `!async` or `!net` call inside such a closure, also through a private function, checked after the fixpoint of the inferred effects; `time.sleep` is not detected, as `!time` also covers the clock). A closure literal given directly to `s.spawn` stays kept (E0483): the call returns before it runs. The cheaper alternatives were rejected: closures with `mut` parameters are still missing from the language (6.1g9), and a machine fix to `Shared` would rewrite every use of the variable.
  - *Every library error has `Show`* (`fs.Err` and `json.Err` lacked it: `main` returning `Res[(), fs.Err]` was E0217 from the entry wrapper); `@derive(Eq, Show)` on both.

- **The compiler builds what the checker accepts, and more first guesses are valid (6.1n, from the 3-sample large run after 6.1m).**
  - *A closure with many captures* was refused natively (E0481 "takes at most 6 integer or 8 float parameters"): the captures are parameters of the closure's function, and a closure value is called through registers. `lower.closure` now puts all captures in one tuple when captures plus arguments would be more than six integers or eight floats, and takes it apart when the closure starts (the cells of 6.1k included); no backend changed. The result type of a closure whose body never ends (the `T` of `task.scope(|s| loop { ... })`, an accept loop, b02#2) was left unknown and refused natively ("type `?132` needs the memory model"); a variable that only such a body was unified with is `()` when nothing else decides it (`typeck.note_never`, `finish`). Other unknown types stay unknown: `let f = |v| v[0..2]` is still E0481 natively.
  - *A type named like a library type* (`struct Order` in an invoice program, `Map`, `Set`, `Scope`, `Range`, `Index`, `Pool`, `Json`, `Opt`, `Res`) was E0201 or, for `Order`, a wall of E0217 errors from the library. The program's own type is now `main.Order` to the compiler (`qualify.shadow_library`, run by `stdlink.link_text` on the program's items: every place the name is written) and the library keeps its own `Order`; derived `Show` and `type_info` still say `Order`. The names the language is made of stay reserved (E0201): `Int`, `Str`, `List`, `Array`, `Slice`, `Bytes`, `Ptr`, `Never`, the numbers, `Bool`, `Char` and the SIMD types; the names of the prelude's traits (`Eq`, `Ord`, `Hash`, `Show`, `Clone`, `Default`, `Add`, `Sub`, `Mul`, `Div`, `Rem`, `Neg`, `From`, `Send`) were reserved too until 6.1p, which allows them for a struct, an enum or an alias of the program (a `trait` of the program with such a name stays E0201). A program that shadows `Opt` or `Res` gets its own type by that name; `some`, `ok`, `err` and `?` keep the library's. Modules of a package were already qualified; they may take these names now too.
  - *A bare variant inside `ok(..)`, `err(..)` and `some(..)`* (`ok(VI(1))` in a function that returns `Res[Val, E]`, c01): the type that is wanted of the call is unified with the type of `ok`, `err` or `some` before the arguments are checked, so the argument is expected to be a `Val`. With no expected type anywhere (`let x = if c { VI(1) } else { VN }`) the bare name is still E0200.
  - *Escapes.* Text and char literals take `\a \b \f \v`, `\/` and `\xHH` (a byte below 128) besides `\n \r \t \0 \\ \" \' \{ \} \u{HEX}`. In a text, a backslash that starts no escape (`"\d+"`, `"C:\path"`, a JSON `"\u00{h}"`: a letter or sign the escapes do not know, `\u` without a brace, `\x` without two digits) is kept as a character with warning W0010 and the fix `\\`; a char literal `'\'` (no closing quote after the `\'`) is the backslash with warning W0008 and the fix `'\\'`. `\x80`, `\u{110000}` and the like stay E0003.
  - *Naming of values* is a warning, not an error: a camelCase local or parameter (`byLen`, `inList`) is W0009 with the snake_case name as a guessed fix (the program is unambiguous, and renaming needs every use); types, traits, variants, constants, functions, fields and modules keep E0210.
  - *A `let` that a closure changes* (`let rem = ...; xs.for_each(|x| rem.insert(x, 1))`, d04#3) is a `var` like any `let` the function changes (`promote_let` no longer stops at closures); the rules of 6.1k decide whether the closure may change it (a closure the callee keeps is E0483 as for a `var`).

- **The remaining first-try failures of the 3-sample run after 6.1n (73/90) (6.1o).**
  - *A quote written `\"` inside the braces of an interpolation* (`"cycle: {c.join(\" -> \")}"`; a02#3 and e03#2) is read as `"` with the warning W0011 (the fix removes the backslashes). The braces of an interpolation hold plain code, so `\"` there can mean nothing else; the lexer follows a text opened by `\"` up to the `\"` that closes it, and the parser reads the expression with those backslashes blanked (`lexer.plain_quotes`, same length, so spans stay). The other two runs with E0005 (b04#1, e04#3) lacked the last `}` of `main` in a file with no indentation: the error is at the `{` that is never closed, with the fix that inserts the `}` at the end of the file; it is not guessed (a file cut short would then compile).
  - *Shadowing is allowed* (e02#2: `let path = arg(0)`, later `let path = match tgt.find("?") {..}`). "No shadowing of locals" was a rule of readability, not of soundness: every local has its own identity in the resolver, so the new `let`, parameter, closure parameter or pattern variable hides the old name for the rest of its scope, as in Rust (E0205 stays only for a name bound twice in one parameter list or pattern; unused bindings still warn, and a `let` the function changes is still made a `var`). The price is that a name can mean two things in one function; the models' habit (re-using a name for the trimmed, parsed or unwrapped form of a value) is common enough that refusing it cost first tries.
  - *A `{` that opens no interpolation is the character* (W0012, fix `\{`): one that no `}` closes on its line (`c == "{"`, `"open {"`), and one that starts a JSON member (`"{\"a\":1}"`). Before, the scan ran across the closing quote and reported E0002 and E0006 at the end of the line. An empty `{}` and a count like `{2,5}` stay E0006. A `{` followed by a text and a `}` on the same line (`"{" + x + "}"`) stays an interpolation of that text: a text alone between braces is a legal expression, so it is not guessed.
  - *A one-character text and a `Char` are the literal of the type that is wanted* (`c == "-"`, `"-" == c`, `cs[i] == " "`, `s == '-'`, `let c: Char = "x"`): `check_expr` records the wanted type for such a literal and the lowering writes that constant. A value of the other type (`c == other_text`) stays E0400.
  - *`xs.par_map(f)`, `par_filter`, `par_reduce` are methods of `List`* (d03#3; the topic `tasks` already called them so): `impl[T:Send] List[T]` in `std.task`, and a program that writes `.par_map(` imports `std.task` without `use` (`stdlink`).
  - *`Map[Str, T]` and `OrdMap[Str, T]` have a `Json` form* (e05#3: a `@derive(Json)` struct with `customers: Map[Str, Customer]`): an object, members in key order for `Map` and in insertion order for `OrdMap`; decoding builds the map and names the member in the error path (`$.customers.b`). Other key types are not `Json`. `Data` of e05#2 was the program's own struct without `@derive(Json)`: not covered, the error says to derive it (a derive is explicit; guessing it would give every struct a JSON form).
  - *A `Bool` comparator* (`xs.sort_by(|a, b| a.id < b.id)`, e05#2) says whether `a` comes before `b`: `CmpResult for Bool`, `true` ranks as less. `max_by` with a comparator compares `cmp(best, x)` for it.
  - *Types of other languages* (`str_t`, `String`, `Vec`, `HashMap`, `double`, `Option`...) in a type position are E0202 with the guessed fix to the Siqod type (c04#3 wrote `List[str_t]`).

- **The remaining first-try failures of the 3-sample run after 6.1o (77/90) (6.1p).**
  - *The combinators models expect on `Opt` and `Res`*: `Res.unwrap_err()` and `expect_err(why)` (a01#1), `map_or(fallback, f)`, `map_or_else(g, f)` (`g` takes the error for a `Res`, nothing for an `Opt`), `unwrap_or_default()` (the type's `Default`: `0`, `""`, `false`, `[]`; needs `T: Default`), `Opt.is_none_or(pred)` and `Opt.zip(other)`. Not added: `or` and `and` (keywords of the language, not method names); `ok()`, `err()`, `is_ok_and`, `is_err_and` and `unwrap_or_else` already existed.
  - *Copies, by the name of a copy*: `sorted_by(f)`, `sorted_by_key(f)` and `sort_by_key(f)` (d02#3 wrote `sorted_by(|e| ..)`) are `sort_by`: a sorted copy, `f` a key or, for `sorted_by` and `sort_by` alone, a comparator of two parameters (typeck picks `sort_cmp` by the closure as it does for `sort_by`). `sort_by_key` is not in place as in Rust: no list method with a key sorts in place (only `sort()` does), so a discarded result is the usual E0437. `sorted()` and `reversed()` were there.
  - *A struct without `@derive(Json)` given to `json.encode`* (b05#2: `ErrOut`) stays E0428: a derive is explicit, and an implied one would give every struct a JSON form (a program's types would carry code nobody asked for, and the check "does this field have a `Json` form" would never fail). The error now has the safe fix: `@derive(Json)` on its own line above the struct, or `, Json` inside the `@derive(..)` it has. The same fix is on every E0428 that names a trait `@derive` can give (`Eq`, `Ord`, `Hash`, `Show`, `Clone`, `Default`, `Json`) for a struct or enum of the program, and on "cannot derive `T` for `S`: field of type `F` does not implement `T`" for the type `F`, when `F` is a type of the program (the fixes apply in rounds: `siq fix` takes the non-overlapping ones and checks again). A type of the library or of another module has none.
  - *`asm` is a keyword only where it starts an inline-asm block* (c04#1: `fn asm(text, ops, args, lines)` in an assembler): the program's own function, struct, constant or local named `asm` is allowed and wins; the call of the built-in is the one where nothing of the program has that name. Still E0201: the other built-in values (`some`, `none`, `ok`, `err`, `panic`, `todo`, `unreachable`, `type_info`, `embed`, `size_of`).
  - *A type named like a trait of the prelude* (e05#1: `struct Ord { .. }` for an order of a customer, a `Show` enum, an `Eq`): a struct, an enum or an alias of the program may take the name by the rule of 6.1n (`main.Ord` to the compiler, `Ord` in messages and derived `Show`); the traits `Ord`, `Eq`, ... of `@derive`, bounds and operators are the library's, and in the program's text every written `Ord` is the program's own type (so `T: Ord`, `impl Ord for X` and `@derive(Ord)` cannot be written next to it: a program that needs both names one of them differently). A `trait` of the program named like a prelude trait is E0201 (its `@derive` and operators would be ambiguous). Truly ambiguous, so still reserved: the types of values.
  - *The other runtime failures of the run are the programs' own*: a04#2 (a code fence writes a newline after `<code>`), c01#2 and #3 (the column counts the carriage return of a Windows line ending), c02#2, c03#2 and #3 (their own JSON and TOML writers print a tab and a newline raw; the library's `json.encode` escapes them), c04#2 (`break` leaves the loop before the error is written: the step limit is never reported), f03#1 (a handler answers `201` to a `GET`; `http.reply` takes the status given and has no default to blame). The library was not changed for them.

- **Why the parser programs (c01 to c05) miss (6.1q).** Seven of the fifteen runs failed first try (Siqod 53% against 80 to 100% for the other languages); each was traced in its first answer and, for the escapes, in the solver's own command (the table is in the Log of `tasks.md`). Library and docs: (1) `Str.lines()` (`std.core`): the pieces between line feeds, a `\r` before the feed dropped, no empty piece after the last feed (`"a\r\nb\n".lines()` is `["a", "b"]`, `"".lines()` is `[]`; a lone `\r` stays; `split("\n")` is unchanged). The other languages read a file as lines by default (Python's text mode, Rust's `lines()`, Go's scanner) while `fs.read_text` is exact (c02 counts bytes), so a Siqod program that never thinks of Windows line ends counted the `\r` in a column (c01#2, #3: `3:5` for `3:4`); the core and the reference now say `lines()` where they said `split("\n")`. (2) A line feed typed inside the quotes (c04#2: `"` at the end of a line and `"` at the start of the next, where `"\n"` was meant; E0005 and E0002 for ten lines, the run never recovered) is one E0002 whose guessed fix replaces the line feed with `\n`, with a note; the lexer goes on as if the writer had written `\n`, so no second error follows. `check --brief` and the human fix line show a replaced line feed as `\n`. (3) Not a language matter: the escapes. In c02#2, c03#2 and c03#3 the solver's command had `"\\n"` (a backslash and an `n`, for a writer that prints escapes) and the file on disk had `"\n"`: the pairs were lost between the command and the file in 16 of the 22 Siqod heredocs that had one (54 of 72 pairs) and in none of 54 pairs of Python, Rust and TypeScript answers written the same way (the cause is in the harness's tool layer, not in `check.py`, `siq fmt` or `siq check`, which leave the file alone); the Rust tests of this repository carry the same loss in a handful of `replace("\r\n", "\n")` literals, written with a raw line feed and no `\r`, harmless there. The core now says what an escape is (`\n \t \\ \"`) and the text sheet that `"\\n"` is two characters. (4) The rest is the programs' logic (c04#1 was the name `asm`, fixed in 6.1p; c04#2 broke out of its loop before writing the error). The reference and the core were made shorter (same rules, less wording) and now carry shadowing with the automatic `var`, the comparator of `sort_by`, `lines` and `map_or`; the "`let x` twice" row of the mistakes table, wrong since 6.1o, is gone.

### 2.6 Example
```siqod
use std.fs
use std.json

/// A user record.
@derive(Eq, Show, Json)
pub struct User {
    id: Int
    name: Str
    email: Opt[Str]
    invariant id > 0
}

pub enum LoadErr {
    NotFound(Int)
    Io(fs.Err)
    Parse(json.Err)
}

/// Reads a user from disk.
pub fn load_user(id: Int) -> Res[User, LoadErr] !fs
    requires id > 0
{
    let text = fs.read_text("users/{id}.json")?
    ok(json.decode[User](text)?)
}

pub fn greet(u: User) -> Str {
    match u.email {
        some(e) => "Hello {u.name} <{e}>"
        none => "Hello {u.name}"
    }
}

test "greet without email" {
    assert greet(User { id: 1, name: "Ada", email: none }) == "Hello Ada"
}
```

---

## 3. Types

### 3.1 Primitive and core types
| Type | Meaning |
|---|---|
| `Int` | 64-bit signed. The default integer, including indices. |
| `I8 I16 I32 I64 U8 U16 U32 U64` | Fixed width, for FFI, binary formats and hardware. |
| `F32 F64`, `Float` = `F64` | Floating point. |
| `Bool`, `Char` | `Char` is a Unicode scalar value. |
| `Str`, `Bytes` | Immutable UTF-8 text; raw bytes. |
| `Buf[T]` | A packed buffer of numbers, changed in place (below). |
| `List[T] Map[K, V] Set[T]` | Collections. `Map` and `Set` keep keys ordered (`K: Ord`); read with `m.get(k)`, iterate with `m.entries()`. |
| `Array[T, N]` | `N` values of `T` kept together, a value like a tuple of `N` equal types (below). |
| `Slice[T]` | A view into a sequence; parameters only. |
| `Opt[T]` | `some(x)` or `none`. Replaces null. |
| `Res[T, E]` | `ok(x)` or `err(e)`. Replaces exceptions. |
| `()`, `Never` | Unit; the type of expressions that do not return. |

`Buf[T]` is the mutable packed buffer: `T` is a number type of a fixed size (`U8`, `I8`, `U16`, `I16`, `U32`, `I32`, `U64`, `Int`, `F32`, `Float`; anything else is `E0470`), and the elements lie side by side at that size (`[count | len | elements]`, the memory rounded up to whole words), where a `List` spends 8 bytes on each. It is a value like a list, with the same copy-on-write: `b[i] = x` stores in place when the buffer has one owner and copies it first when it has another, so a copy never sees a later change. `Buf.new(n)` gives `n` zeros, `b[i]` and `b[lo..hi]` read (an element has type `T`, a slice is a new buffer), `for x in b` iterates, `b.len()`, `b.fill(x)`, `b.copy_from(at, src, lo, hi)` (a word at a time; `src` may be a copy of `b`), `Buf.of(list)` and `b.to_list()` convert, `Eq` and `Show` (the list of elements) are there, and every index or range out of bounds traps like a list's. A `Buf[U8]` and `Bytes` are the same memory: `b.to_bytes()` and `bytes.to_buf()` cost one reference count at any number of owners (the bytes are copied when the buffer is next changed, by copy-on-write). `U8x16.load_buf(b, i)` reads the 16 bytes of the elements from `i` on (16, 8, 4 or 2 of them, the low byte of each first) and `b.store16(i, v)` stores them, natively and in the interpreter (`wasm` has no vectors). Framebuffers, glyph atlases, vertex data and sound are `Buf`s (§11, `docs/ui-design.md`). Loops over a `Buf` cost what the same loops over a `Ptr` cost (`docs/performance.md`, 5.6c2).

`Bytes` is immutable like `Str` and natively laid out the same way (`[rc | len | bytes]`), without the promise of UTF-8, so `s.to_bytes()` and a validated `b.text() -> Opt[Str]` cost one reference count. Its elements are `Int`s from 0 to 255 (`b[i]`, `for x in b`: an `Int` rather than a `U8`, as the library computes on bytes in `Int`), `b[a..b]` slices bytes, `Bytes.of(values)` takes each value modulo 256, `b.plus(c)` and `Bytes.join_all(parts)` join (no `+` yet). It has `Eq` and `Show` (the list of values), no `Ord`. Network reads and writes (`read_bytes`, `write_bytes`), HTTP bodies (`req.body`, `resp.body`; `text()` reads one as text, U+FFFD for bytes that are not UTF-8), Base64 (`encode_bytes`, `decode_bytes`) and `hash.sha256_bytes` take and give `Bytes`; the interpreters hold them as lists of values.

**[decided 2026-11-18] `F32` that stays `F32` (a language change, P7 of `docs/gpu-design.md`): a real `F32` type with its own single-precision operations; `Float` stays `F64`.** Floats are held as doubles in SIR (§11): an `F32` is an `F64` that is narrowed at the FFI, so `F32` arithmetic rounds once in double precision, not in single, and `F32` programs are not bit-reproducible against hardware or between targets that differ in how they narrow. Recommended: a real `F32` type with its own operations (`+ - * /`, `sqrt`, comparisons, conversions) lowered to single-precision instructions on every backend and in the interpreter, with no implicit fused multiply-add. It is needed for shader semantics on the software GPU device that match the GPU's single precision, and for `F32` determinism across targets. The alternative, single precision in the shader subset only, leaves `F32` outside shaders inexact. Not decided; until it is, deterministic art maths is `F64` (`docs/art-design.md` A1). Task 5.9g0a `[?]`.

There are no implicit conversions. `x.to[F64]()` converts explicitly. A `Char` converts the same way to `Str` and `Int` (`c.to[Str]()` is `"{c}"`, which stays the cheaper spelling, and `c.to[Int]()` is `c.code()`): the prelude trait `From[Char]` is implemented for both and `Char.to[T: From[Char]]` calls `T.from(self)` (6.1f); any other target is E0428 with a note. Integer literals adapt to any integer type and float literals to any float type, but an integer literal never becomes a float: `x * 2` with `x: Float` is an error whose fix is `2.0`.

**Fixed arrays (5.6c5f).** `Array[T, N]` (`N` an integer literal) is a value of exactly `N` elements of `T`: the object of a tuple of `N` equal types (a heap object that scalar replacement removes where it does not escape, and that a copy leaves independent: the elements are shared until one is written, then the writer's copy changes in place). `[a, b, c]` is an `Array[T, 3]` where one is wanted (a wrong count is `E0486`), `Array.fill(x)` is `x` repeated `N` times with `N` from the wanted type (`let a: Array[Float, 16] = Array.fill(0.0)`; an `N` nothing gives is `E0486`), `a.len()`, `a.get(i) -> Opt[T]`, `a.to_list()` and `Array.from_list(xs)` (traps unless the length is `N`). `a[i]`, `a[i] = x`, `a[i] += x` and `s.arr[i][j] = x` index with a bounds check: a constant outside `0..N` is `E0487` when the program is checked, a variable index traps (`array index out of bounds`); a constant index is a plain field access, a variable one a call of a small function per array type that switches on the index (so a loop over a big array should use `for x in a`, which reads each element once, or a `Buf`). `for x in a`, `==`, `<`, `Hash`, `Show` (`[1, 2, 3]` like a list), `Clone` and `Default` work; `Json` does not. It is a field of structs and enums and an element of lists, maps and other arrays, and the C array of an `@layout(c)` struct (§11). `std.vec`'s `Mat3` and `Mat4` hold `Array[Float, 9]` and `Array[Float, 16]`. **Not done**: slices of an array (`a[1..3]`), `map`/`zip` methods, an `N` that is a named constant or a generic parameter of a function (only the literal), an inline-in-the-parent layout (an array field is an object of its own, as a nested struct is).

### 3.2 Numeric safety
- Integer overflow panics in every build mode. Other behavior is opt-in, by method: `a.wrap_add(b)`, `wrap_sub` and `wrap_mul` compute modulo 2^bits of the type (every integer type; the low 64 bits of the product, then the type's width). **[open]** `sat_add`, `checked_add`.
- Division by zero and out-of-bounds indexing panic. Checks the compiler can prove redundant are removed.

### 3.3 Structs and enums
```siqod
struct Point { x: Float, y: Float }
enum Shape {
    Circle(Float)
    Rect { w: Float, h: Float }
}
```
- Fields are public unless marked `priv` (decided in 6.1i: every struct a model wrote for another module hit E0216 until each field said `pub`, and a field is rarely meant to be hidden). A `priv` field is private to its module: another module cannot read or set it, nor build the struct with a literal while it has one (E0216; the fix removes `priv`), so a library keeps its representation (`net.Conn`, `regex.Regex`) behind its functions; the library marks those fields `priv`. `pub` before a field is accepted and means the same as nothing. Variant fields are as visible as their enum.
- No inheritance. Shared behavior comes from traits.
- Enums may be recursive (`enum Tree { Leaf, Node(Tree, Tree) }`); the compiler boxes them. A struct may not contain itself by value; put the field behind `Opt`, `List` or `Ref`.
- Construction: `Point { x: 1.0, y: 2.0 }`, `Shape.Circle(1.0)`, `Shape.Rect { w: 1.0, h: 2.0 }`.
- A variant with a payload (and `some`, `ok`, `err`) is also a function value: `xs.map(Shape.Circle)`, `ui.input(label, v, Msg.Name)`, of type `|Float| -> Shape`. A variant with named fields is not (E0418). A function stored in a field is called as `(a.view)(m)` (or `a.view(m)` when the struct has no method of that name).

### 3.4 Pattern matching
- `match` must be exhaustive. Missing cases are reported as concrete patterns (`some(false)`, `Rect { .. }`) and the fix inserts the missing arms.
- Guarded arms (`x if x > 0 =>`) never count toward coverage.
- Unreachable arms warn.
- A `_` arm that stands for only a few enum variants warns and suggests naming them, so variants added later are not silently swallowed.
- `let` and `for` patterns must be irrefutable.
- Inside a match, variants may be written unqualified (`Circle(r)`); the scrutinee's type determines the enum.

### 3.5 Generics
- Square brackets: `List[Int]`, `fn max[T: Ord](a: T, b: T) -> T`. Angle brackets would be ambiguous with comparisons.
- Monomorphized: generic code costs nothing at run time.
- Explicit instantiation when inference has nothing to go on: `parse[Int](s)`.
- Lowercase generic parameters are effect variables (see 6).

### 3.6 Traits
```siqod
trait Area {
    fn area(self) -> Float
    fn is_big(self) -> Bool {
        self.area() > 100.0
    }
}

impl Area for Shape {
    fn area(self) -> Float {
        match self {
            Circle(r) => 3.14159 * r * r
            Rect { w, h } => w * h
        }
    }
}
```
- Static dispatch by default; `dyn Area` for dynamic dispatch.
- Orphan rule: `impl T for X` lives in the module of `T` or of `X`, so two packages can never conflict.
- The standard traits are ordinary Siqod source in the prelude: `Eq`, `Ord` (`cmp -> Order`), `Hash`, `Show`, `Clone`, `Default`, `Add[Rhs, Out]`, `Sub[Rhs, Out]`, `Mul[Rhs, Out]`, `Div[Rhs, Out]`, `Rem[Rhs, Out]` (both arguments default to the type itself), `Neg`, `Index[K, V]`, `From[T]`, `Iter[T]`, `Send`, `Json`.
- Derivable: `Eq, Ord, Hash, Show, Clone, Default, Json`. Deriving requires every field to implement the trait. `Send` (a value a task may return or send on a channel) needs nothing: every type but pointers and references has it.
- A missing trait method is reported with a stub carrying the exact signature.
- A method taking `mut self` needs a mutable receiver (`var` or a `mut` parameter).
- Associated functions are called on the type: `Point.new(1, 2)`, `T.default()`.
- Types implementing `Iter[T]` work in `for`; types implementing `Index[K, V]` support `x[k]`.
- `Map[K, V]` implements `Index[K, V]` in the library: `m[k]` reads (a missing key panics with `key not found in map`; `m.get(k)` returns an `Opt`), `m[k] = v` inserts or replaces, and `m[k] += d` (any compound assignment) starts a missing key from the `Default` of `V` (`0`, `0.0`, `""`, `[]`, `none`) with one lookup. They lower to the library methods `Map.index`, `Map.put` and `Map.slot` / `slot_get` / `slot_set`; a value type without `Default` is E0428. Other types can be changed by index only if they are lists or maps (E0408).

### 3.7 Inference
- Full local inference inside function bodies; expected types flow into closures and literals.
- **Public functions carry complete signatures**: parameters, return type, errors, effects. Code calling a function never needs to read its body.

---

## 4. Memory model

Goals: memory safety, no garbage collector, no lifetime annotations, performance close to C.

**Mutable value semantics** (in the line of Swift value types, Hylo, and Perceus reference counting):

1. **Everything is a value.** `let b = a` is logically a copy. Mutating `b` never affects `a`. With no shared mutable state there is no aliasing.
2. **Copies are cheap.** Heap-backed types (`Str`, `List`, `Map`, ...) are reference counted with copy-on-write. The compiler moves on last use, mutates in place when the value is uniquely owned, and cancels redundant increment/decrement pairs. Most code performs no reference-count operations at all.
3. **References cannot be stored.** References exist only while passing parameters. With nothing to outlive, lifetimes do not exist.
4. **Parameter modes:**

   | Declaration | Meaning | Call site |
   |---|---|---|
   | `x: T` | read-only borrow | `f(x)` |
   | `mut x: T` | in-place mutation, exclusive | `f(mut x)` |
   | `own x: T` | takes ownership | `f(own x)`, `x` is dead afterwards |

   The mode is repeated at the call site, so a single line shows what it changes.
5. **Exclusivity.** A value lent as `mut` cannot be accessed through any other path for the duration of the call (`f(mut a, a)` is rejected). Because references are never stored, the check is local. A `mut` argument may go through list or buffer elements: `f(mut xs[i].done)`, `f(mut t.items[i + 1])`, the index a variable, a literal or arithmetic on them (it is evaluated again to store the result back, so a call is refused, and so is an index the same call changes, `f(mut i, mut xs[i])`). Two elements `xs[i]` and `xs[j]` may be one, so `f(mut xs[i], xs[j])` and `f(mut xs[i], mut xs[j])` are `E0452`; literal indexes that differ (`xs[0]`, `xs[1]`) do not overlap. Reading an element of the value a call changes, `v.set(i, v[j])`, is fine: the element is copied into the argument first.
6. **Moves.** Only locals and `own` parameters can be moved. A moved local cannot be used again on any path until it is reassigned; a move inside a loop is caught on the next iteration. Parameters taken by borrow or `mut` belong to the caller and must be copied (`own x.clone()`). `own` applied to a field or a temporary passes a copy. A closure never moves a variable it captures.

**Explicit sharing** when a design needs it:

| Type | Use |
|---|---|
| `Ref[T]` | Shared mutable object (graphs, UI state). Single-threaded, reference counted. |
| `Weak[T]` | Non-owning reference, to break cycles. |
| `Shared[T]` | Cross-thread: atomic count plus lock: `Shared.new(x)`, `s.get()`, `s.set(x)`, `s.update(|v| ...)` (the closure's result replaces the value), `s.read(|v| ...)`; a copy is another handle to the same value. |
| `Atomic[T]` | Lock-free atomics of a word (an integer, `Bool` or `Char`, `E0464`): `Atomic.new(n)`, `load`, `store`, `swap`, `compare_exchange`, `add` (`Atomic[Int]`, wrapping); sequentially consistent. |

`Shared` and `Atomic` objects are shared from birth (their counts are atomic). A `Shared` cell is `[count | lock | value]`: `update` and `read` take the lock (a spin lock that gives the processor away while it waits), move the value out to the closure and back, then unlock. The value itself stays plain while the lock is held, so it is changed in place by whoever holds it; what may join it from outside (what the closure captures) is shared before the closure runs, and what leaves it (the closure's result) after. The closure must not wait (`E0465`): with one thread a task waiting there would block every other task from the value for good, and a lock found held while no other thread runs is reported as a deadlock. `lock(|mut v| ...)`, which would change the value with no copy, waits for closures with `mut` parameters; `update` copies a collection it changes (`var w = v; w.push(x); w`).

**`Send`.** A value crosses to another task (and maybe another thread) through what a spawned task's closure captures, a channel, a task's result, `Shared` and `Atomic`, and the closure of `task.sys_thread`. Every type is `Send` except `Ref[T]`, `Weak[T]`, `Ptr[T]`, `Arena`, `Pool` and what holds them; `Shared` and `Atomic` are `Send` whatever they hold. Channels and results already demand `T: Send`; a closure passed to `s.spawn`, `task.sys_thread` or a data-parallel helper (`par_map`, ...) may not capture a value that is not `Send` (`E0466`). Values are immutable unless uniquely owned, and every count of a value two threads can reach is atomic, so safe code has no data races.

**Reference counting.** The compiler inserts every count operation; there is no tracing collector. From liveness, a value is `dup`ed only when it is consumed and still needed, and `drop`ped right after its last use. `x: T` parameters are borrowed and cost nothing; `own` and `mut` parameters, results, constructors and block arguments transfer ownership. Updating a uniquely owned value mutates it in place; a shared one is copied first (copy-on-write).

**Object layout.** Heap-backed values are pointers to `[reference count | payload]`. A string is `[rc | len | UTF-8 bytes]`; string literals live in read-only data with `rc = -1`, which marks them immortal, so they are never counted or freed.

**Counts across threads.** A count is plain (one thread reaches the object: `inc`/`dec`, no atomics) until the object crosses to another thread. Crossing marks it *shared* in its count word: a count `n` becomes `SHARED + n` with `SHARED = -2^62`, far below the immortal range (`-2^31..-1`). Every count operation already tests the sign on its fast path (immortal objects are skipped), so plain code pays nothing new: only a negative count goes out of line, where an immortal object is left alone and a shared one is counted with an atomic instruction (`lock add`/`lock xadd`, `ldaxr`/`stlxr` loops on AArch64, which ARMv8.0 has). The mark is set when a value is handed to another thread (a thread's closure, `task.sys_send_box` of the scheduler: spawned tasks, channel values, results), by a share function generated per type like the drop functions: an object with a count of 1 has one owner, who gives it away, so it stays plain and only what it holds is visited; an object with other owners becomes shared, and so does everything below it (the walk stops at shared and immortal objects, so it is paid once). A shared object is never unique, so copy-on-write copies it before an update (the copy is plain again); the last of its atomic decrements frees it, on whichever thread. Values a thread allocates and keeps never cross and stay plain. Allocation is per thread: each thread has its own free lists and chunk (a block the runtime finds from the stack pointer, whose stack lies in a slot of `SLOT` bytes, on Linux and macOS; from a TLS slot on Windows), a block freed on another thread joins that thread's lists, and the counts of live objects of `--check-leaks` are added up as threads are joined. A program that starts no thread keeps the code of before: the allocator finds no block to look up and output takes no lock.

**Low level.** `Arena` and `Pool` allocators. Inside `unsafe { }`: raw `Ptr[T]`, volatile access, `asm`, address arithmetic, permitted only in functions declaring `!unsafe`.

**[measure]** Phase 1 benchmarks compare this model against Rust and C.

---

## 5. Errors and contracts

- Recoverable failure: `Res[T, E]` and `?`. `?` works on `Res` inside functions returning `Res`, and on `Opt` inside functions returning `Opt`; mixing the two requires an explicit `x.ok_or(e)?` or `x.ok()?`.
- Error conversion by `?` is automatic when the target error enum has exactly one variant holding the source error (`Io(fs.Err)` receives an `fs.Err`). Otherwise it goes through `impl From[E1] for E2`. No conversion boilerplate for the common case.
- A discarded `Res` is a compile error. Propagate it, match on it, or write `let _ = ...` to discard it on purpose. Any other discarded value is dropped without a word.
- Programmer error (broken contract, out-of-bounds, overflow): `panic`, tracked by the `!panic` effect. `!panic` is inferred and never required in a signature (6.1k: a panic is a bug, not a capability; models wrote `unwrap` in `pub` functions and were refused for it by `E0440`): a `pub fn` that can panic compiles without it and its callers do not see it; a written `!panic` is still accepted (and `W0006` when nothing in the function can panic). Not done: showing the inferred `!panic` in `siq ctx`/`api` and an attribute that demands its absence (`@nopanic`). A panic ends the current task and can be contained at a task boundary.
- No exceptions, no `try`/`catch`.
- The end of a program (6.1g2): `main` may return `Res[T, E]` (`E: Show`): an `err(e)` makes the program write `error: {e}` to standard error and end with status 1; any other result is status 0. A `main` that returns an `Int` is not a status (programs end `main` with a value they mean nothing by: 36 programs of the test corpus do), and the status of a `Res` is 0 or 1; other statuses are `proc.exit`. This is the simplest form that keeps the checks of the end of `main` (the drops and `--check-leaks`) on every path: `main` always returns, and a wrapper the linker adds (`entry_main`, which calls the prelude's `main_exit`) does the ending. `proc.exit(code)` (`!proc`) is the immediate form from any depth: with no unwinding in the language, nothing that is alive is released and the leak check is skipped (as after a trap, but with the status given and no message); to end cleanly, return from `main`.

```siqod
fn sqrt(x: Float) -> Float
    requires x >= 0.0
    ensures |r| r >= 0.0
{ ... }

struct Range { lo: Int, hi: Int, invariant lo <= hi }
```
- Contracts are checked at compile time whenever their inputs are constants: a call with literal arguments, a struct literal with literal fields, or a contract that does not depend on its inputs at all. `sqrt(-1.0)` is rejected by the compiler.
- Otherwise contracts are checked at run time in debug and test builds.
- Release builds keep `requires` checks by default (`--contracts=off` disables them); `ensures` and `invariant` are off.
- **[open]** Static verification of contracts with an SMT solver.

---

## 6. Effects

A function's signature states everything it can do. Effects double as capabilities: a package that does not declare `!net` cannot reach the network.

| Effect | Meaning |
|---|---|
| `!fs` | file system |
| `!net` | network |
| `!env` | environment, arguments |
| `!proc` | processes |
| `!time` | clocks |
| `!rand` | randomness |
| `!stdio` | console: standard input, output and error (`print`, `eprint`, `io.write`, `io.read_line`, `io.read_all`, `io.lines`) |
| `!io` | shorthand for all of the above (`fs net env proc time rand stdio`) |
| `!alloc` | heap allocation (enforced on `freestanding`) |
| `!async` | may suspend |
| `!panic` | may panic (arithmetic panics excluded); inferred, never required in a signature |
| `!unsafe` | raw memory, `asm` |
| `!ffi` | foreign calls |
| `!ui` | windows, drawing and input (`std.ui`, `docs/ui-design.md`); not part of `!io` |
| `!web` | the page of a program built with `--target wasm --web`: DOM, events, `fetch`, timers, storage, canvas (`std.web`, §11); not part of `!io` |
| `!audio` | sound output: the page's `AudioContext` through `std.audio_web` (5.9a); the mixer of `std.audio` is pure and has no effect; not part of `!io` |
| `!gpu` | creating and submitting GPU work (`std.gpu`, `docs/gpu-design.md`); planned, not implemented; not part of `!io`; shader functions are pure |

- `print` is a call of the prelude with `!stdio` (6.1j; it was `!io`, all six, before): a function that declares `!fs` and prints is told to add `!stdio`. `!io` still covers it and the others, so old code compiles. A function that performs the whole group at one place (a call of a function declared `!io`) is told to declare `!io`, once, not the members one by one.
- A function without effects is pure.
- **Effects that no code of Siqod performs.** A window, a draw call or the page (`!ui`, `!web`) is performed by the host, so no body contains the call that performs it and a declared `!ui` would be `W0006`. A library function that stands for such an effect says so with `@performs(ui)` (on a method of an `impl` too): it counts as performing the named effects at its name, so its own `!ui` is not `W0006`, and a caller declares `!ui` like for any callee (a private caller has it inferred). `@performs` on a function that does not declare the effect is `E0440`; a name that is not an effect, or the group `io`, is `E0478`. The attribute is for libraries (`std.ui`, `std.web`) and their stubs.
- Public functions declare their effects; private ones may have them inferred. A trait method and a method of a trait `impl` are checked as written, like `pub` ones.
- Effect polymorphism: `fn map[T, U, e](xs: List[T], f: |T| -> U !e) -> List[U] !e`. One `map` serves pure, I/O and async callers.
- The effects of a closure are charged to the function that writes it; calling a function-typed parameter performs the effects of its type, and so does passing it on to a callee that calls it (a parameter whose function type names an effect parameter the callee declares): `fn g[e](f: || -> () !e) !e { apply(f) }` needs its `!e`.
- A failing `assert` panics, so `assert` performs `!panic` (which no signature has to say, §5).
- Private functions have their effects inferred, transitively and through recursion; a list written on one is a **lower bound** (6.1j): its effects are the written ones and what the body performs, so a model that writes `fn load() !fs { ... print(..) }` is not corrected (a listed effect it never performs is still `W0006`). A private function with an effect parameter (`![e]`) keeps its list. `pub fn` and trait methods are strict: the list must cover what the body performs (`E0440`). `main` is inferred whether or not it is `pub`. The methods of an inherent `impl` that are private (no `pub`) are inferred like private functions, and a caller is charged their inferred effects; the methods of a trait `impl` stay strict.
- A declared effect that is never performed is a warning: signatures stay exact.
- Contracts and constant initializers must be pure.
- `asm` and foreign calls must appear inside `unsafe { }`, and `unsafe { }` performs `!unsafe`.
- Effects can be replaced in tests: `with fs = fs.memory() { ... }` discharges `!fs` inside the block. No mocking framework needed.

**Replacing an effect.** `with name = value { ... }` puts `value` in the place of what the effect `name` reaches, inside the block and in everything the block calls, and the block's function does not perform the effect (the effect checker takes it off, so a test of code that reads files or fetches needs no `!fs`, no `!net`). Three modules have something that can take their place (`E0474` for another):

| Statement | Inside the block |
|---|---|
| `with fs = fs.memory() { }` | Every operation of `std.fs` works on files in memory (`fs.memory().file(path, text)` prepares some); nothing is read from or written to the disk. |
| `with net = net.fake(routes) { }` | `net.connect` reaches the routes and nothing else, and `std.http` with it. A route is `("host:port", answer)`: `answer` (`\|Str\| -> Str`) gets what a connection wrote since it last read and returns what it reads next. Other hosts are not found, nothing listens, no socket is opened; `https` URLs go over such connections as plain text. |
| `with time = time.fixed(ms) { }` | `time.now` and `time.unix_millis` read a clock that stands at `ms` (milliseconds since 1970) and that `time.sleep` moves on without waiting. |

The statement is the scope statement over the module's `install`: `with fs = files { body }` is `with fs.install(files) { body }` for the program and names `fs` for the effect checker, so the replacement ends on every way out of the block, inner ones before outer ones, and the statement has the block's value. What is installed lives in a word of the program (one each for `fs`, `net` and `time`; a value moved into it like a task's), read by the module's operations: it is the whole program's while the block runs, so tasks started in the block see it, and so would tasks that run while the block waits. It works on the interpreter and natively; on `wasm` for `time` (the other two modules are not there).

**Scopes.** `with value { ... }` (no name and no `=`) runs the block and then calls `value.exit()`, on every way out of it: its end, `return`, `break`, `continue` and `?`; scopes inside one another leave innermost first. The value's type implements the prelude trait `Scope` (`fn exit(mut self)`; anything else is `E0471`), and the statement has the block's value (`let n = with timer("parse") { parse(text) }`). It is what a container of an interface, a lock or a timer is closed with: the call that closes cannot be forgotten or misplaced, because it is not written. The statement is the block `{ var w = value; defer w.exit(); { ... } }` with a hidden name (`_with<offset>`), so a trap leaves without `exit`, as it skips `defer`. Like `if`, the head takes no struct literal (`with (Row { .. }) { }` or a variable).

---

## 7. Concurrency

- **Structured.** Every task starts inside a scope; the scope does not end before its tasks do. No leaked tasks.
  ```siqod
  fn fetch_all(urls: List[Str]) -> List[Res[http.Response, http.Err]] !net !async {
      task.scope(|s| {
          let handles = urls.map(|u| s.spawn(|| http.get(u)))
          handles.map(|h| h.join())
      })
  }
  ```
- **No `await`.** Calling an `!async` function suspends implicitly; the effect in the signature carries the information.
- Functions that wait compile to stackless state machines, so tasks need no threads, fibers or stacks of their own, and run in a kernel without a runtime. The scheduler is a library. A pass on SIR after reference counting (`coro.rs`, `coro.sq`; `siq sir --async` prints its analysis) does it, on the program the interpreter and the code generator both take:
  - **Which functions suspend.** A function suspends when it reaches the one wait of the scheduler (`task.sys_suspend`; `net.sys_yield` too, since network waits let other tasks run although `std.net` is `!net` and not `!async`), calls a suspending function, or calls a closure of a *frame shape*. A shape is a closure type without its effects (parameter and result types); it is a frame shape when some closure of that shape suspends. Every closure of a frame shape follows the frame convention, whatever its body does, because a call site cannot tell closures apart and effect subtyping lets a pure closure stand where an `!async` one is expected; the two sets grow together to a fixed point over the whole (monomorphic) program. So a generic function is a state machine in the instances whose closure shapes are frame shapes, and the shape, not the effect list, decides. The cost of the approximation: a pure closure that shares its shape with a waiting one becomes a frame too.
  - **Frames.** The frame of a suspending `f` is an enum: variant 0 holds the result, 1 the parameters before the start, `2 + k` the values live across suspension point `k` (by liveness, a `drop` counting as a use) and, for a call, the frame of the callee it waits for. A frame owns what it holds; borrowed parameters are taken over (released when `f` returns), so a frame that never finishes is released like any value. `f` itself becomes `f(own frame) -> frame`: a `switch` on the variant takes the state out of the frame and continues; a point builds the frame of its state and returns it, in the memory of the frame `f` was given (frames are allocated at the size of their largest variant, and a unique one is rewritten in place: `take_variant_field`, `reuse`), and so does the end, with the result; a call of a suspending `g` builds `g`'s start frame, the one allocation of the call, and resumes it until it is done, keeping it in `f`'s frame meanwhile. Values defined before a point and used after it get a second definition where they are reloaded, and their uses are rewired to the reaching definition (block parameters where definitions meet, removed when trivial).
  - **Closures and tasks.** A closure of a frame shape is built on `g$start`, which returns the frame as a closure `|| -> task.Next[T]`; calling it runs one step and gives `Done(result)`, `More(rest)`, or `Again` when the frame stayed in its word, so the same closure goes on and nothing is allocated. A body that suspends steps through `g$step` over its frame (moved into a word, so the step owns it); one that does not runs whole in `g$lazy`. `spawn` makes such a frame of the task's body (`task.sys_frame`). A `main` (or test) that suspends becomes `main$run`, which hands its frame to the scheduler.
  - **The scheduler** is Siqod code in `std.task` (the FIFO ready queue, joins, channels, `select` activity, scopes, the deadlock error). Its state is one value kept in a word of the runtime between operations; task results, channel values and frames of different types are moved into words (`task.sys_box`, `sys_unbox`: nothing natively, a table in the interpreter). Waiting tasks are chained per channel, task and scope, so a send wakes its receivers without scanning every task. A task stopping without waiting for anything is ready again at the back (a yield). When no task is ready, the main task is resumed to fail with the deadlock error where it waits. In the interpreter a failing task's failure is kept (`task.sys_try_step`) and given to whoever joins it, with the functions it passed through; natively it ends the program. Traces leave out the scheduler (`task.sys_...`) and what the transform adds (names with `$`).
- **No data races.** Only `Send` values cross task boundaries. Plain values are `Send`; `Ref[T]` is not; `Shared[T]` is.
- Channels and `select` live in the library; `xs.par_map(f)` for data parallelism.
- A task runs until it waits (`join`, `recv`, `yield_now`, the end of a scope); ready tasks run first come first served. A program in which every task waits stops with a deadlock error. A failing task fails whoever joins it, or else its scope.
- **Threads (decision of 2026-11-16).** Plain tasks (`task.scope`, `spawn`, `join`, channels, `select`, `sleep`, socket waits) run on **one thread, in the fixed order above, on every target**: a native program prints what the interpreter prints for any task program. Only the data-parallel helpers (`par_map`, `par_filter`, `par_reduce`) use the cores, and so does what a program asks for explicitly: `task.pool(n)` in the program, or `SIQ_THREADS=n` (n from 2) in the environment, which run every task on a pool of `n` threads, in no fixed order. `SIQ_THREADS=1` means no threads at all (the helpers' parts run in order on the one thread, `task.pool` does nothing). The cores are bounded as before: `SIQ_THREADS`, else the processors the program may run on, at most 64; Linux programs that link C libraries and Android programs have one (5.1a1); the interpreter, `wasm` and `freestanding` always have one.
  - **How.** The pool starts lazily: `sys_run_main` starts threads only when `SIQ_THREADS=n` (read by the count routine of `threads.sq`, which also says whether the variable named the number: `task.sys_threads_set`) asks for a pool, else `par_map` and the like call `sys_grow` before they spawn their parts (`spawn_part`: tasks flagged `pooled`), and `task.pool(n)` calls it for every task. The threads made are kept (`helpers`) and joined when `main` ends. Every thread, the main one too, loops in `sys_work`: it takes the scheduler out of its word, picks a ready task, puts the scheduler back, runs a step of the task (`sys_run`), then takes the scheduler again to note what became of it. The main thread takes the first ready task, whatever its kind, and alone waits for sockets and times and finds deadlocks (the order of the plain tasks is the ready queue's, as in the interpreter whichever threads run); the others take only tasks flagged `pooled` (the parts of the helpers) from the queue, unless a pool was asked for, when every thread does everything. The word is a lock once threads run (`sys_take_word` swaps 1 in until it gets the state; while no thread runs it is read and cleared as before), so the scheduler's state is changed by one thread at a time and its plain counts stay right; a step runs outside it, in parallel with the steps of other tasks. Each thread notes the task it runs (`current`, by `sys_worker`); a task woken while its step still runs is only marked not waiting, and is ready again when its step ends (`active`). With nothing to take a thread waits for one (it gives the processor away, then sleeps in steps up to a millisecond); when nothing is ready and no task runs, the main thread waits for sockets and times, with the scheduler let go meanwhile (it counts as running, so that no other thread finds a deadlock; it finds what became ready again by task; with other threads it waits for sockets 10 ms at a time, since they may end the program meanwhile), and when nothing waits either, task 0 is resumed to fail with the deadlock error. What crosses to a task is shared first (§4): what a spawned closure captures (all of it: the task's frame, kept in a word, holds it too), channel values and results (`sys_send_box`), once threads run: a value that crossed through a channel *before* the pool started, and that the sender still holds, is not shared (a corner of `par_*` with a channel filled earlier: left to 5.1c4).
  - **Why one thread by default (decided 2026-11-16, replacing the decision of 5.1).** 5.1 made the pool the default for every task and hid the cost in the tests (`SIQ_THREADS=1` in `compiler/.cargo/config.toml`). The cost was real: a native program with `select` over two producers printed `1:1 1:3 1:5 0:0 0:2 0:4` instead of `0:0 1:1 ...` in 2 of 80 runs on Windows, and every effect of a task program (output, files, sockets) depended on the machine's cores. The parallel speed-ups are in the data-parallel helpers, whose parts have no order to keep; tasks that wait and talk are about order. So order is the default and the cores are asked for. The one-thread scheduler is also what a host loop drives (below).
- **The scheduler as a guest (5.6c6, 5.5d).** A program with a loop of its own (a window's, the page's, a test's) does not hand `main` to the scheduler: `task.start(f)` starts a task outside any scope (the `!async` of `f` is the scheduler's: the checker does not charge it to the caller, for closures written at the call and for functions that declare their effects), `task.sys_drive()` runs the ready tasks on the calling thread (at most 4096 steps) and returns what the loop has to wait for (`Drive`: `ready` when it stopped at the limit, the next `deadline` on the clock of `sys_now`, the `sockets` waited for as `socket * 2 + write`, `live` host tasks, `busy` when `par_*` parts run on other threads), `h.poll()` is a join that does not wait. Whatever may make a task ready from outside, `Channel.post(x)` (a send that does not wait), `close`, `start`, a cancellation, a `par_*` part ending on another thread, or `task.sys_wake()` from any thread, calls the loop's waker (`sys_set_waker`) once per drive, and the loop calls `sys_drive` (the waker runs on whichever thread, with the scheduler held, so it must only make the loop's wait end: an event object, a pipe, a message; a waker taken out of the state and called after it was let go raced on its closure's reference count, which is not atomic, on AArch64 under qemu: found by the `gfx` scenes of `linux-arm64`); a loop written in Siqod waits with `sys_host_wait` (sockets, the deadline, the flag of a wake every 5 ms) and counts other sources of wakes with `sys_external` (a loop with nothing to wait for and none is a deadlock, which fails as the scheduler's own does). `task.run_hosted(f)` is that loop for a test. The tests run every task program of the library tests (channels, scopes, `select`, `par_*`, timers, sockets, HTTP) through it, on the interpreter and natively, and compare the output with the scheduler's own loop. **Cancelling** (`h.cancel()`, `s.cancel()` for a scope; cancelling a task cancels the tasks of the scopes it opened): the task leaves the ready queue and every list of waiting tasks, whoever joins it fails (`a task that was cancelled was joined`) and whoever waits for its scope is woken; its frame is released by stepping it while the thread is *cancelling* (`task.sys_cancel_flag` holds the thread's number plus one): a step function (`g$step`, `g$lazy`) that sees the flag releases what the frame holds, through `g$cancel`, which also cancels the frames of the functions it waits in, and gives `Again`; the compiler adds the check and the functions to programs that contain `task.sys_set_cancel_flag`, which is any program that starts a task (the spawn refers to `sys_release_frame`), and to none that has no task (no measurable cost: `docs/performance.md`, 5.6c6). A task cancelled while its step runs ends at the step's end. Leak-checked natively (`tests/host/cancel.sq`). **The page** (5.5d): in a program that links `std.web`, `main` of a program that waits is a task, `_start` returns after its first run, and the module exports `host_drive()`: the page's host calls it after `_start` and after every event, timer and answer, and sets a timer for the milliseconds it returns (`-1` none, `0` at once). One rule follows from the frames above: a closure type is a frame shape when some closure of that type waits, so a task body of type `||->()` that waits makes every `||->()` closure a frame, the page's handlers too, and `event`, which calls them, could not run them: the build of such a page is refused (`web.event` is exported but waits); give the task bodies a result.
- **Timed waits.** `task.sleep(ms)` waits while the other tasks run (`time.sleep` stops the whole program). Network operations take a time limit in milliseconds (`net.connect_within(host, port, ms)`, `c.with_timeout(ms)`, `l.with_timeout(ms)`) and fail with `net.Err.Timeout` when it passes. The scheduler keeps the times of waiting tasks beside their sockets: with no task ready it waits in one `poll` (one sleep when no task waits for a socket) until the first socket or time, a task woken by one no longer waits for the other, and it reads the clock only once a program has made a timed wait (`task.sys_now`, `task.sys_pause`). A timed wait is `!async`, not `!time`: like waiting for a channel it changes only the order in which tasks run, and the clock is part of the scheduler's interface as its poll is.

---

## 8. Modules and packages

- One file is one module; a directory is a namespace. `use std.fs`, `use pkg.net.http as h`.
- A module's items are named `<package>.<path>.<name>` after loading; `use pkg.x.y` imports `src/x/y.sq`, reached through its alias (`y.f()`, `y.Shape.Rect { .. }`). Only `pub` items are reachable (E0211).
- No import cycles. No glob imports: the origin of every name is visible.
- Visibility: module-private by default, `pub`, and `pub(pkg)`.

`siq.toml`:
```toml
[package]
name = "webshop"
version = "0.1.0"
edition = "2027"

[caps]
allow = ["fs", "net", "async"]

[deps]
httpx = "1.2"
postgres = { version = "0.9", caps = ["net"] }
```
- **Capabilities.** A dependency using an effect it was not granted fails the build (E0214). Supply-chain attacks need a capability they do not get. A dependency is `name = { path = "../name", caps = [..] }`; its modules are `use name.x` and `use name` (its `src/lib.sq`). A package cannot grant a dependency more than it holds itself. `io` is the group on both sides (6.1j): a grant of `io` covers a declared `!fs`, `!stdio` and so on, and a grant of `fs` does not cover a declared `!io` (it names the whole group). `stdio` (the console) is a capability like the others and is not granted to a dependency by default: a library that prints needs `caps = ["stdio"]` in its `[deps]` entry, and a root package needs nothing (its own effects are not checked against `[caps]`). A dependency that prints from a private function without declaring an effect is not stopped: only declared effects (the signatures a dependent can see) are checked.
- `siq.lock` pins every dependency by a SHA-256 of its manifest and sources, and a changed dependency fails the build until `siq lock` accepts it; builds are reproducible bit for bit.
- Semantic versioning is checked: `siq lock --release` records the public API, and `siq semver` demands a major version for a removed or changed item (a minor one before 1.0) and a minor one for a new item.
- Editions let the language evolve without breaking old code; `siq migrate` upgrades it.

---

## 9. Metaprogramming

No macros. Ordinary Siqod code runs at compile time:
```siqod
const FIB_20 = comptime fib(20)

fn fields_text[T: Show](x: T) -> Str {
    var out = ""
    comptime for f in type_info[T].fields {
        out += "{f.name}={f.get(x)} "
    }
    out
}
```
- `comptime` code must be pure (no effects but `panic`), cannot read the locals around it, and yields a number, boolean, character or text; it runs on the interpreter with a step budget before code generation.
- **Reflection.** Generics are monomorphized, so every type is known when the program is lowered. `type_info[T]` is a `TypeInfo[T]`: `name` (without generic arguments, "" for a tuple) and `kind` (`int`, `float`, `bool`, `char`, `str`, `unit`, `list`, `tuple`, `struct`, `enum`, `other`).
- `comptime for f in type_info[T].fields { .. }` is unrolled when the program is lowered, once per field of a struct or tuple (an enum has none). `f` is a `FieldInfo[T, F]`: `name`, `index`, `ty` (a `TypeInfo[F]`) and `f.get(x) -> F`. `comptime for v in type_info[T].variants` goes over the variants of an enum (a struct or tuple is its own only variant); `v` is a `VariantInfo[T, F]` whose fields form the tuple `F`: `name`, `index`, `named`, `count`, `v.get(x) -> Opt[F]` (the fields when `x` is that variant), `v.make(fields: F) -> T`, and `comptime for f in v.fields` over them.
- The body is checked once, with `F` a generic parameter named after the loop variable (`f@<offset>` in messages) that has the bounds of `T`, or the traits a concrete `T` derives (which `@derive` requires of every field); each unrolled copy is lowered with the real field type. The loop variable is meaningful only inside its loop; `break` and `continue` have no loop to leave.
- A loop over fields whose body has the field's type builds a value of the type from the iterations: `ok(comptime for f in type_info[T].fields { decode_member(f.name)? })` is a `T`. Generic code constructs values this way, with no placeholder values.
- `@derive(Show)` and `@derive(Json)` are library code on top of this (`Str.of_struct`, `of_variant`, `of_tuple`, `of_items`; `json.struct_to`, `struct_from`, `enum_to`, ...); the compiler only picks the function for the kind of the type, as it does for `hash_of`. They run the same in the interpreter and natively. `Eq`, `Ord` and `Hash` keep the comparison and hash functions the lowering generates per type: they are field by field without allocation, and reflection would make them neither shorter nor faster.
- Embedded files: `comptime embed("logo.png")` is the file's bytes as `Bytes`. The path is a plain string literal, relative to the directory of the source file it is written in (in a package, of that module's file), with `/` on every system; the front end reads the file when the program is compiled (`E0473` when it cannot, `E0472` for a path that is not a literal or an `embed` without `comptime`), and the bytes are a constant of the image that the value points at: no copy and no allocation when the program runs, natively and on `wasm`. The files a package's sources embed are part of what `siq.lock` pins (§9). `siq expand` shows the generated code. Nothing is hidden.

---

## 10. Testing

- `test "name" { }` sits next to the code it tests.
- `prop "name" (xs: List[Int]) { ... }` for property-based tests: 100 inputs generated from the parameter types, seeded by the name so every run is the same; a failing input is shrunk and reported (`falsified by xs = [0, 0, 0]`).
- Code blocks in `///` comments run as tests.
- Library modules carry `test` blocks too, next to the code, with access to its private items. They join no program: `siq test std.net` runs them (the command makes a program whose first line `// siq test std.net` tells the linker to keep that module's tests).
- `siq test --coverage`, `siq bench`. **[open]** `fuzz` blocks.

---

## 11. Platforms and low-level access

The standard library is Siqod source shipped inside `siq`. `core` (methods of `List`, `Str`, `Opt`, `Res`; `Map`, `Set`) is always present; other modules join through `use std.<module>`. Operations that need the machine are declared `@intrinsic` and implemented by the compiler; everything else (`Opt.unwrap`, `math.gcd`, ...) is ordinary Siqod, checked and compiled like user code. Library items are named by their module everywhere, including inside it: `fs.Err`, `fs.Err.NotFound(path)`. Operating-system access goes through a small private system interface per module (`fs.sys_read`, ...), implemented by the compiler for each target; error mapping and everything else stay in Siqod. A library module may build on others (`std.http` on `std.net`, `std.url` and `std.tls`, `std.tls` on `std.crypto`, `std.compress` on `std.hash`, `std.png` on `std.compress`, `std.template` on `std.json`): the linker adds them after it. `std.template` writes its tags in double brackets (`[[x]]`, `[[for x in xs]]`, `[[if x]]`, `[[end]]`) because braces interpolate in Siqod strings, and takes any `Json` value as data, so programs fill templates with their own `@derive(Json)` types. `std.net`'s interface (`net.sys_connect`, ...) is public so that the Siqod interpreter's host can call it. The library is checked like user code; its warnings are not shown, and an error in it is a bug of the library, reported as `E0217` (module, line, column and the original message) and never built on.

`std.png` reads and writes PNG images in Siqod, on `std.compress`: `png.decode(bytes)` gives a `png.Image` (`width`, `height`, `rgba: Buf[U8]`, four bytes a pixel, rows from the top, alpha not multiplied in) for every colour type and bit depth, interlaced or not (a 16-bit sample keeps its high byte, a shallower gray one is scaled to 0..255; gamma and profiles are not applied); `png.encode(img)` writes 8-bit RGBA and `png.encode_as(img, kind)` gray, RGB or a palette of up to 256 colours, each row behind the filter with the smallest residue, never interlaced. Errors are `png.Err` (`Bad(what)`, `Truncated`, `Checksum(chunk)`). Files as bytes are `fs.read_bytes(path)` and `fs.write_bytes(path, bytes)`.

`std.crypto` (hashes, HMAC, HKDF, X25519, AEADs, ECDSA and RSA) and `std.tls` (TLS 1.3) are Siqod code too. TLS needs three things of the system, and gets them under `!net`, as the resolver gets its files (`net.sys_file`), so that fetching an `https` URL keeps the effect of fetching an `http` one: `net.sys_random(n)` (`getrandom`, `getentropy`, `BCryptGenRandom`), `net.sys_wall()` (the clock of `time.sys_wall`, for the validity of certificates) and `net.sys_roots()` (Windows' `ROOT` and `AuthRoot` stores through crypt32; elsewhere -7, and the library reads the root keychain of macOS or the certificate file of the system). A program that may reach the network may therefore make keys and read the clock, which a server could give it anyway. `std.crypto` itself is pure: ECDSA signing takes its nonce from the key and the digest (RFC 6979). Code on secrets has no branch or table index that depends on them (field arithmetic, the X25519 and ECDSA ladders, tag comparisons), except AES, whose tables are indexed by secret bytes. The protocol is a value (`tls.Session`) fed with the bytes received that queues the records to send, so it is tested without a network against the trace of RFC 8448; `tls.Conn` runs one over a `net.Conn`.

| Library layer | Contents | Requires |
|---|---|---|
| `core` | types, `Opt`, `Res`, traits, math, `Slice`, `Array` | nothing |
| `alloc` | `Str`, `List`, `Map`, `Ref` | an allocator |
| `std` | `fs`, `net`, `task`, `time`, `proc`, `env`, `io` | an operating system |
| `web`, `gfx`, `ui` | platform libraries | the target |

The design of `gfx` and `ui` (not yet implemented) is `docs/ui-design.md`.

Targets: `native` (Windows, Linux, macOS, iOS, Android), `wasm` (browser, WASI), `freestanding` (kernels, microcontrollers; `core` plus optional `alloc`).

Native target names are the system, then the architecture where the system has more than one: `windows`, `linux` (x86-64), `linux-arm64`, `macos` (`macos-arm64`), `ios-arm64` (`ios`, devices), `ios-sim` (the simulator on Apple Silicon), `android-arm64`, `android-x64` (the emulator's), `android` (both, in one APK). `siq build --target linux-arm64` writes a static ELF executable for AArch64 Linux with the code generator of `macos`: the x86-64 code translated to AArch64 (2.7), the Linux runtime unchanged, and each `syscall` a call of a shim that makes the AArch64 system call (`svc`): the numbers differ, `open`, `access`, `mkdir`, `rmdir` and `unlink` become the `*at` calls, `poll` becomes `ppoll`, and an unknown number fails with `ENOSYS`. Segments are aligned to 64 KiB, so that kernels with 4, 16 or 64 KiB pages load it. A program that calls C is linked dynamically, as on `linux` (`/lib/ld-linux-aarch64.so.1`, `R_AARCH64_GLOB_DAT` slots), and calls with the AAPCS64 of Linux: eight integer and eight float registers, variadic arguments like the others (Darwin puts them on the stack), stack arguments in 8-byte slots (Darwin packs them by size). `-g` writes the DWARF of `linux` without `.debug_frame`, as on macOS.

`siq build --target linux-riscv64` writes a static ELF executable for RV64GC Linux, by the same translation (5.4a): `x64.Asm` with `rv` set turns each x86-64 instruction into a few RV64 words (`rv64.sq`), the Linux runtime is unchanged, and each `syscall` is a call of a shim that makes the system call of the generic table RISC-V shares with AArch64 (`ecall`, number in a7; `open` and its relatives become the `*at` calls). RISC-V has no flags, so an instruction that sets them leaves a description of its operands (the registers that still hold them, or an immediate) and the conditional jump, `setcc` or `cmov` that reads them becomes one branch on those operands (a write to a register the description names first copies it into `gp` or `tp`); the overflow of a multiplication is computed where it is made, and the comparison of floats is three bits in `gp`. Registers: rdi, rsi, rdx, rcx, r8, r9 are a0-a5, rax is a6, rbx and rbp are s1 and s0, r10 and r11 are t1 and t2, r12-r15 are s2-s5, rsp is `sp` itself, and t0 and t3-t6 are scratch; a Siqod function keeps its return address like the AArch64 one (`fn_entry` pushes ra) and a call of the runtime pushes the address after it, so frames and traces are those of x86-64. Jumps and calls are `auipc` and `jalr` pairs (reach 2 GiB), a conditional jump to a label that is not yet bound is an inverted branch over such a pair; a backward one within 4 KiB is a plain branch. SIMD vectors (`std.simd`, and the library's own byte search) are two floating-point registers each (f(n) and f(16+n)) and the lane operations the arithmetic of a register's lanes ("SIMD within a register"): the same results, one lane at a time. A program that calls C (`extern "c"`) or takes the address of a callback (`Ptr.of`) is refused with `E0218`: the image is static and has no C library. Threads (`std.task` with `SIQ_THREADS`, `Shared`) work through `clone` as on AArch64. `-g` writes the sections of `linux` with the frames of the translation.

`siq build --target freestanding-riscv64` writes a kernel image for the `virt` machine of QEMU (`qemu-system-riscv64 -machine virt -bios none -kernel`): one segment at 0x80000000 whose first word jumps to the entry, which sets the stack (64 KiB after a 64 MiB arena, and 4 KiB for the trap vector) and `mtvec`; output goes to the 16550 UART at 0x10000000 (a byte at a time, once the transmitter is free) and the entry's status ends the machine through the test finisher at 0x100000 (0 is success, any other status is the exit status of the emulator). A hardware exception enters `mtvec`: the message `invalid memory access` and the trace from `mepc` and the stack pointer, status 101, as a crash does on Linux.

`siq build --target android-arm64` (or `android-x64`) writes an app: an `.apk` that `siq` packages and signs itself, with no Java, Gradle or SDK tool. Its code is a shared object (`lib/ABI/libNAME.so`, `--lib` writes it alone) that `NativeActivity` loads, no Java code (`hasCode` false): the program compiled for `linux-arm64` (`linux`), position-independent as those already are, with an entry `ANativeActivity_onCreate` that keeps the C callee-saved registers (x19-x30 and d8-d15 on AArch64, as raw words before the translated code makes x28 its stack pointer), runs `main` on the main thread with no arguments and an empty environment, asks the activity to finish and returns. Output goes to the system log instead of descriptors 1 and 2, which an app has on `/dev/null`: line by line through `__android_log_write` (liblog), tag `siq`, standard output at the info priority and standard error at the error one; a trap logs its message and trace there and, instead of ending the process (an app's process that dies under its activity is started again, in a loop), goes back to the entry's stack and leaves like `main`'s end; then `exit STATUS` is logged under `siq-status` (0, 101 after a trap, 102 for `--check-leaks`), so that whoever started the app (the tests) knows that the program is over. No crash handler is installed in an app: the Java runtime takes `SIGSEGV` for its own null checks and passes on only what is not its own, through the C library's `sigaction`, so a crash is the platform's report (a tombstone). On x86-64 the system calls go through a shim like AArch64's, because the filter (seccomp) of app processes allows only the calls of the C library: `open`, `poll`, `access`, `mkdir`, `rmdir` and `unlink` become `openat`, `ppoll`, `faccessat`, `mkdirat` and `unlinkat`. The ELF image is linked dynamically against bionic (`elf.link_android`): `libc.so`, `liblog.so`, `libandroid.so` and the libraries of `extern "c"` (bionic names: `libc.so` and `libm.so` for the C runtime), a SysV hash table through which the loader finds the exported entry, segments on 16 KiB pages (64 KiB on AArch64) for devices with larger pages, and section headers, which bionic requires of a shared object (`.dynamic` and its string table, matching the dynamic segment). An app may call C functions only from the libraries the NDK makes public (libc, libm, libdl, liblog, libandroid, libz, graphics and media); another `@link` library is refused with `E0218`, since `siq` does not pack libraries into the APK yet. The APK is a zip archive of stored entries: `AndroidManifest.xml` in Android's binary XML (a UTF-16 string pool, the resource ids of the `android:` attributes; package `dev.siqod.NAME`, minimum SDK 24, target 35, the internet permission, `debuggable`, `extractNativeLibs` false, `NativeActivity` with `android.app.lib_name`, the launcher's intent filter, every configuration change handled so that the activity is not made again) and the shared objects uncompressed on 16 KiB boundaries (an extra field of `zipalign`'s kind), so that the system maps them from the archive; no `resources.arsc` and no `classes.dex`. It is signed with APK Signature Scheme v2 (the only scheme from Android 7.0 on, hence the minimum SDK): the content digest over 1 MiB chunks of the entries, the central directory and the end record, ECDSA P-256 with SHA-256 by `std.crypto` (RFC 6979 nonces, so the same program gives the same APK), and a self-signed X.509 certificate written in DER from the key with fixed dates and a serial number from the key, so that a key always gives the same certificate, by which Android knows an app. The debug key is generated once from the system's random numbers and kept in `~/.siq/android-debug-key` (`SIQ_ANDROID_KEY` names another file); apps signed by it replace each other on a device. `--exe` writes an executable for `adb shell` instead (the program as for Linux, its own crash handler included, linked dynamically against bionic, `/system/bin/linker64`: the AArch64 translation of x86-64 emulators runs only such images), which is how the test programs run on a device. `-g` adds the DWARF of `linux` to both. Verified on the emulator of the development machine (Android 16, API 36, x86-64, whose translation runs the AArch64 images and apps too); not yet on a phone.

`siq build --target ios-sim` (or `ios-arm64`) writes an app: the bundle `NAME.app`, a directory with `Info.plist`, the executable `NAME` and `_CodeSignature/CodeResources`, which `siq` writes and signs itself, with no Xcode tool. The executable is the macOS one (2.7) with the platform of iOS in `LC_BUILD_VERSION` (`PLATFORM_IOSSIMULATOR` or `PLATFORM_IOS`, iOS 14.0 or later): iOS has the same kernel interface, dyld, chained fixups and libSystem as macOS on Apple Silicon, so the runtime, the system-call shim over libSystem, the crash handler and `std.net` are unchanged, and `/usr/lib/libSystem.B.dylib` resolves to the simulator's or the device's own. There is no UIKit: an app needs `UIApplicationMain` (and through it the Objective-C runtime and a scene) only to show a window and take input, which no program can do before the user interface (5.6), so the smallest app that runs is a process that runs `main` from dyld with its arguments, as a command-line program does, and ends; the system launches it from its bundle and does not ask more of it. Decided when the platform's own user interface is chosen (5.6): `UIApplicationMain` through `objc_msgSend` from Siqod, the application delegate a class registered at run time. An app's output goes to its descriptors 1 and 2 (what `xcrun simctl launch --console` shows; a launched app has them on `/dev/null` otherwise) and also to the unified log, line by line through `syslog` (`LOG_NOTICE` for standard output, `LOG_ERR` for standard error; `log show --predicate 'processID == PID'`), since `os_log` would need its format strings in a section of the image that the log reads at display time; when `main` returns or a trap ends the program, what is left of a line is logged and then `siq-status: exit STATUS` (0, 101 after a trap, 102 for `--check-leaks`), so that whoever launched the app knows that the program is over and how. The bundle is sealed as `codesign` seals one: the code signature is ad-hoc, its identifier the bundle's (`dev.siqod.NAME`, the name's letters and digits, `-` for the rest), and binds `Info.plist` (special slot 1, the SHA-256 of the file), an empty requirement set (slot 2) and `CodeResources` (slot 3), the rules of an iOS bundle and no files, since the bundle has no resources; `codesign --verify --deep --strict` accepts it, and the simulator installs and runs it. `Info.plist` is XML (bundle identifier, executable, `APPL`, version 1, `CFBundleSupportedPlatforms` and `DTPlatformName` of the target, `MinimumOSVersion` 14.0, iPhone and iPad, `arm64`). A device runs only code signed by a certificate Apple issued to a developer, with a provisioning profile that names the device, the team's application identifier and that certificate; both come from the user's Apple account, and the certificate's private key lives in the Mac's keychain, which does not hand it out. So the signature for a device is the one thing `siq` leaves to the system: `--bundle-id ID` names the app (any target of iOS; the profile must be for it), `--profile FILE` (`ios-arm64`) puts the profile in the bundle as `embedded.mobileprovision`, listed in `CodeResources` with its SHA-256, and writes next to the bundle `NAME.entitlements`, the entitlements the profile grants this app (read from the property list inside the profile's signed message: `application-identifier`, the team's prefix and the bundle identifier, which the profile's own identifier or pattern `PREFIX.*` must cover; `com.apple.developer.team-identifier`; `get-task-allow` of a development profile), exactly what Xcode derives for such an app; `--sign IDENTITY` then runs `codesign -f -s IDENTITY --entitlements NAME.entitlements --generate-entitlement-der NAME.app` (the line `siq` prints without `--sign`), which replaces the ad-hoc signature by one made with the key in the keychain (it asks the user for access to the key the first time, in a dialog on the Mac's screen, so not from a remote shell). The bundle `siq` writes verifies on its own, ad hoc, before that; simulator apps and everything else stay signed by `siq` alone. The signed app is installed and run with `xcrun devicectl device install app --device UDID NAME.app` and `device process launch --console --device UDID ID`. `--exe` writes the executable alone, which `xcrun simctl spawn DEVICE PATH` runs in a booted simulator with its standard output, error and status: that is how the test programs run in the simulator. `-g` adds the DWARF segment of macOS. Every Mach-O image has an `LC_UUID` (from its code and platform), by which the log and crash reports name it, and an app keeps the format strings of its `syslog` calls in a `__TEXT,__cstring` section, where the log looks them up. Verified in the simulator of the development Mac (iOS 27.0, an iPhone 16 device created for the tests) and on a phone (an iPhone 15 with iOS 27.0.1, a development profile of the user's team): apps without `UIApplicationMain` install, start, print on the console of `devicectl` (lines end in `\r\n` there) and end, with tasks, threads, sockets and TLS over loopback, and nothing of the system ends them early while they run for seconds; a trap prints its message and trace and the process leaves with 101, which `lldb` on the device shows and `devicectl` does not (it reports "exit code 0" of every app), so the status of an app is read from `siq-status` in the log.
`siq build --target freestanding` (x86-64 today) writes a static ELF image that makes no system call: its entry `_start` is a function a boot loader (or a test) calls, returning the status in rax (0, or 101 after a trap) and the address of the console in rdx. `io.print` and traps write to the console, a buffer in the image's data (a length word, then 64 KiB); memory comes from a 256 MiB arena in the data, in the size classes of the Linux allocator. Tasks need nothing more (§7), so `std.task` programs run there; a program that uses files, clocks, the environment, the network or C functions is refused.

`siq build --target wasm` (and `selfhost build --target wasm`, the same bytes) writes a WebAssembly 1.0 module (`NAME.wasm`) for WASI preview 1 runtimes (wasmtime, wasmer, node's `wasi`): no proposal beyond the first standard (no multi-value, bulk memory, sign extension or tail calls; nothing measured needed them), imports from `wasi_snapshot_preview1` (and from `env` for the `extern "host"` functions of a page, below), exports `memory`, `_start` and the program's `@export` functions. It comes from SIR directly (`wasm.rs`, `wasm.sq`):
- Every SIR value is a local: integers, booleans, characters and addresses an i64 (signed types sign-extended, unsigned ones zero-extended, as in native registers), floats an f64 (`F32` held as `F64`). Arithmetic, conversions and bounds trap where native code does, with its messages.
- Control flow is structured where the graph is reducible (Ramsey, "Beyond Relooper", 2022: a `loop` at each back-edge target, a `block` before each block with two or more forward edges, everything else nested in its dominator); a function with a loop entered elsewhere than at its head (`coro` resumes inside loops) runs its blocks as the arms of one `br_table` in a loop instead.
- Memory is the native layout in linear memory (§4), addresses as i64 values; closures hold indices into the module's table (trampoline and capture release), and drop functions are generated per type as natively. The heap grows with `memory.grow` in 1 MiB chunks with the size classes of the Linux allocator; large blocks are reused best-fit, since memory cannot shrink.
- The runtime (output, traps, the allocator, the string and list helpers, arguments, the environment, clocks, sleeping) is one text in a subset of the WebAssembly text format, `compiler/std/wasm.wat`, that both compilers assemble, rather than code mirrored twice: the Siqod compiler reads it from its library directory.
- A trap writes `error: message` to standard error and ends the program with status 101 (`proc_exit`); there is no call trace (the module cannot walk its own stack), and a recursion too deep for the runtime's stack is the runtime's own trap. `--check-leaks` ends with 102 as natively.
- `std.task` works unchanged: tasks are state machines (§7) and the scheduler's poll has no sockets to wait for. Sockets, files, C functions, raw memory (`Ptr`) and `asm` are refused with `E0218`.

**The browser (5.5).** `siq build --target wasm --web` writes, beside `NAME.wasm`, `NAME.js` (the host: the eight imports of the runtime in JavaScript, `instantiate`, no bundler, no npm; its text is `compiler/std/web_host.js`, carried by the compiler like the library) and `NAME.html` (loads the host and shows what the program prints in `<pre id="siq-out">`, errors as `span.siq-err`, and its end in `<p id="siq-status">`: `exited with status 0`, `failed with status 101` for a trap of the runtime, `trapped: …` with status 134 when the engine stopped the module). A page opened from a file cannot fetch the module: serve the directory (`python -m http.server`). `window.siq` has `status` (`running`, `exited`, `failed`, `trapped`; also `data-siq-status` on the document), `code`, `stdout`, `stderr`, and `done`, a promise of the end of `main`. The program's arguments are the page's `?arg=a&arg=b`; the environment is empty; `time.sleep` is the host's wait.
- A program that needs nothing of the page runs in a Worker (blob URL made from the host's own text), so that `time.sleep` (a wait on a `SharedArrayBuffer` where there is one, else a spin) and long computations never block the page. A program with imports of `env` (below) runs on the page's thread, where the DOM is: `main` runs to its end, then the page calls the program's handlers one at a time; `time.sleep` blocks the page there, and a long handler freezes it. **The scheduler of `std.task` is a guest of the page's loop (5.5d, §7)**: the module exports `host_drive()` besides `event(id)` (below); the host calls `host_drive` after `_start` and after every call of `event` (DOM events, timers, `requestAnimationFrame`, answers of `fetch`), runs the ready tasks, and sets one timer for the milliseconds it returns (`-1`: nothing to wait for, `0`: again at once); a `main` that waits (`task.sleep`, channels, scopes) is a task and the page stays responsive meanwhile (`tests/web/tasks.sq`, in a browser and under node with `tests/web_drive.mjs`). Handlers must not be frames (§7: give task bodies a result).
- **Imports of the page: `extern "host" { fn name(params) -> Result }`.** A block like `extern "c"`, but its functions are imports of the module's `env` named `name`, called by the compiler and the host alone: no `unsafe`, no `!ffi`; a call performs `!web` (the effect of the page, its own, not part of `!io`; a package lists `web` in `[caps]`). Every value is held as the module holds it: an `Int`, `Bool` or `Char` an i64 (a BigInt in JavaScript: the host's own functions take numbers and the host converts), a `Float` an f64, a `Str`, `Bytes`, `List` or `Buf` the address of its object (`[count | len | elements]`: the bytes of a `Str` or `Buf[U8]` start 16 bytes in and `len` is at 8; the host reads `len` and the elements from `memory`), `()` as i64 0; a result is an `Int`, `Bool`, `Float` or `()` (a text comes back through the host's result buffer: `web_result_read(buf)` copies it into a `Buf[U8]` of the right length and the function that made it returned the length; `-1` is none). A function the page has not got fails when called with a message naming it; a program supplies its own through `window.siqImports = { env: { name: (a, b) => … } }` before the host loads (i64 values are BigInts). The functions are refused on every other target (`siq run`, native builds) with their name. `E0305` now says `"c"` and `"host"`.
- **Exports: `@export(host)`** on a top-level, non-generic function makes it a root of the program and an export of the module under its own name (the last part after `.`); its parameters and result are numbers (i64 or f64, BigInts in JavaScript). The page calls them whenever it likes after `_start` returned; the instance and its memory live on. `std.web` has one, `event(id)`, which runs the handler with that number.
- **`std.web`** (`compiler/std/web.sq`, linked by `use std.web`): `web.query(selector) -> Opt[Element]`, `web.create(tag)`, `web.body()`, `Element.set_text/text/set_attr/attr/set_prop/get_prop/set_style/append/remove/clear/focus/on(event, handler)`, `web.event_int(name)`/`event_str(name)`/`prevent_default()` inside a handler (the fields of the event object: `clientX`, `button`, `ctrlKey`, `key`, `type`), `set_timeout`, `set_interval`, `request_frame`, `clear_timer`, `now`, `fetch(url, done)` and `send(method, url, body, done)` (`done` gets a `web.Response{status, body}`; status 0 means the request could not be made), `storage_get/set/remove`, `location`, `push_state`, `replace_state`, `set_title`, `log`, `error`, and `web.canvas(w, h)` with `Element.put_pixels(image.px, w, h, x, y)` (`putImageData` of a `gfx.Image`'s pixels, which are the bytes red, green, blue, alpha the canvas wants: the CPU renderer shows in a page with the same bytes as the golden PNGs). A handler is a closure without parameters, kept in a word of the program of its own (the fourth beside those of `fs`, `net` and `time` in §6: `web.sys_fake`), so it lives as long as the page; closures capture by value, so state that handlers share is a `Shared[Int]` (or an `Atomic`). Handlers are never freed (a one-shot `fetch` or timer leaves its slot), and `--check-leaks` at the end of `main` of an event program reports them: leave it off for pages that keep handlers.
- **Sound (5.9a, `std.audio`, `std.audio_web`, topic `audio`).** `std.audio` is pure Siqod on `Float` and 16-bit samples: `Sound` (made by `Synth`: sine, square, triangle, saw and noise waves, a linear pitch slide, an ADSR envelope; or read by `Sound.from_wav`: PCM of 8, 16, 24 and 32 bits, float of 32 and 64, mono or stereo, extensible, `Err` and never a trap) and `Mixer` (voices with volume, pan, loop; at most 32; `render(frames)` gives interleaved stereo `Buf[I16]` in blocks of any size with the same samples; equal-power pan, linear resampling, a cut at full scale). The headless backend is `render` itself: `compiler/tests/audio` mixes scripted scenes and compares the bytes with golden WAV files on the interpreter, natively and on wasm (`F32` is not used: 5.9g0a is open, and samples held as `I16` and mixed as `Float` are the same bits everywhere). The browser backend, `std.audio_web` (linked on mention like `gfx_font`, so a headless program has no import of the page), has its own effect `!audio`: the compiler makes the functions of an `extern "host"` block whose names start with `audio_` perform `audio` instead of `web`. `audio_web.start()` registers a callback with the page (`web.handler`, called through `event`) and the host makes the `AudioContext` (44100 Hz) at the person's first gesture (`keydown`, `pointerdown`, `pointerup`, `mousedown`, `mouseup`, `touchend`, `click`, caught on the window before the program's handlers; browsers keep a page silent until then), starts an `AudioWorklet` from a Blob (a `ScriptProcessorNode` where there is none) that asks the main thread for 1024-frame blocks when fewer than 3072 are queued, and answers each request by calling the callback: `audio_want` gives the frames wanted, the mixer renders them and `audio_push` hands the block to the page (converted to float). `Audio.play` before the first gesture drops the sound. `window.siq.audio` shows `state`, `mode`, `pulls`, `frames`, `peak` and `time` (`currentTime`). Latency is about 25 to 45 ms. Not done: WASAPI, CoreAudio, ALSA/PulseAudio, AAudio and AVAudioEngine backends (5.9a1 to 5.9a5), streaming decoders (OGG, MP3), effects (reverb, filters), 3D positioning.
- Not done: `with web = web.fake() { }` for tests on the interpreter, pointer, wheel and composition events of `ui` (5.6h6), `ResizeObserver`, the clipboard and the color-scheme query (they are more `extern "host"` functions in the host and the library), `std.http` over `fetch`.

```siqod
@layout(c)
struct GdtEntry { limit: U16, base_lo: U16, ... }

@interrupt
fn timer_handler() !unsafe {
    unsafe { asm("cli") }
}
```
Attributes: `@layout(c)`, `@packed`, `@align(N)`, `@inline`, `@cold`, `@no_mangle`, `@section`, `@interrupt`, `@export`.

**SIMD vectors.** Five built-in types of 128 bits, the width SSE2 and NEON share: `U8x16`, `I32x4`, `I64x2`, `F32x4`, `F64x2` (lanes `U8`, `I32`, `Int`, `F32`, `Float`). One short name per type is fewer tokens than a generic `Vec[F32, 4]` and leaves nothing to check about lane counts. Values come from `T.splat(x)`, `T.of(a, b, ...)` (not `U8x16`), `I64x2.load(xs, at)` / `F64x2.load(xs, at)` (two elements of a list) and `U8x16.load(bytes, at)` (sixteen bytes); `v[i]` reads a lane and `v[i] = x` sets one, both bounds-checked. `+ - * /` (`*` and `/` of floats) and `& | ^` (integers) work lane by lane, as do `+=` and `-=`; integer `+` and `-` trap when any lane overflows, as numbers do (`wrap_add`, `wrap_sub` wrap). Comparisons are methods that give a mask of the same lane width, every lane all ones or zero: `cmp_eq`, `cmp_ne`, `cmp_lt`, `cmp_le`, `cmp_gt`, `cmp_ge` (`<` and friends stay `Bool` operators of ordered types, which vectors are not); `m.select(a, b)` picks lanes (integer masks), `v.mask()` is the top bit of each lane as an `Int` (lane 0 in bit 0, for `Int.trailing_zeros` and counting), `any`, `all`, `min`, `max` (lane-wise; for floats the lane of `self` where it is less, else `other`'s, as `minpd` does), `sum` (an `Int` for integer lanes), `min_lane`, `max_lane` and `to_list`; `==` compares all lanes and vectors show as lists. A vector lives in a register: it may be a local, a parameter or a result, never part of another type or value (a list of vectors, a field, a tuple part, an `Opt`, a closure that takes, returns or captures one: `E0456`), so code generation never lays one out in memory beyond its own frame slot. Natively they are xmm registers (NEON registers on AArch64, the translation emitting NEON directly where SSE2 has no single instruction); the first eight float or vector parameters travel in registers, and a function needing more is refused. The interpreters hold a vector as the list of its lanes (an `F32x4`'s rounded to 32 bits). The operations of the machine are `@intrinsic` in `core`; the rest of the methods are Siqod in `std/simd.sq`, linked when a program names a vector type, so programs without vectors check as fast as before. The library and the backend use them where it pays: `Str.find` (and `contains`, `split`, `replace`) and `Bytes.find` look for the first byte of what they search sixteen bytes at a time; `xs.sum()` of a list of `Int`s, and a loop the optimizer recognizes as `for i in a..xs.len() { t += xs[i] }` (it becomes `List.sum_from(xs, a, t)`), add eight elements at a time in four accumulators. The integer sum keeps its meaning exactly: it traps where adding one element at a time would overflow. The vector loop runs only when no partial sum can overflow in any order (on x86-64, every element below 2^32 and fewer than 2^29 of them, checked by or-ing the elements together; on AArch64, lanes added with unsigned saturation, which stay below 2^63 only when no element is negative and no sum leaves the range); otherwise, or when the last step overflows, the elements are added one at a time from the start, which traps at the same element as the loop. There are no 256-bit (AVX2) types: SSE2 is the x86-64 baseline the executables assume, and an AVX2 path would need a check of the processor at run time or a target option; until a measured workload needs it, 128 bits it is.

**Inline `asm`.** `asm("...")` inside `unsafe { }` takes x86-64 instructions in Intel order (one per line or separated by `;`) over `rax`, `rcx`, `rdx` and the values the string interpolates, `{x}` (integers, `Bool`, `Char`, `Ptr`; each in a register the compiler picks), and gives the final `rax` as an `Int` (dropped where no value is wanted, as in `unsafe { asm("cli") }` at the end of a function returning `()`). Only instructions the code generator's encoder has (moves, `lea`, arithmetic and logic, shifts, `test`, `imul`, fences, `pause`, `cli`, `sti`, `hlt`, `rdtsc`) and no control flow: the compiler checks the text (`E0457`) and knows what the block does to registers (it counts as a call). Because the encoder translates for AArch64, the same text runs on macOS, but for the instructions AArch64 has no equivalent of. Interpolation is the binding syntax because strings already have it: no new syntax for inputs, and an operand is spelled where it is used. The interpreters cannot run it and stop with a message.

**C interop.**
```siqod
extern "c" {
    fn sqlite3_open(path: Ptr[U8], db: Ptr[Ptr[Sqlite3]]) -> I32
    fn printf(fmt: Ptr[U8], ...) -> I32
}
```
Extern functions are implicitly `!ffi !unsafe` and keep the symbol's spelling. A trailing `...` declares a variadic C function: the arguments after the parameters are passed by their own types, which must be numbers, `Bool`, `Char` or `Ptr` (`F32` goes as a double; `E0438` otherwise), with the platform's variadic convention. `@link("name")` on the block names the library (`name.dll`, `libname.so`); without it the symbols come from the C runtime (`msvcrt.dll`; `libc.so.6` and `libm.so.6`). Linux programs that call C are dynamic executables; all others stay static. Calls use the platform C convention; `Ptr[T]` is a plain address with `alloc`, `free`, `read`, `write` and `offset` (all `!unsafe`), and `Str.to_c` / `Str.from_c` copy text across. `@layout(c)` structs (numbers, `Bool`, `Char`, `Ptr` fields and other `@layout(c)` structs, laid out inline; `@packed` removes padding) cross by pointer (`Ptr[T]`) or by value (below). `siq bind header.h` generates bindings; `@export(c)` makes Siqod callable from C, Rust, Python, Swift and Kotlin.

**Callbacks and function pointers.** `@export(c) fn compare(a: Ptr[I64], b: Ptr[I64]) -> I32 !unsafe { ... }` is a Siqod function that foreign code can call: `Ptr.of(compare)` (the name of the function and nothing else, `E0475`) is its address, a `Ptr[T]` of whatever `T` the context wants, and what C calls there is a small entry made for the platform's C convention (Win64: four arguments in `rcx rdx r8 r9` / `xmm0-3` by position; System V: six integer and eight float registers; AAPCS64, Darwin included: eight and eight) that keeps the registers C expects kept (the code of Siqod uses them freely), moves the arguments to where Siqod functions take them, extends narrow integers and `Bool` as Siqod holds them, widens an `F32` (Siqod holds floats as doubles; C passes and returns a single), runs the function and puts the result where C looks for it. The function is a plain, non-generic function of the program; its parameters (by value) and result are numbers, `Bool`, `Char`, `Ptr[T]` or `@layout(c)` structs (`E0476`), with any number of parameters (the ones that do not fit the registers come from the stack, as C leaves them). Siqod code entered this way runs on the caller's stack with the program's one allocator and scheduler, so a callback may arrive only where Siqod code may run: on the thread that took the address with `Ptr.of` (the thread running `main`, nearly always: a window procedure, an Objective-C method, a `qsort` comparison, a COM method called from a message loop) or on a thread of the scheduler's pool (`task.par_map`, `s.spawn` with `SIQ_THREADS` above one). On any other thread, a thread that C or the system started (`CreateThread`, `pthread_create`, an audio callback), the program ends with `error: a C callback arrived on a thread that Siqod did not start` and status 101: the allocator would be shared without its lock. Marshalling such a call to the main thread belongs to the scheduler as a guest of a host loop (5.6c6). A call through a function pointer is a foreign function declared with `@fnptr`, whose first parameter is the address and whose other parameters and result are the prototype: `@fnptr fn call_cmp(f: Ptr[U8], a: Ptr[I64], b: Ptr[I64]) -> I32` in an `extern "c"` block, called as `call_cmp(Ptr.of(compare), p, q)` or with the address a C function returned (`IUnknown::AddRef` read from a vtable). Native programs only: the interpreter has no address to give (`Ptr.of` traps) and `wasm` refuses them with `E0218`. An `F32` parameter or result of an ordinary `extern "c"` function crosses as a single (before callbacks it went out as the double that Siqod holds it as, which C read as garbage); the `...` arguments stay doubles.

**Structs by value (5.6c5d).** A `@layout(c)` struct is passed to and returned from a C function (`extern "c"`, `@fnptr`) and received and returned by an `@export(c)` function as the C convention of the platform passes it, with no pointer in the Siqod text: the program holds an ordinary struct object, and the compiler writes it as C memory (the fields at their C offsets, a nested struct inline) in the frame of the call, then moves the pieces to where the convention puts them; a result comes back the same way into a new object. The classification (`selfhost/src/cabi.sq`) is: **Win64**, an aggregate of 1, 2, 4 or 8 bytes is one integer register (floats too), any other is passed by a pointer to a copy made by the caller, and a result of another size goes through a hidden first pointer in `rcx` (returned in `rax`); **System V x86-64**, up to 16 bytes it goes by eightbytes, an eightbyte in an integer register unless all of its fields are floats (then in a vector register, two `F32` packed), all of it on the stack when the registers left do not take every eightbyte, and larger or unaligned in memory on the stack; a result by the same classes in `rax` `rdx` `xmm0` `xmm1`, or through a hidden first pointer in `rdi`; **AAPCS64** (Linux, Android, Darwin), a homogeneous aggregate of one to four `F32` or `F64` (nested structs and arrays counted) in as many consecutive vector registers, one per member (all on the stack when they do not fit, which also ends the use of vector registers for later arguments), other aggregates up to 16 bytes in one or two integer registers (or on the stack when two are not left), larger ones by a pointer to a copy, a result in `v0`-`v3`, `x0` `x1`, or in memory the address of which is in `x8`; on the stack Linux gives every argument a slot of 8 bytes, Darwin packs scalars and homogeneous aggregates at their own size and alignment and rounds other aggregates to 8. A `@packed` struct, or a variadic function with a struct, cannot cross by value (refused when the program is built). A C array inside a struct is an `Array[T, N]` field (`float rgba[4]` is `rgba: Array[F32, 4]`; of numbers or of `@layout(c)` structs, `N` at least 1): it lies inline at the alignment of its element, and the plan of a call counts its elements as that many members, as it counts the fields of a struct, so classification, the stack and the registers are those of the same struct written with `N` fields (5.6c5f; the old way, `a0 a1 a2`, still works). An array by itself is not a C parameter or result (C passes it as a pointer: use `Ptr`).

**One symbol, several prototypes; frameworks; UTF-16.** `@symbol("name")` on a foreign function says which symbol it is imported as, so that one C symbol is declared as often as it is called with different types, each declaration under its own name: `@symbol("objc_msgSend") fn send_length(receiver: Ptr[U8], selector: Ptr[U8]) -> U64` and `@symbol("objc_msgSend") fn send_float(...) -> Float` (`E0477` if the name is not a plain string). A library named `NAME.framework` in `@link("...")` is the system's framework of that name on macOS and iOS (`/System/Library/Frameworks/NAME.framework/NAME`: `@link("Foundation.framework")`, `@link("AppKit.framework")`); `@link("/usr/lib/libobjc.A.dylib")` names a path, and on Windows `@link("user32")` is `user32.dll`. As with every library, it is loaded when a function of it is called. `Str.to_utf16()` gives the text as a `Buf[U16]` of UTF-16 code units (a character above U+FFFF as a surrogate pair, no terminator), `Str.from_utf16(units)` is the way back (an unpaired surrogate becomes U+FFFD), and `to_utf16_c()` / `from_utf16_c(p)` are the NUL-terminated copies in memory that the `W` functions of Win32, JNI and `NSString` take (`!unsafe`; release with `free`).

---

## 12. The compiler as a service

Tools and agents talk to the compiler directly.

| Command | Purpose |
|---|---|
| `siq check --json` | Every diagnostic with a stable code, exact span and a machine-applicable patch. |
| `siq fix` | Apply the safe patches; `--all` also applies guesses (closest names, `todo()` placeholders). |
| `siq explain E0430` | Explanation of a diagnostic code. |
| `siq ctx <symbol>` | The minimum context needed to use a symbol: signatures, types, docs, no bodies. |
| `siq query type <file:line:col>` | Type of an expression. |
| `siq query callers <file> <fn>` | Call sites and references of a function or `Type.method`. |
| `siq api <file \| std.module>` | Compressed public API: signatures and docs, no bodies, no private fields. |
| `siq expand <item>` | Code after `comptime` and derives. |
| `siq topic [NAME]` | The specification in layers (6.2a): the core (under 1,500 tokens) without a name, `list` for the topic sheets (collections, text, errors, testing, tasks, net, ffi, simd, targets, packages, ui, audio), `full` for the whole reference. The files are `spec/core.md`, `spec/topics/*.md` and `spec/siqod.llms.md`, carried inside `siq` (`selfhost/src/topicsrc.sq`, made by `siq topicsrc spec selfhost/src/topicsrc.sq`) and checked by `compiler/tests/spec.rs`: every `siqod` block compiles, a `siqod run` block followed by an `output` block must print it. `siq ctx topic [NAME]` and `siq ctx NAME` are the same. |
| `siq mcp [--exe PATH]` | The same as a tool server for agents (6.2c): the Model Context Protocol over standard input and output, one JSON-RPC 2.0 message per line; versions 2024-11-05 to 2025-11-25 by `initialize`, 2026-07-28 by `_meta` on every request and `server/discover` (a version not known is `-32022` with the supported ones). Tools `check` (brief by default), `fix`, `ctx`, `api`, `query`, `explain`, `topic`, `run`, `test`, `fmt`, `build`, each the command of the same name run as a child (`--exe`, `SIQ_EXE`, else `siq`), so the text is what the command line prints; answers are cut at `max_chars` (8,000) at a line end with `[truncated: ... offset=N ...]`. A wrong call is a result with `isError`, an unknown tool or method a JSON-RPC error. |
| `siq lsp` | Editor support over the Language Server Protocol: diagnostics, hover, go to definition, outline, quick fixes, completion, formatting. |

Rule: every diagnostic carries at least one concrete fix unless none can exist. All fixes of one diagnostic form a single patch. A patch is `safe` unless it is a guess; JSON output says which.

```json
{
  "code": "E0400",
  "severity": "error",
  "msg": "mismatched types: expected `Float`, found `{integer}`",
  "at": { "line": 4, "col": 23, "end_line": 4, "end_col": 24, "offset": 79, "len": 1 },
  "fix": [{ "line": 4, "col": 24, "offset": 80, "len": 0, "with": ".0" }],
  "notes": ["integer literals do not convert to floats implicitly"],
  "explain": "siq explain E0400"
}
```

Diagnostics do not cascade: when a file has syntax errors, semantic passes are skipped; patterns that failed to type-check produce no coverage warnings.

---

## 13. Compiler architecture

```
.sq ─► lexer ─► parser ─► AST ─► name resolution ─► type, effect and ownership checks
                                                              │
                                                              ▼
                                               SIR (SSA, explicit move/retain/release)
                                                              │
                         optimizations: RC elision, in-place update, inlining,
                                        bounds-check elimination, purity
                                                              │
                       ┌──────────────────────────────────────┼──────────────┐
                 interpreter                     native backend                WASM
                 (comptime)         instruction selection, register allocation
                                         x86-64 · ARM64 · RISC-V
                                                              │
                                              linker: PE · ELF · Mach-O
```
- Query-based incremental compilation; parallel per module and function.
- An error-recovering parser reports every syntax error in one pass.
- One binary: compiler, linker, package manager, formatter, test runner, language server.
- No second compiler checks the first, so the compiler checks itself: the SIR verifier (`selfhost/src/verify.sq`) runs after every pass on request (`siq sir FILE --verify`, `siq build --verify`: `E0900` names the pass, function, block and value) and checks the structure of every function (terminators, block arguments, dominance of definitions), the types of operands and, after reference counting, that every `dup` has a drop path and no value is used after its last reference. `siq sir FILE --verify-mutants` breaks the program in memory in twenty ways and reports whether the verifier noticed; the test suite runs the verifier over the whole repository and the compiler's own build.

---

## 14. Performance targets [measure]

| Metric | Target |
|---|---|
| Run time (release) | 90–100% of C and Rust |
| Memory | within 10% of Rust |
| Incremental dev build | 100k lines in under one second |
| Startup | equal to C (no runtime) |
| Hello world binary | under 100 KB |

---

## 15. Deliberately left out

| Feature | Reason |
|---|---|
| `null` | Replaced by `Opt`. |
| Exceptions | Invisible control flow. |
| Inheritance | Fragile base classes; traits suffice. |
| Macros | Expansion cannot be predicted from the call site; `comptime` instead. |
| Implicit conversions | Silent data loss. |
| Overloading | Ambiguous call targets; generics and traits instead. |
| Default arguments | An `Options` struct instead. |
| Global mutable state | Only through `Shared[T]` or `unsafe`, and the `Shared[T]` is a value that is passed (a handle: a copy of it is the same cell); a module has no variables of its own. A top-level `var` or `let` of a library file is a statement of the script body, which its functions do not see, and a `const` is evaluated again at each use, so one that holds a `Shared`, `Atomic` or `Ref` is `E0479` (it used to check and then be a new cell every time). A library that needs a context creates it in a function the program calls once (`gui.start()`) and its functions take the handle; an ambient context behind `!ui` needs a program-wide cell that is made once (a global slot in every backend, lazily initialised and thread-safe), which is not built (5.6b3a1). |
| Glob imports | Name origins become invisible. |
| Significant indentation | Fragile under generated patches. |

---

## 16. Settled decisions

| Topic | Decision |
|---|---|
| Keywords | English |
| File extension | `.sq` |
| License | MIT or Apache-2.0 |
| Default arguments | None; use an `Options` struct |
| Contracts in release | `requires` on; `ensures` and `invariant` off |
| First platforms | Windows x64, Linux x64; then macOS ARM64 and Linux ARM64 (translated x86-64 instruction stream, see `selfhost/src/a64.sq`) |
| Backend | Own code generator and linker; no LLVM, no C |
| Compiler of record | The compiler in Siqod (`selfhost/`); the Rust compiler is frozen in `bootstrap/rust/` as a fallback seed (R.2f) |
| Seed executables | Published as GitHub releases (`seed-*` tags), not committed; their SHA-256 in `bootstrap/seeds.sha256` (R.2g) |
| Primary author of Siqod code | Machines; zero ambiguity, token economy and correctness come first |
