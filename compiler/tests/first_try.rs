//! First-try friction (6.1f): programs a model writes naturally that must compile and run, on the interpreter and
//! natively, with the output recorded next to them (`first_try/NAME.sq`, `NAME.out`).
//!
//! - `local_ok`: `ok`, `err` and `some` as the names of locals, parameters and closure parameters, with `Res`/`Opt`
//!   constructors, patterns and `?` working in the same scope
//! - `discarded_branches`: the branches of an `if`/`match` used as a statement need not agree on a type
//! - `late_receiver`: a method called on a value whose type is only decided further down (`Map.new()` filled later)
//! - `late_operand`: `+` and `+=` on a value whose type is only decided further down (`g.get(k).unwrap() + [w]` before the first `insert`): the list or text on the other side is its type
//! - `closure_methods`: about seventy library methods called on a closure parameter whose type is only known from the call
//! - `trait_methods`: `cmp`, `hash` and `default` called on numbers, text, tuples, structs and enums that have no impl of their own
//! - `char_to`: `c.to[Str]()` and `c.to[Int]()` on a `Char`
//! - `opt_text`: the explicit ways to show the value of an `Opt` or `Res` (`unwrap`, `unwrap_or`, `map`, `show`), which E0482 and the E0425 fix lead to
//! - `auto_use`, `partial_effects`, `bare_variant`, `to_str` (6.1j): library modules with no `use`, a partial effect list on a private
//!   function, `pub fn main` and a private method that print, a bare variant where the enum is known, `x.to_str()` and
//!   `text.bytes()` for `Bytes`: each must check with no diagnostic at all
//! - `closure_outer_vars`, `discarded_values` (6.1k): a closure given directly to a function that only calls it changes a `var` declared
//!   outside it (`for_each`, `sort_by`, `any`, `fold`, `task.scope`, a function of the program, nested closures, `return` inside,
//!   `|x| total += x`); a function or closure that gives nothing ends in a value, which is dropped; `pub fn` with `unwrap` and an
//!   index; `Int.zfill`
//! - `guesses_6_1l` (6.1l): `Unit` for `()`, a method written without `()` (`c.code`, `s.len`), `test` as a name, a `let` the function
//!   changes, `|k, v|` for a tuple parameter, a `main` that returns `Res[(), fs.Err]`; `tests` below: handlers that change outer variables,
//!   the `Show` of every library error, what stays an error
//! - `comparators_6_1m` (6.1m): `sort_by`, `min_by` and `max_by` with a comparator of two parameters (a number or an `Order`), next to the key
//!   function of one; `tests` below: what stays an error
//! - `guesses_6_1n` (6.1n): types named like library types (`Order`, `Map`), bare variants inside `ok(..)`, `err(..)` and `some(..)`,
//!   closures with more than six captured integers or eight floats, a `let` that a closure changes, a closure that never ends,
//!   `\xHH`, `\u{..}`, `\/` and `\a` in text and chars; also built and run for `--target wasm` (`wasm.rs`)
//! - `guesses_6_1o` (6.1o): `c == "-"` for a `Char`, a name bound again (`let path` twice, in a block, in a closure), `xs.par_map(f)` and its two
//!   siblings, `Map[Str, T]` and `OrdMap[Str, T]` in a `Json` struct, a `Bool` comparator (also built and run for `--target wasm`, `wasm.rs`); `tests` below: what warns and what stays an error
//! - `guesses_6_1p` (6.1p): `unwrap_err`, `map_or`, `unwrap_or_default` and the other combinators of `Opt` and `Res`, `sorted_by`, `sorted_by_key`,
//!   `sort_by_key`, a function named `asm`, types named `Ord`, `Show` and `Eq` (also built and run for `--target wasm`, `wasm.rs`)
//! - `guesses_6_1q` (6.1q): `text.lines()` (no `\r`, no empty last piece) and the escapes of a writer of its own (`"\\n"`; also built and run
//!   for `--target wasm`, `wasm.rs`); `tests` below: a line feed inside a text is one E0002 with the fix `\n`
//! - `guesses_6_1r` (6.1r): an integer literal where a float is meant (`let a: Float = 3`, `a * 2`, `total += 1`), a local named `todo`,
//!   `unreachable` or `size_of`, functions named like the private helpers of the library (`float_text`, `big_add`; also built and run for
//!   `--target wasm`, `wasm.rs`); `tests` below: `"{}"`, a format spec (`{x:.2f}`), and what stays an error
//! - `guesses_6_1s` (6.1s): `out.sort_by(..)`, `xs.sorted()` and `xs.reversed()` as statements change the variable, `m.keys().sort()` in a `for`,
//!   a variant named `Neg`, `Show` or `Add`, `?` turning a `fs.Err`/`json.Err` into a `Str` error, `Json` without `@derive`, `n.to[Str]()` (also
//!   built and run for `--target wasm`, `wasm.rs`); `tests` below: an unused `Map.new()`, a capital letter in `for L in ..`, `for x in xs.sort()`
//! - `floats_6_1r` (6.1r): an integer literal as a float in a constant, a `requires`, a literal pattern, `comptime`, `some(1)`, a `Map` value (also on wasm)
//! - `mixed_operators` (5.11a2): `pos += vel * dt`, `-dir`, `2.0 * v`, `v / 2.0`, `m * v`, `a * b` on matrices, `q * v`, and `Mul[Float]`,
//!   `Mul[Money, Money] for Int`, `Neg` on types of the program
//! - `operator_result` (9.28a): impls whose result has another type than the left operand (`impl Add[Int, Int] for P`) wherever an expected
//!   type flows in (argument, return, field, list element, branch, compound assignment, comparison); literals keep their typing
//! - `fixed_arrays` (5.6c5f): `Array[T, N]` as a struct field and a parameter, `[a, b, c]` and `Array.fill(x)` where one is wanted, `a[i] = x`,
//!   `a[i] *= x`, `for x in a`, `==`, copies, and the matrices of `std.vec` that are arrays
//! - `model_guesses`: `p: mut T` for `mut p: T`, `Char.from_code(n)` as a `Char`, `s[a..]` on text, fields public without a marker

mod common;

