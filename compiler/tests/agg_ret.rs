//! 9.739: a function that returns a plain aggregate (a tuple, a struct or a variant of numbers, `Bool`s and `Char`s, at most four words, the tag of a variant
//! one of them) gives it back in registers on the internal calling convention, on every native target. The answers are the interpreter's (the optimizer on and
//! off, with `--check-leaks` and `--verify-regs`, with `SIQ_NO_REGRET=1`, which keeps the object), the image is smaller and a call allocates nothing, and the
//! two wrong builds (`SIQ_AGG_MUTANT=swap_int`, `swap_float`: the first two integer or float parts in each other's register) give other answers.

mod common;

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
fn run_with(flags: &[&str], env: &[(&str, &std::ffi::OsStr)]) -> Result<String, String> {
    let src = include_str!("lib/agg_ret.sq");
    let dir = common::program("agg-ret.sq", src);
    let exe = dir.join("agg-ret.exe");
    let exe_s = exe.to_string_lossy().to_string();
    let mut args = vec!["build", "agg-ret.sq", "-o", exe_s.as_str()];
    args.extend_from_slice(flags);
    let mut cmd = std::process::Command::new(common::siq());
    cmd.current_dir(&dir).args(&args);
    for (k, v) in env {
        cmd.env(k, v);
    }
    let o = common::out_of(common::output_within(&mut cmd).unwrap());
    if o.status != 0 {
        return Err(format!("{}{}", o.stdout, o.stderr));
    }
    let out = common::run_exe(&exe, &[]);
    let _ = std::fs::remove_dir_all(&dir);
    Ok(String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n"))
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn every_shape_gives_the_interpreters_answers() {
    let want = common::interp(include_str!("lib/agg_ret.sq")).unwrap_or_else(|e| panic!("the interpreter trapped: {e}"));
    for (tag, flags, env) in [
        ("default", vec![], vec![]),
        ("no-opt", vec!["--no-opt"], vec![]),
        ("checked", vec!["--check-leaks", "--verify-regs"], vec![]),
        ("no-opt checked", vec!["--no-opt", "--check-leaks", "--verify-regs"], vec![]),
        ("no regret", vec!["--no-opt"], vec![("SIQ_NO_REGRET", std::ffi::OsStr::new("1"))]),
    ] {
        let got = run_with(&flags, &env).unwrap_or_else(|e| panic!("{tag}: {e}"));
        assert_eq!(got, want, "{tag}");
    }
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn a_swapped_return_register_is_caught() {
    let want = common::interp(include_str!("lib/agg_ret.sq")).unwrap();
    for m in ["swap_int", "swap_float"] {
        let got = run_with(&["--no-opt"], &[("SIQ_AGG_MUTANT", std::ffi::OsStr::new(m))]).unwrap_or_else(|e| panic!("{m}: {e}"));
        assert_ne!(got, want, "the wrong build `{m}` gives the right answers: the golden does not look at that register");
    }
}
