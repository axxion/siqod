//! SP.8 (Lane L8): dominator-tree scoped GVN (`opt_gvn.sq`):
//! - Cross-block elimination of identical pure and identically-trapping instructions
//!   (commutative integer ops, constants in different blocks, scalar fields, `List.len`, `index`).
//! - Sibling-branch scope isolation (no leakage across non-dominating arms).
//! - Trap preservation (message, source location, and order for div-by-zero, overflow, bounds).
//! - Float bit-exactness (`+0.0` vs `-0.0`, non-commutative float add/mul).
//! - Deliberate wrong-build mutant (`gvnmut`) caught by runtime differential check.
//! - Bisect/disable controls (`SIQ_GVN=0|1`, `SIQ_GVN_LIMIT=N`, `--disable-pass=gvn`, `--opt-bisect-limit`).

mod common;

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

const CROSS_BLOCK_GVN: &str = r#"
struct Pair {
    x: Int
    y: Int
}

fn compute(p: Pair, xs: List[Int], i: Int, flag: Bool) -> Int {
    let a = p.x * p.y
    let n = xs.len()
    let e = xs[i]
    var out = a + n + e
    if flag {
        // Dominated duplicates: commutative mul, same scalar fields, same len & index.
        let b = p.y * p.x
        let m = xs.len()
        let e2 = xs[i]
        out += b + m + e2 + p.x
    } else {
        let c = p.x * p.y
        out += c + p.y
    }
    out
}

fn main() {
    let p = Pair { x: 7, y: 11 }
    let xs = [10, 20, 30, 40]
    let r1 = compute(p, xs, 2, true)
    let r2 = compute(p, xs, 1, false)
    print("{r1} {r2}")
}
"#;

#[test]
fn dominator_gvn_eliminates_cross_block_duplicates() {
    let dir = common::program("gvn.sq", CROSS_BLOCK_GVN);
    let v = common::siq_in(&dir, &["sir", "gvn.sq", "--opt=all,gvn", "--verify", "--opt-again"]);
    assert_eq!(v.status, 0, "verify failed:\n{}\n{}", v.stdout, v.stderr);

    let off = common::siq_in(&dir, &["sir", "gvn.sq", "--opt=all"]);
    let on = common::siq_in(&dir, &["sir", "gvn.sq", "--opt=all,gvn"]);
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(off.status, 0);
    assert_eq!(on.status, 0);

    let f_off = func(&lf(&off.stdout), "compute");
    let f_on = func(&lf(&on.stdout), "compute");
    let muls_off = f_off.matches(" = mul ").count();
    let muls_on = f_on.matches(" = mul ").count();
    assert!(
        muls_on < muls_off,
        "expected GVN to eliminate dominated mul(s): off={muls_off}, on={muls_on}\nOFF:\n{f_off}\nON:\n{f_on}"
    );
    let idx_off = f_off.matches("builtin index(").count();
    let idx_on = f_on.matches("builtin index(").count();
    assert!(
        idx_on < idx_off,
        "expected GVN to eliminate dominated index: off={idx_off}, on={idx_on}\nOFF:\n{f_off}\nON:\n{f_on}"
    );

    let base = common::interp_named("gvn.sq", CROSS_BLOCK_GVN, &[], &["--no-opt"]).unwrap();
    let gvn_i = common::interp_named("gvn.sq", CROSS_BLOCK_GVN, &[], &["--opt=all,gvn"]).unwrap();
    assert_eq!(lf(&base), lf(&gvn_i), "interp mismatch");

    #[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
    {
        let exe = common::build_exe("gvn_cross", CROSS_BLOCK_GVN, &["--opt=all,gvn"]).unwrap();
        let out = common::run_exe(&exe, &[]);
        let _ = std::fs::remove_dir_all(exe.parent().unwrap());
        assert_eq!(out.status.code(), Some(0));
        assert_eq!(lf(&String::from_utf8_lossy(&out.stdout)), lf(&base), "native mismatch");
    }
}

