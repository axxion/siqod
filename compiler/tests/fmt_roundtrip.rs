//! Regression tests for `siq fmt`: token-gluing edge cases, idempotency,
//! diagnostic preservation, and compiled binary byte-equality.

mod common;

use std::fs;
use std::process::Command;

fn run_siq(args: &[&str]) -> std::process::Output {
    Command::new(common::siq()).args(args).output().unwrap()
}

fn check_roundtrip(dir: &std::path::Path, name: &str, src: &str, expect_equal_exe: bool) {
    let path = dir.join(format!("{name}.sq"));
    fs::write(&path, src).unwrap();
    let path_str = path.to_str().unwrap();

    // Check before formatting.
    let chk_before = run_siq(&["check", "--json", path_str]);
    assert!(
        chk_before.status.success(),
        "{name}: check before fmt failed: {}",
        String::from_utf8_lossy(&chk_before.stderr)
    );

    // Optional build before formatting (built from the same path so embedded path metadata matches).
    let exe_before = dir.join(format!("{name}_before.exe"));
    if expect_equal_exe {
        let b1 = run_siq(&["build", path_str, "-o", exe_before.to_str().unwrap()]);
        assert!(
            b1.status.success(),
            "{name}: build before fmt failed: {}",
            String::from_utf8_lossy(&b1.stderr)
        );
    }

    // First format pass.
    let f1 = run_siq(&["fmt", path_str]);
    assert!(
        f1.status.success(),
        "{name}: first fmt failed: {}",
        String::from_utf8_lossy(&f1.stderr)
    );
    let after1 = fs::read_to_string(&path).unwrap();

    // Second format pass must be idempotent.
    let f2 = run_siq(&["fmt", path_str]);
    assert!(
        f2.status.success(),
        "{name}: second fmt failed: {}",
        String::from_utf8_lossy(&f2.stderr)
    );
    let after2 = fs::read_to_string(&path).unwrap();
    assert_eq!(after1, after2, "{name}: fmt is not idempotent");

    // Check after formatting must still succeed.
    let chk_after = run_siq(&["check", "--json", path_str]);
    assert!(
        chk_after.status.success(),
        "{name}: check after fmt failed:\nsource:\n{after1}\nstderr:\n{}",
        String::from_utf8_lossy(&chk_after.stderr)
    );

    // Optional build after formatting must produce identical bytes.
    if expect_equal_exe {
        let exe_after = dir.join(format!("{name}_after.exe"));
        let b2 = run_siq(&["build", path_str, "-o", exe_after.to_str().unwrap()]);
        assert!(
            b2.status.success(),
            "{name}: build after fmt failed: {}",
            String::from_utf8_lossy(&b2.stderr)
        );
        let bytes1 = fs::read(&exe_before).unwrap();
        let bytes2 = fs::read(&exe_after).unwrap();
        assert_eq!(bytes1, bytes2, "{name}: compiled binary changed after fmt");
    }
}

/// Nested closures such as `|p| |x: Int| ...` must keep a space between the closing `|` and
/// the next opening `|` so the lexer does not read `||` after a value token as an `or` (`W0030`).
#[test]
fn nested_closures_preserve_pipe_separation() {
    let tmp = common::scratch("fmt_nested_closures");
    let cases = [
        (
            "nested_typed",
            "fn main() {\n    let g = |x: Int| |y: Int| x + y\n    print(\"{g(1)(2)}\")\n}\n",
        ),
        (
            "closure_returning_empty",
            "fn main() {\n    let g = |x: Int| || x\n    print(\"{g(7)()}\")\n}\n",
        ),
        (
            "empty_returning_closure",
            "fn main() {\n    let g = || |x: Int| x + 1\n    print(\"{g()(4)}\")\n}\n",
        ),
        (
            "empty_returning_empty",
            "fn main() {\n    let g = || || 42\n    print(\"{g()()}\")\n}\n",
        ),
        (
            "empty_closure_hugs",
            "fn main() {\n    let g = | | 9\n    print(\"{g()}\")\n}\n",
        ),
        (
            "bitor_expression",
            "fn main() {\n    let a = 3\n    let b = a | 4\n    print(\"{b}\")\n}\n",
        ),
    ];
    for (name, src) in cases {
        check_roundtrip(&tmp, name, src, true);
    }

    // Verify canonical spacing on nested closures.
    let nested = fs::read_to_string(tmp.join("nested_typed.sq")).unwrap();
    assert!(nested.contains("|x:Int| |y:Int|x+y"), "unexpected layout:\n{nested}");
    let empty = fs::read_to_string(tmp.join("empty_closure_hugs.sq")).unwrap();
    assert!(empty.contains("let g=||9"), "unexpected layout:\n{empty}");
}

