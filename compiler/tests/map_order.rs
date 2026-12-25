//! Keys that collide in a `Map` or `Set` whose `Ord` tells fewer values apart than `Eq` does: `map_order/order.sq` checks
//! inserts, overwrites, removals and lookups against a model, on the interpreter and natively.

mod common;

const WANT: &str = "coarse: bad 0, lengths agree true\nfloat: bad 0, lengths agree true\nown eq: bad 0, lengths agree true\nlevel: 2 1, nan 400 400\n";

fn source() -> String {
    std::fs::read_to_string(common::root().join("compiler/tests/map_order/order.sq")).unwrap().replace("\r\n", "\n")
}

#[test]
fn order_and_equality_on_the_interpreter() {
    let src: &'static str = Box::leak(source().into_boxed_str());
    assert_eq!(common::interp_named("t.sq", src, &[], &[]).unwrap(), WANT);
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn order_and_equality_natively() {
    let path = common::build_exe("t", &source(), &["--check-leaks"]).unwrap_or_else(|e| panic!("{e}"));
    let out = common::run_exe(&path, &[]);
    let _ = std::fs::remove_dir_all(path.parent().unwrap());
    assert_eq!(out.status.code(), Some(0), "{}", String::from_utf8_lossy(&out.stderr));
    assert_eq!(String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n"), WANT);
}
