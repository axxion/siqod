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

/// What a bare `with` closed (a copy) is not used through the name: a program that is built, for the system calls.
#[test]
fn what_a_bare_with_closed_is_not_used_through_the_name() {
    let dir = common::scratch("scope_closed");
    let exe = dir.join(if cfg!(windows) { "c.exe" } else { "c" });
    let out = std::process::Command::new(common::siq())
        .arg("build")
        .arg(common::root().join("compiler/tests/scope_std/closed.sq"))
        .arg("-o")
        .arg(&exe)
        .output()
        .unwrap();
    assert!(out.status.success(), "{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    let out = common::output_within(&mut std::process::Command::new(&exe)).unwrap();
    assert!(out.status.success(), "{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
}