/// `compiler/tests/lib/dyn_plugins.sq` uses `.map(|p| |x: Int| p.run(x))`; formatting it must
/// remain valid, idempotent, and pass `siq check`.
#[test]
fn dyn_plugins_formats_cleanly_and_checks() {
    let tmp = common::scratch("fmt_dyn_plugins");
    let src = fs::read_to_string(common::root().join("compiler/tests/lib/dyn_plugins.sq")).unwrap();
    check_roundtrip(&tmp, "dyn_plugins", &src, false);
}

/// 9.896: `pub(pkg)` must keep a space before the following item keyword (`pub(pkg) fn`,
/// `pub(pkg) struct`, etc.) so formatted standard-library files match `compiler/tests/primitives.rs`
/// and formatting is idempotent whether the input had a space or not.
#[test]
fn pub_pkg_keeps_canonical_space() {
    let tmp = common::scratch("fmt_pub_pkg");
    let cases = [
        (
            "pub_pkg_spaced",
            "pub(pkg) struct Boxed {\n    pub val: Int\n}\npub(pkg) enum Kind {\n    One\n}\npub(pkg) fn helper(x: Int) -> Int {\n    x + 1\n}\nfn main() {\n    let b = Boxed { val: helper(41) }\n    let _k = Kind.One\n    print(\"{b.val}\")\n}\n",
        ),
        (
            "pub_pkg_glued",
            "pub(pkg)struct Boxed{\npub val:Int\n}\npub(pkg)enum Kind{\nOne\n}\npub(pkg)fn helper(x:Int)->Int{\nx+1\n}\nfn main(){\nlet b=Boxed{val:helper(41)}\nlet _k=Kind.One\nprint(\"{b.val}\")\n}\n",
        ),
    ];
    for (name, src) in cases {
        check_roundtrip(&tmp, name, src, true);
        let formatted = fs::read_to_string(tmp.join(format!("{name}.sq"))).unwrap();
        assert!(formatted.contains("pub(pkg) struct Boxed{"), "{name}: unexpected layout:\n{formatted}");
        assert!(formatted.contains("pub(pkg) enum Kind{"), "{name}: unexpected layout:\n{formatted}");
        assert!(formatted.contains("pub(pkg) fn helper(x:Int)->Int{"), "{name}: unexpected layout:\n{formatted}");
    }
}

/// Invalid syntax and invalid UTF-8 inputs must return a non-zero exit status without panicking.
#[test]
fn invalid_inputs_do_not_crash_fmt() {
    let tmp = common::scratch("fmt_invalid");
    let bad_syntax = tmp.join("bad.sq");
    fs::write(&bad_syntax, "fn main( {\n    let x = \n").unwrap();
    let r1 = run_siq(&["fmt", bad_syntax.to_str().unwrap()]);
    assert_eq!(r1.status.code(), Some(1));

    let bad_utf8 = tmp.join("bad_utf8.sq");
    fs::write(&bad_utf8, [0x80u8, 0x81, 0xFE, 0xFF]).unwrap();
    let r2 = run_siq(&["fmt", bad_utf8.to_str().unwrap()]);
    assert_eq!(r2.status.code(), Some(2));
}

