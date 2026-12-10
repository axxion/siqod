//! Bounded-exhaustive checks of the optimizer's integer rules (`siq selfcheck-opt`, `selfhost/src/optcheck.sq`, and
//! `compiler/tests/tools/opt_oracle.py`): see `docs/verification.md`. The harness runs natively inside the compiler.

mod common;

use std::process::Command;
use std::time::Instant;

/// The lines of `siq selfcheck-opt part K` for each of the ten parts, run as ten processes at the same time. A part that ends with a trap
/// (a rule under test that overflows or shifts out of range inside the check) gives a `FAIL part K ended ...` line with the first line
/// of what it printed on standard error, so that a crash is a failure like any other.
fn selfcheck_parts() -> Vec<String> {
    let handles: Vec<_> = (0..10)
        .map(|k| {
            std::thread::spawn(move || {
                let mut cmd = Command::new(common::siq());
                cmd.args(["selfcheck-opt", "part", &k.to_string()]);
                let out = common::output_within(&mut cmd).unwrap();
                let mut lines: Vec<String> = common::text(&out.stdout).lines().map(String::from).collect();
                if !out.status.success() {
                    let err = String::from_utf8_lossy(&out.stderr);
                    let what = if k < 8 { "an integer type" } else if k == 8 { "the floats" } else { "the intervals" };
                    lines.insert(0, format!("FAIL part {k} ({what}) ended with {}: {}", out.status, err.lines().next().unwrap_or("")));
                }
                lines
            })
        })
        .collect();
    handles.into_iter().flat_map(|h| h.join().unwrap()).collect()
}

fn python() -> Option<&'static str> {
    ["python", "python3"].into_iter().find(|p| Command::new(p).arg("-c").arg("pass").output().is_ok_and(|o| o.status.success()))
}

/// Every integer `SBin` and `SUn` rule of `simplify` against a separate model of the language: constants (all pairs of the
/// 8-bit types, boundary and drawn pairs of the others), identities with an unknown operand, which operations `is_pure` lets
/// the optimizer drop, the absence of float rules, and `range_add` / `range_mul` against exact arithmetic.
#[test]
fn the_rules_of_the_optimizer_agree_with_the_model() {
    let start = Instant::now();
    let lines = selfcheck_parts();
    let fails: Vec<&String> = lines.iter().filter(|l| l.starts_with("FAIL")).collect();
    assert!(fails.is_empty(), "{} failures, the first ones:\n{}", fails.len(), fails.iter().take(40).map(|s| s.as_str()).collect::<Vec<_>>().join("\n"));
    // Both interval functions are exact today (nothing wider than the exact interval, `none` only where none fits). A change that loosens
    // one is sound and so no `FAIL`, but it makes loops slower: it shows in this line, which is then updated on purpose.
    let ranges = lines.iter().find(|l| l.contains("interval pairs")).expect("no interval line");
    assert!(ranges.ends_with("range_add: 0 wider than exact, 0 none though it fits; range_mul: 0 wider than exact, 0 none though it fits"), "{ranges}");
    // Ten parts (the eight integer types, the floats, the intervals), each ending with the number of its cases.
    let counts: Vec<u64> = lines.iter().filter_map(|l| l.strip_prefix("info: ").and_then(|r| r.strip_suffix(" cases")).and_then(|n| n.parse().ok())).collect();
    assert_eq!(counts.len(), 10, "{lines:?}");
    let cases: u64 = counts.iter().sum();
    assert!(cases > 4_000_000, "only {cases} cases were tried");
    assert!(start.elapsed().as_secs() < 60, "took {:?}", start.elapsed());
}

fn oracle(args: &[&str]) {
    let Some(python) = python() else {
        eprintln!("skipped: no Python");
        return;
    };
    let script = common::root().join("compiler/tests/tools/opt_oracle.py");
    let mut cmd = Command::new(python);
    cmd.arg("-I").arg(&script).arg("--siq").arg(common::siq()).args(args);
    let out = common::output_within(&mut cmd).unwrap();
    let text = common::text(&out.stdout);
    assert!(out.status.success(), "opt_oracle.py {args:?}:\n{text}\n{}", String::from_utf8_lossy(&out.stderr));
}

/// The reference model inside the compiler against the same model in Python with arbitrary-precision integers (digests over
/// all 8-bit pairs and the boundary and drawn pairs of the other types), and the multiplier and shift of `codegen.magic` for
/// division by constants (a reduced run: all divisors up to 4,096, extremes, drawn dividends).
#[test]
fn the_model_and_the_division_constants_agree_with_python() {
    oracle(&["--quick"]);
}

/// The full run of the division constants: every divisor to 65,536 and the largest ones, and a million drawn dividends for each
/// of the classes of divisors. Takes a few minutes in Python: `cargo test --release --test opt_exh -- --ignored`.
#[test]
#[ignore = "slow"]
fn the_division_constants_agree_with_python_in_full() {
    oracle(&["magic"]);
}

// ------------------------------------------------------------------------------------------------ floats

/// The values the float operations are tried at: both zeros, the infinities, a `NaN`, a subnormal, the edge of the normal numbers, 2^53
/// and its neighbours, halves.
const FLOAT_VALUES: [&str; 17] = [
    "0.0",
    "(-0.0)",
    "1.0",
    "(-1.0)",
    "0.5",
    "2.5",
    "(-2.5)",
    "math.inf()",
    "(-math.inf())",
    "math.nan()",
    "5e-324",
    "2.2250738585072014e-308",
    "1e308",
    "9007199254740992.0",
    "9007199254740993.0",
    "4503599627370495.5",
    "0.1",
];