fn cases() -> Vec<(&'static str, &'static str, &'static str)> {
    vec![
        ("local_ok", include_str!("first_try/local_ok.sq"), include_str!("first_try/local_ok.out")),
        ("discarded_branches", include_str!("first_try/discarded_branches.sq"), include_str!("first_try/discarded_branches.out")),
        ("late_receiver", include_str!("first_try/late_receiver.sq"), include_str!("first_try/late_receiver.out")),
        ("late_operand", include_str!("first_try/late_operand.sq"), include_str!("first_try/late_operand.out")),
        ("closure_methods", include_str!("first_try/closure_methods.sq"), include_str!("first_try/closure_methods.out")),
        ("trait_methods", include_str!("first_try/trait_methods.sq"), include_str!("first_try/trait_methods.out")),
        ("char_to", include_str!("first_try/char_to.sq"), include_str!("first_try/char_to.out")),
        ("opt_text", include_str!("first_try/opt_text.sq"), include_str!("first_try/opt_text.out")),
        ("model_guesses", include_str!("first_try/model_guesses.sq"), include_str!("first_try/model_guesses.out")),
        ("auto_use", include_str!("first_try/auto_use.sq"), include_str!("first_try/auto_use.out")),
        ("partial_effects", include_str!("first_try/partial_effects.sq"), include_str!("first_try/partial_effects.out")),
        ("bare_variant", include_str!("first_try/bare_variant.sq"), include_str!("first_try/bare_variant.out")),
        ("to_str", include_str!("first_try/to_str.sq"), include_str!("first_try/to_str.out")),
        ("closure_outer_vars", include_str!("first_try/closure_outer_vars.sq"), include_str!("first_try/closure_outer_vars.out")),
        ("discarded_values", include_str!("first_try/discarded_values.sq"), include_str!("first_try/discarded_values.out")),
        ("guesses_6_1l", include_str!("first_try/guesses_6_1l.sq"), include_str!("first_try/guesses_6_1l.out")),
        ("comparators_6_1m", include_str!("first_try/comparators_6_1m.sq"), include_str!("first_try/comparators_6_1m.out")),
        ("guesses_6_1n", include_str!("first_try/guesses_6_1n.sq"), include_str!("first_try/guesses_6_1n.out")),
        ("guesses_6_1o", include_str!("first_try/guesses_6_1o.sq"), include_str!("first_try/guesses_6_1o.out")),
        ("guesses_6_1p", include_str!("first_try/guesses_6_1p.sq"), include_str!("first_try/guesses_6_1p.out")),
        ("guesses_6_1q", include_str!("first_try/guesses_6_1q.sq"), include_str!("first_try/guesses_6_1q.out")),
        ("guesses_6_1r", include_str!("first_try/guesses_6_1r.sq"), include_str!("first_try/guesses_6_1r.out")),
        ("floats_6_1r", include_str!("first_try/floats_6_1r.sq"), include_str!("first_try/floats_6_1r.out")),
        ("guesses_6_1s", include_str!("first_try/guesses_6_1s.sq"), include_str!("first_try/guesses_6_1s.out")),
        ("operator_result", include_str!("first_try/operator_result.sq"), include_str!("first_try/operator_result.out")),
        ("mixed_operators", include_str!("first_try/mixed_operators.sq"), include_str!("first_try/mixed_operators.out")),
        ("fixed_arrays", include_str!("first_try/fixed_arrays.sq"), include_str!("first_try/fixed_arrays.out")),
    ]
}

