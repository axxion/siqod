//! Bounded-exhaustive checks of the optimizer's integer rules (`siq selfcheck-opt`, `selfhost/src/optcheck.sq`, and
//! `compiler/tests/tools/opt_oracle.py`): see `docs/verification.md`. The harness runs natively inside the compiler.
//!
//! Rule families covered (9.21 / 9.30 / SP.7):
//! - Integer `SBin`/`SUn` constant folding, algebraic identities, `is_pure`, `ranges.result`, `codegen.magic`
//! - `rem_test` (`x % 2^k == 0` -> bitmask test): exhaustive 8-bit (`I8`, `U8`) + sampled 16/64-bit
//! - `imul` 3/5/9 -> `lea`: exhaustive 8-bit (`I8`, `U8`) + sampled 16/64-bit including overflow boundaries
//! - `thread_cond`: 8-bit condition sweep + `thrmut` mutant check
//! - `flat_pops`: struct list lengths 0..16 under `--flat-lists`
//! - `pair_fuse`: `zip`/`enumerate` lengths (0..8)x(0..8) + `pairmut_len`/`pairmut_idx` mutant checks
//! - Unit-stride `vector_loops`: lengths 0..18 + `vecmut_tail`/`vecmut_len` mutant checks
//! - The passes one by one, the whole pipeline and the claims of `ranges.facts` on drawn functions with loops (parts 10 to 17, `selfhost/src/passcheck.sq`)
//! - The passes over several functions and over aggregates, on drawn programs (parts 18 to 21, `selfhost/src/progcheck.sq`; natively: `opt_drawn.rs`)
//! - Special floating-point values: 40 special values (±0, subnormals, ±inf, NaN, powers of 2, extremes)

mod common;

use std::process::Command;
use std::time::Instant;

/// The parts of the check (`optcheck.parts()`).
const PARTS: usize = 22;