const SIBLING_SCOPE: &str = r#"
fn sibling(a: Int, b: Int, flag: Bool) -> Int {
    if flag {
        let x = a / b
        x + 1
    } else {
        let y = a / b
        y + 2
    }
}

fn main() {
    let r1 = sibling(20, 4, true)
    let r2 = sibling(20, 4, false)
    print("{r1} {r2}")
}
"#;

#[test]
fn sibling_branches_do_not_leak_scope() {
    let dir = common::program("sib.sq", SIBLING_SCOPE);
    let v = common::siq_in(&dir, &["sir", "sib.sq", "--opt=all,gvn", "--verify", "--opt-again"]);
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(v.status, 0, "verify failed on sibling branches:\n{}\n{}", v.stdout, v.stderr);

    let base = common::interp_named("sib.sq", SIBLING_SCOPE, &[], &["--no-opt"]).unwrap();
    let gvn_i = common::interp_named("sib.sq", SIBLING_SCOPE, &[], &["--opt=all,gvn"]).unwrap();
    assert_eq!(lf(&base), lf(&gvn_i));
}

#[test]
fn trapping_ops_preserve_message_place_and_order() {
    let cases = [
        (
            "div_zero",
            r#"
fn f(a: Int, b: Int, flag: Bool) -> Int {
    let q = a / b
    if flag {
        q + (a / b)
    } else {
        q
    }
}
fn main() { print(f(10, 0, true)) }
"#,
        ),
        (
            "overflow_add",
            r#"
fn f(a: Int, b: Int, flag: Bool) -> Int {
    let s = a + b
    if flag {
        s + (b + a)
    } else {
        s
    }
}
fn main() { print(f(9223372036854775807, 1, true)) }
"#,
        ),
        (
            "bounds_index",
            r#"
fn f(xs: List[Int], i: Int, flag: Bool) -> Int {
    let v = xs[i]
    if flag {
        v + xs[i]
    } else {
        v
    }
}
fn main() { print(f([1, 2, 3], 5, true)) }
"#,
        ),
        (
            "trap_order",
            r#"
fn f(a: Int, b: Int, xs: List[Int], i: Int, flag: Bool) -> Int {
    let q = a / b
    if flag {
        let v = xs[i]
        q + v + (a / b)
    } else {
        q
    }
}
fn main() { print(f(10, 0, [1], 9, true)) }
"#,
        ),
    ];

    for (name, src) in cases {
        let dir = common::program(&format!("{name}.sq"), src);
        let file = format!("{name}.sq");
        let noopt = common::siq_in(&dir, &["run", &file, "--no-opt"]);
        let gvn_only = common::siq_in(&dir, &["run", &file, "--opt=gvn"]);
        let opt_off = common::siq_in(&dir, &["run", &file, "--opt=all"]);
        let opt_on = common::siq_in(&dir, &["run", &file, "--opt=all,gvn"]);
        let _ = std::fs::remove_dir_all(&dir);
        assert_ne!(noopt.status, 0, "{name}: expected trap");
        assert_eq!(noopt.status, gvn_only.status, "{name}: status mismatch (noopt vs gvn)");
        assert_eq!(lf(&noopt.stderr), lf(&gvn_only.stderr), "{name}: trap stderr mismatch (noopt vs gvn)");
        assert_eq!(opt_off.status, opt_on.status, "{name}: status mismatch (all vs all,gvn)");
        assert_eq!(lf(&opt_off.stderr), lf(&opt_on.stderr), "{name}: trap stderr mismatch (all vs all,gvn)");
    }
}

const FLOAT_BITS: &str = r#"
fn f(x: Float, flag: Bool) -> (Int, Int) {
    let a = x + 0.0
    let b = if flag { x + (-0.0) } else { x + 0.0 }
    (a.bits(), b.bits())
}

fn main() {
    let (a1, b1) = f(-0.0, true)
    let (a2, b2) = f(-0.0, false)
    print("{a1} {b1} {a2} {b2}")
}
"#;

