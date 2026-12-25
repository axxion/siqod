//! `with` over the closable types of the library (`scope_std/scope.sq`): each has a `Scope`, and leaving the block closes it for every copy.
mod common;

#[test]
fn leaving_the_block_closes_what_the_library_opens() {
    for extra in [&[][..], &["--sim", "--verify"][..]] {
        let out = std::process::Command::new(common::siq())
            .arg("test")
            .arg(common::root().join("compiler/tests/scope_std/scope.sq"))
            .args(extra)
            .output()
            .unwrap();
        assert!(out.status.success(), "{extra:?}: {}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    }
}