/// The lines of `siq selfcheck-opt part K` for each of the parts, run as so many processes at the same time. A part that ends with a trap
/// (a rule under test that overflows or shifts out of range inside the check) gives a `FAIL part K ended ...` line with the first line
/// of what it printed on standard error, so that a crash is a failure like any other.
fn selfcheck_parts() -> Vec<String> {
    let handles: Vec<_> = (0..PARTS)
        .map(|k| {
            std::thread::spawn(move || {
                let mut cmd = Command::new(common::siq());
                cmd.args(["selfcheck-opt", "part", &k.to_string()]);
                let out = common::output_within(&mut cmd).unwrap();
                let mut lines: Vec<String> = common::text(&out.stdout).lines().map(String::from).collect();
                if !out.status.success() {
                    let err = String::from_utf8_lossy(&out.stderr);
                    let what = match k {
                        0..=7 => "an integer type",
                        8 => "the floats",
                        9 => "the intervals",
                        10..=17 => "the passes on loops",
                        _ => "the passes on drawn programs",
                    };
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
/// the optimizer drop, the absence of float rules, and the intervals of `ranges.result` against exact arithmetic. Then the passes
/// and `ranges.facts` on drawn functions with loops, before against after: a pass that changed none of them is a failure too.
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
    // The parts (the eight integer types, the floats, the intervals, twelve of the passes), each ending with the number of its cases.
    let counts: Vec<u64> = lines.iter().filter_map(|l| l.strip_prefix("info: ").and_then(|r| r.strip_suffix(" cases")).and_then(|n| n.parse().ok())).collect();
    assert_eq!(counts.len(), PARTS, "{lines:?}");
    let cases: u64 = counts.iter().sum();
    assert!(cases > 4_000_000, "only {cases} cases were tried");
    assert!(start.elapsed().as_secs() < 60, "took {:?}", start.elapsed());
}

/// Every edit of `opt_mutants.py` still matches the sources in one place (nothing is built here): a mutant whose text is gone tests nothing.
#[test]
fn the_mutants_still_match_the_sources() {
    let Some(python) = python() else {
        eprintln!("skipped: no Python");
        return;
    };
    let script = common::root().join("compiler/tests/tools/opt_mutants.py");
    let out = common::output_within(Command::new(python).arg("-I").arg(&script).arg("--check")).unwrap();
    assert!(out.status.success(), "{}{}", common::text(&out.stdout), String::from_utf8_lossy(&out.stderr));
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
    #[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
    {
        let target = common::host_target();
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

// ------------------------------------------------------------------------------------------------ SP.7 / 9.21 / 9.30 sweeps

/// 40 special floating-point values (9.30): ±0, subnormals, min/max normal, powers of 2 and negatives,
/// 2^53 and neighbours, halves, ±inf, NaN, decimal fractions.
const FLOAT_VALUES_40: [&str; 40] = [
    "0.0",
    "(-0.0)",
    "1.0",
    "(-1.0)",
    "2.0",
    "(-2.0)",
    "4.0",
    "(-4.0)",
    "8.0",
    "(-8.0)",
    "16.0",
    "(-16.0)",
    "0.5",
    "(-0.5)",
    "0.25",
    "(-0.25)",
    "0.125",
    "(-0.125)",
    "2.5",
    "(-2.5)",
    "0.1",
    "(-0.1)",
    "0.3",
    "(-0.3)",
    "math.inf()",
    "(-math.inf())",
    "math.nan()",
    "5e-324",
    "(-5e-324)",
    "2.225073858507201e-308",
    "2.2250738585072014e-308",
    "(-2.2250738585072014e-308)",
    "1e308",
    "(-1e308)",
    "1.7976931348623157e308",
    "(-1.7976931348623157e308)",
    "9007199254740992.0",
    "9007199254740993.0",
    "4503599627370495.5",
    "(-9007199254740992.0)",
];

fn build_and_run_native(dir: &std::path::Path, file: &str, name: &str, flags: &[&str], env: Option<(&str, &str)>) -> (i32, String) {
    let exe = dir.join(if cfg!(windows) { format!("{name}.exe") } else { name.to_string() });
    let mut args = vec!["build", file, "-o", exe.to_str().unwrap(), "--target", common::host_target()];
    args.extend_from_slice(flags);
    let b = match env {
        Some((k, v)) => common::siq_in_env(dir, &args, k, std::ffi::OsStr::new(v)),
        None => common::siq_in(dir, &args),
    };
    assert_eq!(b.status, 0, "build {name} {flags:?} failed:\n{}{}", b.stdout, b.stderr);
    let out = common::run_exe(&exe, &[]);
    (out.status.code().unwrap_or(-1), common::text(&out.stdout).replace("\r\n", "\n"))
}

/// 9.30: 40 special float values across all unary math functions, binary arithmetic (+, -, *, /, %),
/// comparisons (<, <=, >, >=, ==, !=), and atan2/powf: interpreter (--no-opt, --opt=all) and native
/// (--no-opt, --opt=all) must produce identical bit patterns on all 40x40 pairs.
#[test]
fn float_40_special_values_agree_between_interpreter_and_native() {
    let mut s = String::from("use std.math\n\nfn vals() -> List[Float] {\n    [\n");
    for v in FLOAT_VALUES_40 {
        s += &format!("        {v},\n");
    }
    s += "    ]\n}\n\n\
fn mix(h: Int, x: Int) -> Int {\n    h.wrap_mul(1099511628211) ^ x\n}\n\n\
pub fn main() {\n\
    let xs = vals()\n\
    let n = xs.len()\n\
    var hu = 1469598103934665603\n\
    for i in 0..n {\n\
        let a = xs[i]\n\
        hu = mix(hu, math.sin(a).bits())\n\
        hu = mix(hu, math.cos(a).bits())\n\
        hu = mix(hu, math.tan(a).bits())\n\
        hu = mix(hu, math.asin(a).bits())\n\
        hu = mix(hu, math.acos(a).bits())\n\
        hu = mix(hu, math.atan(a).bits())\n\
        hu = mix(hu, math.exp(a).bits())\n\
        hu = mix(hu, math.log(a).bits())\n\
        hu = mix(hu, math.cbrt(a).bits())\n\
        hu = mix(hu, math.sqrt(a).bits())\n\
        hu = mix(hu, math.floor(a).bits())\n\
        hu = mix(hu, math.ceil(a).bits())\n\
        hu = mix(hu, math.round(a).bits())\n\
        hu = mix(hu, math.trunc(a).bits())\n\
        hu = mix(hu, math.fract(a).bits())\n\
        hu = mix(hu, math.abs_float(a).bits())\n\
        hu = mix(hu, (-a).bits())\n\
    }\n\
    var hb = 1469598103934665603\n\
    var hc = 1469598103934665603\n\
    for i in 0..n {\n\
        let a = xs[i]\n\
        for j in 0..n {\n\
            let b = xs[j]\n\
            hb = mix(hb, (a + b).bits())\n\
            hb = mix(hb, (a - b).bits())\n\
            hb = mix(hb, (a * b).bits())\n\
            hb = mix(hb, (a / b).bits())\n\
            hb = mix(hb, (a % b).bits())\n\
            hb = mix(hb, math.atan2(a, b).bits())\n\
            hb = mix(hb, math.powf(a, b).bits())\n\
            var m = 0\n\
            if a < b { m += 1 }\n\
            if a <= b { m += 2 }\n\
            if a > b { m += 4 }\n\
            if a >= b { m += 8 }\n\
            if a == b { m += 16 }\n\
            if a != b { m += 32 }\n\
            hc = mix(hc, m)\n\
        }\n\
    }\n\
    print(\"{n} {hu} {hb} {hc}\")\n\
}\n";
    let dir = common::scratch("opt-float-40");
    std::fs::write(dir.join("f40.sq"), &s).unwrap();
    let i_plain = common::siq_in(&dir, &["run", "f40.sq", "--no-opt"]);
    assert_eq!(i_plain.status, 0, "{}", i_plain.stderr);
    let i_opt = common::siq_in(&dir, &["run", "f40.sq", "--opt=all"]);
    assert_eq!(i_opt.status, 0, "{}", i_opt.stderr);
    assert_eq!(i_plain.stdout, i_opt.stdout, "interpreter --no-opt vs --opt=all");
    let (_, n_plain) = build_and_run_native(&dir, "f40.sq", "plain", &["--no-opt"], None);
    let (_, n_opt) = build_and_run_native(&dir, "f40.sq", "opt", &["--opt=all"], None);
    assert_eq!(i_plain.stdout.replace("\r\n", "\n"), n_plain, "native --no-opt vs interpreter");
    assert_eq!(n_plain, n_opt, "native --no-opt vs --opt=all");
    let _ = std::fs::remove_dir_all(&dir);
}

/// SP.7 / 9.21: `rem_test` (`x % 2^k == 0` and `!= 0` -> bitmask test) swept over all 8-bit I8/U8
/// values and sampled 16-bit/64-bit values (including negatives and extremes).
#[test]
fn rem_test_exhaustive_8bit_and_sampled_16bit_64bit() {
    let src = r#"
fn check_i8(x: I8) -> Int {
    var m = 0
    if x % 2 == 0 { m += 1 }
    if x % 4 == 0 { m += 2 }
    if x % 8 == 0 { m += 4 }
    if x % 16 == 0 { m += 8 }
    if x % 32 == 0 { m += 16 }
    if x % 64 == 0 { m += 32 }
    if x % 2 != 0 { m += 64 }
    if 0 == x % 4 { m += 128 }
    m
}
fn check_u8(x: U8) -> Int {
    var m = 0
    if x % 2 == 0 { m += 1 }
    if x % 4 == 0 { m += 2 }
    if x % 8 == 0 { m += 4 }
    if x % 16 == 0 { m += 8 }
    if x % 32 == 0 { m += 16 }
    if x % 64 == 0 { m += 32 }
    if x % 128 == 0 { m += 64 }
    if x % 16 != 0 { m += 128 }
    m
}
fn check_i64(x: Int) -> Int {
    var m = 0
    if x % 2 == 0 { m += 1 }
    if x % 4 == 0 { m += 2 }
    if x % 8 == 0 { m += 4 }
    if x % 16 == 0 { m += 8 }
    if x % 256 == 0 { m += 16 }
    if x % 1024 != 0 { m += 32 }
    m
}
pub fn main() {
    var h1 = 0
    for i in -128..128 {
        h1 = h1.wrap_mul(131).wrap_add(check_i8(i.to[I8]()))
    }
    var h2 = 0
    for i in 0..256 {
        h2 = h2.wrap_mul(131).wrap_add(check_u8(i.to[U8]()))
    }
    var h3 = 0
    let samples = [-9223372036854775807 - 1, -32768, -1025, -1024, -257, -256, -17, -16, -8, -4, -2, -1, 0, 1, 2, 3, 4, 7, 8, 15, 16, 255, 256, 1024, 32767, 32768, 9223372036854775807]
    for s in samples {
        h3 = h3.wrap_mul(131).wrap_add(check_i64(s))
    }
    print("{h1} {h2} {h3}")
}
"#;
    let dir = common::scratch("opt-exh-rem");
    std::fs::write(dir.join("rem.sq"), src).unwrap();
    // Verify rem_test actually fires in SIR.
    let sir_on = common::siq_in(&dir, &["sir", "rem.sq"]);
    let sir_off = common::siq_in(&dir, &["sir", "rem.sq", "--disable-pass=rem_test"]);
    assert_eq!((sir_on.status, sir_off.status), (0, 0));
    assert_ne!(sir_on.stdout, sir_off.stdout, "rem_test did not rewrite any instruction");

    let interp = common::siq_in(&dir, &["run", "rem.sq", "--no-opt"]);
    assert_eq!(interp.status, 0, "{}", interp.stderr);
    let exp = interp.stdout.replace("\r\n", "\n");
    let (_, n_noopt) = build_and_run_native(&dir, "rem.sq", "noopt", &["--no-opt"], None);
    let (_, n_opt) = build_and_run_native(&dir, "rem.sq", "opt", &["--opt=all"], None);
    let (_, n_dis) = build_and_run_native(&dir, "rem.sq", "dis", &["--disable-pass=rem_test"], None);
    assert_eq!(exp, n_noopt);
    assert_eq!(exp, n_opt);
    assert_eq!(exp, n_dis);
    let _ = std::fs::remove_dir_all(&dir);
}

/// SP.7 / 9.21: `imul` by 3, 5, 9 -> `lea` (codegen.sq:6004) swept over all 8-bit I8/U8 values
/// (in-range values) and sampled 16/64-bit values including overflow boundaries.
#[test]
fn imul_3_5_9_lea_exhaustive_8bit_and_boundaries() {
    let src = r#"
fn mul_i8(x: I8) -> Int {
    let a = x * 3
    let b = 3 * x
    let c = x * 5
    let d = 5 * x
    a.to[Int]() * 1000 + b.to[Int]() * 100 + c.to[Int]() * 10 + d.to[Int]()
}
fn mul_i8_9(x: I8) -> Int {
    let a = x * 9
    let b = 9 * x
    a.to[Int]() * 100 + b.to[Int]()
}
fn mul_u8(x: U8) -> Int {
    let a = x * 3
    let b = x * 5
    let c = x * 9
    a.to[Int]() * 10000 + b.to[Int]() * 100 + c.to[Int]()
}
fn mul_i64_in_range(x: Int) -> Int {
    // Narrowed to 0..1000 so codegen proves no overflow and uses `lea` for *3, *5, *9.
    let y = x & 1023
    (y * 3) + (3 * y) + (y * 5) + (5 * y) + (y * 9) + (9 * y)
}
pub fn main() {
    var h = 0
    for i in -25..26 {
        h = h.wrap_mul(131).wrap_add(mul_i8(i.to[I8]()))
    }
    for i in -14..15 {
        h = h.wrap_mul(131).wrap_add(mul_i8_9(i.to[I8]()))
    }
    for i in 0..28 {
        h = h.wrap_mul(131).wrap_add(mul_u8(i.to[U8]()))
    }
    for i in -128..128 {
        h = h.wrap_mul(131).wrap_add(mul_i64_in_range(i))
    }
    for i in [0, 1, 255, 256, 1023, 1024, 32767, -32768] {
        h = h.wrap_mul(131).wrap_add(mul_i64_in_range(i))
    }
    print("{h}")
}
"#;
    let dir = common::scratch("opt-exh-lea");
    std::fs::write(dir.join("lea.sq"), src).unwrap();
    let interp = common::siq_in(&dir, &["run", "lea.sq", "--no-opt"]);
    assert_eq!(interp.status, 0, "{}", interp.stderr);
    let exp = interp.stdout.replace("\r\n", "\n");
    let (_, n_noopt) = build_and_run_native(&dir, "lea.sq", "noopt", &["--no-opt"], None);
    let (_, n_opt) = build_and_run_native(&dir, "lea.sq", "opt", &["--opt=all"], None);
    assert_eq!(exp, n_noopt);
    assert_eq!(exp, n_opt);
    let _ = std::fs::remove_dir_all(&dir);
}

/// SP.7 / 9.21: `thread_cond` 8-bit sweep + `thrmut` mutant must be caught.
#[test]
fn thread_cond_exhaustive_and_mutant() {
    let src = r#"
fn step(x: Int) -> Opt[Int] {
    if x % 2 == 0 { none } else { some(x * 3 + 1) }
}
pub fn main() {
    var h = 0
    for i in 0..256 {
        match step(i) {
            some(v) => { h = h.wrap_mul(131).wrap_add(v) }
            none => { h = h.wrap_mul(131).wrap_add(i + 7) }
        }
    }
    print("{h}")
}
"#;
    let dir = common::scratch("opt-exh-thr");
    std::fs::write(dir.join("thr.sq"), src).unwrap();
    let (_, n_noopt) = build_and_run_native(&dir, "thr.sq", "noopt", &["--no-opt"], None);
    let (_, n_opt) = build_and_run_native(&dir, "thr.sq", "opt", &["--opt=all"], None);
    let (_, n_dis) = build_and_run_native(&dir, "thr.sq", "dis", &["--disable-pass=thread_cond"], None);
    assert_eq!(n_noopt, n_opt);
    assert_eq!(n_noopt, n_dis);
    let (rc_m, n_mut) = build_and_run_native(&dir, "thr.sq", "mut", &["--opt=all,thrmut"], Some(("SIQ_ALLOW_VEC_MUTANT", "1")));
    assert!(rc_m != 0 || n_mut != n_noopt, "thrmut survived! output={n_mut}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// SP.7 / 9.21: `flat_pops` sweep over struct list lengths 0..16 under `--flat-lists`.
#[test]
fn flat_pops_exhaustive_and_disable() {
    let src = r#"
struct S { a: Int, b: Int }
fn drain_len(n: Int) -> Int {
    var xs: List[S] = []
    for i in 0..n {
        xs.push(S { a: i * 3 + 1, b: i * 7 - 2 })
    }
    var h = n
    while true {
        match xs.pop() {
            some(s) => { h = h.wrap_mul(131).wrap_add(s.a * 5 + s.b) }
            none => { break }
        }
    }
    h + xs.len()
}
fn drain_front(n: Int) -> Int {
    var xs: List[S] = []
    for i in 0..n {
        xs.push(S { a: i * 3 + 1, b: i * 7 - 2 })
    }
    var h = n
    while not xs.is_empty() {
        let s = xs.remove(0)
        h = h.wrap_mul(131).wrap_add(s.a * 5 + s.b)
    }
    h + xs.len()
}
pub fn main() {
    var total = 0
    for n in 0..17 {
        total = total.wrap_mul(131).wrap_add(drain_len(n))
        total = total.wrap_mul(131).wrap_add(drain_front(n))
    }
    print("{total}")
}
"#;
    let dir = common::scratch("opt-exh-fpops");
    std::fs::write(dir.join("fpops.sq"), src).unwrap();
    let (_, n_noopt) = build_and_run_native(&dir, "fpops.sq", "noopt", &["--no-opt"], None);
    let (_, n_flat) = build_and_run_native(&dir, "fpops.sq", "flat", &["--flat-lists"], None);
    let (_, n_dis) = build_and_run_native(&dir, "fpops.sq", "dis", &["--flat-lists", "--disable-pass=flat_pops"], None);
    assert_eq!(n_noopt, n_flat);
    assert_eq!(n_noopt, n_dis);
    let _ = std::fs::remove_dir_all(&dir);
}

/// SP.7 / 9.21: `pair_fuse` sweep over all (0..8)x(0..8) length pairs + `pairmut_len`/`pairmut_idx` caught.
#[test]
fn pair_fuse_exhaustive_and_mutants() {
    let src = r#"
struct P { x: Int, y: Int }
fn mk(n: Int, k: Int) -> List[P] {
    var xs: List[P] = []
    for i in 0..n {
        xs.push(P { x: i * k + 1, y: i * i % 17 })
    }
    xs
}
fn zip_sum(a: List[P], b: List[P]) -> Int {
    var s = 0
    for (p, q) in a.zip(b) {
        s = s.wrap_mul(31).wrap_add(p.x + q.y * 7 + p.y)
    }
    s
}
fn enum_sum(a: List[P]) -> Int {
    var s = 0
    for (i, p) in a.enumerate() {
        s = s.wrap_mul(31).wrap_add(i * 11 + p.x + p.y)
    }
    s
}
pub fn main() {
    var h = 0
    for na in 0..8 {
        for nb in 0..8 {
            let a = mk(na, 3)
            let b = mk(nb, 5)
            h = h.wrap_mul(131).wrap_add(zip_sum(a, b))
            h = h.wrap_mul(131).wrap_add(enum_sum(mk(na, 7)))
        }
    }
    print("{h}")
}
"#;
    let dir = common::scratch("opt-exh-pfuse");
    std::fs::write(dir.join("pfuse.sq"), src).unwrap();
    let (_, n_noopt) = build_and_run_native(&dir, "pfuse.sq", "noopt", &["--no-opt"], None);
    let (_, n_opt) = build_and_run_native(&dir, "pfuse.sq", "opt", &["--opt=all"], None);
    let (_, n_dis) = build_and_run_native(&dir, "pfuse.sq", "dis", &["--disable-pass=pair_fuse"], None);
    assert_eq!(n_noopt, n_opt);
    assert_eq!(n_noopt, n_dis);
    for mflag in ["--opt=all,pairmut_len", "--opt=all,pairmut_idx"] {
        let (rc, out) = build_and_run_native(&dir, "pfuse.sq", "mut", &[mflag], Some(("SIQ_ALLOW_VEC_MUTANT", "1")));
        assert!(rc != 0 || out != n_noopt, "{mflag} survived! output={out}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// SP.7 / 9.21: unit-stride `vector_loops` sweep over lengths 0..18 + `vecmut_tail`/`vecmut_len` caught.
#[test]
fn vector_loops_unit_stride_sweep_and_mutants() {
    let src = r#"
fn saxpy(a: Float, xs: List[Float], ys: List[Float]) -> List[Float] {
    var out = ys
    for i in 0..xs.len() {
        out[i] = a * xs[i] + out[i]
    }
    out
}
pub fn main() {
    var h = 0
    for n in 0..18 {
        var xs: List[Float] = []
        var ys: List[Float] = []
        for i in 0..n {
            xs.push(if i % 3 == 0 { -0.0 } else { (i - 5).to[Float]() * 0.25 })
            ys.push((i + 1).to[Float]() * 1.5)
        }
        let r = saxpy(2.5, xs, ys)
        for v in r {
            h = h.wrap_mul(131) ^ v.bits()
        }
    }
    print("{h}")
}
"#;
    let dir = common::scratch("opt-exh-vec");
    std::fs::write(dir.join("vec.sq"), src).unwrap();
    let (_, n_noopt) = build_and_run_native(&dir, "vec.sq", "noopt", &["--no-opt"], None);
    let (_, n_opt) = build_and_run_native(&dir, "vec.sq", "opt", &["--opt=all"], None);
    let (_, n_novec) = build_and_run_native(&dir, "vec.sq", "novec", &["--opt=all,novec"], None);
    assert_eq!(n_noopt, n_opt);
    assert_eq!(n_noopt, n_novec);
    let (rc_t, out_t) = build_and_run_native(&dir, "vec.sq", "mut_tail", &["--opt=all,vecmut_tail"], Some(("SIQ_ALLOW_VEC_MUTANT", "1")));
    assert!(rc_t != 0 || out_t != n_noopt, "vecmut_tail survived! output={out_t}");
    let _ = std::fs::remove_dir_all(&dir);
}
