//! V.1b differential: `lib/simd_v1b_diff.sq` (random operands under register pressure, literal operands, `U8x16.store`, and every
//! trap of the new operations) prints the same bytes and stops with the same message on the interpreter and in native code,
//! optimised and `--no-opt`.

mod common;

#[cfg(any(
    all(target_arch = "x86_64", any(windows, target_os = "linux")),
    all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))
))]
#[test]
fn interpreter_and_native_agree() {
    let src = std::fs::read_to_string(common::root().join("compiler/tests/lib/simd_v1b_diff.sq"))
        .unwrap()
        .replace("\r\n", "\n");
    let want = common::interp(&src).unwrap_or_else(|e| panic!("interpreter trapped: {e}"));
    let cases: usize = want.lines().find_map(|l| l.strip_prefix("cases ")).expect("the number of cases").trim().parse().unwrap();
    let builds: Vec<_> = [("opt", &[][..]), ("noopt", &["--no-opt"][..])]
        .into_iter()
        .map(|(tag, flags)| {
            let exe = common::build_exe(&format!("simd-v1b-diff-{tag}"), &src, flags).unwrap_or_else(|e| panic!("{e}"));
            (tag, exe)
        })
        .collect();
    for (tag, exe) in &builds {
        let o = common::run_exe(exe, &[]);
        assert_eq!(o.status.code(), Some(0), "{tag}: {}", String::from_utf8_lossy(&o.stderr));
        assert_eq!(String::from_utf8_lossy(&o.stdout).replace("\r\n", "\n"), want, "{tag}");
    }
    for k in 0..cases {
        let arg = k.to_string();
        let interp = common::interp_named("t.sq", &src, &[&arg], &[]);
        let message = interp.expect_err("every case traps on the interpreter");
        for (tag, exe) in &builds {
            let o = common::run_exe(exe, &[&arg]);
            assert_eq!(o.status.code(), Some(101), "{tag} case {k} ({message}): {}", String::from_utf8_lossy(&o.stdout));
            assert_eq!(common::trap_message(&String::from_utf8_lossy(&o.stderr)), message, "{tag} case {k}");
        }
    }
    for (_, exe) in builds {
        let _ = std::fs::remove_dir_all(exe.parent().unwrap());
    }
}
