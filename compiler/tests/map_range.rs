//! `Map.of` (9.8): `map_range/of.sq` builds maps from pairs (a repeated key, no pairs, tuple keys, 600 pairs, text keys). The ordered access of a
//! `Map` (9.9: `range`, `entries_from`, `entries_after`, `first_at_or_after`, `last_at_or_before`): `map_range/range.sq` checks every call against
//! a model made from `entries()` on maps of 0, 1, 5, 255, 256, 300 and 700 entries (below and above the size where a map gets a hash table) with
//! many bounds and page sizes, and shows `Str` and tuple keys. The lines are the same on the interpreter and natively.

mod common;

const OF: &str = "{\"a\": 1, \"b\": 3}\n0\n{(0, 5): \"b\", (1, 2): \"a\"}\n600 1 0 600\n3 1\n";

const RANGE: &str = "{\"a\": 1, \"b\": 3}\n0\nsize 0 bad 0\nsize 1 bad 0\nsize 5 bad 0\nsize 255 bad 0\nsize 256 bad 0\nsize 300 bad 0\nsize 700 bad 0\n\
[(\"k10\", 10), (\"k100\", 100), (\"k101\", 101), (\"k102\", 102), (\"k103\", 103)] [(\"k98\", 98), (\"k99\", 99)] some((\"k5\", 5)) some((\"k5\", 5)) none\n\
[((1, 1), 1), ((1, 8), 8), ((1, 15), 15), ((1, 22), 22), ((1, 29), 29)] [((6, 293), 293)]\n";

fn source(name: &str) -> String {
    std::fs::read_to_string(common::root().join("compiler/tests/map_range").join(name)).unwrap().replace("\r\n", "\n")
}

fn interp(name: &str, want: &str) {
    let src: &'static str = Box::leak(source(name).into_boxed_str());
    assert_eq!(common::interp_named("t.sq", src, &[], &[]).unwrap(), want);
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
fn native(name: &str, want: &str) {
    let path = common::build_exe("t", &source(name), &["--check-leaks"]).unwrap_or_else(|e| panic!("{e}"));
    let out = common::run_exe(&path, &[]);
    let _ = std::fs::remove_dir_all(path.parent().unwrap());
    assert_eq!(out.status.code(), Some(0), "{}", String::from_utf8_lossy(&out.stderr));
    assert_eq!(String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n"), want);
}

#[test]
fn map_of_on_the_interpreter() {
    interp("of.sq", OF);
}

#[test]
fn map_ranges_on_the_interpreter() {
    interp("range.sq", RANGE);
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn map_of_natively() {
    native("of.sq", OF);
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn map_ranges_natively() {
    native("range.sq", RANGE);
}