#[test]
fn float_signed_zero_bits_are_preserved() {
    let dir = common::program("fbits.sq", FLOAT_BITS);
    let v = common::siq_in(&dir, &["sir", "fbits.sq", "--opt=all,gvn", "--verify", "--opt-again"]);
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(v.status, 0, "verify failed:\n{}\n{}", v.stdout, v.stderr);

    let base = common::interp_named("fbits.sq", FLOAT_BITS, &[], &["--no-opt"]).unwrap();
    let gvn_i = common::interp_named("fbits.sq", FLOAT_BITS, &[], &["--opt=all,gvn"]).unwrap();
    assert_eq!(lf(&base), lf(&gvn_i), "float signed-zero bits differed under GVN");
}

const MUTANT_PROG: &str = r#"
fn diff_pair(a: Int, b: Int, flag: Bool) -> Int {
    let x = a - b
    if flag {
        let y = b - a
        x * 100 + y
    } else {
        x
    }
}

fn main() {
    print(diff_pair(10, 3, true))
}
"#;

#[test]
fn gvnmut_deliberate_mutant_is_caught() {
    let base = common::interp_named("mut.sq", MUTANT_PROG, &[], &["--no-opt"]).unwrap();
    let gvn = common::interp_named("mut.sq", MUTANT_PROG, &[], &["--opt=all,gvn"]).unwrap();
    let mutant = common::interp_named("mut.sq", MUTANT_PROG, &[], &["--opt=all,gvn,gvnmut"]).unwrap();
    assert_eq!(lf(&base), lf(&gvn), "sound GVN must match unoptimized");
    assert_ne!(
        lf(&base),
        lf(&mutant),
        "deliberate gvnmut mutant was NOT caught (base={base:?}, mutant={mutant:?})"
    );
}

#[test]
fn gvn_bisect_limit_and_disable_pass_controls() {
    let dir = common::program("ctl.sq", CROSS_BLOCK_GVN);
    let off = common::siq_in(&dir, &["sir", "ctl.sq", "--opt=all"]);
    let disabled = common::siq_in(&dir, &["sir", "ctl.sq", "--opt=all,gvn", "--disable-pass=gvn"]);
    assert_eq!(off.status, 0);
    assert_eq!(disabled.status, 0);
    assert_eq!(
        lf(&off.stdout),
        lf(&disabled.stdout),
        "--disable-pass=gvn must match --opt=all"
    );

    // SIQ_GVN_LIMIT=0 must perform 0 replacements and match --opt=all.
    let lim0 = common::siq_in_env(&dir, &["sir", "ctl.sq", "--opt=all,gvn"], "SIQ_GVN_LIMIT", std::ffi::OsStr::new("0"));
    assert_eq!(lim0.status, 0);
    assert_eq!(
        lf(&off.stdout),
        lf(&lim0.stdout),
        "SIQ_GVN_LIMIT=0 must match --opt=all"
    );

    // --opt-bisect-limit=-1 lists `gvn` in known passes.
    let bis = common::siq_in(&dir, &["sir", "ctl.sq", "--opt=all,gvn", "--opt-bisect-limit=-1"]);
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(bis.status, 0);
    assert!(
        bis.stderr.contains("BISECT: passes:") && bis.stderr.contains(",gvn,"),
        "expected gvn in BISECT passes:\n{}",
        bis.stderr
    );
}

const UTF8_LEN_VS_BYTELEN: &str = r#"
fn check_str(s: Str, flag: Bool) -> (Int, Int, Str) {
    let bl = s.byte_len()
    let cl = if flag { s.len() } else { s.len() }
    (bl, cl, s[0..cl])
}

fn main() {
    let (bl, cl, sub) = check_str("é日本", true)
    print("{bl} {cl} {sub}")
}
"#;

#[test]
fn str_byte_len_and_str_len_are_distinct() {
    let base = common::interp_named("utf8.sq", UTF8_LEN_VS_BYTELEN, &[], &["--no-opt"]).unwrap();
    let gvn_i = common::interp_named("utf8.sq", UTF8_LEN_VS_BYTELEN, &[], &["--opt=all,gvn"]).unwrap();
    assert_eq!(lf(&base), lf(&gvn_i));
    assert_eq!(lf(&gvn_i).trim(), "8 3 é日本");
}
