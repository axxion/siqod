//! Language gaps found by the UI spike (5.6b3): each program runs in the interpreter and natively with the same output.
#![cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", target_os = "macos")))]

mod common;

/// The program under the interpreter and as a native executable: the same output, no leaks; the output.
fn same(name: &str, src: &'static str) -> String {
    let interp = common::interp(src).unwrap_or_else(|e| panic!("{name}: the interpreter trapped: {e}"));
    let path = common::build_exe(name, src, &["--check-leaks"]).unwrap_or_else(|e| panic!("{name}: {e}"));
    let out = common::run_exe(&path, &[]);
    let _ = std::fs::remove_dir_all(path.parent().unwrap());
    let (code, stdout, stderr) = (out.status.code().unwrap_or(-1), String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n"), String::from_utf8_lossy(&out.stderr).into_owned());
    assert_eq!((code, stderr.as_str()), (0, ""), "{name}: native run failed");
    assert_eq!(stdout, interp, "{name}: native differs from the interpreter");
    interp
}

/// 5.6b3d: an enum variant with a payload, `some`, `ok` and `err` are functions wherever a function value may stand.
#[test]
fn variant_constructors_are_function_values() {
    let out = same("variant-values", include_str!("standalone/variant_values.sq"));
    assert_eq!(out, include_str!("standalone/variant_values.out").replace("\r\n", "\n"));
}

#[test]
fn variant_with_named_fields_is_not_a_value() {
    let src = "enum Shape { Circle(Float), Rect { w: Float, h: Float } }\nfn main() {\n    let f = Shape.Rect\n    print(\"{f}\")\n}\n";
    assert!(common::codes(src).contains(&"E0418".to_string()));
}

/// 5.6b3e: a closure held in a field is called as `(a.view)(m)` and as `a.view(m)`, in generic structs and nested fields too.
#[test]
fn a_function_field_can_be_called_in_place() {
    let out = same("field-calls", include_str!("standalone/field_calls.sq"));
    assert_eq!(out, include_str!("standalone/field_calls.out").replace("\r\n", "\n"));
}

/// 5.6b3f: `print` performs the whole `!io` group, so a public function that declares only part of it (`!fs !env`) is
/// told to declare `!io`, once, and not each missing member (`!net !proc !rand !time`).
#[test]
fn print_needs_io_once() {
    let src = "use std.fs
use std.env
pub fn start() !fs !env {
    print(\"x\")
}
pub fn ok_one() !io {
    print(\"x\")
}
";
    let found: Vec<_> = common::findings(src).into_iter().filter(|f| f.0 == "E0440").collect();
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].1.contains("`!io`"), "{found:?}");
}
