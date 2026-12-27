//! SP.5 (Lane L5): self tail-call to loop (`opt_tail.sq`), dead-argument elimination,
//! trap-frame preservation (9.17), sign-proved accumulator form (9.45), `--verify --opt-again`
//! convergence, depth 10^6 constant-stack tail recursion, and the deliberate `tailmut` mutant.

mod common;

use std::process::Command;

fn lf(s: &str) -> String {
    s.replace("\r\n", "\n")
}

fn func(text: &str, name: &str) -> String {
    let head = format!("fn {name} -> ");
    text.split("\n\n")
        .find(|f| f.starts_with(&head))
        .unwrap_or_else(|| panic!("no function {name} in\n{text}"))
        .to_string()
}

// Without the dead `tag`, `fib` is memoized (9.93 drops the parameter), and no tail loop is left to look at.
const NOMEMO: &str = "--disable-pass=memoize";

const FIBCALLS: &str = r#"
fn fib(n: Int, tag: Str) -> Int {
    if n < 2 { n } else { fib(n - 1, tag) + fib(n - 2, tag) }
}
fn main() {
    print(fib(-5, "x"))
    print(fib(0, "x"))
    print(fib(1, "x"))
    print(fib(10, "x"))
    print(fib(20, "x"))
}
"#;

#[test]
fn fibcalls_dead_arg_and_acc_loop_verified() {
    let dir = common::program("t.sq", FIBCALLS);
    // Verify and convergence with --opt-again.
    let v = common::siq_in(&dir, &["sir", "t.sq", "--opt=all,tail", NOMEMO, "--verify", "--opt-again"]);
    assert_eq!(v.status, 0, "verify failed:\n{}\n{}", v.stdout, v.stderr);
    // Check SIR shape: `fib` takes only 1 param (Int), has a loop (only 1 self-call left).
    let dump = common::siq_in(&dir, &["sir", "t.sq", "--opt=all,tail", NOMEMO]);
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(dump.status, 0, "{}{}", dump.stdout, dump.stderr);
    let f = func(&lf(&dump.stdout), "fib");
    assert!(f.contains("b0(v0: Int):"), "dead Str param not eliminated:\n{f}");
    let self_calls = f.matches("call fib(").count();
    assert_eq!(self_calls, 1, "expected 1 self-call after tail-loop, got {self_calls}:\n{f}");

    // Interpreter and native outputs match --no-opt and --opt=all.
    let base = common::interp_named("t.sq", FIBCALLS, &[], &["--no-opt"]).unwrap();
    let tail_i = common::interp_named("t.sq", FIBCALLS, &[], &["--opt=all,tail"]).unwrap();
    assert_eq!(lf(&base), lf(&tail_i));

    #[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
    {
        let exe = common::build_exe("fibcalls_tail", FIBCALLS, &["--opt=all,tail"]).unwrap();
        let out = common::run_exe(&exe, &[]);
        let _ = std::fs::remove_dir_all(exe.parent().unwrap());
        assert_eq!(out.status.code(), Some(0));
        assert_eq!(lf(&String::from_utf8_lossy(&out.stdout)), lf(&base));
    }
}

const FIB_TRAP: &str = r#"
fn fib(n: Int, tag: Str) -> Int {
    if n < 2 { n } else { fib(n - 1, tag) + fib(n - 2, tag) }
}
fn main() {
    print(fib(93, "x"))
}
"#;

#[test]
fn fib_overflow_trap_keeps_message_and_frames() {
    // Compare trap stderr between --opt=all and --opt=all,tail (interpreter and native).
    // Note: fib(93) takes too long unmemoized, so test a fast-growing fib-like accumulator function:
    // f(n) = if n < 2 { n } else { f(n-1) + f(n-2) } with base 10^18 so it overflows at depth 4.
    let src = r#"
fn boom(n: Int, tag: Str) -> Int {
    if n < 2 { 4000000000000000000 } else { boom(n - 1, tag) + boom(n - 2, tag) }
}
fn main() {
    print(boom(4, "x"))
}
"#;
    let _ = FIB_TRAP;
    let dir = common::program("trap.sq", src);
    let r_off = common::siq_in(&dir, &["run", "trap.sq", "--opt=all"]);
    let r_on = common::siq_in(&dir, &["run", "trap.sq", "--opt=all,tail"]);
    let _ = std::fs::remove_dir_all(&dir);
    assert_ne!(r_off.status, 0);
    assert_eq!(r_off.status, r_on.status);
    assert_eq!(lf(&r_off.stderr), lf(&r_on.stderr), "interp trap mismatch");

    #[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
    {
        let e_off = common::build_exe("boom_off", src, &["--opt=all"]).unwrap();
        let e_on = common::build_exe("boom_on", src, &["--opt=all,tail"]).unwrap();
        let o_off = common::run_exe(&e_off, &[]);
        let o_on = common::run_exe(&e_on, &[]);
        let _ = std::fs::remove_dir_all(e_off.parent().unwrap());
        let _ = std::fs::remove_dir_all(e_on.parent().unwrap());
        assert_ne!(o_off.status.code(), Some(0));
        assert_eq!(o_off.status.code(), o_on.status.code());
        let s_off = lf(&String::from_utf8_lossy(&o_off.stderr)).replace("boom_off.sq", "boom.sq");
        let s_on = lf(&String::from_utf8_lossy(&o_on.stderr)).replace("boom_on.sq", "boom.sq");
        assert_eq!(s_off, s_on, "native trap mismatch");
    }
}

