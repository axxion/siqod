//! `Map.of` (9.8): `map_range/of.sq` builds maps from pairs (a repeated key, no pairs, tuple keys, 600 pairs, text keys); the lines are the same
//! on the interpreter and natively.

mod common;

const WANT: &str = "{\"a\": 1, \"b\": 3}
0
{(0, 5): \"b\", (1, 2): \"a\"}
600 1 0 600
3 1
";

fn source() -> String {
    std::fs::read_to_string(common::root().join("compiler/tests/map_range/of.sq")).unwrap().replace("\r\n", "\n")
}

#[test]
fn map_of_on_the_interpreter() {
    let src: &'static str = Box::leak(source().into_boxed_str());
    assert_eq!(common::interp_named("t.sq", src, &[], &[]).unwrap(), WANT);
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", target_os = "macos")))]
#[test]
fn map_of_natively() {
    let path = common::build_exe("t", &source(), &["--check-leaks"]).unwrap_or_else(|e| panic!("{e}"));
    let out = common::run_exe(&path, &[]);
    let _ = std::fs::remove_dir_all(path.parent().unwrap());
    assert_eq!(out.status.code(), Some(0), "{}", String::from_utf8_lossy(&out.stderr));
    assert_eq!(String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n"), WANT);
}