/// The programs written the way a model guesses are valid as written: no error and no warning.
#[test]
fn the_guesses_check_with_zero_diagnostics() {
    for (name, src, _) in cases() {
        if ["late_operand", "auto_use", "partial_effects", "bare_variant", "to_str", "closure_outer_vars", "discarded_values", "guesses_6_1l", "comparators_6_1m", "guesses_6_1n", "guesses_6_1o", "guesses_6_1p", "guesses_6_1q", "guesses_6_1r", "floats_6_1r", "guesses_6_1s", "mixed_operators", "fixed_arrays", "operator_result"].contains(&name) {
            let found = common::findings(&src.replace("
", "
"));
            assert!(found.is_empty(), "{name}: {found:?}");
        }
    }
}

/// A guess is accepted only where the context says what it means; elsewhere the old report stays.
#[test]
fn guesses_without_a_context_are_still_reported() {
    // A bare variant with no expected type, and in the left operand of `==`.
    let c = common::codes("@derive(Eq)
enum Mode { Fast, Slow }

fn main() {
    let m = Fast
    print(m == Slow)
}
");
    // `let m = Fast` has no expected type, so `m` is unknown and `== Slow` has none either.
    assert!(!c.is_empty() && c.iter().all(|x| x == "E0200"), "{c:?}");
    let c = common::codes("@derive(Eq)
enum Mode { Fast, Slow }

fn f(m: Mode) -> Bool {
    Slow == m
}

fn main() {
    print(f(Fast))
}
");
    assert_eq!(c, vec!["E0200".to_string()], "{c:?}");
    // A name of another enum's variant where a different enum is expected.
    let c = common::codes("enum A { X, Y }
enum B { Z }

fn f() -> B {
    X
}

fn main() {
    print(f() == Z)
}
");
    assert!(c.contains(&"E0200".to_string()), "{c:?}");
    // `to_str` of an `Opt` is as wrong as an `Opt` in text.
    let c = common::codes("fn main() {
    let o: Opt[Int] = some(1)
    print(o.to_str())
}
");
    assert_eq!(c, vec!["E0482".to_string()], "{c:?}");
    // A library module named only as a local keeps the local; no import is needed or added for it to work.
    let ok = common::interp("fn main() {
    let time = [1, 2]
    print(time.len())
}
").unwrap();
    assert_eq!(ok, "2
");
}

#[test]
fn programs_run_on_the_interpreter() {
    for (name, src, want) in cases() {
        let got = common::interp_named(&format!("{name}.sq"), &src.replace("\r\n", "\n"), &[], &[]).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!(got.replace("\r\n", "\n"), want.replace("\r\n", "\n"), "{name}");
    }
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn programs_run_natively() {
    for (name, src, want) in cases() {
        let exe = common::build_exe(name, &src.replace("\r\n", "\n"), &["--check-leaks"]).unwrap_or_else(|e| panic!("{name}: {e}"));
        let out = common::run_exe(&exe, &[]);
        let _ = std::fs::remove_dir_all(exe.parent().unwrap());
        assert_eq!(out.status.code(), Some(0), "{name}: {}", String::from_utf8_lossy(&out.stderr));
        assert_eq!(String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n"), want.replace("\r\n", "\n"), "{name}");
    }
}

/// What a backend cannot compile is a diagnostic with a code, never a bare internal error.
#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn what_the_native_backend_cannot_compile_has_a_code() {
    let src = "fn main() {
    let f = |v| v[0..2]
    print(f(\"abc\"))
}
";
    let err = common::build_exe("unknown_index", src, &[]).expect_err("the index of an unknown type is not compiled");
    // Since 6.8c the checker refuses it first, as a type nothing decides (E0489); before, the backend said E0481.
    assert!(err.contains("error[E0489]") || (err.contains("error[E0481]") && err.contains("siq explain E0481")), "{err}");
}

/// 6.1k: what stays an error. A closure the callee keeps holds a copy (E0483); the receiver or another argument of the
/// call must not be the variable the closure changes (E0484); a dropped `Res` is E0437, with `?` as the fix when the
/// function returns a `Res`; a panic in a `pub fn` needs no `!panic`.
#[test]
fn what_stays_an_error_after_6_1k() {
    let kept = common::codes("fn keep(f: || -> Int) -> List[|| -> Int] {\n    [f]\n}\n\nfn main() {\n    var n = 0\n    let k = keep(|| {\n        n += 1\n        n\n    })\n    print(k.len())\n}\n");
    assert_eq!(kept, vec!["E0483".to_string()], "{kept:?}");
    let held = common::codes("fn main() {\n    var n = 0\n    let f = || {\n        n += 1\n        n\n    }\n    print(f())\n}\n");
    assert_eq!(held, vec!["E0483".to_string()], "{held:?}");
    let spawned = common::codes("fn main() {\n    var n = 0\n    task.scope(|s| {\n        s.spawn(|| {\n            n += 1\n        })\n    })\n    print(n)\n}\n");
    assert!(spawned.contains(&"E0483".to_string()), "{spawned:?}");
    let shared = common::codes("fn main() {\n    var xs = [1, 2]\n    let a = xs.map(|x| {\n        xs.push(x)\n        x\n    })\n    print(a)\n}\n");
    assert_eq!(shared, vec!["E0484".to_string()], "{shared:?}");
    let res = common::codes("fn h() -> Res[Int, Str] {\n    ok(1)\n}\n\nfn f() {\n    h()\n}\n\nfn g() -> Res[Int, Str] {\n    h()\n    ok(2)\n}\n\nfn main() {\n    f()\n    print(g().show())\n}\n");
    assert_eq!(res, vec!["E0437".to_string(), "E0437".to_string()], "{res:?}");
    let panics = common::codes("pub fn first(xs: List[Int]) -> Int {\n    xs.max().unwrap()\n}\n\nfn main() {\n    print(first([1]))\n}\n");
    assert!(panics.is_empty(), "{panics:?}");
}

/// 6.1l: the handler of an HTTP server changes the variables of `main` (the b01 and b05 programs of the large run), a
/// `let` that its function changes is a `var`, and `main` may return any library error: zero diagnostics.
#[test]
fn server_handlers_and_main_results_check_with_zero_diagnostics() {
    let server = "use std.http

fn main() {
    var store: Map[Str, Str] = Map.new()
    var hits = 0
    match http.listen(\"127.0.0.1\", 0) {
        ok(server) => {
            let _ = server.serve(|req| {
                if req.method == \"PUT\" {
                    store.insert(req.path, req.text())
                    http.reply(201, \"ok\")
                } else {
                    hits += 1
                    http.reply(200, \"{store.len()} {hits}\")
                }
            })
        }
        err(_) => print(\"cannot listen\")
    }
}
";
    let found = common::findings(server);
    assert!(found.is_empty(), "{found:?}");
    for err in ["fs.Err", "net.Err", "http.Err", "json.Err", "tls.Err", "png.Err", "compress.Err", "template.Err"] {
        let src = format!("fn main() -> Res[(), {err}] {{
    ok(())
}}
");
        let found = common::findings(&src);
        assert!(found.is_empty(), "{err}: {found:?}");
        let out = common::interp(&src).unwrap_or_else(|e| panic!("{err}: {e}"));
        assert_eq!(out, "", "{err}");
    }
    // The error of `main` is shown on standard error with the status 1.
    let dir = common::program("t.sq", "fn main() -> Res[(), fs.Err] {
    let t = fs.read_text(\"no/such/file\")?
    print(t)
    ok(())
}
");
    let o = common::siq_in(&dir, &["run", "t.sq"]);
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(o.status, 1, "{}{}", o.stdout, o.stderr);
    assert!(o.stderr.contains("NotFound") && o.stderr.contains("no/such/file"), "{}", o.stderr);
}

/// 6.1l: what stays an error. A handler that waits while it changes a variable (E0485), a closure the server keeps
/// itself, a parameter or a captured `let` that is changed, a three-parameter closure for a pair, a method that needs
/// arguments written without them, and a type of the program named `Unit`.
#[test]
fn what_stays_an_error_after_6_1l() {
    let waits = common::codes("use std.http

fn main() {
    var n = 0
    match http.listen(\"127.0.0.1\", 0) {
        ok(server) => {
            let _ = server.serve(|_req| {
                n += 1
                match http.get(\"http://127.0.0.1:1/\") {
                    ok(r) => http.reply(200, r.text())
                    err(_) => http.reply(500, \"x\")
                }
            })
        }
        err(_) => print(\"cannot listen\")
    }
    print(n)
}
");
    assert_eq!(waits, vec!["E0485".to_string()], "{waits:?}");
    let param = common::codes("fn add(xs: List[Int]) -> List[Int] {
    xs.push(1)
    xs
}

fn main() {
    print(add([]))
}
");
    assert_eq!(param, vec!["E0426".to_string()], "{param:?}");
    let assigned = common::codes("fn f(n: Int) -> Int {
    n = n + 1
    n
}

fn main() {
    print(f(1))
}
");
    assert_eq!(assigned, vec!["E0408".to_string()], "{assigned:?}");
    let captured = common::codes("fn main() {
    let n = 0
    [1, 2].for_each(|x| n += x)
    print(n)
}
");
    assert!(captured.is_empty(), "6.1n: a `let` a closure changes is a `var`: {captured:?}");
    let arity = common::codes("fn main() {
    let m: Map[Str, Int] = Map.new()
    print(m.entries().map(|a, b, c| a))
}
");
    assert!(arity.contains(&"E0400".to_string()), "{arity:?}");
    let needs_args = common::codes("fn main() {
    let n = \"a b\".split
    print(n)
}
");
    assert!(!needs_args.is_empty(), "{needs_args:?}");
    let own_type = common::interp("struct Unit {
    hp: Int
}

fn main() {
    let u = Unit { hp: 3 }
    print(u.hp)
}
").unwrap();
    assert_eq!(own_type, "3
");
    let unit_args = common::codes("fn f() -> Unit[Int] {
}

fn main() {
    f()
}
");
    assert!(!unit_args.is_empty(), "{unit_args:?}");
}

/// 6.1l: `test` and `prop` are keywords only where a test starts.
#[test]
fn test_is_a_name_outside_the_start_of_a_test() {
    let out = common::interp("fn test(x: Int) -> Int {
    x + 1
}

fn main() {
    let prop = test(1)
    var test2 = prop
    test2 += 1
    print(test2)
}
").unwrap();
    assert_eq!(out, "3
");
    let t = common::tests("test \"adds\" {
    assert 1 + 1 == 2
}
");
    assert_eq!(t.len(), 1);
}

/// 6.1l: the scope of the handler rule and of the `let` rule. A method named `spawn` of the program's own keeps its
/// closure (E0483); a handler that waits through a private function holds the variable while it waits (E0485); a `let`
/// that a closure changes from outside stays an error whichever change came first; a closure that passes an outer `var`
/// on as `mut` changes it for real.
#[test]
fn scopes_and_lets_after_6_1l() {
    let own = common::codes(r#"struct MyScope {
    id: Int
}

impl MyScope {
    fn spawn(self, f: || -> Int) -> List[|| -> Int] {
        [f]
    }
}

fn main() {
    var n = 0
    let s = MyScope { id: 1 }
    let h = s.spawn(|| {
        n += 1
        n
    })
    print(h.len())
}
"#);
    assert_eq!(own, vec!["E0483".to_string()], "{own:?}");
    let helper = common::codes(r#"use std.http

fn fetch() -> Str {
    match http.get("http://127.0.0.1:1/") {
        ok(r) => r.text()
        err(_) => "x"
    }
}

fn main() {
    var n = 0
    match http.listen("127.0.0.1", 0) {
        ok(server) => {
            let _ = server.serve(|_req| {
                n += 1
                http.reply(200, fetch())
            })
        }
        err(_) => print("cannot listen")
    }
    print(n)
}
"#);
    assert_eq!(helper, vec!["E0485".to_string()], "{helper:?}");
    let order = common::codes(r#"fn main() {
    let n = 0
    n += 1
    [1].for_each(|x| n += x)
    print(n)
}
"#);
    assert!(order.is_empty(), "6.1n: {order:?}");
    let on_mut = common::codes(r#"fn fill(mut xs: List[Int]) {
    xs.push(2)
}

fn main() {
    let xs = [1]
    [1].for_each(|_x| fill(mut xs))
    print(xs.len())
}
"#);
    assert!(on_mut.is_empty(), "6.1n: {on_mut:?}");
    let ran = common::interp(r#"fn fill(mut xs: List[Int]) {
    xs.push(2)
}

fn main() {
    var xs = [1]
    [1].for_each(|_x| fill(mut xs))
    let ys = []
    fill(mut ys)
    print("{xs.len()} {ys.len()}")
}
"#).unwrap();
    assert_eq!(ran, "2 1\n");
    // The comparator of two pairs is a comparator (6.1m); a closure that uses one parameter takes the pair apart (6.1l).
    let ran = common::interp(r#"fn main() {
    let m: Map[Str, Int] = Map.new()
    m.insert("a", 2)
    m.insert("b", 1)
    print(m.entries().sort_by(|a, b| a.1 - b.1))
    print(m.entries().sort_by(|_k, v| v))
}
"#).unwrap();
    assert_eq!(ran, "[(\"b\", 1), (\"a\", 2)]
[(\"b\", 1), (\"a\", 2)]
");
    // A comparator that does not return a number, an `Order` or a `Bool` says what it must return.
    let note = common::check(r#"fn main() {
    print([3, 1, 2].sort_by(|a, b| "{a}"))
}
"#);
    assert!(!note.0 && note.1.contains("does not implement `CmpResult`") && note.1.contains("a comparator returns a number"), "{note:?}");
}

/// 6.1n: the guesses of the large run that are only warned about, and what stays an error. A char literal written `'\'` is
/// the backslash (W0008), a stray backslash in text is kept (W0010), a camelCase local or parameter is W0009; the escapes
/// of C, Rust and JSON are valid; a type may be named like a library type except the names the language is made of.
#[test]
fn what_6_1n_warns_about_and_what_stays_an_error() {
    let ws = |src: &str| common::codes(src);
    // c03 and c05: `'\'` for the backslash.
    let c = ws(r#"fn main() {
    let d = 'x'
    if d == '\' {
        print("backslash")
    }
    print("done")
}
"#);
    assert_eq!(c, vec!["W0008".to_string()], "{c:?}");
    let ran = common::interp(r#"fn main() {
    let b = '\'
    print(b.code())
    print('\''.code())
}
"#)
    .unwrap();
    assert_eq!(ran, "92\n39\n");
    // c02: `\u00` in text, `\d` for a regular expression, a path.
    let ran = common::interp(r#"fn main() {
    let h = "1f"
    print("\u00{h}")
    print("\d+")
    print("C:\path")
}
"#)
    .unwrap();
    assert_eq!(ran, "\\u001f\n\\d+\nC:\\path\n");
    let c = ws("fn main() {\n    print(\"\\d+\")\n}\n");
    assert_eq!(c, vec!["W0010".to_string()], "{c:?}");
    // The escapes models know from C, Rust and JSON.
    let ran = common::interp(r#"fn main() {
    print("\x41\u{42}\/\b\f\v\a".len())
    print('\x41')
    print("\x41")
}
"#)
    .unwrap();
    assert_eq!(ran, "7\nA\nA\n");
    // What stays an error: a byte above 127 as `\x`, an escape that is no scalar value.
    let c = ws(r#"fn main() {
    print("\x80")
}
"#);
    assert_eq!(c, vec!["E0003".to_string()], "{c:?}");
    let c = ws(r#"fn main() {
    print("\u{110000}")
}
"#);
    assert_eq!(c, vec!["E0003".to_string()], "{c:?}");
    // e03: a camelCase local and parameter are warnings with a guessed rename; types and functions keep their errors.
    let c = ws(r#"fn count(inList: List[Int]) -> Int {
    let byLen = inList.len()
    byLen
}

fn main() {
    print(count([1, 2]))
}
"#);
    assert_eq!(c, vec!["W0009".to_string(), "W0009".to_string()], "{c:?}");
    let c = ws("struct Bad_type {\n    n: Int,\n}\n\nfn get(v: Bad_type) -> Int {\n    v.n\n}\n\nfn main() {\n    print(get(Bad_type { n: 1 }))\n}\n");
    assert_eq!(c, vec!["E0210".to_string()], "{c:?}");
    let c = ws("fn badName() -> Int {\n    1\n}\n\nfn main() {\n    print(badName())\n}\n");
    assert_eq!(c, vec!["E0210".to_string()], "{c:?}");
    // e05: `Order` for an order; the names the language is made of stay reserved.
    let ran = common::interp("@derive(Show)\nstruct Order {\n    id: Int,\n}\n\nfn main() {\n    let o = Order { id: 1 }\n    print(o)\n    print([2, 1].sort_by(|a, b| a.cmp(b)))\n}\n").unwrap();
    assert_eq!(ran, "Order { id: 1 }\n[1, 2]\n");
    let c = ws("struct Int {\n    n: Int,\n}\n\nfn main() {\n}\n");
    assert_eq!(c, vec!["E0201".to_string()], "{c:?}");
    // d04#3: a `let` that a closure given to `for_each` changes is a `var`; a closure the callee keeps may not change it.
    let c = ws("fn main() {\n    let rem = 0\n    [1, 2].for_each(|x| rem += x)\n    print(rem)\n}\n");
    assert!(c.is_empty(), "{c:?}");
    let c = ws("fn keep(f: || -> Int) -> List[|| -> Int] {\n    [f]\n}\n\nfn main() {\n    let n = 0\n    let k = keep(|| {\n        n += 1\n        n\n    })\n    print(k.len())\n}\n");
    assert_eq!(c, vec!["E0483".to_string()], "{c:?}");
}

/// 6.1o: what the guesses of the last large run are read as, what warns and what stays an error. A quote written `\"` inside
/// the braces of an interpolation is a quote (W0011); a `{` that no `}` closes on its line, or that starts a JSON member, is
/// the character (W0012); a literal takes the type that is wanted of it but a value does not; names may be bound again; a
/// missing last `}` is reported at the `{` that stays open, with the fix at the end of the file.
#[test]
fn what_6_1o_warns_about_and_what_stays_an_error() {
    let ws = |src: &str| common::codes(src);
    // a02#3, e03#2: `\"` inside the braces.
    let src = "fn main() {\n    let xs = [\"a\", \"b\"]\n    print(\"cycle: {xs.join(\\\" -> \\\")} {xs.len()}\")\n}\n";
    assert_eq!(ws(src), vec!["W0011".to_string()], "{:?}", ws(src));
    assert_eq!(common::interp(src).unwrap(), "cycle: a -> b 2\n");
    let d = common::check_json(src);
    assert_eq!(d.len(), 1, "{d:?}");
    // `{` meant as the character: `"{"`, an open brace in a text, the text of a JSON object.
    let src = "fn main() {\n    let c = '{'\n    print(c == \"{\")\n    print(\"open {\")\n    print(\"{\\\"a\\\":1}\")\n    print(\"{\\\"k\\\": [1, {2 + 3}]}\")\n}\n";
    assert_eq!(ws(src), vec!["W0012".to_string(); 4], "{:?}", ws(src));
    assert_eq!(common::interp(src).unwrap(), "true\nopen {\n{\"a\":1}\n{\"k\": [1, 5]}\n");
    // An empty `{}` is the two characters with a warning (6.1r); a count stays an error; `{{` is not an escape.
    assert_eq!(ws("fn main() {\n    print(\"a {} b\")\n}\n"), vec!["W0013".to_string()]);
    assert_eq!(ws("fn main() {\n    print(\"a{2,5}\")\n}\n"), vec!["E0006".to_string()]);
    // A literal takes the wanted type; a value does not.
    let ran = common::interp("fn main() {\n    let c = 'x'\n    let s = \"x\"\n    print(c == \"x\")\n    print(\"x\" == c)\n    print(s == 'x')\n    print(s != 'y')\n}\n").unwrap();
    assert_eq!(ran, "true\ntrue\ntrue\ntrue\n");
    let c = ws("fn f(c: Char, s: Str) -> Bool {\n    c == s\n}\n\nfn main() {\n    print(f('a', \"a\"))\n}\n");
    assert_eq!(c, vec!["E0400".to_string()], "{c:?}");
    let c = ws("fn main() {\n    let c = 'x'\n    print(c == \"xy\")\n}\n");
    assert_eq!(c, vec!["E0400".to_string()], "{c:?}");
    // A name bound again, in the block and in a nested one, is new (and a `let` the function changes is a `var`).
    let ran = common::interp("fn main() {\n    let a = 1\n    let a = a + 1\n    if a > 0 {\n        let a = \"inner\"\n        print(a)\n    }\n    let a = a * 10\n    a += 1\n    print(a)\n}\n").unwrap();
    assert_eq!(ran, "inner\n21\n");
    // e04#3, b04#1: the missing last `}` is reported where the block opened; the fix closes it at the end of the file.
    let d = common::check_json("fn main() {\n    let n = 1\n    if n > 0 {\n        print(\"positive\")\n    }\n");
    assert_eq!(common::first_fix(&d[0]), "}", "{d:?}");
    // (9.448: one record for a missing `}`; the parser's "expected `}`, found end of file" after it is dropped)
    assert_eq!(ws("fn main() {\n    let n = 1\n    if n > 0 {\n        print(\"positive\")\n    }\n"), vec!["E0005".to_string()]);
    // c04#3: a type of another language is E0202 with a guessed fix.
    let d = common::check_json("fn f(a: List[str_t]) {\n}\n\nfn main() {\n}\n");
    assert_eq!(d.len(), 1, "{d:?}");
    assert_eq!(common::first_fix(&d[0]), "Str");
    // e05#3: only a text key makes a JSON object; e05#2: a struct with no derive has no JSON form.
    let c = ws("@derive(Json)\nstruct D {\n    m: Map[Int, Ptr[Int]],\n}\n\nfn main() {\n    print(1)\n}\n");
    assert_eq!(c, vec!["E0428".to_string()], "{c:?}");
    // (6.1s: a struct whose fields all have a JSON form has it without the derive.)
    let c = ws("struct D {\n    n: Int,\n}\n\nfn main() {\n    let d: D = json.decode(\"1\").unwrap()\n    print(d.n)\n}\n");
    assert!(c.is_empty(), "{c:?}");
    let c = ws("struct D {\n    m: Map[Int, Ptr[Int]],\n}\n\nfn main() {\n    let d: D = json.decode(\"1\").unwrap()\n    print(d.m.len())\n}\n");
    assert!(c.contains(&"E0428".to_string()), "{c:?}");
}

/// 6.1p: a struct without `@derive(Json)` given to `json.encode` is E0428 with the safe fix that derives it (b05#2: a new
/// `@derive(Json)` line, or `, Json` in the derive the struct has); `asm` and the names of the traits of the prelude may name
/// the program's own items, and what stays reserved is still E0201.
#[test]
fn what_6_1p_fixes_and_what_stays_an_error() {
    let ws = |src: &str| common::codes(src);
    // 6.1s: the derive is not needed for `Json`: no diagnostic, and the text is the same as with it. The fix of 6.1p stays for the other traits.
    for src in [
        "use std.json\n\nstruct Out {\n    error: Str,\n}\n\nfn main() {\n    print(json.encode(Out { error: \"x\" }))\n}\n",
        "use std.json\n\n@derive(Eq)\nstruct Out {\n    error: Str,\n}\n\nfn main() {\n    print(json.encode(Out { error: \"x\" }))\n}\n",
        "use std.json\n\nstruct In {\n    n: Int,\n}\n\n@derive(Json)\nstruct Out {\n    inner: In,\n}\n\nfn main() {\n    print(json.encode(Out { inner: In { n: 1 } }))\n}\n",
        "use std.json\n\nenum Kind {\n    A,\n    B(Int),\n}\n\nstruct Out {\n    k: List[Kind],\n    next: Opt[Str],\n}\n\nfn main() {\n    print(json.encode(Out { k: [Kind.A, Kind.B(2)], next: none }))\n}\n",
    ] {
        assert!(common::codes(src).is_empty(), "{src}");
        assert!(common::interp(src).unwrap().contains('"'), "{src}");
    }
    // A type that has no JSON form is still E0428, and no derive is offered.
    let src = "use std.json\n\nstruct Out {\n    m: Map[Int, Ptr[Int]],\n}\n\nfn main() {\n    print(json.encode(Out { m: Map.new() }))\n}\n";
    assert_eq!(common::codes(src), vec!["E0428".to_string()]);
    // The fix on a struct that lacks another derive: `Eq`.
    let src = "struct Out {\n    error: Str,\n}\n\nfn main() {\n    let a = Out { error: \"x\" }\n    print(a == a)\n}\n";
    let d = common::check_json(src);
    assert!(!d.is_empty(), "{d:?}");
    // `asm`: a function, a struct and a local of the program; the inline-asm call is still the built-in one.
    assert_eq!(ws("fn asm(a: Int) -> Int {\n    a + 1\n}\n\nfn main() {\n    print(asm(1))\n}\n"), Vec::<String>::new());
    assert_eq!(ws("fn main() {\n    var asm = 2\n    asm += 1\n    print(asm)\n}\n"), Vec::<String>::new());
    // Names of the prelude's traits: a struct or an enum of the program may have one, a trait may not.
    assert_eq!(ws("struct Ord {\n    id: Int,\n}\n\nfn main() {\n    print(Ord { id: 1 }.id)\n}\n"), Vec::<String>::new());
    assert_eq!(ws("enum Hash {\n    A,\n}\n\nfn main() {\n    let h = Hash.A\n    match h {\n        A => print(1)\n    }\n}\n"), Vec::<String>::new());
    assert!(ws("trait Show {\n    fn say(self) -> Str\n}\n\nfn main() {\n    print(1)\n}\n").contains(&"E0201".to_string()));
    // The types of values stay reserved.
    assert_eq!(ws("struct Str {\n    id: Int,\n}\n\nfn main() {\n    print(1)\n}\n"), vec!["E0201".to_string()]);
}

/// 6.1q: a line feed written inside the quotes (c04#2 wrote `"` and `"` on two lines where `"\n"` was meant) is one E0002
/// with the guessed fix `\n` and a note, not the run of E0005 and E0002 that followed; a text that is only not closed keeps
/// the fix that inserts the quote.
#[test]
fn a_line_feed_inside_a_text_is_one_error_with_its_fix() {
    let src = "fn main() {\n    let s = \"one\n\"\n    print(s.len())\n}\n";
    let d = common::check_json(src);
    assert_eq!(d.len(), 1, "{d:?}");
    assert_eq!(common::first_fix(&d[0]), "\\n");
    assert_eq!(common::codes(src), vec!["E0002".to_string()]);
    let fixed = "fn main() {\n    let s = \"one\\n\"\n    print(s.len())\n}\n";
    assert_eq!(common::interp(fixed).unwrap().trim_end(), "4");
    // The next line does not start a quote: the text was not closed, the fix is the quote.
    let src = "fn main() {\n    let s = \"one\n    print(s.len())\n}\n";
    let d = common::check_json(src);
    assert_eq!(common::first_fix(&d[0]), "\"");
    assert!(common::codes(src).contains(&"E0002".to_string()));
}

/// What stays an error with operators of mixed types (5.11a2): the right operand an impl does not take, an integer
/// literal where the impl takes a `Float` (the fix is `.0`), a result that is not the type of the place of `+=`, a type
/// that has no `Neg`, and the bound `[T: Mul]` that only the form of a type with itself satisfies.
#[test]
fn what_stays_an_error_with_mixed_operators() {
    let head = "use std.vec\nstruct Money { cents: Int }\nimpl Mul[Int] for Money {\n    fn mul(self, n: Int) -> Money {\n        Money { cents: self.cents * n }\n    }\n}\nimpl Mul[Money, Int] for Money {\n    fn mul(self, m: Money) -> Int {\n        self.cents * m.cents\n    }\n}\n";
    let case = |body: &str| common::codes(&format!("{head}fn main() {{\n    let v = vec.Vec3.new(1.0, 2.0, 3.0)\n    let m = Money {{ cents: 3 }}\n{body}\n}}\n")).into_iter().filter(|c| c.starts_with('E')).collect::<Vec<_>>();
    // An integer literal is the `Float` the impl takes (6.1r: it was an error whose fix was `.0`); an `Int` value is not.
    let src = format!("{head}fn main() {{\n    let v = vec.Vec3.new(1.0, 2.0, 3.0)\n    let w = v * 2\n    print(w.x)\n}}\n");
    assert_eq!(common::codes(&src), Vec::<String>::new());
    assert_eq!(common::interp(&src).unwrap().trim(), "2.0");
    let d = common::check_json(&format!("{head}fn main() {{\n    let v = vec.Vec3.new(1.0, 2.0, 3.0)\n    let n: Int = 2\n    let w = v * n\n    print(w.x)\n}}\n"));
    assert_eq!(d.len(), 1, "{d:?}");
    // No impl for a text on the right, or a vector for a `Money`.
    assert_eq!(case("    let w = v * \"a\"\n    print(w.x)"), ["E0401"]);
    assert_eq!(case("    let k = m * v\n    print(k)"), ["E0401"]);
    // The result of `m * m` is an `Int`: it cannot be put back into a `Money` with `*=`.
    assert_eq!(case("    var s = m\n    s *= m\n    print(s.cents)"), ["E0401"]);
    // `Money` has no `Neg`; a matrix has no `+`.
    assert_eq!(case("    print((-m).cents)"), ["E0401"]);
    assert_eq!(case("    let a = vec.Mat4.identity()\n    let b = a + a\n    print(b.at(0, 0))"), ["E0401"]);
    // `[T: Mul]` means `T * T -> T`: a type that only takes a number does not satisfy it.
    let src = format!("{head}fn square[T: Mul](x: T) -> T {{\n    x * x\n}}\nfn main() {{\n    let m = Money {{ cents: 3 }}\n    let s = square(m)\n    print(s.cents)\n}}\n");
    assert!(common::codes(&src).contains(&"E0428".to_string()), "{:?}", common::codes(&src));
    // Two impls of the same operator for the same right operand.
    let dup = "struct A { n: Int }\nimpl Mul[Int] for A {\n    fn mul(self, n: Int) -> A {\n        A { n: self.n * n }\n    }\n}\nimpl Mul[Int] for A {\n    fn mul(self, n: Int) -> A {\n        A { n: self.n + n }\n    }\n}\nfn main() {\n    print(1)\n}\n";
    assert_eq!(common::codes(dup), ["E0424"]);
}

/// 6.1r: an integer literal is a float where a float is wanted (`let a: Float = 3`, `a * 2`, `total += 1`; Haiku runs wrote them), `"{}"` is
/// the two characters (an empty JSON object, c02#2 and #3) with W0013, and a format spec of another language (`{x:.2f}`, `{n:>5}`, `{n:03}`)
/// is E0100 with the fix that writes the layout with methods. What stays an error: an `Int` value for a `Float`.
#[test]
fn what_6_1r_warns_fixes_and_what_stays_an_error() {
    let ws = |src: &str| common::codes(src);
    // The empty braces, in a text and as a JSON object.
    let src = "fn main() {\n    print(\"a {} b {  } c\")\n    print(\"{}\")\n}\n";
    assert_eq!(ws(src), vec!["W0013".to_string(); 3], "{:?}", ws(src));
    assert_eq!(common::interp(src).unwrap(), "a {} b {  } c\n{}\n");
    let d = common::check_json(src);
    assert_eq!(common::first_fix(&d[0]), "\\", "{d:?}");
    // The specs: one error each, the fix is the methods; the lexer's remarks on the spec (`.2f` is a number with a suffix) are gone.
    for (spec, fixed, want) in [
        ("x:.2f", "x.fixed(2)", "3.14"),
        ("n:5", "n.to_str().pad_left(5)", "    7"),
        ("n:>5", "n.to_str().pad_left(5)", "    7"),
        ("s:<4", "s.to_str().pad_right(4)", "ab  "),
        ("n:03", "n.to_str().zfill(3)", "007"),
        ("x:8.3f", "x.fixed(3).pad_left(8)", "   3.142"),
        ("n:*>4", "n.to_str().pad_left_with(4,'*')", "***7"),
        ("n:?", "n.show()", "7"),
    ] {
        let prog = |inner: &str| format!("fn main() {{\n    let x = 3.14159\n    let n = 7\n    let s = \"ab\"\n    print(\"[{{{inner}}}]\")\n}}\n");
        let src = prog(spec);
        assert_eq!(ws(&src), vec!["E0100".to_string()], "{spec}: {:?}", ws(&src));
        let d = common::check_json(&src);
        assert_eq!(d.len(), 1, "{spec}: {d:?}");
        let (name, methods) = fixed.split_at(1);
        assert!(spec.starts_with(name), "{spec}");
        assert_eq!(common::first_fix(&d[0]), methods, "{spec}: {d:?}");
        let ran = common::interp(&prog(fixed)).unwrap();
        assert_eq!(ran, format!("[{want}]\n"), "{spec}");
    }
    // A spec with no fix (`*^7`) and an expression that is not a postfix one (`n + 1:.2f`): the one error, no fix.
    for inner in ["n:*^7", "n + 1:.2f"] {
        let src = format!("fn main() {{\n    let n = 7\n    print(\"{{{inner}}}\")\n}}\n");
        let d = common::check_json(&src);
        assert_eq!(d.len(), 1, "{inner}: {d:?}");
        assert!(d[0].get("fix").and_then(|f| f.as_array()).is_some_and(|f| f.is_empty()), "{inner}: {d:?}");
    }
    // An integer literal is a float where a float is wanted, in every place a float can be.
    let src = "struct P {\n    x: Float,\n}\n\nfn half(v: Float) -> Float {\n    v / 2\n}\n\nfn main() {\n    let a: Float = 3\n    var t = 0\n    t += 1.5\n    let p = P { x: 1 }\n    let l: List[Float] = [1, 2.5]\n    print(\"{a * 2} {1 + a} {t} {p.x} {l} {half(5)} {a > 2} {-4 + a}\")\n}\n";
    assert_eq!(ws(src), Vec::<String>::new());
    assert_eq!(common::interp(src).unwrap(), "6.0 4.0 1.5 1.0 [1.0, 2.5] 2.5 true -1.0\n");
    // An integer literal stays an integer where nothing wants a float.
    assert_eq!(common::interp("fn main() {\n    let n = 7\n    print(\"{n / 2} {n * 2}\")\n}\n").unwrap(), "3 14\n");
    // A value of type `Int` is not a literal: a `Float` is not made of it (`.to[Float]()` is the conversion), and the other way round.
    let c = ws("fn main() {\n    let n: Int = 3\n    let f: Float = n\n    print(f)\n}\n");
    assert_eq!(c, vec!["E0400".to_string()], "{c:?}");
    let c = ws("fn main() {\n    let x = 2.5\n    let n: Int = x\n    print(n)\n}\n");
    assert_eq!(c, vec!["E0400".to_string()], "{c:?}");
    let c = ws("fn main() {\n    let xs = [1, 2, 3]\n    let a = 2.5\n    print(xs[a])\n}\n");
    assert!(!c.is_empty(), "{c:?}");
}

/// 6.1r: a program's own function or constant named like any top-level function of `core` or `prelude` (their private helpers too:
/// `float_text`, `big_mul`) is the program's own, and the other library modules' names change nothing. One generated program defines a
/// function for every top-level function name in `compiler/std/*.sq` and a constant for every constant, calls each, and prints the sum.
#[test]
fn functions_named_like_the_helpers_of_the_library_build_and_run() {
    let dir = common::root().join("compiler/std");
    let mut names: Vec<String> = Vec::new();
    let mut consts: Vec<String> = Vec::new();
    let mut files: Vec<_> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().path()).collect();
    files.sort();
    for f in files {
        if f.extension().is_none_or(|e| e != "sq") {
            continue;
        }
        for line in std::fs::read_to_string(&f).unwrap().lines() {
            let line = line.strip_prefix("pub(pkg) ").or_else(|| line.strip_prefix("pub ")).unwrap_or(line);
            let ident = |rest: &str| rest.chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '_').collect::<String>();
            if let Some(rest) = line.strip_prefix("fn ") {
                let n = ident(rest);
                // The name the program prints with and the built-in ones, which cannot be redefined.
                let reserved = ["main", "print", "ok", "err", "some", "none", "panic", "todo", "unreachable", "asm", "embed", "size_of", "type_info"];
                if !n.is_empty() && !names.contains(&n) && !reserved.contains(&n.as_str()) {
                    names.push(n);
                }
            } else if let Some(rest) = line.strip_prefix("const ") {
                let n = ident(rest);
                if !n.is_empty() && n.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_') && !consts.contains(&n) {
                    consts.push(n);
                }
            }
        }
    }
    assert!(names.len() > 500, "{}", names.len());
    let mut src = String::new();
    let mut want: u64 = 0;
    for (i, n) in names.iter().enumerate() {
        src += &format!("fn {n}(x: Int) -> Int {{\n    x + {i}\n}}\n\n");
        want += 1 + i as u64;
    }
    for (i, n) in consts.iter().enumerate() {
        src += &format!("const {n}: Int = {i}\n\n");
        want += i as u64;
    }
    src += "fn main() {\n    var lib_total = 0\n";
    for n in &names {
        src += &format!("    lib_total += {n}(1)\n");
    }
    for n in &consts {
        src += &format!("    lib_total += {n}\n");
    }
    src += "    print(\"{lib_total}\")\n}\n";
    let found = common::findings(&src);
    assert!(found.is_empty(), "{found:?}");
    let ran = common::interp(&src).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(ran.trim(), want.to_string());
    #[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
    {
        let exe = common::build_exe("library_names", &src, &["--check-leaks"]).unwrap_or_else(|e| panic!("{e}"));
        let out = common::run_exe(&exe, &[]);
        let _ = std::fs::remove_dir_all(exe.parent().unwrap());
        assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), want.to_string(), "{}", String::from_utf8_lossy(&out.stderr));
    }
}

/// 6.1s: a variable nothing reads needs no type (the warning says to remove it), a capital letter makes the name in a `match` arm a variant (E0409 says so),
/// and `for x in xs.sort()` on a variable gives the fix `sorted`.
#[test]
fn what_6_1s_accepts_and_explains() {
    let c = common::codes("fn main() {\n    var users = Map.new()\n    print(1)\n}\n");
    assert_eq!(c, vec!["W0001".to_string()], "{c:?}");
    // Filled later in a closure: the type follows from the use.
    let c = common::codes("fn main() {\n    var users = Map.new()\n    [1, 2].for_each(|n| users.insert(n, \"x\"))\n    print(users.len())\n}\n");
    assert!(c.is_empty(), "{c:?}");
    // A capital name in a `match` arm is a variant, so one that does not exist is E0409 (a typo never becomes a catch-all arm); in `for`
    // and `let` it is a variable (external evaluation run 1), with the warning W0009.
    let (ok, msg) = common::check("fn main() {\n    match 3 {\n        L => print(L)\n        _ => print(0)\n    }\n}\n");
    assert!(!ok);
    assert!(msg.contains("E0409") && msg.contains("is not a variable") && msg.contains("(`l`)"), "{msg}");
    let c = common::codes("fn main() {\n    for L in 0..3 {\n        print(L)\n    }\n}\n");
    assert_eq!(c, vec!["W0009".to_string()], "{c:?}");
    let (ok, msg) = common::check("fn main() {\n    var xs = [3, 1, 2]\n    for x in xs.sort() {\n        print(x)\n    }\n}\n");
    assert!(!ok);
    assert!(msg.contains("E0419") && msg.contains("sorted"), "{msg}");
    // A statement on something that is no variable stays a call whose copy is dropped; a user type's own `sort_by` is not touched.
    let c = common::codes("struct Q {\n    n: Int,\n}\n\nimpl Q {\n    fn sort_by(self, k: |Int| -> Int) -> Int {\n        k(self.n)\n    }\n}\n\nfn main() {\n    let q = Q { n: 3 }\n    q.sort_by(|x| x)\n    print(q.n)\n}\n");
    assert!(c.is_empty(), "{c:?}");
    // A parameter that is not `mut` is still reported, with the name of the method the writer used.
    let (ok, msg) = common::check("fn f(xs: List[Int]) -> List[Int] {\n    xs.sort_by(|a| a)\n    xs\n}\n\nfn main() {\n    print(f([2, 1]))\n}\n");
    assert!(!ok);
    assert!(msg.contains("E0426") && msg.contains("`sort_by` changes `xs`"), "{msg}");
}

/// What stays an error with an operator on a value of a type not known yet: a list on the right makes the value a list, so a later
/// insert of a number is one E0400 (not an E0401 about `Add` on top of it), and a map whose value type nothing decides is one E0489.
#[test]
fn what_stays_an_error_with_a_late_operand() {
    let head = "fn main() {\n    var g = Map.new()\n    let w = \"a\"\n";
    let case = |body: &str| common::codes(&format!("{head}{body}\n}}\n")).into_iter().filter(|c| c.starts_with('E')).collect::<Vec<_>>();
    assert_eq!(case("    if g.contains(\"k\") { g.insert(\"k\", g.get(\"k\").unwrap() + [w]) } else { g.insert(\"k\", 5) }\n    print(g)"), ["E0400"]);
    assert_eq!(case("    if g.contains(\"k\") { g.insert(\"k\", g.get(\"k\").unwrap() + \"s\") } else { g.insert(\"k\", [w]) }\n    print(g)"), ["E0400"]);
    assert_eq!(case("    if g.contains(\"k\") {\n        var x = g.get(\"k\").unwrap()\n        x += [w]\n        g.insert(\"k\", x)\n    } else { g.insert(\"k\", 3) }\n    print(g)"), ["E0400"]);
    assert_eq!(case("    if g.contains(\"k\") { g.insert(\"k\", g.get(\"k\").unwrap() + g.get(\"j\").unwrap()) }\n    print(g)"), ["E0489"]);
    // A type of the program with no `Add` is still the E0401 with the note, whether or not the map is filled before.
    let src = "struct P { x: Int }\nfn main() {\n    var g = Map.new()\n    g.insert(\"k\", P { x: 1 })\n    g.insert(\"k\", g.get(\"k\").unwrap() + P { x: 2 })\n}\n";
    assert_eq!(common::codes(src), ["E0401"]);
}