#[test]
fn trapping_direct_tail_call_preserves_stack_frames() {
    let src = r#"
fn down(n: Int, d: Int) -> Int {
    if n == 0 { 10 / d } else { down(n - 1, d) }
}
fn main() {
    print(down(5, 0))
}
"#;
    let dir = common::program("down.sq", src);
    let r_off = common::siq_in(&dir, &["run", "down.sq", "--opt=all"]);
    let r_on = common::siq_in(&dir, &["run", "down.sq", "--opt=all,tail"]);
    let _ = std::fs::remove_dir_all(&dir);
    assert_ne!(r_off.status, 0);
    assert_eq!(lf(&r_off.stderr), lf(&r_on.stderr), "trapping direct tail call must preserve stack frames");
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn trap_free_direct_tail_call_runs_one_million_deep() {
    let src = r#"
fn sum_wrap(n: Int, acc: Int) -> Int {
    if n == 0 { acc } else { sum_wrap(n.wrap_sub(1), acc.wrap_add(n)) }
}
fn main() {
    print(sum_wrap(1000000, 0))
}
"#;
    let dir = common::program("deep.sq", src);
    let v = common::siq_in(&dir, &["sir", "deep.sq", "--opt=all,tail", "--verify", "--opt-again"]);
    assert_eq!(v.status, 0, "{}{}", v.stdout, v.stderr);
    let dump = common::siq_in(&dir, &["sir", "deep.sq", "--opt=all,tail"]);
    let _ = std::fs::remove_dir_all(&dir);
    let f = func(&lf(&dump.stdout), "sum_wrap");
    assert!(!f.contains("call sum_wrap("), "trap-free direct tail call should become a loop:\n{f}");

    let exe = common::build_exe("deep_tail", src, &["--opt=all,tail"]).unwrap();
    let out = common::run_exe(&exe, &[]);
    let _ = std::fs::remove_dir_all(exe.parent().unwrap());
    assert_eq!(out.status.code(), Some(0), "stderr: {}", String::from_utf8_lossy(&out.stderr));
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "500000500000");
}

#[test]
fn tailmut_is_refused_without_env_and_caught_with_env() {
    let dir = common::program("m.sq", FIBCALLS);
    // Refused without SIQ_ALLOW_VEC_MUTANT=1 on build.
    let refused = common::siq_in(&dir, &["build", "m.sq", "-o", "m.exe", "--opt=all,tail,tailmut"]);
    assert_ne!(refused.status, 0, "tailmut must be refused without SIQ_ALLOW_VEC_MUTANT=1");

    // With SIQ_ALLOW_VEC_MUTANT=1, mutant compiles and produces wrong output (caught!).
    let base = common::interp_named("m.sq", FIBCALLS, &[], &["--no-opt"]).unwrap();
    let mut cmd = Command::new(common::siq());
    cmd.current_dir(&dir)
        .env("SIQ_ALLOW_VEC_MUTANT", "1")
        .args(["run", "m.sq", "--opt=all,tail,tailmut", NOMEMO]);
    let out = common::output_within(&mut cmd).unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    assert!(out.status.success(), "stderr: {}", String::from_utf8_lossy(&out.stderr));
    let got = lf(&String::from_utf8_lossy(&out.stdout));
    assert_ne!(got, lf(&base), "tailmut must change output so the test suite catches it");
}

#[test]
fn what_a_call_does_before_it_decides_is_done_once_and_in_its_own_frame() {
    // (name, program, status, output, lines `in f` of the trace): `--opt=all,tail` shows the same as `--opt=all`.
    let cases = [
        ("print", "fn f(n: Int) -> Int {\n    print(n)\n    if n < 1 { 1 } else { f(n - 1) + f(n - 2) }\n}\nfn main() { print(\"res={f(2)}\") }\n", 0, "2\n1\n0\n-1\n0\nres=3\n", 0),
        ("constant", "fn f(n: Int) -> Int {\n    print(n)\n    if n < 1 { 1 } else { 1 + f(n - 1) }\n}\nfn main() { print(\"res={f(2)}\") }\n", 0, "2\n1\n0\nres=3\n", 0),
        ("trap_first", "fn f(n: Int, k: Int) -> Int {\n    let _z = 100 / (n - k)\n    if n < 1 { 1 } else { 1 + f(n - 1, k) }\n}\nfn main() { print(f(5, 2)) }\n", 101, "", 4),
        ("overflow", "fn f(n: Int) -> Int {\n    if n < 1 { 1 } else { 4611686018427387904 + f(n - 1) }\n}\nfn main() { print(f(5)) }\n", 101, "", 4),
    ];
    for (name, src, status, out, frames) in cases {
        let dir = common::program("t.sq", src);
        let run = |opt: &str| common::siq_in_env(&dir, &["run", opt, "t.sq"], "SIQ_RUN_INTERPRETER", std::ffi::OsStr::new("1"));
        let (off, on) = (run("--opt=all"), run("--opt=all,tail"));
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!((off.status, lf(&off.stdout)), (status, out.to_string()), "{name}: {}", off.stderr);
        assert_eq!((off.status, lf(&off.stdout), lf(&off.stderr)), (on.status, lf(&on.stdout), lf(&on.stderr)), "{name}");
        assert_eq!(on.stderr.matches("  in f at ").count(), frames, "{name}: {}", on.stderr);
    }
}