/// What `check` accepts, `fmt` writes: `!` after another prefix operator is `not(not a)`, for there is no `not not a`; and the fixes of the warning (W0030)
/// give a program too.
#[test]
fn a_bang_after_a_prefix_operator_is_written_in_brackets() {
    let tmp = common::scratch("fmt_bang");
    for (name, value, want) in [
        ("two", "!!a", "not(not a)"),
        ("three", "!!!a", "not(not(not a))"),
        ("after_not", "not !a", "not(not a)"),
        ("before_and", "!!a and !a", "not(not a)and not a"),
        ("compared", "!!a==a", "(not(not a))==a"),
        ("in_text", "\"{!!a}\"==\"true\"", ""),
    ] {
        let src = format!("let a = true\nlet b = {value}\nprint(b)\n");
        let path = tmp.join(format!("{name}.sq"));
        fs::write(&path, &src).unwrap();
        let file = path.to_str().unwrap();
        let before = run_siq(&["run", file]);
        assert!(before.status.success(), "{name}: {}", String::from_utf8_lossy(&before.stderr));
        // `fix` until nothing is left to fix.
        for _ in 0..4 {
            run_siq(&["fix", file]);
        }
        let fixed = run_siq(&["check", file]);
        let said = format!("{}{}", String::from_utf8_lossy(&fixed.stdout), String::from_utf8_lossy(&fixed.stderr));
        assert!(fixed.status.success() && !said.contains("W0030"), "{name}: after `fix`:\n{}\n{said}", fs::read_to_string(&path).unwrap());
        assert_eq!(run_siq(&["run", file]).stdout, before.stdout, "{name}: after `fix`");
        fs::write(&path, &src).unwrap();
        check_roundtrip(&tmp, name, &src, false);
        let formatted = fs::read_to_string(&path).unwrap();
        assert!(formatted.contains(want), "{name}: want {want} in\n{formatted}");
        assert_eq!(run_siq(&["run", file]).stdout, before.stdout, "{name}: after `fmt`");
    }
}

/// A `|` at the start of a line inside brackets is the operator: it opens no parameter list, so the empty lists after it stay `||`.
#[test]
fn a_bit_or_that_starts_a_line_leaves_the_closures_after_it_alone() {
    let tmp = common::scratch("fmt_pipe");
    let src = "let c = (1\n| 2)\nfn apply(f: || -> Int) -> Int {\nf()\n}\nlet g = [\n|x: Int| x + c,\n|y: Int| y\n| 4,\n]\nprint(c + apply(|| 5) + g[0](1) + g[1](2))\n";
    check_roundtrip(&tmp, "pipe", src, true);
    let formatted = fs::read_to_string(tmp.join("pipe.sq")).unwrap();
    for want in ["\n|2)", "f:||->Int", "apply(||5)", "\n|x:Int|x+c,", "\n|y:Int|y\n|4,"] {
        assert!(formatted.contains(want), "want {want:?} in\n{formatted}");
    }
}

/// The tree `siq parse` shows of `path`, without the places in the file.
fn tree_of(path: &std::path::Path) -> String {
    let out = run_siq(&["parse", path.to_str().unwrap()]);
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(out.status.success() && text.starts_with("Module"), "{}: {}", path.display(), &text[..text.len().min(400)]);
    let place = |l: &&str| ["lo: ", "hi: ", "sig_end: "].iter().any(|p| l.trim_start().starts_with(p));
    text.lines().filter(|l| !place(l)).collect::<Vec<_>>().join("\n")
}

/// `compiler/std/core.sq`, where `pub(pkg) fn` follows `@intrinsic` functions without a body: `fmt` is idempotent on it and keeps its tree,
/// and keeps the visibility of each such function apart from the declaration before it.
#[test]
fn core_formats_without_changing_what_it_says() {
    let tmp = common::scratch("fmt_core");
    let original = common::root().join("compiler/std/core.sq");
    let path = tmp.join("core.sq");
    fs::copy(&original, &path).unwrap();
    assert!(run_siq(&["fmt", path.to_str().unwrap()]).status.success());
    let once = fs::read_to_string(&path).unwrap();
    assert!(run_siq(&["fmt", path.to_str().unwrap()]).status.success());
    assert_eq!(fs::read_to_string(&path).unwrap(), once, "fmt of core.sq is not idempotent");
    let (before, after) = (tree_of(&original), tree_of(&path));
    let first = before.lines().zip(after.lines()).position(|(a, b)| a != b);
    assert!(before == after, "fmt changed the meaning of core.sq: the trees differ at line {first:?}");
    let count = |t: &str| t.lines().filter(|l| l.trim_end() == "@intrinsic").count();
    let source = fs::read_to_string(&original).unwrap().replace("\r\n", "\n");
    assert_eq!(count(&once.replace("\r\n", "\n")), count(&source));
    assert!(once.contains("@intrinsic\npub(pkg) fn "), "{}", &once[..once.len().min(2000)]);
}
