//! A `with` block reports a writer or file it could not close (`with_close/close.sq`).
mod common;

#[test]
fn a_failed_close_at_the_end_of_with_is_not_lost() {
    for extra in [&[][..], &["--sim", "--verify"][..]] {
        let out = std::process::Command::new(common::siq())
            .arg("test")
            .arg(common::root().join("compiler/tests/with_close/close.sq"))
            .args(extra)
            .output()
            .unwrap();
        assert!(out.status.success(), "{extra:?}: {}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    }
}
