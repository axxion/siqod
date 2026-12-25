//! `json.decode_strict` (semantics E8): a member that no field names and a key an object has twice are `Shape` errors, at any
//! depth; `json.decode` reads the same texts as before.
mod common;

use std::process::Command;

#[test]
fn strict_refuses_unknown_and_repeated_keys_and_decode_is_as_before() {
    let file = common::root().join("compiler/tests/json_strict/run.sq");
    let want = std::fs::read_to_string(common::root().join("compiler/tests/json_strict/run.out")).unwrap().replace("\r\n", "\n");
    let run = |extra: &[&str]| {
        let mut cmd = Command::new(common::siq());
        cmd.arg("run").arg(&file).args(extra);
        common::out_of(common::output_within(&mut cmd).unwrap())
    };
    for extra in [&[][..], &["--no-opt"][..]] {
        let out = run(extra);
        assert_eq!(out.status, 0, "{}{}", out.stdout, out.stderr);
        assert_eq!(out.stdout, want, "{extra:?}");
    }
    let dir = common::scratch("json_strict");
    let exe = dir.join(if cfg!(windows) { "p.exe" } else { "p" });
    let built = common::out_of(common::output_within(Command::new(common::siq()).arg("build").arg(&file).arg("-o").arg(&exe)).unwrap());
    assert_eq!(built.status, 0, "{}{}", built.stdout, built.stderr);
    let out = common::out_of(common::output_within(&mut Command::new(&exe)).unwrap());
    assert_eq!(out.stdout, want, "{}", out.stderr);
}
