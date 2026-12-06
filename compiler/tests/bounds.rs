//! 7.9: negative effect bounds, `!noalloc` and `!nopanic` (`siq topic bounds`, `selfhost/src/bounds.sq`). The programs of
//! `tests/bounds` are accepted and print the same lines on the interpreter (with and without the optimizer) and natively; the
//! refusals (a way to allocate or to panic each, and the calls the check cannot see into) are in `tests/bounds/refuse_*.sq`
//! (recorded in the files beside them) and, one cause at a time, below; the library's own words are audited (`siq bounds-audit`) and the
//! list of what the checker cannot prove again is recorded in `tests/expect/bounds_audit.txt`.

mod common;

fn ok_program() -> (String, String) {
    let dir = common::root().join("compiler/tests/bounds");
    let src = std::fs::read_to_string(dir.join("ok_callbacks.sq")).unwrap().replace("\r\n", "\n");
    let want = std::fs::read_to_string(dir.join("ok_callbacks.expected")).unwrap().replace("\r\n", "\n");
    (src, want)
}

#[test]
fn accepted_programs_print_the_same_lines_everywhere() {
    let (src, want) = ok_program();
    assert_eq!(common::codes(&src), Vec::<String>::new(), "the program must check clean");
    assert_eq!(common::interp(&src).unwrap(), want, "interpreter");
    assert_eq!(common::interp_named("t.sq", &src, &[], &["--no-opt"]).unwrap(), want, "interpreter, optimizer off");
    #[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", target_os = "macos")))]
    {
        let exe = common::build_exe("bounds_ok", &src, &[]).unwrap();
        let out = common::run_exe(&exe, &[]);
        assert_eq!(String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n"), want, "native");
        let _ = std::fs::remove_dir_all(exe.parent().unwrap());
    }
}

fn has(src: &str, code: &str) -> bool {
    common::codes(src).iter().any(|c| c == code)
}

/// Every way to allocate under `!noalloc`.
#[test]
fn each_way_to_allocate_is_refused() {
    let cases: [(&str, &str, &str); 10] = [
        ("a list literal", "pub fn f() -> Int !noalloc {\n    let xs = [1, 2]\n    xs.len()\n}\nfn main() {}\n", "E0511"),
        ("text with a value in it", "pub fn f(n: Int) -> Int !noalloc {\n    let s = \"n={n}\"\n    s.byte_len()\n}\nfn main() {}\n", "E0511"),
        ("`+` on text", "pub fn f(a: Str, b: Str) -> Int !noalloc {\n    let s = a + b\n    s.byte_len()\n}\nfn main() {}\n", "E0511"),
        ("a push", "pub fn f(mut xs: List[Int]) !noalloc {\n    xs.push(1)\n}\nfn main() {}\n", "E0513"),
        ("a new buffer", "pub fn f() -> Int !noalloc {\n    let b: Buf[Int] = Buf.new(4)\n    b.len()\n}\nfn main() {}\n", "E0513"),
        ("a closure that captures", "pub fn f(n: Int) -> Int !noalloc {\n    let g = |x: Int| x + n\n    0\n}\nfn main() {}\n", "E0511"),
        ("a slice", "pub fn f(b: Buf[Int]) !noalloc {\n    let c = b[1..2]\n}\nfn main() {}\n", "E0511"),
        ("a `mut` parameter with a `Float` result", "pub fn f(mut b: Buf[Int]) -> Float !noalloc {\n    0.0\n}\nfn main() {}\n", "E0511"),
        ("two `mut` parameters", "pub fn f(mut a: Buf[Int], mut b: Buf[Int]) !noalloc {\n}\nfn main() {}\n", "E0511"),
        ("a call of an unbounded function", "pub fn g(x: Int) -> Int {\n    x\n}\npub fn f(x: Int) -> Int !noalloc {\n    g(x)\n}\nfn main() {}\n", "E0513"),
    ];
    for (what, src, code) in cases {
        assert!(has(src, code), "{what}: {code} expected, got {:?}", common::codes(src));
    }
}

/// Every way to panic under `!nopanic`.
#[test]
fn each_way_to_panic_is_refused() {
    let cases: [(&str, &str, &str); 11] = [
        ("an index", "pub fn f(xs: Buf[Int], i: Int) -> Int !nopanic {\n    xs[i]\n}\nfn main() {}\n", "E0512"),
        ("a division", "pub fn f(a: Int, b: Int) -> Int !nopanic {\n    a / b\n}\nfn main() {}\n", "E0512"),
        ("a remainder", "pub fn f(a: Int, b: Int) -> Int !nopanic {\n    a % b\n}\nfn main() {}\n", "E0512"),
        ("an addition", "pub fn f(a: Int, b: Int) -> Int !nopanic {\n    a + b\n}\nfn main() {}\n", "E0512"),
        ("a negation", "pub fn f(a: Int) -> Int !nopanic {\n    -a\n}\nfn main() {}\n", "E0512"),
        ("a shift", "pub fn f(a: Int, k: Int) -> Int !nopanic {\n    a << k\n}\nfn main() {}\n", "E0512"),
        ("an assert", "pub fn f(a: Int) !nopanic {\n    assert a > 0\n}\nfn main() {}\n", "E0512"),
        ("a panic", "pub fn f() !nopanic {\n    panic(\"no\")\n}\nfn main() {}\n", "E0512"),
        ("an unwrap", "pub fn f(o: Opt[Int]) -> Int !nopanic {\n    o.unwrap()\n}\nfn main() {}\n", "E0513"),
        ("a contract", "pub fn f(a: Int) -> Int !nopanic\n    requires a > 0\n{\n    a\n}\nfn main() {}\n", "E0512"),
        (
            "an index after a reassignment",
            "pub fn f(mut b: Buf[Int], c: Buf[Int]) -> Int !nopanic {\n    var t = 0\n    for i in 0..b.len() {\n        t = t.wrap_add(b[i])\n    }\n    b = c\n    t\n}\nfn main() {}\n",
            "E0512",
        ),
    ];
    for (what, src, code) in cases {
        assert!(has(src, code), "{what}: {code} expected, got {:?}", common::codes(src));
    }
}

/// What the check accepts: the ways that need no proof, and the proofs it knows.
#[test]
fn what_needs_no_proof_is_accepted() {
    let cases: [(&str, &str); 8] = [
        ("a literal divisor", "pub fn f(a: Int) -> Int !nopanic !noalloc {\n    a / 2\n}\nfn main() {}\n"),
        ("wrapping arithmetic", "pub fn f(a: Int, b: Int) -> Int !nopanic !noalloc {\n    a.wrap_add(b).wrap_mul(3)\n}\nfn main() {}\n"),
        ("floats", "pub fn f(a: Float, b: Float) -> Float !nopanic !noalloc {\n    a / b + a * b - a\n}\nfn main() {}\n"),
        ("a loop over the length", "pub fn f(mut b: Buf[Int]) !nopanic !noalloc {\n    for i in 0..b.len() {\n        b[i] = i\n    }\n}\nfn main() {}\n"),
        ("a loop over an array", "pub fn f(mut b: Array[Int, 4]) !nopanic !noalloc {\n    for i in 0..4 {\n        b[i] = i\n    }\n}\nfn main() {}\n"),
        ("a test of the index", "pub fn f(b: Buf[Int], i: Int) -> Int !nopanic !noalloc {\n    if i >= 0 and i < b.len() {\n        b[i]\n    } else {\n        0\n    }\n}\nfn main() {}\n"),
        ("a private callee, inferred", "fn g(x: Int) -> Int {\n    x.wrap_add(1)\n}\npub fn f(x: Int) -> Int !nopanic !noalloc {\n    g(g(x))\n}\nfn main() {}\n"),
        ("a bounded function value", "pub fn f(g: |Int| -> Int !noalloc, x: Int) -> Int !noalloc {\n    g(x)\n}\npub fn h(x: Int) -> Int {\n    f(|v| v.wrap_add(1), x)\n}\nfn main() {}\n"),
    ];
    for (what, src) in cases {
        assert_eq!(common::codes(src), Vec::<String>::new(), "{what}");
    }
}

/// The bounds are promises, not effects: a bounded function is called from anywhere, needs no capability, and its callers declare nothing.
#[test]
fn bounds_are_not_effects() {
    let src = "pub fn f(x: Int) -> Int !noalloc !nopanic {\n    x.wrap_add(1)\n}\npub fn g(x: Int) -> Int {\n    f(x)\n}\nfn main() !stdio {\n    print(g(1))\n}\n";
    assert_eq!(common::codes(src), Vec::<String>::new());
    assert_eq!(common::interp(src).unwrap().trim(), "2");
    // The library's methods say the bounds, and a method with no parameters and no effects is still called without `()` (6.1l: `s.len`).
    assert_eq!(common::interp("fn main() !stdio {
    let s = \"abc\"
    print(s.len + 1)
}
").unwrap().trim(), "4");
    // A signature cannot ask for what it also allows.
    assert!(has("pub fn f() !panic !nopanic {\n}\nfn main() {}\n", "E0515"));
    assert!(has("pub fn f() !alloc !noalloc {\n}\nfn main() {}\n", "E0515"));
    // A closure that prints, given where a bound is wanted, is a bounded closure that is not bounded (E0513), not an effect error.
    let closure = "pub fn t(f: |Int| -> Int !noalloc, x: Int) -> Int !noalloc {\n    f(x)\n}\npub fn u(x: Int) -> Int !stdio {\n    t(|v| {\n        print(v)\n        v\n    }, x)\n}\nfn main() {}\n";
    let codes = common::codes(closure);
    assert!(codes.contains(&"E0513".to_string()) && !codes.contains(&"E0488".to_string()), "{codes:?}");
}

/// The library's own `!noalloc` and `!nopanic`: what the checker cannot prove again from the bodies is what the library vouches for.
#[test]
fn the_trusted_base_is_what_was_recorded() {
    let dir = common::scratch("bounds-audit");
    let o = common::siq_in(&dir, &["bounds-audit"]);
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    let got = o.stdout.replace("\r\n", "\n");
    let path = common::root().join("compiler/tests/expect/bounds_audit.txt");
    if std::env::var_os("SIQ_BLESS").is_some_and(|v| !v.is_empty()) {
        std::fs::write(&path, &got).unwrap();
        return;
    }
    let want = std::fs::read_to_string(&path).unwrap().replace("\r\n", "\n");
    assert_eq!(got.trim_end(), want.trim_end(), "the library says a bound the checker cannot prove: review it, then bless with SIQ_BLESS=1");
}

/// The refusals of `tests/bounds/refuse_*.sq`, one line each (`siq check --brief`), as recorded in `refuse_*.expected`
/// (`SIQ_BLESS=1` writes them; read the difference before committing it).
#[test]
fn refusals_are_what_was_recorded() {
    let dir = common::root().join("compiler/tests/bounds");
    let bless = std::env::var_os("SIQ_BLESS").is_some_and(|v| !v.is_empty());
    for name in ["refuse_basic", "refuse_calls", "refuse_values"] {
        let src = std::fs::read_to_string(dir.join(format!("{name}.sq"))).unwrap().replace("\r\n", "\n");
        let work = common::program("t.sq", &src);
        let o = common::siq_in(&work, &["check", "--brief", "t.sq"]);
        let _ = std::fs::remove_dir_all(&work);
        let got = format!("{}{}", o.stdout, o.stderr).replace("\r\n", "\n");
        let path = dir.join(format!("{name}.expected"));
        if bless {
            std::fs::write(&path, &got).unwrap();
            continue;
        }
        let want = std::fs::read_to_string(&path).unwrap().replace("\r\n", "\n");
        assert_eq!(got.trim_end(), want.trim_end(), "{name}");
    }
}
