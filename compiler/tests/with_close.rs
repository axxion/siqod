//! A `with` block reports a writer or file it could not close (`with_close/close.sq`), and a type can end differently after an `err` (`with_close/exit_err.sq`).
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

/// Every way out of a block, with an `err` and without: `exit_err` runs before `exit` for an `err` that leaves the block and for a cancel, and
/// a type that does not write it is ended as before.
#[test]
fn exit_err_runs_only_when_the_block_fails() {
    let file = common::root().join("compiler/tests/with_close/exit_err.sq");
    let want = std::fs::read_to_string(common::root().join("compiler/tests/with_close/expected/exit_err.txt")).unwrap().replace("\r\n", "\n");
    for flags in [&["run"][..], &["run", "--no-opt"][..]] {
        let out = std::process::Command::new(common::siq()).args(flags).arg(&file).output().unwrap();
        let said = String::from_utf8_lossy(&out.stderr);
        // (a cancel skips the `exit` of `Slow`, but its `exit_err` runs: nothing to warn of)
        assert!(out.status.success() && !said.contains("W0026"), "{flags:?}: {said}");
        assert_eq!(String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n"), want, "{flags:?}");
    }
    #[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
    {
        let exe = common::build_exe("exit_err", &std::fs::read_to_string(&file).unwrap(), &["--check-leaks"]).unwrap_or_else(|e| panic!("{e}"));
        let o = common::run_limited(std::process::Command::new(&exe), 60);
        assert_eq!((o.status, o.stdout.replace("\r\n", "\n"), o.stderr), (0, want, String::new()));
        let _ = std::fs::remove_dir_all(exe.parent().unwrap());
    }
}

/// No call of `exit_err` is written anywhere, so an effect of it that `exit` does not have would not be seen: it is refused.
#[test]
fn exit_err_has_only_the_effects_of_exit() {
    for (exit, refused) in [("", true), (" !stdio", false)] {
        let text = format!("struct A {{ n: Int }}\nimpl Scope for A {{\n    fn exit(mut self){exit} {{}}\n    fn exit_err(mut self) !stdio {{\n        print(\"x\")\n    }}\n}}\nfn main() {{\n    let a = A {{ n: 1 }}\n    with a {{}}\n}}\n");
        let dir = common::scratch("exit-err-effects");
        std::fs::write(dir.join("a.sq"), text).unwrap();
        let o = common::siq_in(&dir, &["check", "a.sq"]);
        let said = format!("{}{}", o.stdout, o.stderr);
        assert_eq!((o.status == 1, said.contains("E0524")), (refused, refused), "{said}");
    }
}
