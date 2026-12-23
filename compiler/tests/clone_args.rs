//! Cloning on constant, closure and dead arguments (9.93):
//! - `List.int_order` (used by `sort_by` on `Int` keys) specializes its key closure so the key loop has no `call_indirect`.
//! - Self-recursive callees called with a known closure specialize and call their own clone directly.
//! - Parameters that every caller passes the same scalar constant for are folded in place and dropped.
//! - Dead (unused) parameters are dropped from private callees while keeping `mut` parameters and caller traps intact.
//! - Small callees (<= 60 instructions) called with distinct profitable constants get at most 2 specialized clones.

mod common;

fn lf(s: &str) -> String {
    s.replace("\r\n", "\n")
}

fn sir_of(name: &str, src: &str, extra: &[&str]) -> String {
    let dir = common::program(name, &lf(src));
    let mut args = vec!["sir", name];
    args.extend_from_slice(extra);
    let out = common::siq_in(&dir, &args);
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(out.status, 0, "{name}: {}", out.stderr);
    lf(&out.stdout)
}

fn check_same(name: &str, src: &str) {
    let src = lf(src);
    let (want_out, want_trap) = common::interp_full(&src, &["--no-opt"]).unwrap_or_else(|| panic!("{name} --no-opt failed"));
    let (opt_out, opt_trap) = common::interp_full(&src, &[]).unwrap_or_else(|| panic!("{name} opt failed"));
    assert_eq!((lf(&opt_out), opt_trap.clone()), (lf(&want_out), want_trap.clone()), "{name}: interp opt vs no-opt");

    // Convergence: `--opt-again` must not change the SIR.
    let once = sir_of(name, &src, &[]);
    let twice = sir_of(name, &src, &["--opt-again"]);
    assert_eq!(once, twice, "{name}: --opt-again did not converge");

    #[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", target_os = "macos")))]
    {
        for flags in [vec!["--check-leaks", "--verify"], vec!["--no-opt", "--check-leaks"]] {
            let exe = common::build_exe(name, &src, &flags).unwrap_or_else(|e| panic!("{name} {flags:?}: {e}"));
            let out = common::run_exe(&exe, &[]);
            let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
            let trap = if out.status.code() == Some(0) { None } else { Some(common::trap_message(&stderr)) };
            assert_eq!((lf(&String::from_utf8_lossy(&out.stdout)), trap), (lf(&want_out), want_trap.clone()), "{name} {flags:?}: stderr={stderr}");
            if want_trap.is_none() {
                assert_eq!((out.status.code(), stderr.as_str()), (Some(0), ""), "{name} {flags:?}");
            }
            let _ = std::fs::remove_dir_all(exe.parent().unwrap());
        }
    }
}

fn func_bodies<'a>(dump: &'a str, prefix: &str) -> Vec<&'a str> {
    dump.split("\nfn ").filter(|f| f.starts_with(prefix)).collect()
}

#[test]
fn int_order_specializes_known_key_closure() {
    let src = r#"
struct Item {
    key: Int
    val: Int
}

fn main() {
    var xs: List[Item] = []
    var x = 12345
    for i in 0..1200 {
        x = (x * 1103515245 + 12345) % 2147483648
        xs.push(Item { key: x, val: i })
    }
    let m = 997
    let ys = xs.sort_by(|a| a.key % m)
    print("{ys[0].key} {ys[600].val} {ys[1199].key}")
}
"#;
    check_same("int_order_clone.sq", src);
    let dump = format!("\n{}", sir_of("int_order_clone.sq", src, &[]));
    let copies = func_bodies(&dump, "List.int_order[");
    assert!(copies.len() >= 2, "expected a specialized copy of List.int_order, got {}:\n{dump}", copies.len());
    assert!(copies.iter().any(|c| !c.contains("call_indirect")), "specialized List.int_order still has call_indirect:\n{}", copies.join("\n---\n"));
}

#[test]
fn recursive_callee_specializes_known_closure() {
    let src = r#"
fn walk(n: Int, acc: Int, f: |Int| -> Int) -> Int {
    if n <= 0 {
        return acc
    }
    let next = acc + f(n)
    walk(n - 1, next, f)
}

fn main() {
    let k = 3
    let a = walk(12, 0, |x| x * k + 1)
    let b = walk(10, 5, |x| x * 2)
    print("{a} {b}")
}
"#;
    check_same("rec_closure.sq", src);
    let dump = format!("\n{}", sir_of("rec_closure.sq", src, &[]));
    let copies = func_bodies(&dump, "walk ");
    assert!(copies.len() >= 3, "expected specialized copies of recursive walk, got {}:\n{dump}", copies.len());
    let direct_copies = copies.iter().filter(|c| !c.contains("call_indirect") && !c.contains("closure_is:") && !c.contains("closure ")).count();
    assert!(direct_copies >= 2, "expected 2 direct closure-free specialized copies of walk, got {direct_copies}:\n{}", copies.join("\n---\n"));
}

