//! First-try friction (6.1f): programs a model writes naturally that must compile and run, on the interpreter and
//! natively, with the output recorded next to them (`first_try/NAME.sq`, `NAME.out`).
//!
//! - `local_ok`: `ok`, `err` and `some` as the names of locals, parameters and closure parameters, with `Res`/`Opt`
//!   constructors, patterns and `?` working in the same scope
//! - `discarded_branches`: the branches of an `if`/`match` used as a statement need not agree on a type
//! - `late_receiver`: a method called on a value whose type is only decided further down (`Map.new()` filled later)
//! - `closure_methods`: about seventy library methods called on a closure parameter whose type is only known from the call
//! - `trait_methods`: `cmp`, `hash` and `default` called on numbers, text, tuples, structs and enums that have no impl of their own
//! - `char_to`: `c.to[Str]()` and `c.to[Int]()` on a `Char`
//! - `opt_text`: the explicit ways to show the value of an `Opt` or `Res` (`unwrap`, `unwrap_or`, `map`, `show`), which E0482 and the E0425 fix lead to
//! - `auto_use`, `partial_effects`, `bare_variant`, `to_str` (6.1j): library modules with no `use`, a partial effect list on a private
//!   function, `pub fn main` and a private method that print, a bare variant where the enum is known, `x.to_str()` and
//!   `text.bytes()` for `Bytes`: each must check with no diagnostic at all
//! - `model_guesses`: `p: mut T` for `mut p: T`, `Char.from_code(n)` as a `Char`, `s[a..]` on text, fields public without a marker

mod common;

fn cases() -> Vec<(&'static str, &'static str, &'static str)> {
    vec![
        ("local_ok", include_str!("first_try/local_ok.sq"), include_str!("first_try/local_ok.out")),
        ("discarded_branches", include_str!("first_try/discarded_branches.sq"), include_str!("first_try/discarded_branches.out")),
        ("late_receiver", include_str!("first_try/late_receiver.sq"), include_str!("first_try/late_receiver.out")),
        ("closure_methods", include_str!("first_try/closure_methods.sq"), include_str!("first_try/closure_methods.out")),
        ("trait_methods", include_str!("first_try/trait_methods.sq"), include_str!("first_try/trait_methods.out")),
        ("char_to", include_str!("first_try/char_to.sq"), include_str!("first_try/char_to.out")),
        ("opt_text", include_str!("first_try/opt_text.sq"), include_str!("first_try/opt_text.out")),
        ("model_guesses", include_str!("first_try/model_guesses.sq"), include_str!("first_try/model_guesses.out")),
        ("auto_use", include_str!("first_try/auto_use.sq"), include_str!("first_try/auto_use.out")),
        ("partial_effects", include_str!("first_try/partial_effects.sq"), include_str!("first_try/partial_effects.out")),
        ("bare_variant", include_str!("first_try/bare_variant.sq"), include_str!("first_try/bare_variant.out")),
        ("to_str", include_str!("first_try/to_str.sq"), include_str!("first_try/to_str.out")),
    ]
}

/// The programs written the way a model guesses are valid as written: no error and no warning.
#[test]
fn the_guesses_check_with_zero_diagnostics() {
    for (name, src, _) in cases() {
        if ["auto_use", "partial_effects", "bare_variant", "to_str"].contains(&name) {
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

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", target_os = "macos")))]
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
#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", target_os = "macos")))]
#[test]
fn what_the_native_backend_cannot_compile_has_a_code() {
    let src = "fn main() {
    let f = |v| v[0..2]
    print(f(\"abc\"))
}
";
    let err = common::build_exe("unknown_index", src, &[]).expect_err("the index of an unknown type is not compiled");
    assert!(err.contains("error[E0481]") && err.contains("siq explain E0481"), "{err}");
}
