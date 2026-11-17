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
    ]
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