#[test]
fn universal_constant_parameters_are_dropped() {
    let src = r#"
fn compute(x: Int, mode: Int, extra: Bool) -> Int {
    var acc = 0
    for i in 0..x {
        if extra {
            acc += i * mode + 1
        } else {
            acc -= i * 99
        }
    }
    acc
}

fn main() {
    let base = arg(0).int_or(5)
    var s = 0
    for n in 1..base {
        s += compute(n, 4, true)
    }
    s += compute(base + 2, 4, true)
    print("{s}")
}
"#;
    check_same("const_drop.sq", src);
    let dump = format!("\n{}", sir_of("const_drop.sq", src, &[]));
    let copies = func_bodies(&dump, "compute ");
    assert_eq!(copies.len(), 1, "universal constant should specialize in place, got {}:\n{dump}", copies.len());
    let body = copies[0];
    assert!(body.contains("b0(v0: Int):"), "expected mode and extra to be dropped from compute:\n{body}");
    assert!(!body.contains("const 99"), "dead branch on constant extra was not folded:\n{body}");
}

#[test]
fn dead_parameters_are_dropped_preserving_mut_and_traps() {
    let src = r#"
fn bump(mut out: Int, unused: Int, step: Int, dead_str: Str) -> Int {
    var s = 0
    for i in 0..step {
        s += i + out
    }
    out += s
    s
}

fn main() {
    let step = arg(0).int_or(5)
    var x = 2
    let a = bump(mut x, 111, step, "ignore")
    let b = bump(mut x, 222, step + 1, "also_ignore")
    print("{a} {b} {x}")
}
"#;
    check_same("dead_param.sq", src);
    let dump = format!("\n{}", sir_of("dead_param.sq", src, &[]));
    let copies = func_bodies(&dump, "bump ");
    assert_eq!(copies.len(), 1, "{dump}");
    let body = copies[0];
    assert!(!body.contains("Str"), "dead Str parameter was not dropped from bump:\n{body}");
    // Only `out` and `step` should remain (2 params).
    assert!(body.contains("b0(v0: Int, v1: Int):"), "expected 2 remaining params in bump:\n{body}");

    // A trapping expression passed to a dead parameter must still trap with the exact same message.
    let trap_src = r#"
fn ignore_arg(x: Int, dead: Int) -> Int {
    var s = 0
    for i in 0..x {
        s += i
    }
    s
}

fn main() {
    var z = 0
    z += 0
    print("{ignore_arg(5, 10 / z)}")
}
"#;
    check_same("dead_param_trap.sq", trap_src);
}

#[test]
fn constant_cloning_respects_size_and_clone_caps() {
    let src = r#"
fn dispatch(x: Int, mode: Int) -> Int {
    var acc = 0
    for i in 0..x {
        if mode == 0 {
            acc += i * 2 + 1
        } else if mode == 1 {
            acc += i * 3 + 2
        } else {
            acc += i * 5 + 3
        }
    }
    acc
}

fn main() {
    let n = arg(0).int_or(6)
    var a = dispatch(n, 0)
    a += dispatch(n + 1, 0)
    a += dispatch(n, 1)
    a += dispatch(n, 2)
    print("{a}")
}
"#;
    check_same("const_clone_cap.sq", src);
    let dump = format!("\n{}", sir_of("const_clone_cap.sq", src, &[]));
    let copies = func_bodies(&dump, "dispatch ");
    // Original + at most 2 clones = 3 copies total.
    assert_eq!(copies.len(), 3, "expected original + 2 constant clones for dispatch, got {}:\n{dump}", copies.len());
    let one_param = copies.iter().filter(|c| c.contains("b0(v0: Int):")).count();
    assert_eq!(one_param, 2, "expected 2 specialized 1-param clones of dispatch:\n{}", copies.join("\n---\n"));

    // A callee over 60 instructions must NOT be cloned for distinct constant arguments.
    let mut big_body = String::from("    var acc = x\n    if mode == 0 {\n");
    for i in 0..25 {
        big_body += &format!("        acc = acc * 3 + {}\n", i + 1);
    }
    big_body += "    } else {\n";
    for i in 0..25 {
        big_body += &format!("        acc = acc * 5 + {}\n", i + 2);
    }
    big_body += "    }\n    acc\n";
    let big_src = format!(
        "fn big_fn(x: Int, mode: Int) -> Int {{\n{big_body}}}\nfn main() {{\n    let n = arg(0).int_or(4)\n    print(\"{{big_fn(n, 0) + big_fn(n, 1)}}\")\n}}\n"
    );
    check_same("const_clone_big.sq", &big_src);
    let big_dump = format!("\n{}", sir_of("const_clone_big.sq", &big_src, &[]));
    let big_copies = func_bodies(&big_dump, "big_fn ");
    assert_eq!(big_copies.len(), 1, "callee > 60 instructions should not be cloned on constants, got {}:\n{big_dump}", big_copies.len());
}
