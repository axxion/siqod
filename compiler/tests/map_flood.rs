//! Keys that collide cannot make a `Map` or `Set` slow (9.287): `map_flood/flood.sq` fills a map and a set with 32,768 text keys
//! whose hashes are equal and with as many ordinary keys, and compares the two times in the same process (the bound is a ratio,
//! with a floor, so a slow or shared machine does not matter: before the fix the colliding keys took hundreds of times longer and
//! the program prints `false`). It also checks, against a model, inserts, removals, updates and lookups on 2,048 colliding keys
//! (the table has become a tree) and on 3,000 keys of a struct with an `Eq` of its own, whose hash is 0. The lines are the same on
//! the interpreter and natively.

mod common;

const WANT: &str = "model 2048 bad 0 len 1363 1363\ncustom 2000 2000 gone 2000 hit 2000 sorted true\nflood within bound: true\n";

fn source() -> String {
    std::fs::read_to_string(common::root().join("compiler/tests/map_flood/flood.sq")).unwrap().replace("\r\n", "\n")
}

#[test]
fn colliding_keys_on_the_interpreter() {
    let src: &'static str = Box::leak(source().into_boxed_str());
    assert_eq!(common::interp_named("t.sq", src, &[], &[]).unwrap(), WANT);
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn colliding_keys_natively() {
    let path = common::build_exe("t", &source(), &["--check-leaks"]).unwrap_or_else(|e| panic!("{e}"));
    let out = common::run_exe(&path, &[]);
    let _ = std::fs::remove_dir_all(path.parent().unwrap());
    assert_eq!(out.status.code(), Some(0), "{}", String::from_utf8_lossy(&out.stderr));
    assert_eq!(String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n"), WANT);
}
