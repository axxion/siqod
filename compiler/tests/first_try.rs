//! First-try friction (6.1f): programs a model writes naturally that must compile and run, on the interpreter and
//! natively, with the output recorded next to them (`first_try/NAME.sq`, `NAME.out`).
//!
//! - `local_ok`: `ok`, `err` and `some` as the names of locals, parameters and closure parameters, with `Res`/`Opt`
//!   constructors, patterns and `?` working in the same scope
//! - `discarded_branches`: the branches of an `if`/`match` used as a statement need not agree on a type
//! - `char_to`: `c.to[Str]()` and `c.to[Int]()` on a `Char`

mod common;

fn cases() -> Vec<(&'static str, &'static str, &'static str)> {
    vec![
        ("local_ok", include_str!("first_try/local_ok.sq"), include_str!("first_try/local_ok.out")),
        ("discarded_branches", include_str!("first_try/discarded_branches.sq"), include_str!("first_try/discarded_branches.out")),
        ("char_to", include_str!("first_try/char_to.sq"), include_str!("first_try/char_to.out")),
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