/// A program that prints the bits (or the truth value) of the float functions of `std.math` and the float operators at those values.
/// The operands are picked inside each function (`val(i)`), and each function returns an `Int` and calls itself in a branch that never
/// runs, so it is not inlined: `main` calls it with constants, which is what the optimizer evaluates when the program is compiled (a call
/// whose result is a `Float` is not evaluated).
fn float_program() -> String {
    let unary = ["sin", "cos", "tan", "asin", "acos", "atan", "exp", "log", "cbrt", "sqrt", "floor", "ceil", "round", "trunc", "fract", "abs_float"];
    let binary = ["atan2", "powf"];
    let ops = [("add", "+"), ("sub", "-"), ("mul", "*"), ("div", "/"), ("rem", "%")];
    let cmps = [("lt", "<"), ("le", "<="), ("gt", ">"), ("ge", ">="), ("eq", "=="), ("ne", "!=")];
    let mut s = String::from("use std.io\nuse std.math\n\nfn val(k: Int) -> Float {\n");
    for (i, v) in FLOAT_VALUES.iter().enumerate() {
        s += &format!("    if k == {i} {{\n        return {v}\n    }}\n");
    }
    s += "    0.0\n}\n\n";
    let function = |name: &str, args: usize, body: &str| {
        let params = if args == 1 { "i: Int" } else { "i: Int, j: Int" };
        let next = if args == 1 { "i + 1" } else { "i + 1, j" };
        format!("fn {name}({params}) -> Int {{\n    if i < 0 {{\n        return {name}({next})\n    }}\n{body}}}\n\n")
    };
    for f in unary {
        s += &function(&format!("u_{f}"), 1, &format!("    math.{f}(val(i)).bits()\n"));
    }
    for f in binary {
        s += &function(&format!("b_{f}"), 2, &format!("    math.{f}(val(i), val(j)).bits()\n"));
    }
    for (n, o) in ops {
        s += &function(&format!("o_{n}"), 2, &format!("    (val(i) {o} val(j)).bits()\n"));
    }
    for (n, o) in cmps {
        s += &function(&format!("c_{n}"), 2, &format!("    if val(i) {o} val(j) {{\n        1\n    }} else {{\n        0\n    }}\n"));
    }
    s += "pub fn main() !io {\n";
    let n = FLOAT_VALUES.len();
    for f in unary {
        for i in 0..n {
            s += &format!("    io.print(\"u_{f} {i} {{u_{f}({i})}}\")\n");
        }
    }
    for f in binary {
        for i in 0..n {
            for j in 0..n {
                s += &format!("    io.print(\"b_{f} {i} {j} {{b_{f}({i}, {j})}}\")\n");
            }
        }
    }
    for (p, list) in [("o", &ops[..]), ("c", &cmps[..])] {
        for (name, _) in list.iter() {
            for i in 0..n {
                for j in 0..n {
                    s += &format!("    io.print(\"{p}_{name} {i} {j} {{{p}_{name}({i}, {j})}}\")\n");
                }
            }
        }
    }
    s += "}\n";
    s
}

/// What the interpreter prints for the program with no pass and with all of them, and what native code prints with and without the
/// optimizer: the same bits everywhere (a `NaN` reads out of `bits()` as the one canonical pattern). With the passes, `main` has no call
/// left: every function was evaluated by the interpreter when the program was compiled (`fold_pure_calls`), so the values the executable
/// prints with the optimizer were computed at compile time and those it prints without it at run time.
#[test]
fn float_operations_at_special_values_are_the_same_at_compile_time_and_at_run_time() {
    let src = float_program();
    let dir = common::scratch("opt-float");
    std::fs::write(dir.join("f.sq"), &src).unwrap();
    let run = |flag: &str| {
        let o = common::siq_in(&dir, &["run", "f.sq", flag]);
        assert_eq!(o.status, 0, "siq run {flag}: {}{}", o.stdout.chars().take(300).collect::<String>(), o.stderr);
        o.stdout.replace("\r\n", "\n")
    };
    let sir = common::siq_in(&dir, &["sir", "f.sq"]);
    assert_eq!(sir.status, 0, "{}", sir.stderr);
    let text = sir.stdout.replace("\r\n", "\n");
    let main = text.split("\nfn ").chain(text.strip_prefix("fn ")).find(|f| f.starts_with("main ")).expect("no main");
    let calls = main.lines().filter(|l| l.contains(" call ")).count();
    assert_eq!(calls, 0, "{calls} calls of main were not evaluated when the program was compiled");
    let plain = run("--no-opt");
    let folded = run("--opt=all");
    assert!(plain.lines().count() > 3500, "{} lines", plain.lines().count());
    let diff = |a: &str, b: &str| a.lines().zip(b.lines()).filter(|(x, y)| x != y).take(10).map(|(x, y)| format!("{x}  |  {y}")).collect::<Vec<_>>();
    assert_eq!(diff(&plain, &folded), Vec::<String>::new(), "the interpreter with and without the optimizer");
    assert_eq!(plain, folded);
    #[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", target_os = "macos")))]
    {
        let target = if cfg!(windows) { "windows" } else if cfg!(target_os = "macos") { "macos" } else { "linux" };
        for (flag, name) in [("--no-opt", "plain"), ("--opt=all", "opt")] {
            let exe = dir.join(if cfg!(windows) { format!("{name}.exe") } else { name.to_string() });
            let b = common::siq_in(&dir, &["build", "f.sq", "-o", exe.to_str().unwrap(), "--target", target, flag]);
            assert_eq!(b.status, 0, "{}", b.stderr);
            let out = common::run_exe(&exe, &[]);
            let native = common::text(&out.stdout).replace("\r\n", "\n");
            assert_eq!(diff(&plain, &native), Vec::<String>::new(), "native {flag} against the interpreter");
            assert_eq!(plain, native);
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}
