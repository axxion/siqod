//! 6.5: contracts proved at compile time (`siq topic contracts`, `selfhost/src/contracts.sq`). `siq check --contracts` lists what the prover
//! found for each `requires` and `ensures`; a proved one has no test in the code the compiler writes, a disproved one is an error with the
//! integers that break it, the rest stay run-time checks as before. The prover must never be wrong, so the last test runs generated
//! programs twice, as they are and with every test kept (`--opt=...,keep_contracts`), on many inputs, and fails if a contract the
//! prover proved ever fails, or if the two runs differ in any way.

mod common;

use common::json;

#[derive(Debug, Clone)]
struct Verdict {
    f: String,
    kind: String,
    index: i64,
    status: String,
    why: String,
}

fn field(v: &json::Value, k: &str) -> String {
    v.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string()
}

/// `siq check --json` of `src`: the verdicts for its contracts and the codes of its errors.
fn verdicts(src: &str) -> (Vec<Verdict>, Vec<String>) {
    let dir = common::program("t.sq", src);
    let o = common::siq_in(&dir, &["check", "--json", "t.sq"]);
    let _ = std::fs::remove_dir_all(&dir);
    let v = json::parse(o.stdout.trim()).unwrap_or_else(|| panic!("no JSON:\n{}{}", o.stdout, o.stderr));
    let file = &v.as_array().unwrap()[0];
    let mut out = vec![];
    for c in file.get("contracts").and_then(|c| c.as_array()).unwrap_or(&[]) {
        out.push(Verdict {
            f: field(c, "fn"),
            kind: field(c, "kind"),
            index: c.get("index").and_then(|x| x.as_i64()).unwrap_or(0),
            status: field(c, "status"),
            why: if c.get("counterexample").is_some() { field(c, "counterexample") } else { field(c, "reason") },
        });
    }
    let mut errs = vec![];
    for d in file.get("diagnostics").and_then(|d| d.as_array()).unwrap_or(&[]) {
        if field(d, "severity") == "error" {
            errs.push(format!("{}: {}", field(d, "code"), field(d, "msg")));
        }
    }
    (out, errs)
}

fn status(vs: &[Verdict], f: &str, kind: &str, index: i64) -> String {
    vs.iter().find(|v| v.f == f && v.kind == kind && v.index == index).map_or("missing".to_string(), |v| v.status.clone())
}

const STRAIGHT: &str = "fn inc(n: Int) -> Int
    requires n >= 0
    requires n < 1000
    ensures |r| r > n
    ensures |r| r <= n + 1
{
    n + 1
}
fn clamp3(x: Int, lo: Int, hi: Int) -> Int
    requires lo <= hi
    ensures |r| r >= lo and r <= hi
{
    if x < lo {
        return lo
    }
    if x > hi {
        return hi
    }
    x
}
fn plus_one(x: Int) -> Int
    ensures |r| r == x + 1 or r == 0
{
    x + 1
}
fn square(x: Int) -> Int
    ensures |r| r >= 0
{
    x * x
}
fn sum2(a: Int, b: Int) -> Int
    ensures |r| r == a + b and r - a == b
{
    let s = a + b
    s
}
fn main() {
    print(\"{inc(3)} {clamp3(5, 1, 3)} {plus_one(1)} {square(3)} {sum2(1, 2)}\")
}
";

#[test]
fn straight_line_integer_contracts_are_proved_and_the_rest_stay_runtime() {
    let (vs, errs) = verdicts(STRAIGHT);
    assert!(errs.is_empty(), "{errs:?}");
    for (f, kind, i, want) in [
        ("inc", "ensures", 1, "proved"),
        ("inc", "ensures", 2, "proved"),
        ("inc", "requires", 1, "proved"),
        ("inc", "requires", 2, "proved"),
        ("clamp3", "ensures", 1, "proved"),
        ("clamp3", "requires", 1, "proved"),
        ("plus_one", "ensures", 1, "proved"),
        // `x * x` is not a linear term: the prover cannot tell its sign.
        ("square", "ensures", 1, "runtime"),
        ("sum2", "ensures", 1, "proved"),
    ] {
        assert_eq!(status(&vs, f, kind, i), want, "{kind} {i} of {f}: {vs:?}");
    }
}

#[test]
fn a_proved_contract_has_no_test_in_the_code_and_the_program_prints_the_same() {
    let dir = common::program("t.sq", STRAIGHT);
    let plain = common::siq_in(&dir, &["sir", "t.sq", "--opt=none"]);
    let kept = common::siq_in(&dir, &["sir", "t.sq", "--opt=keep_contracts"]);
    let run = common::siq_in(&dir, &["run", "t.sq"]);
    let run_kept = common::siq_in(&dir, &["run", "t.sq", "--opt=fold,params,branch,cfg,dce,sroa,loop,pure,memo,keep_contracts"]);
    let _ = std::fs::remove_dir_all(&dir);
    for gone in ["ensures #1 of `inc`", "ensures #2 of `inc`", "requires #1 of `inc`", "ensures #1 of `clamp3`", "requires #1 of `clamp3`", "ensures #1 of `plus_one`"] {
        assert!(!plain.stdout.contains(gone), "{gone} is still in the code");
        assert!(kept.stdout.contains(gone), "{gone} is not in the code written with every test kept");
    }
    assert!(plain.stdout.contains("ensures #1 of `square`"), "an unproved contract stays");
    assert_eq!(run.status, 0, "{}", run.stderr);
    assert_eq!(run.stdout, run_kept.stdout);
    assert_eq!(run.stdout.trim(), "4 3 2 9 3");
}

#[test]
fn a_disproved_contract_is_an_error_with_integers_that_break_it() {
    let src = "fn bad(a: Int, b: Int) -> Int
    requires a > 0
    ensures |r| r > a
{
    a - b
}
fn main() {
    print(\"{bad(1, 0 - 1)}\")
}
";
    let (vs, errs) = verdicts(src);
    assert_eq!(status(&vs, "bad", "ensures", 1), "disproved", "{vs:?}");
    let v = vs.iter().find(|v| v.f == "bad" && v.kind == "ensures").unwrap();
    assert!(v.why.contains("a = 1") && v.why.contains("b = 0"), "{}", v.why);
    assert!(errs.iter().any(|e| e.starts_with("E0518")), "{errs:?}");
    // The listing says the same.
    let dir = common::program("t.sq", src);
    let o = common::siq_in(&dir, &["check", "--contracts", "t.sq"]);
    let _ = std::fs::remove_dir_all(&dir);
    assert!(o.stdout.contains("disproved `ensures` 1 of `bad` for a = 1, b = 0"), "{}", o.stdout);
    assert!(o.stdout.contains("contracts: 1 proved, 1 disproved, 0 left as run-time checks"), "{}", o.stdout);
    assert_eq!(o.status, 1);
}

#[test]
fn the_contract_s_own_overflow_keeps_it_at_run_time() {
    // `r * 2 - x` can overflow where `x` is large: removing the test would turn a panic into a result.
    let src = "fn twice(x: Int) -> Int
    requires x >= 0
    ensures |r| r * 2 - x == x
{
    x
}
fn main() {
    print(\"{twice(4)}\")
}
";
    let (vs, errs) = verdicts(src);
    assert!(errs.is_empty(), "{errs:?}");
    assert_ne!(status(&vs, "twice", "ensures", 1), "proved", "{vs:?}");
}

#[test]
fn calls_and_loops() {
    let src = "fn pos(i: Int) -> Int
    requires i >= 0
    ensures |r| r > i
{
    i + 1
}
fn safe(a: Int, b: Int) -> Int
    requires a >= b
    ensures |r| r >= 0
{
    a - b
}
fn sum_to(n: Int) -> Int
    requires n >= 0
    ensures |r| r >= 0
{
    var t = 0
    for i in 0..n {
        t += pos(i)
    }
    n
}
fn countdown(n: Int) -> Int
    requires n >= 0
    ensures |r| r <= 0
{
    var k = n
    while k > 0 {
        k -= 1
    }
    k
}
fn use_safe(x: Int) -> Int
    requires x >= 3
    ensures |r| r >= 0
{
    let y = safe(x, 2)
    y + pos(y)
}
fn unsure(x: Int) -> Int {
    safe(x, 0)
}
fn main() {
    print(\"{sum_to(3)} {countdown(4)} {use_safe(5)} {unsure(1)}\")
}
";
    let (vs, errs) = verdicts(src);
    assert!(errs.is_empty(), "{errs:?}");
    for (f, kind, i, want) in [
        // The loop variable is in its range, which is all `pos` asks.
        ("pos", "requires", 1, "proved"),
        ("pos", "ensures", 1, "proved"),
        ("sum_to", "ensures", 1, "proved"),
        ("countdown", "ensures", 1, "proved"),
        // `safe(x, 2)` with `x >= 3`, and `safe(x, 0)` with nothing known about `x`.
        ("safe", "requires", 1, "runtime"),
        ("use_safe", "ensures", 1, "proved"),
    ] {
        assert_eq!(status(&vs, f, kind, i), want, "{kind} {i} of {f}: {vs:?}");
    }
    let (out, _) = common::interp_full(src, &[]).unwrap();
    assert_eq!(out.trim(), "3 0 7 1");
}

// ------------------------------------------------------------------------------------------------ 6.5b: match, `?`, break, `/` and `%`

const JUMPS: &str = "fn m1(x: Int) -> Int
    requires x >= 0
    requires x < 3
    ensures |r| r >= 5 and r <= 20
{
    match x {
        0 => 10,
        1 => 20,
        _ => 5,
    }
}
fn m2(x: Int) -> Int
    ensures |r| r >= 0
{
    match x {
        n if n < 0 => 0 - n,
        n => n,
    }
}
fn m3(x: Int) -> Int
    requires x >= 0 and x <= 9
    ensures |r| r >= 0 and r <= 2
{
    let k = match x {
        0..=3 => 0,
        4..=6 => 1,
        _ => 2,
    }
    k
}
fn m4(x: Int) -> Int
    ensures |r| r >= 0
{
    match x {
        0 => 10,
        1 => 20,
        _ => x,
    }
}
fn at_most(k: Int) -> Int
    requires k >= 0 and k <= 5
{
    k
}
fn b1(n: Int) -> Int
    requires n >= 0
    ensures |r| r == n
{
    for i in 0..n {
        if i > 5 {
            break
        }
        let _x = at_most(i)
    }
    n
}
fn w1(n: Int) -> Int
    requires n >= 0
    ensures |r| r >= 10
{
    var k = n
    while k < 10 {
        if k == 3 {
            break
        }
        k += 1
    }
    k
}
fn w2(n: Int) -> Int
    requires n >= 0
    ensures |r| r >= 10
{
    var k = n
    while k < 10 {
        k += 1
    }
    k
}
fn r1(n: Int) -> Int
    requires n >= 0
    ensures |r| r >= -1 and r <= 3
{
    for i in 0..n {
        if i == 3 {
            return i
        }
    }
    -1
}
fn r2(n: Int) -> Int
    requires n >= 0
    ensures |r| r <= 3
{
    for i in 0..n {
        return i + 10
    }
    0
}
fn k1(x: Int) -> Int
    ensures |r| r > 5
{
    let _y = if x > 0 {
        return 1
    } else {
        10
    }
    10
}
fn main() {
    print(\"{m1(1)} {m2(0 - 4)} {m3(5)} {m4(7)} {b1(8)} {w1(0)} {w2(0)} {r1(9)} {r2(0)}\")
}
";

#[test]
fn match_break_and_return_in_a_loop_are_followed() {
    let (vs, errs) = verdicts(JUMPS);
    for (f, kind, i, want) in [
        ("m1", "ensures", 1, "proved"),
        ("m2", "ensures", 1, "proved"),
        ("m3", "ensures", 1, "proved"),
        // The last arm takes every other value, negative ones too.
        ("m4", "ensures", 1, "disproved"),
        // The calls in a loop with a `break` prove what `at_most` asks (the loop variable is in range, and `i > 5` ended the run).
        ("at_most", "requires", 1, "proved"),
        ("b1", "ensures", 1, "proved"),
        // A `break` leaves the loop where the condition may still hold: no fact about `k` is known after it.
        ("w1", "ensures", 1, "runtime"),
        ("w2", "ensures", 1, "proved"),
        ("r1", "ensures", 1, "proved"),
        ("r2", "ensures", 1, "runtime"),
        // `return 1` ends the function there: the `ensures` is checked on that path, not on the `10` after it.
        ("k1", "ensures", 1, "disproved"),
    ] {
        assert_eq!(status(&vs, f, kind, i), want, "{kind} {i} of {f}: {vs:?}");
    }
    let m4 = vs.iter().find(|v| v.f == "m4").unwrap();
    assert!(m4.why.contains("x = -1"), "{}", m4.why);
    assert_eq!(errs.iter().filter(|e| e.starts_with("E0518")).count(), 2, "{errs:?}");
}

#[test]
fn a_proved_contract_through_match_and_loops_is_dropped_from_the_code_and_an_unproved_one_stays() {
    let src = JUMPS.replace("fn k1(x: Int) -> Int\n    ensures |r| r > 5\n", "fn k1(x: Int) -> Int\n    ensures |r| r > 0\n").replace("fn m4(x: Int) -> Int\n    ensures |r| r >= 0\n", "fn m4(x: Int) -> Int\n    ensures |r| r >= -100\n");
    let src = src.replace("    requires x >= 0 and x <= 9\n    ensures |r| r >= 0 and r <= 2\n", "    requires x >= 0 and x <= 9\n    ensures |r| r >= 0 and r <= 2\n").replace("        _ => x,\n", "        _ => 7,\n");
    let dir = common::program("t.sq", &src);
    let plain = common::siq_in(&dir, &["sir", "t.sq", "--opt=none"]);
    let kept = common::siq_in(&dir, &["sir", "t.sq", "--opt=keep_contracts"]);
    let run = common::siq_in(&dir, &["run", "t.sq"]);
    let run_kept = common::siq_in(&dir, &["run", "t.sq", "--opt=fold,params,branch,cfg,dce,sroa,loop,pure,memo,keep_contracts"]);
    let _ = std::fs::remove_dir_all(&dir);
    for gone in ["ensures #1 of `m1`", "ensures #1 of `m2`", "ensures #1 of `m3`", "requires #1 of `at_most`", "ensures #1 of `r1`", "ensures #1 of `b1`", "ensures #1 of `w2`", "ensures #1 of `m4`", "ensures #1 of `k1`"] {
        assert!(!plain.stdout.contains(gone), "{gone} is still in the code:\n{}", plain.stderr);
        assert!(kept.stdout.contains(gone), "{gone} is not in the code written with every test kept");
    }
    for stays in ["ensures #1 of `w1`", "ensures #1 of `r2`"] {
        assert!(plain.stdout.contains(stays), "{stays} was taken out without a proof");
    }
    assert_eq!(run.status, run_kept.status, "{}{}", run.stderr, run_kept.stderr);
    assert_eq!(run.stdout, run_kept.stdout);
}

#[test]
fn question_mark_bodies_are_followed_and_prove_the_requires_of_their_calls() {
    let src = "fn needs(n: Int) -> Int
    requires n > 0
{
    n
}
fn loose(n: Int) -> Int
    requires n > 0
{
    n
}
fn parse(a: Int) -> Res[Int, Str] {
    if a > 100 {
        return err(\"big\")
    }
    ok(a)
}
fn t1(a: Int) -> Res[Int, Str]
    requires a > 0
{
    let v = parse(a)?
    ok(needs(a) + v)
}
fn t2(a: Int) -> Res[Int, Str] {
    let v = parse(a)?
    ok(loose(a) + v)
}
fn t3(a: Int) -> Res[Int, Str]
    ensures |r| a > 0
{
    let v = parse(a)?
    ok(v)
}
fn main() {
    let _a = t1(3)
    let _b = t2(4)
    let _c = t3(5)
}
";
    let (vs, errs) = verdicts(src);
    assert!(errs.is_empty(), "{errs:?}");
    assert_eq!(status(&vs, "needs", "requires", 1), "proved", "{vs:?}");
    // `a` may be anything in `t2`.
    assert_eq!(status(&vs, "loose", "requires", 1), "runtime", "{vs:?}");
    assert_eq!(status(&vs, "t1", "requires", 1), "proved", "{vs:?}");
    // The error path of `?` ends the function where `a > 0` was not shown: the `ensures` is not proved, and no counterexample is named.
    assert_eq!(status(&vs, "t3", "ensures", 1), "runtime", "{vs:?}");
    let dir = common::program("t.sq", src);
    let plain = common::siq_in(&dir, &["sir", "t.sq", "--opt=none"]);
    let _ = std::fs::remove_dir_all(&dir);
    assert!(!plain.stdout.contains("requires #1 of `needs`"), "the proved requires is still in the code");
    assert!(plain.stdout.contains("requires #1 of `loose`"), "an unproved requires was taken out");
}

#[test]
fn division_and_remainder_by_a_constant() {
    let src = "fn d1(x: Int) -> Int
    requires x >= 0
    ensures |r| r >= 0 and r <= x
{
    x / 2
}
fn d2(x: Int) -> Int
    ensures |r| r >= 0 and r < 5
{
    (x % 5 + 5) % 5
}
fn d3(x: Int) -> Int
    ensures |r| r * 2 + x % 2 == x
{
    x / 2
}
fn d8(x: Int) -> Int
    requires x >= 0
    ensures |r| r >= 1
{
    x % 10 + 1
}
fn d9(x: Int) -> Int
    ensures |r| r <= 4 and r >= -4
{
    x % 5
}
fn main() {
    print(\"{d1(9)} {d2(0 - 7)} {d3(0 - 9)} {d8(3)} {d9(0 - 8)}\")
}
";
    let (vs, errs) = verdicts(src);
    assert!(errs.is_empty(), "{errs:?}");
    for f in ["d1", "d2", "d3", "d8", "d9"] {
        assert_eq!(status(&vs, f, "ensures", 1), "proved", "ensures of {f}: {vs:?}");
    }
    let (out, _) = common::interp_full(src, &[]).unwrap();
    assert_eq!(out.trim(), "4 3 -4 4 -3");
}

#[test]
fn what_the_prover_leaves_out_is_never_a_reason_to_disprove() {
    // The right side of `and` runs only where the left one is true: its call proves nothing about `a` for the other values.
    let src = "fn f(x: Int) -> Int
    requires x > 0
{
    x
}
fn h(a: Int) -> Int
    ensures |r| a > 0
{
    let b = a > 5 and f(a) > 0
    if b {
        return 1
    }
    0
}
fn g(a: Int) -> Int
    ensures |r| a > 0
{
    let b = a <= 5 or f(a) > 0
    if b {
        return 1
    }
    0
}
fn u(x: Int) -> Int
    requires x.pow(2) > 0
    ensures |r| r != 0
{
    x
}
fn main() {
    print(\"{h(7)} {g(7)} {u(3)}\")
}
";
    let (vs, errs) = verdicts(src);
    // `h(0)` returns 0 with `a == 0`: the contract is false, and it is not proved.
    assert_eq!(status(&vs, "h", "ensures", 1), "disproved", "{vs:?}");
    assert_eq!(status(&vs, "g", "ensures", 1), "disproved", "{vs:?}");
    // A `requires` the prover cannot write down (a method call) may exclude the integers it would name: no error for `u`.
    assert_ne!(status(&vs, "u", "ensures", 1), "proved", "{vs:?}");
    assert_ne!(status(&vs, "u", "ensures", 1), "disproved", "{vs:?}");
    assert_eq!(errs.iter().filter(|e| e.starts_with("E0518")).count(), 2, "{errs:?}");
}

/// Runs `body` on the counterexample `why` of a disproved `ensures`: the body must not stop, the `requires` must hold, and the contract must
/// fail (or its own evaluation stop the program, which a test that kept it would report as a failure too).
fn assert_cex(who: &str, params: &[String], body: &str, reqs: &[String], ens: &str, why: &str) {
    let vals = cex_values(why, params);
    let mut t = String::from("fn id(x: Int) -> Int {
    x
}
");
    t.push_str(&format!("fn nc({}) -> Int {{
{body}
}}
", params.iter().map(|p| format!("{p}: Int")).collect::<Vec<_>>().join(", ")));
    let lets: String = params.iter().zip(vals.iter()).map(|(p, x)| format!("    let {p} = id({x})
")).collect();
    let asserts: String = reqs.iter().map(|q| format!("    assert {q}
")).collect();
    let args = params.join(", ");
    t.push_str(&format!("test \"body\" {{
{lets}    let _r = nc({args})
}}
"));
    t.push_str(&format!("test \"reqs\" {{
{lets}{asserts}}}
"));
    t.push_str(&format!("test \"breaks\" {{
{lets}    let r = nc({args})
    assert not ({ens})
}}
"));
    let ran = run_tests(&t, &[]);
    assert!(ran[0].1.ok, "{who}: the body stops on the counterexample `{why}`: {}
{t}", ran[0].1.error);
    assert!(ran[1].1.ok || ran[1].1.error.contains("overflow"), "{who}: `{why}` does not satisfy the requires: {}
{t}", ran[1].1.error);
    assert!(ran[2].1.ok || ran[2].1.error.contains("overflow"), "{who}: `{why}` does not break the contract: {}
{t}", ran[2].1.error);
}

struct Case {
    name: &'static str,
    params: &'static str,
    reqs: &'static [&'static str],
    ens: &'static str,
    body: &'static str,
    /// The verdict of the `ensures`.
    want: &'static str,
}

/// The cases as functions with their contracts (all over `Int`): each verdict is the wanted one, and the counterexample of each disproved
/// `ensures` is run on the function without its contracts, where it must break the contract and not stop the body.
fn judge(cases: &[Case]) {
    let mut src = String::new();
    for c in cases {
        src.push_str(&format!("fn {}({}) -> Int\n", c.name, c.params));
        for q in c.reqs {
            src.push_str(&format!("    requires {q}\n"));
        }
        src.push_str(&format!("    ensures |r| {}\n{{\n{}\n}}\n", c.ens, c.body));
    }
    src.push_str("fn main() {}\n");
    let (vs, _) = verdicts(&src);
    for c in cases {
        assert_eq!(status(&vs, c.name, "ensures", 1), c.want, "ensures of {}: {vs:?}\n{src}", c.name);
        if c.want == "disproved" {
            let v = vs.iter().find(|v| v.f == c.name && v.kind == "ensures").unwrap();
            let params: Vec<String> = c.params.split(',').map(|p| p.split(':').next().unwrap().trim().to_string()).collect();
            let reqs: Vec<String> = c.reqs.iter().map(|q| q.to_string()).collect();
            assert_cex(c.name, &params, c.body, &reqs, c.ens, &v.why);
        }
    }
}

#[test]
fn abs_min_max_clamp_and_conversions_are_exact_and_counterexamples_name_them() {
    judge(&[
        Case { name: "a1", params: "x: Int", reqs: &[], ens: "r >= 0", body: "    x.abs()", want: "proved" },
        Case { name: "a2", params: "x: Int", reqs: &[], ens: "r > 0", body: "    x.abs()", want: "disproved" },
        Case { name: "a3", params: "x: Int", reqs: &[], ens: "r == x or r == 0 - x", body: "    abs(x)", want: "proved" },
        Case { name: "a4", params: "x: Int", reqs: &[], ens: "r >= x", body: "    math.abs(x)", want: "proved" },
        Case { name: "a5", params: "x: Int", reqs: &[], ens: "r > x", body: "    x.abs()", want: "disproved" },
        Case { name: "a6", params: "x: Int", reqs: &[], ens: "r != 7", body: "    x.abs()", want: "disproved" },
        Case { name: "m1", params: "a: Int, b: Int", reqs: &[], ens: "r <= a and r <= b and (r == a or r == b)", body: "    a.min(b)", want: "proved" },
        Case { name: "m2", params: "a: Int, b: Int", reqs: &[], ens: "r >= a and r >= b and (r == a or r == b)", body: "    max(a, b)", want: "proved" },
        Case { name: "m3", params: "a: Int, b: Int", reqs: &[], ens: "r == b", body: "    math.min(a, b)", want: "disproved" },
        Case { name: "m4", params: "a: Int, b: Int", reqs: &[], ens: "r < b", body: "    a.max(b)", want: "disproved" },
        Case { name: "m5", params: "a: Int, b: Int", reqs: &[], ens: "r <= a", body: "    a.max(b)", want: "disproved" },
        Case { name: "c1", params: "x: Int, lo: Int, hi: Int", reqs: &["lo <= hi"], ens: "r >= lo and r <= hi", body: "    x.clamp(lo, hi)", want: "proved" },
        Case { name: "c2", params: "x: Int, lo: Int, hi: Int", reqs: &["lo <= hi"], ens: "r >= lo and r <= hi", body: "    math.clamp(x, lo, hi)", want: "proved" },
        Case { name: "c3", params: "x: Int, lo: Int, hi: Int", reqs: &["lo <= hi"], ens: "r == x", body: "    x.clamp(lo, hi)", want: "disproved" },
        // Without `lo <= hi` the method of `Int` answers `lo` for `x < lo`: not within `lo..=hi`.
        Case { name: "c4", params: "x: Int, lo: Int, hi: Int", reqs: &[], ens: "r >= lo and r <= hi", body: "    x.clamp(lo, hi)", want: "disproved" },
        // The library's `clamp` stops the program where `lo > hi`, so the contract holds on every run that gets to it.
        Case { name: "c5", params: "x: Int, lo: Int, hi: Int", reqs: &[], ens: "r >= lo and r <= hi", body: "    math.clamp(x, lo, hi)", want: "proved" },
        // `x.to[I32]()` is `x` where it fits, and stops the program where it does not.
        Case { name: "t1", params: "x: Int", reqs: &[], ens: "r == x", body: "    x.to[I32]().to[Int]()", want: "proved" },
        Case { name: "t2", params: "x: Int", reqs: &[], ens: "r <= 2147483647 and r >= -2147483648", body: "    x.to[I32]().to[Int]()", want: "proved" },
        Case { name: "t3", params: "x: Int", reqs: &[], ens: "r < 100", body: "    x.to[U8]().to[Int]()", want: "disproved" },
        Case { name: "t4", params: "x: Int", reqs: &[], ens: "r <= 255", body: "    x.to[U8]().to[Int]()", want: "proved" },
        Case { name: "t5", params: "x: Int", reqs: &[], ens: "r == x + 1", body: "    x.to[I8]().to[Int]() + 2", want: "disproved" },
        // `U64` has no range the prover follows: the conversion stays a test.
        Case { name: "t6", params: "x: Int", reqs: &[], ens: "r >= 0", body: "    x.to[U64]().to[Int]()", want: "runtime" },
    ]);
}

#[test]
fn the_contracts_own_evaluation_is_part_of_what_must_be_shown() {
    // `r.abs()` traps for the least `Int`, `a / b` for the least over -1: a contract that says them is not proved, with the test removed
    // the program would not stop where it does with it. (`Int` is `-M - 1 ..= M` for a `M` the prover does not know: a bound written
    // with the real least value says nothing about it, so `a > 0 - 1000000` is what keeps `a` from the least value here.)
    let src = format!(
        "fn g(x: Int) -> Int
    ensures |r| r.abs() >= 0
{{
    x
}}
fn h(x: Int) -> Int
    requires x.abs() >= 0
{{
    x
}}
fn q(a: Int, b: Int) -> Int
    requires b != 0
    ensures |r| a / b > 0 or true
{{
    0
}}
fn q2(a: Int, b: Int) -> Int
    requires b != 0
    requires a > 0 - 1000000
    ensures |r| a / b > 0 or true
{{
    0
}}
fn p(a: Int, b: Int) -> Int
    requires b != 0
    ensures |r| a % b >= 0 or true
{{
    0
}}
fn s(x: Int) -> Int
    ensures |r| x.min(3) <= 3
{{
    0
}}
fn mx(x: Int, y: Int) -> Int
    ensures |r| (x + 1).max(y) >= y
{{
    0
}}
fn id(x: Int) -> Int {{
    x
}}
fn main() {{
    print(g(id(1)) + h(id(1)) + q(id(1), id(1)) + q2(id(1), id(1)) + p(id(1), id(1)) + s(id(1)) + mx(id(1), id(1)))
}}
"
    );
    let (vs, errs) = verdicts(&src);
    assert!(errs.is_empty(), "{errs:?}");
    assert_ne!(status(&vs, "g", "ensures", 1), "proved", "{vs:?}");
    assert_ne!(status(&vs, "h", "requires", 1), "proved", "{vs:?}");
    assert_ne!(status(&vs, "q", "ensures", 1), "proved", "{vs:?}");
    // With `a` known not to be the least value the quotient fits.
    assert_eq!(status(&vs, "q2", "ensures", 1), "proved", "{vs:?}");
    // `%` by -1 gives 0 and does not stop: nothing to show.
    assert_eq!(status(&vs, "p", "ensures", 1), "proved", "{vs:?}");
    assert_eq!(status(&vs, "s", "ensures", 1), "proved", "{vs:?}");
    // `x + 1` may overflow: the contract's own `+` is not shown not to.
    assert_ne!(status(&vs, "mx", "ensures", 1), "proved", "{vs:?}");
    // The program, as built and with every test kept, ends the same way.
    let (out, _) = common::interp_full(&src, &[]).unwrap();
    assert_eq!(out.trim(), "2");
    let (out2, _) = common::interp_full(&src, &["--opt=keep_contracts"]).unwrap();
    assert_eq!(out2.trim(), "2");
}

#[test]
fn quotients_remainders_and_products_can_be_named_in_a_counterexample() {
    judge(&[
        // By a constant (it was `runtime`: the quotient is not an input).
        Case { name: "d1", params: "x: Int", reqs: &[], ens: "r * 2 == x", body: "    x / 2", want: "disproved" },
        Case { name: "d2", params: "x: Int", reqs: &[], ens: "r >= 0", body: "    x / 2", want: "disproved" },
        Case { name: "d3", params: "x: Int", reqs: &[], ens: "r == x", body: "    x / 2 * 2", want: "disproved" },
        Case { name: "d4", params: "x: Int", reqs: &[], ens: "r >= 0", body: "    x % 5", want: "disproved" },
        Case { name: "d5", params: "x: Int", reqs: &[], ens: "r > 0 - 5 and r < 5", body: "    x % 5", want: "proved" },
        // By a variable.
        Case { name: "v1", params: "a: Int, b: Int", reqs: &[], ens: "r >= 0", body: "    a / b", want: "disproved" },
        Case { name: "v2", params: "a: Int, b: Int", reqs: &["b != 0"], ens: "r * b <= a", body: "    a / b", want: "disproved" },
        Case { name: "v3", params: "a: Int, b: Int", reqs: &["b > 0"], ens: "r > a", body: "    a / b", want: "disproved" },
        Case { name: "v4", params: "a: Int, b: Int", reqs: &[], ens: "r == 0", body: "    a % b", want: "disproved" },
        Case { name: "v5", params: "a: Int, b: Int", reqs: &["b > 0", "a >= 0"], ens: "r >= 0 and r <= a", body: "    a / b", want: "proved" },
        Case { name: "v6", params: "a: Int, b: Int", reqs: &["b > 0", "a >= 0"], ens: "r >= 0 and r < b", body: "    a % b", want: "proved" },
        Case { name: "v7", params: "a: Int, b: Int", reqs: &["b > 0"], ens: "r > 0 - b and r < b", body: "    a % b", want: "proved" },
        Case { name: "v8", params: "a: Int, b: Int", reqs: &["b > 0"], ens: "r >= 0", body: "    a % b", want: "disproved" },
        Case { name: "v9", params: "a: Int, b: Int", reqs: &[], ens: "r != 3", body: "    a / (b - 1)", want: "disproved" },
        // A product of two unknowns.
        Case { name: "p1", params: "a: Int, b: Int", reqs: &[], ens: "r >= 0", body: "    a * b", want: "disproved" },
        Case { name: "p2", params: "a: Int, b: Int", reqs: &[], ens: "r == b * a", body: "    a * b", want: "proved" },
        Case { name: "p3", params: "a: Int, b: Int", reqs: &["a > 0", "b > 0"], ens: "r > a * b", body: "    a * b", want: "disproved" },
        Case { name: "p4", params: "a: Int, b: Int", reqs: &[], ens: "r != 12", body: "    a * b", want: "disproved" },
    ]);
}

#[test]
fn a_match_on_two_values_says_exactly_when_an_arm_runs() {
    judge(&[
        Case { name: "t1", params: "x: Int, y: Int", reqs: &[], ens: "r >= 1 and r <= 3", body: "    match (x, y) {\n        (0, _) => 1\n        (_, 0) => 2\n        _ => 3\n    }", want: "proved" },
        Case { name: "t2", params: "x: Int, y: Int", reqs: &[], ens: "r == x", body: "    match (x, y) {\n        (0, _) => x\n        _ => x + y\n    }", want: "disproved" },
        Case { name: "t3", params: "x: Int, y: Int", reqs: &[], ens: "r == x + y", body: "    match (x, y) {\n        (0, _) => y\n        (_, 0) => x\n        _ => x + y\n    }", want: "proved" },
        Case { name: "t4", params: "x: Int, y: Int", reqs: &[], ens: "r >= x and r >= y", body: "    match (x, y) {\n        (a, b) if a > b => a\n        (_, b) => b\n    }", want: "proved" },
        Case { name: "t5", params: "x: Int, y: Int", reqs: &[], ens: "r > x", body: "    match (x, y) {\n        (a, b) if a > b => a\n        (_, b) => b\n    }", want: "disproved" },
        Case { name: "t6", params: "x: Int, y: Int", reqs: &[], ens: "r == 0", body: "    match (x, y) {\n        (0, _) | (_, 0) => 0\n        _ => 1\n    }", want: "disproved" },
        Case { name: "t7", params: "x: Int, y: Int", reqs: &[], ens: "r <= 1", body: "    match (x, y) {\n        (0, _) | (_, 0) => 0\n        _ => 1\n    }", want: "proved" },
        Case { name: "t8", params: "x: Int, y: Int", reqs: &[], ens: "r == y", body: "    match (x, y) {\n        (1..=5, n) => n\n        (_, 0) => 0\n        (_, n) => n + 1\n    }", want: "disproved" },
        Case { name: "t9", params: "x: Int, y: Int", reqs: &["y > 0 - 1000", "y < 1000"], ens: "r <= y + 1 and r >= y", body: "    match (x, y) {\n        (1..=5, n) => n\n        (_, 0) => 0\n        (_, n) => n + 1\n    }", want: "proved" },
        // A part the prover knows nothing of (a call): the contract is not decided, nothing is named.
        Case { name: "t11", params: "x: Int, y: Int", reqs: &[], ens: "r == 5", body: "    match (x, y.pow(2)) {\n        (_, 0) => 1\n        _ => 2\n    }", want: "runtime" },
    ]);
}

#[test]
fn a_user_function_or_module_named_like_the_library_is_not_the_library() {
    // A function of the program, a method of a type of the program, a function of another module of the package.
    let src = "struct Sq {
    n: Int
}
impl Sq {
    fn abs(self) -> Int {
        self.n + 100
    }
    fn min(self, o: Int) -> Int {
        self.n + o
    }
}
fn clamp(x: Int, lo: Int, hi: Int) -> Int {
    x + lo + hi
}
fn max(a: Int, b: Int) -> Int {
    a + b
}
fn f1(s: Sq) -> Int
    ensures |r| r >= 0
{
    s.abs()
}
fn f2(s: Sq, k: Int) -> Int
    ensures |r| r <= k
{
    s.min(k)
}
fn f3(x: Int, lo: Int, hi: Int) -> Int
    requires lo <= hi
    ensures |r| r >= lo and r <= hi
{
    clamp(x, lo, hi)
}
fn f4(a: Int, b: Int) -> Int
    ensures |r| r >= a and r >= b
{
    max(a, b)
}
fn main() {
    print(f1(Sq { n: 1 }) + f2(Sq { n: 1 }, 5) + f3(1, 0, 2) + f4(1, 2))
}
";
    let (vs, errs) = verdicts(src);
    for f in ["f1", "f2", "f3", "f4"] {
        assert_ne!(status(&vs, f, "ensures", 1), "proved", "{f} is not the library's function: {vs:?}\n{errs:?}");
        assert_ne!(status(&vs, f, "ensures", 1), "disproved", "{f}: nothing is known of the body: {vs:?}");
    }
    // The same through a module of the package that has the names.
    let dir = common::program(
        "t.sq",
        "use util
fn g1(x: Int) -> Int
    ensures |r| r >= 0
{
    util.abs(x)
}
fn g2(a: Int, b: Int) -> Int
    ensures |r| r <= a
{
    util.min(a, b)
}
fn main() {
    print(g1(1) + g2(1, 2))
}
",
    );
    std::fs::write(dir.join("util.sq"), "pub fn abs(x: Int) -> Int {\n    x - 1000\n}\npub fn min(a: Int, b: Int) -> Int {\n    a + b\n}\n").unwrap();
    let o = common::siq_in(&dir, &["check", "--json", "t.sq"]);
    let _ = std::fs::remove_dir_all(&dir);
    let v = json::parse(o.stdout.trim()).unwrap_or_else(|| panic!("no JSON:\n{}{}", o.stdout, o.stderr));
    let file = &v.as_array().unwrap()[0];
    let mut seen = 0;
    for c in file.get("contracts").and_then(|c| c.as_array()).unwrap_or(&[]) {
        assert_eq!(field(c, "status"), "runtime", "{}: {c:?}", field(c, "fn"));
        seen += 1;
    }
    assert!(seen >= 2, "the contracts of the package program were not listed: {}", o.stdout);
}

// ------------------------------------------------------------------------------------------------ the differential test

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        self.0 >> 33
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
    fn pick<'a, T>(&mut self, xs: &'a [T]) -> &'a T {
        &xs[self.below(xs.len())]
    }
}

fn expr(r: &mut Rng, vars: &[String]) -> String {
    let mut s = String::new();
    let n = 1 + r.below(3);
    for i in 0..n {
        let v = r.pick(vars).clone();
        let w = r.pick(vars).clone();
        let t = match r.below(26) {
            0 | 1 => format!("2 * {v}"),
            2 | 3 => format!("(0 - {v})"),
            // The library's `abs`, `min`, `max` and `clamp` (as methods, as names of the prelude and of `math`), a conversion, a product.
            4 => format!("{v}.abs()"),
            5 => format!("{v}.min({w})"),
            6 => format!("{v}.max({w})"),
            7 => format!("{}({v}, {w})", r.pick(&["min", "max", "math.min", "math.max"])),
            8 => format!("{}({v})", r.pick(&["abs", "math.abs"])),
            9 => format!("{v}.clamp({w}.min({v}), {w}.max({v}))"),
            10 => format!("({v} % 1000).to[I32]().to[Int]()"),
            _ => v,
        };
        if i > 0 {
            s.push_str(if r.below(2) == 0 { " + " } else { " - " });
        }
        s.push_str(&t);
    }
    match r.below(6) {
        0 => s.push_str(&format!(" + {}", r.below(4))),
        1 => s.push_str(&format!(" - {}", 1 + r.below(3))),
        2 if r.below(4) == 0 => s.push_str(" + 9223372036854775800"),
        _ => {}
    }
    s
}

fn cmp(r: &mut Rng, vars: &[String]) -> String {
    let op = *r.pick(&["<", "<=", ">", ">=", "==", "!="]);
    format!("{} {} {}", expr(r, vars), op, expr(r, vars))
}

fn cond(r: &mut Rng, vars: &[String]) -> String {
    match r.below(6) {
        0 => format!("({}) and ({})", cmp(r, vars), cmp(r, vars)),
        1 => format!("({}) or ({})", cmp(r, vars), cmp(r, vars)),
        2 => format!("not ({})", cmp(r, vars)),
        _ => cmp(r, vars),
    }
}

/// One generated function: its pieces, so that the checks can be rebuilt around the same body.
struct Gen {
    params: Vec<String>,
    reqs: Vec<String>,
    ens: Vec<String>,
    body: String,
    /// The wrapper's own `requires`, and that of the function it calls (for the call sites to prove).
    wreqs: Vec<String>,
}

/// A function around `/` or `%` by a constant, with contracts that are true, off by one, or false for negative numbers.
fn div_gen(r: &mut Rng) -> Gen {
    let k = *r.pick(&[1, 2, 3, 5, 7, 10]);
    let (reqs, body, pool): (Vec<String>, String, Vec<String>) = match r.below(4) {
        0 => (
            vec!["a >= 0".to_string()],
            format!("    a / {k}
"),
            vec!["r >= 0".to_string(), "r <= a".to_string(), format!("r * {k} <= a"), format!("r * {k} > a - {k}"), format!("r * {k} == a"), "r < a".to_string()],
        ),
        1 => (
            vec![],
            format!("    a % {k}
"),
            vec![format!("r > 0 - {k}"), format!("r < {k}"), "r >= 0".to_string(), format!("r <= {}", k - 1), format!("r >= 1 - {k}"), "r == a".to_string()],
        ),
        2 => (vec![], format!("    a / {k} * {k} + a % {k}
"), vec!["r == a".to_string(), "r >= a".to_string(), "r <= a".to_string(), "r != a".to_string()]),
        _ => (
            vec![],
            format!("    let q = a / {k}
    let m = a % {k}
    if m < 0 {{
        return q - 1
    }}
    q
"),
            vec![format!("r * {k} <= a"), format!("r * {k} > a - {k}"), "r <= a".to_string(), "r >= 0".to_string()],
        ),
    };
    let ens = (0..1 + r.below(2)).map(|_| r.pick(&pool).clone()).collect();
    Gen { params: vec!["a".to_string()], wreqs: reqs.clone(), reqs, ens, body }
}

fn generate(r: &mut Rng) -> Gen {
    if r.below(5) == 0 {
        return div_gen(r);
    }
    let names = ["a", "b", "c"];
    let n = 1 + r.below(3);
    let params: Vec<String> = names[..n].iter().map(|s| s.to_string()).collect();
    let mut vars = params.clone();
    let mut body = String::new();
    let mut tmp = 0;
    // Each name as an expression of the parameters, while the body is only `let`s and a tail (then `r == tail` is something to prove).
    let mut inl: Vec<(String, String)> = params.iter().map(|p| (p.clone(), p.clone())).collect();
    let mut simple = true;
    for _ in 0..1 + r.below(4) {
        match r.below(20) {
            0 | 1 | 2 | 3 | 4 => {
                let v = format!("t{tmp}");
                tmp += 1;
                let e = expr(r, &vars);
                inl.push((v.clone(), subst(&e, &inl)));
                body.push_str(&format!("    let {v} = {e}\n"));
                vars.push(v);
            }
            5 => {
                simple = false;
                body.push_str(&format!("    if {} {{\n        return {}\n    }}\n", cond(r, &vars), expr(r, &vars)))
            }
            6 => {
                simple = false;
                let v = format!("t{tmp}");
                tmp += 1;
                body.push_str(&format!("    let {v} = if {} {{\n        {}\n    }} else {{\n        {}\n    }}\n", cond(r, &vars), expr(r, &vars), expr(r, &vars)));
                vars.push(v);
            }
            7 => {
                simple = false;
                let v = format!("t{tmp}");
                tmp += 1;
                body.push_str(&format!("    var {v} = {}\n    {v} = {v} + {}\n", expr(r, &vars), expr(r, &vars)));
                vars.push(v);
            }
            8 if r.below(3) == 0 => {
                simple = false;
                body.push_str(&format!("    assert {}\n", cond(r, &vars)))
            }
            // `/` and `%` by a constant.
            10 => {
                simple = false;
                let v = format!("t{tmp}");
                tmp += 1;
                let op = if r.below(2) == 0 { "/" } else { "%" };
                body.push_str(&format!("    let {v} = ({}) {op} {}\n", expr(r, &vars), *r.pick(&[1, 2, 3, 5, 7, 10])));
                vars.push(v);
            }
            // `match` as a value, with literals, a range, a guard and a name.
            11 => {
                simple = false;
                let v = format!("t{tmp}");
                tmp += 1;
                let k = *r.pick(&[0, 1, 2, 5]);
                body.push_str(&format!(
                    "    let {v} = match {} {{\n        {k} => {},\n        1..=3 => {},\n        n if n < {} => {},\n        n => {},\n    }}\n",
                    expr(r, &vars),
                    expr(r, &vars),
                    expr(r, &vars),
                    r.below(5),
                    expr(r, &vars),
                    expr(r, &vars)
                ));
                vars.push(v);
            }
            // `match` as a statement with a `return` in an arm.
            12 => {
                simple = false;
                body.push_str(&format!(
                    "    match {} {{\n        0 => {{\n            return {}\n        }}\n        n if n > 3 => {{\n            assert {}\n        }}\n        _ => {{}}\n    }}\n",
                    expr(r, &vars),
                    expr(r, &vars),
                    cond(r, &vars)
                ));
            }
            // A loop with `break` and a `return` in it; what it assigns is unknown after it.
            13 => {
                simple = false;
                let v = format!("t{tmp}");
                tmp += 1;
                let (head, step) = if r.below(2) == 0 { ("for i in 0..3".to_string(), String::new()) } else { (format!("var j{v} = 0\n    while j{v} < 3"), format!("        j{v} += 1\n")) };
                body.push_str(&format!(
                    "    var {v} = {}\n    {head} {{\n{step}        if {} {{\n            break\n        }}\n        if {} {{\n            return {}\n        }}\n        {v} = {}\n    }}\n",
                    expr(r, &vars),
                    cond(r, &vars),
                    cond(r, &vars),
                    expr(r, &vars),
                    expr(r, &vars)
                ));
                vars.push(v);
            }
            // `/` and `%` by a variable, and a product of two unknowns.
            15 | 16 => {
                simple = false;
                let v = format!("t{tmp}");
                tmp += 1;
                let op = *r.pick(&["/", "%", "*"]);
                body.push_str(&format!("    let {v} = ({}) {op} ({})
", expr(r, &vars), expr(r, &vars)));
                vars.push(v);
            }
            // `match` on two values: a literal, a range, a guard, a name.
            17 => {
                simple = false;
                let v = format!("t{tmp}");
                tmp += 1;
                body.push_str(&format!(
                    "    let {v} = match (({}), ({})) {{
        (0, _) => {},
        (_, 1..=3) => {},
        (n, m) if n < m => {},
        (n, _) => {},
    }}
",
                    expr(r, &vars),
                    expr(r, &vars),
                    expr(r, &vars),
                    expr(r, &vars),
                    expr(r, &vars),
                    expr(r, &vars)
                ));
                vars.push(v);
            }
            18 => {
                simple = false;
                body.push_str(&format!(
                    "    match (({}), ({})) {{
        (0, _) | (_, 0) => {{
            return {}
        }}
        (n, m) if n > m => {{
            assert {}
        }}
        _ => {{}}
    }}
",
                    expr(r, &vars),
                    expr(r, &vars),
                    expr(r, &vars),
                    cond(r, &vars)
                ));
            }
            // A conversion to a smaller type: the program stops where the value does not fit.
            19 => {
                simple = false;
                let v = format!("t{tmp}");
                tmp += 1;
                let (ty, m) = *r.pick(&[("I32", 3000000000i64), ("U8", 300), ("I8", 200), ("U16", 70000)]);
                body.push_str(&format!("    let {v} = (({}) % {m}).to[{ty}]().to[Int]()
", expr(r, &vars)));
                vars.push(v);
            }
            // A call on the right of `and`: what it shows holds only where the left side was true.
            14 => {
                simple = false;
                body.push_str(&format!("    if {} and (id({}) > {}) {{\n        assert {}\n    }}\n", cmp(r, &vars), expr(r, &vars), expr(r, &vars), cond(r, &vars)));
            }
            _ => {
                simple = false;
                let v = format!("t{tmp}");
                tmp += 1;
                body.push_str(&format!("    var {v} = {}\n    if {} {{\n        {v} = {}\n    }}\n", expr(r, &vars), cond(r, &vars), expr(r, &vars)));
                vars.push(v);
            }
        }
    }
    let mut tail_inl = String::new();
    if r.below(4) == 0 {
        simple = false;
        body.push_str(&format!("    if {} {{\n        {}\n    }} else {{\n        {}\n    }}\n", cond(r, &vars), expr(r, &vars), expr(r, &vars)));
    } else {
        let e = expr(r, &vars);
        tail_inl = subst(&e, &inl);
        body.push_str(&format!("    {e}\n"));
    }
    let reqs: Vec<String> = (0..if r.below(3) == 0 { 1 } else { 0 }).map(|_| cond(r, &params)).collect();
    let mut rv = params.clone();
    rv.push("r".to_string());
    let ens: Vec<String> = (0..1 + r.below(2))
        .map(|_| {
            if simple && r.below(10) < 7 {
                // What the body computes, said again: true, or off by one.
                let (op, k) = if r.below(8) == 0 {
                    *r.pick(&[(">", ""), ("<", ""), ("==", " + 1"), (">=", " + 1"), ("<=", " - 1")])
                } else {
                    *r.pick(&[("==", ""), ("==", ""), (">=", ""), ("<=", ""), ("<=", " + 1"), (">=", " - 1"), ("!=", " + 1")])
                };
                format!("r {op} ({tail_inl}){k}")
            } else {
                format!("r {} {}", r.pick(&["<", "<=", ">", ">=", "==", "!="]), expr(r, &rv[..rv.len() - 1]))
            }
        })
        .collect();
    // The wrapper keeps most of the function's `requires` (so the calls prove them) and changes some.
    let wreqs: Vec<String> = reqs.iter().map(|q| if r.below(5) < 3 { q.clone() } else { cond(r, &params) }).collect();
    Gen { params, reqs, ens, body, wreqs }
}

/// `e` with each name of `inl` replaced by its expression, in parentheses.
fn subst(e: &str, inl: &[(String, String)]) -> String {
    let mut out = String::new();
    let mut word = String::new();
    let flush = |word: &mut String, out: &mut String| {
        if !word.is_empty() {
            match inl.iter().find(|(n, _)| n == word) {
                Some((_, x)) => out.push_str(&format!("({x})")),
                None => out.push_str(word),
            }
            word.clear();
        }
    };
    for c in e.chars() {
        if c.is_ascii_alphanumeric() || c == '_' {
            word.push(c);
        } else {
            flush(&mut word, &mut out);
            out.push(c);
        }
    }
    flush(&mut word, &mut out);
    out
}

fn params_text(g: &Gen) -> String {
    g.params.iter().map(|p| format!("{p}: Int")).collect::<Vec<_>>().join(", ")
}

fn contracts_text(reqs: &[String], ens: &[String]) -> String {
    let mut s = String::new();
    for q in reqs {
        s.push_str(&format!("    requires {q}\n"));
    }
    for e in ens {
        s.push_str(&format!("    ensures |r| {e}\n"));
    }
    s
}

/// The program of the generated functions `keep` (indexes), each with a wrapper that calls it and tests that call the wrapper.
fn program_of(gens: &[Gen], keep: &[usize], inputs: &[Vec<Vec<String>>]) -> String {
    let mut s = String::from("fn id(x: Int) -> Int {\n    x\n}\n");
    for &k in keep {
        let g = &gens[k];
        let args = g.params.join(", ");
        s.push_str(&format!("fn f{k}({}) -> Int\n{}{{\n{}}}\n", params_text(g), contracts_text(&g.reqs, &g.ens), g.body));
        s.push_str(&format!("fn w{k}({}) -> Int\n{}{{\n    f{k}({args})\n}}\n", params_text(g), contracts_text(&g.wreqs, &[])));
        for (i, inp) in inputs[k].iter().enumerate() {
            let a = inp.iter().map(|x| format!("id({x})")).collect::<Vec<_>>().join(", ");
            s.push_str(&format!("test \"w{k}_{i}\" {{\n    let _r = w{k}({a})\n}}\n"));
        }
    }
    s
}

const EDGE: [&str; 14] = ["0", "1", "-1", "2", "-2", "3", "5", "-5", "100", "9223372036854775807", "-9223372036854775807 - 1", "9223372036854775806", "-9223372036854775806", "7"];

fn inputs_of(r: &mut Rng, g: &Gen) -> Vec<Vec<String>> {
    let mut out = vec![];
    for _ in 0..24 {
        out.push(g.params.iter().map(|_| if r.below(3) == 0 { format!("{}", r.below(21) as i64 - 10) } else { r.pick(&EDGE).to_string() }).collect());
    }
    out
}

#[derive(Debug, PartialEq, Clone)]
struct Ran {
    ok: bool,
    error: String,
}

fn run_tests(src: &str, flags: &[&str]) -> Vec<(String, Ran)> {
    let dir = common::program("t.sq", src);
    let mut args = vec!["test", "--json", "t.sq"];
    args.extend_from_slice(flags);
    let o = common::siq_in(&dir, &args);
    let _ = std::fs::remove_dir_all(&dir);
    let v = json::parse(o.stdout.trim()).unwrap_or_else(|| panic!("`siq test --json` printed no JSON:\n{}{}", o.stdout, o.stderr));
    v.get("tests")
        .and_then(|t| t.as_array())
        .unwrap()
        .iter()
        .map(|t| (field(t, "test"), Ran { ok: matches!(t.get("ok"), Some(json::Value::Bool(true))), error: field(t, "error") }))
        .collect()
}

/// A counterexample `a = 1, b = 0` as a value for each parameter (0 for one it does not name).
fn cex_values(why: &str, params: &[String]) -> Vec<String> {
    params
        .iter()
        .map(|p| {
            why.split(", ").find_map(|kv| kv.strip_prefix(&format!("{p} = "))).map_or("0".to_string(), |v| if v.starts_with('-') { format!("0 - {}", &v[1..]) } else { v.to_string() })
        })
        .collect()
}

/// The forms of the bodies and contracts of the functions whose contracts are decided (proved or disproved): each must occur in the sample.
const FORMS: [&str; 12] = ["match ", " / ", "break", " % ", "match ((", ") / (", ") * (", ".abs()", ".min(", ".max(", ".clamp(", "to["];

#[test]
fn proved_contracts_never_fail_and_kept_tests_change_nothing() {
    const KEEP_ALL: [&str; 1] = ["--opt=fold,params,branch,cfg,dce,sroa,loop,pure,memo,keep_contracts"];
    let seeds: Vec<u64> = (1..=std::env::var("CONTRACTS_SEEDS").ok().and_then(|n| n.parse().ok()).unwrap_or(24)).collect();
    let results = common::parallel(&seeds, |&seed| {
        let mut r = Rng(seed * 7919 + 17);
        let gens: Vec<Gen> = (0..40).map(|_| generate(&mut r)).collect();
        let inputs: Vec<Vec<Vec<String>>> = gens.iter().map(|g| inputs_of(&mut r, g)).collect();
        let all: Vec<usize> = (0..gens.len()).collect();
        let (vs_all, _) = verdicts(&program_of(&gens, &all, &inputs));
        // A disproved contract is an error: those functions leave the program, and the integers are tried on their own.
        let bad: Vec<usize> = all.iter().copied().filter(|k| vs_all.iter().any(|v| v.f == format!("f{k}") && v.status == "disproved")).collect();
        if std::env::var_os("CONTRACTS_DEBUG").is_some() {
            for &k in bad.iter().take(3) {
                let g = &gens[k];
                let why: Vec<_> = vs_all.iter().filter(|v| v.f == format!("f{k}") && v.status == "disproved").map(|v| format!("{} {} for {}", v.kind, v.index, v.why)).collect();
                eprintln!("seed {seed} f{k}: {why:?}\n{}{}", contracts_text(&g.reqs, &g.ens), g.body);
            }
        }
        let keep: Vec<usize> = all.iter().copied().filter(|k| !bad.contains(k)).collect();
        let mut src = program_of(&gens, &keep, &inputs);
        let (mut vs, mut errs) = verdicts(&src);
        // A wrapper whose call can only fail is an error too. The claim is checked: the arguments go through `id` (which the
        // prover cannot see through), and then no run of the wrapper may succeed.
        let doomed = |errs: &[String]| -> Vec<usize> { errs.iter().filter_map(|e| e.split("this call fails `requires` ").nth(1)?.split("of `f").nth(1)?.split('`').next()?.parse().ok()).collect() };
        let mut never = doomed(&errs);
        for &k in &never {
            let args = gens[k].params.join(", ");
            let hidden: Vec<String> = gens[k].params.iter().map(|p| format!("id({p})")).collect();
            let call = format!("    f{k}({args})\n}}\n");
            assert!(src.contains(&call), "seed {seed}: no wrapper of f{k}\n{src}");
            src = src.replace(&call, &format!("    f{k}({})\n}}\n", hidden.join(", ")));
        }
        if !never.is_empty() {
            (vs, errs) = verdicts(&src);
        }
        // Still an error with nothing known of the arguments: the `requires` holds for no input. The wrapper leaves and its tests
        // call the function itself (a test is not followed), and each of them must fail.
        let empty = doomed(&errs);
        for &k in &empty {
            let from = src.find(&format!("fn w{k}(")).unwrap();
            let to = from + src[from..].find("\n}\n").unwrap() + 3;
            src.replace_range(from..to, "");
            src = src.replace(&format!("= w{k}("), &format!("= f{k}("));
        }
        if !empty.is_empty() {
            (vs, errs) = verdicts(&src);
        }
        never.extend(empty);
        assert!(errs.is_empty(), "seed {seed}: {errs:?}\n{src}");
        let plain = run_tests(&src, &[]);
        let kept = run_tests(&src, &KEEP_ALL);
        assert_eq!(plain.len(), kept.len());
        let proved = vs.iter().filter(|v| v.status == "proved").count();
        // How many decided contracts (proved here, disproved above) are of functions that use each form.
        let mut forms = [0usize; FORMS.len()];
        let mut count_forms = |k: usize| {
            for (i, pat) in FORMS.iter().enumerate() {
                if gens[k].body.contains(pat) || gens[k].ens.iter().any(|e| e.contains(pat)) {
                    forms[i] += 1;
                }
            }
        };
        for v in vs.iter().filter(|v| v.status == "proved" && v.kind == "ensures") {
            if let Some(k) = v.f.strip_prefix('f').and_then(|n| n.parse::<usize>().ok()) {
                count_forms(k);
            }
        }
        for &k in &bad {
            count_forms(k);
        }
        for &k in &never {
            for (name, run) in &plain {
                assert!(!(name.starts_with(&format!("w{k}_")) && run.ok), "seed {seed}: {name} succeeded, but its call was said to fail always\n{src}");
            }
        }
        let mut failed_with_check = 0;
        for ((name, p), (name2, k)) in plain.iter().zip(kept.iter()) {
            assert_eq!(name, name2);
            // With every test kept, a failure that names a proved contract is a proof that was wrong.
            for kind in ["requires", "ensures"] {
                for v in vs.iter().filter(|v| v.status == "proved" && v.kind == kind) {
                    let head = format!("{kind} #{} of `{}` failed", v.index, v.f);
                    assert!(!k.error.contains(&head), "seed {seed}: the proved {head} failed in {name}:\n{src}");
                }
            }
            if !k.ok {
                failed_with_check += 1;
            }
            // Removing proved tests changes nothing that is seen: the same tests pass, with the same messages.
            assert_eq!(p, k, "seed {seed}: {name} differs between the build and the build with every test kept\n{src}");
        }
        // The counterexamples of the disproved contracts are real: the body, given them, breaks the `ensures` (or its evaluation panics).
        let mut cex_checked = 0;
        for &k in &bad {
            let g = &gens[k];
            for v in vs_all.iter().filter(|v| v.f == format!("f{k}") && v.status == "disproved" && v.kind == "ensures") {
                let reqs: Vec<String> = g.reqs.clone();
                assert_cex(&format!("seed {seed} f{k}"), &g.params, &g.body, &reqs, &g.ens[(v.index - 1) as usize], &v.why);
                cex_checked += 1;
            }
        }
        (proved, vs.len(), failed_with_check, bad.len(), cex_checked, plain.len(), plain.iter().filter(|(_, p)| p.ok).count(), forms)
    });
    let proved: usize = results.iter().map(|r| r.0).sum();
    let total: usize = results.iter().map(|r| r.1).sum();
    let failing: usize = results.iter().map(|r| r.2).sum();
    let disproved: usize = results.iter().map(|r| r.3).sum();
    let cex: usize = results.iter().map(|r| r.4).sum();
    let runs: usize = results.iter().map(|r| r.5).sum();
    let passing: usize = results.iter().map(|r| r.6).sum();
    let forms: Vec<usize> = (0..FORMS.len()).map(|i| results.iter().map(|r| r.7[i]).sum()).collect();
    eprintln!("proved or disproved `ensures` of functions with {FORMS:?}: {forms:?}");
    assert!(forms.iter().all(|&n| n > 0), "a form the prover follows never decides a contract in the sample: {forms:?}");
    eprintln!("contracts differential: {total} contracts, {proved} proved, {disproved} functions disproved ({cex} counterexamples run), {runs} test runs, {passing} pass, {failing} end in a failed check");
    assert!(proved > 20, "too few proofs to say anything: {proved} of {total}");
    assert!(total - proved > 20, "no near misses: {proved} of {total} proved");
    assert!(failing > 20, "the inputs never fail a check: nothing was tested");
    assert!(passing > 100, "the inputs pass too seldom to reach the code: {passing} of {runs}");
    assert!(disproved > 0 && cex > 0, "no disproved contract in the sample");
}


/// 9.300: the length of a `List` argument is what a callee's `xs.len()` means, so `at(xs, i)` is proved under the same guards as
/// `at_n(xs.len(), i)`; a wrong index, a list the caller made and a list a callee may change stay at run time.
#[test]
fn length_facts_cross_a_call() {
    let at = "fn at(xs: List[Int], i: Int) -> Int
    requires i >= 0 and i < xs.len()
{
    xs[i]
}
";
    let cases: &[(&str, &str, &str)] = &[
        ("guard", "fn g(xs: List[Int], i: Int) -> Int {\n    if i >= 0 and i < xs.len() {\n        return at(xs, i)\n    }\n    0\n}\n", "proved"),
        ("last", "fn g(xs: List[Int]) -> Int {\n    if xs.len() > 0 {\n        return at(xs, xs.len() - 1)\n    }\n    0\n}\n", "proved"),
        ("for", "fn g(xs: List[Int]) -> Int {\n    var t = 0\n    for i in 0..xs.len() {\n        t = at(xs, i)\n    }\n    t\n}\n", "proved"),
        ("prev", "fn g(xs: List[Int]) -> Int {\n    var t = 0\n    for i in 1..xs.len() {\n        t = at(xs, i - 1)\n    }\n    t\n}\n", "proved"),
        ("two lists", "fn g(xs: List[Int], ps: List[Int]) -> Int\n    requires ps.len() == xs.len() + 1\n{\n    var t = 0\n    for i in 0..xs.len() {\n        t = at(ps, i + 1) + at(xs, i)\n    }\n    t\n}\n", "proved"),
        ("one past", "fn g(xs: List[Int]) -> Int {\n    var t = 0\n    for i in 0..xs.len() {\n        t = at(xs, i + 1)\n    }\n    t\n}\n", "runtime"),
        ("other list", "fn g(xs: List[Int], ys: List[Int], i: Int) -> Int {\n    if i >= 0 and i < xs.len() {\n        return at(ys, i)\n    }\n    0\n}\n", "runtime"),
        ("made here", "fn g(i: Int) -> Int {\n    let ys = [1, 2, 3]\n    if i >= 0 and i < 3 {\n        return at(ys, i)\n    }\n    0\n}\n", "runtime"),
        ("recursive", "fn g(xs: List[Int], n: Int) -> Int {\n    if n <= 0 or xs.len() == 0 {\n        return 0\n    }\n    g(xs, n - 1) + at(xs, 0)\n}\n", "proved"),
    ];
    for (name, g, want) in cases {
        let (vs, errs) = verdicts(&format!("{at}{g}"));
        assert!(errs.is_empty(), "{name}: {errs:?}");
        assert_eq!(status(&vs, "at", "requires", 1), *want, "{name}: {vs:?}");
    }
    // A callee that may change the list: its length afterwards is not the caller's, and the test of `at` stays.
    let src = format!("{at}fn grow(mut xs: List[Int]) -> Int\n    requires xs.len() < 100\n{{\n    xs.push(1)\n    at(xs, 0)\n}}\n");
    let (vs, _) = verdicts(&src);
    assert_eq!(status(&vs, "at", "requires", 1), "runtime", "{vs:?}");
}

/// 9.301: a `requires` that no input can satisfy is the warning W0014 (which clauses contradict), and the proved `ensures` of that function
/// carry `vacuous` in the JSON; a satisfiable `requires` says nothing.
#[test]
fn a_contradictory_requires_is_a_warning() {
    let src = "fn alone(x: Int) -> Int\n    requires x > 0 and x < 0\n    ensures |r| r == 5\n{\n    x\n}\n\
fn pair(x: Int) -> Int\n    requires x > 3\n    requires x < 2\n    ensures |r| r >= 0\n{\n    x\n}\n\
fn types(x: U8) -> U8\n    requires x > 300\n{\n    x\n}\n\
fn fine(x: Int) -> Int\n    requires x > 0\n    requires x < 10\n    ensures |r| r > 0\n{\n    x\n}\n";
    let dir = common::program("t.sq", src);
    let o = common::siq_in(&dir, &["check", "--json", "t.sq"]);
    let _ = std::fs::remove_dir_all(&dir);
    let v = json::parse(o.stdout.trim()).unwrap_or_else(|| panic!("no JSON:\n{}{}", o.stdout, o.stderr));
    let file = &v.as_array().unwrap()[0];
    let warns: Vec<String> = file
        .get("diagnostics")
        .and_then(|d| d.as_array())
        .unwrap_or(&[])
        .iter()
        .filter(|d| field(d, "code") == "W0014")
        .map(|d| field(d, "msg"))
        .collect();
    assert_eq!(warns.len(), 3, "{warns:?}");
    assert!(warns[0].contains("`alone`") && warns[0].contains("clause 1 contradicts itself"), "{warns:?}");
    assert!(warns[1].contains("`pair`") && warns[1].contains("clauses 1 and 2 contradict each other"), "{warns:?}");
    assert!(warns[2].contains("`types`"), "{warns:?}");
    let vac = |f: &str, kind: &str| -> bool {
        file.get("contracts").and_then(|c| c.as_array()).unwrap().iter().any(|c| field(c, "fn") == f && field(c, "kind") == kind && c.get("vacuous").is_some())
    };
    assert!(vac("alone", "ensures") && vac("pair", "ensures") && vac("alone", "requires"));
    assert!(!vac("fine", "ensures") && !vac("fine", "requires"));
}

/// 9.303: shifts by a literal, masks and bit tests are linear facts (`siq selfcheck-proofs` has the law of each rule). What follows from them is
/// proved, what does not (a negative operand, a shift that wraps, a shift past 30) is not, and a counterexample names real operands.
#[test]
fn shifts_masks_and_bit_tests_are_linear_facts() {
    let src = r#"fn shr_floor(x: Int) -> Int
    ensures |r| r * 8 <= x and r * 8 > x - 8
{
    x >> 3
}
fn shr_i8(x: I8) -> I8
    ensures |r| r >= -16 and r <= 15
{
    x >> 3
}
fn shr_u8(x: U8) -> U8
    ensures |r| r <= 31
{
    x >> 3
}
fn mask_range(x: Int) -> Int
    ensures |r| r >= 0 and r <= 7
{
    x & 7
}
fn mask_wrong(x: Int) -> Int
    ensures |r| r < 7
{
    x & 7
}
fn mask_le_x_unbounded(x: Int) -> Int
    ensures |r| r <= x
{
    x & 7
}
fn mask_le_x(x: Int) -> Int
    requires x >= 0
    ensures |r| r <= x
{
    x & 7
}
fn mask_negative(x: Int) -> Int
    requires x < 0
    ensures |r| r == x % 8 + 8
{
    x & 7
}
fn shl_exact(x: Int) -> Int
    requires x >= 0 and x < 1000
    ensures |r| r == 4 * x
{
    x << 2
}
fn shl_unbounded(x: Int) -> Int
    ensures |r| r == 4 * x
{
    x << 2
}
fn shl_i8_wraps(x: I8) -> I8
    ensures |r| r == 2 * x
{
    x << 1
}
fn shl_i8_fits(x: I8) -> I8
    requires x >= -50 and x <= 50
    ensures |r| r == 2 * x
{
    x << 1
}
fn shl_u8(x: U8) -> U8
    requires x < 16
    ensures |r| r == x * 16
{
    x << 4
}
fn xor_self(x: Int) -> Int
    ensures |r| r == 0
{
    x ^ x
}
fn and_self(x: Int) -> Int
    ensures |r| r == x
{
    x & x
}
fn and_le(x: Int, m: Int) -> Int
    requires x >= 0 and m >= 0
    ensures |r| r <= x and r <= m and r >= 0
{
    x & m
}
fn and_le_wrong(x: Int, m: Int) -> Int
    ensures |r| r <= x
{
    x & m
}
fn or_bounds(x: Int, m: Int) -> Int
    requires x >= 0 and m >= 0 and x < 1000 and m < 1000
    ensures |r| r >= x and r >= m and r <= x + m
{
    x | m
}
fn or_wrong(x: Int, m: Int) -> Int
    requires x >= 0 and m >= 0 and x < 1000 and m < 1000
    ensures |r| r < x + m
{
    x | m
}
fn xor_bounds(x: Int, m: Int) -> Int
    requires x >= 0 and m >= 0 and x < 1000 and m < 1000
    ensures |r| r >= 0 and r <= x + m
{
    x ^ m
}
fn shift_big(x: Int) -> Int
    ensures |r| r >= 0
{
    x >> 40
}
fn index_mask(i: Int) -> Int
    requires i >= 0 and i < 100
    ensures |r| r < 8
{
    i & 7
}
fn index_shr(i: Int) -> Int
    requires i >= 0 and i < 128
    ensures |r| r < 16
{
    i >> 3
}
"#;
    let (vs, errs) = verdicts(src);
    let table: &[(&str, &str)] = &[
        ("shr_floor", "runtime"),
        ("shr_i8", "proved"),
        ("shr_u8", "proved"),
        ("mask_range", "proved"),
        ("mask_wrong", "disproved"),
        ("mask_le_x_unbounded", "disproved"),
        ("mask_le_x", "proved"),
        ("mask_negative", "disproved"),
        ("shl_exact", "proved"),
        ("shl_unbounded", "runtime"),
        ("shl_i8_wraps", "disproved"),
        ("shl_i8_fits", "proved"),
        ("shl_u8", "proved"),
        ("xor_self", "proved"),
        ("and_self", "proved"),
        ("and_le", "proved"),
        ("and_le_wrong", "disproved"),
        ("or_bounds", "proved"),
        ("or_wrong", "disproved"),
        ("xor_bounds", "proved"),
        ("shift_big", "runtime"),
        ("index_mask", "proved"),
        ("index_shr", "proved"),
    ];
    for (f, want) in table {
        assert_eq!(status(&vs, f, "ensures", 1), *want, "{f}: {vs:?}");
    }
    // every disproved one is reported as E0518, and nothing else is an error
    assert_eq!(errs.len(), table.iter().filter(|(_, w)| *w == "disproved").count(), "{errs:?}");
    let why = |f: &str| vs.iter().find(|v| v.f == f && v.kind == "ensures").map(|v| v.why.clone()).unwrap();
    assert!(why("mask_wrong").contains("x = -1"), "{}", why("mask_wrong"));
    assert!(why("shl_i8_wraps").contains("x = 100"), "{}", why("shl_i8_wraps"));
    assert!(why("and_le_wrong").contains("x = -1"), "{}", why("and_le_wrong"));
}

/// A program in which a contract fails when it runs: the prover must not call it proved (the test would go, and the program
/// would print a wrong number), and the run must stop at it.
fn near_miss(src: &str, f: &str, kind: &str) {
    let (vs, errs) = verdicts(src);
    assert!(errs.is_empty(), "{f}: {errs:?}\n{src}");
    assert_ne!(status(&vs, f, kind, 1), "proved", "{src}");
    let dir = common::program("t.sq", src);
    let o = common::siq_in(&dir, &["run", "t.sq"]);
    let _ = std::fs::remove_dir_all(&dir);
    assert!(o.status != 0 && o.stderr.contains(&format!("{kind} #1 of `{f}` failed")), "{src}\n{}\n{}", o.stdout, o.stderr);
}

#[test]
fn a_local_changed_by_a_call_inside_an_expression_that_is_not_followed_is_unknown() {
    let bump = "fn bump(mut n: Int) -> Int {\n    n = -5\n    0\n}\nstruct P {\n    a: Int\n}\n";
    for body in [
        "    print(bump(mut n) + 1)\n",
        "    print(\"v {bump(mut n)}\")\n",
        "    var xs = [0]\n    xs.push(bump(mut n))\n    print(xs.len())\n",
        "    let z = [bump(mut n)]\n    print(z.len())\n",
        "    var p = P { a: 0 }\n    p.a = bump(mut n)\n    print(p.a)\n",
        "    var xs = [0, 0]\n    xs[0] = bump(mut n)\n    print(xs.len())\n",
        "    let xs = [3, 4, 5]\n    print(xs[bump(mut n)])\n",
    ] {
        let src = format!("{bump}fn f() -> Int\n    ensures |r| r > 0\n{{\n    var n = 1\n{body}    n\n}}\nfn main() {{\n    print(f())\n}}\n");
        near_miss(&src, "f", "ensures");
    }
    // What a call proves inside the same expression must not rest on the value another call changed.
    near_miss(
        &format!("{bump}fn needs(k: Int) -> Int\n    requires k > 0\n{{\n    k\n}}\nfn two(a: Int, b: Int) -> Int {{\n    a + b\n}}\nfn main() {{\n    var n = 1\n    print(two(bump(mut n), needs(n)))\n}}\n"),
        "needs",
        "requires",
    );
}

#[test]
fn what_the_condition_of_a_while_loop_changes_is_unknown_in_and_after_the_loop() {
    near_miss(
        "fn dec(mut n: Int) -> Bool {\n    n -= 1\n    n > 0\n}\nfn f() -> Int\n    ensures |r| r == 3\n{\n    var n = 3\n    while dec(mut n) {\n        break\n    }\n    n\n}\nfn main() {\n    print(f())\n}\n",
        "f",
        "ensures",
    );
}

#[test]
fn a_tuple_assignment_changes_every_local_it_names() {
    // The swap is followed exactly, so the contract is disproved (it was "proved" and printed -2).
    let (vs, errs) = verdicts("fn f(n: Int) -> Int\n    requires n == 1\n    ensures |r| r > 0\n{\n    var a = n\n    var b = 2\n    (a, b) = (-b, a)\n    print(b)\n    a\n}\nfn main() {\n    print(f(1))\n}\n");
    assert_eq!(status(&vs, "f", "ensures", 1), "disproved", "{vs:?}");
    assert!(errs.iter().any(|e| e.starts_with("E0518")), "{errs:?}");
    near_miss(
        "fn f() -> Int\n    ensures |r| r > 0\n{\n    var a = 1\n    var b = 2\n    for i in 0..1 {\n        (a, b) = (-b, a + i)\n    }\n    print(b)\n    a\n}\nfn main() {\n    print(f())\n}\n",
        "f",
        "ensures",
    );
    // a call in a place of the tuple that is not a local
    near_miss(
        "fn bump(mut n: Int) -> Int {\n    n = -50\n    1\n}\nfn f() -> Int\n    ensures |r| r > 0\n{\n    var n = 1\n    var b = 0\n    var xs = [0, 0]\n    (xs[bump(mut n)], b) = (1, 2)\n    print(b + xs.len())\n    n\n}\nfn main() {\n    print(f())\n}\n",
        "f",
        "ensures",
    );
}

/// The codes and messages of `siq check` of `src` (errors only).
fn errors(src: &str) -> Vec<String> {
    verdicts(src).1
}

#[test]
fn nopanic_counts_a_proved_contract_as_no_panic_and_no_other() {
    let ok = "fn inc(n: Int) -> Int !nopanic\n    requires n < 1000 and n >= 0\n    ensures |r| r > 0\n{\n    n.wrap_add(1)\n}\n";
    // `wrap_add` is not followed: give the prover plain arithmetic.
    let ok = ok.replace("n.wrap_add(1)", "n.min(999).max(0).wrap_add(1)").replace("ensures |r| r > 0\n", "");
    let proved = format!("{ok}fn main() {{\n    print(inc(3))\n}}\n");
    assert!(errors(&proved).is_empty(), "{:?}", errors(&proved));
    // One call that does not prove it keeps the test, and the function can panic.
    let unproved = format!("{ok}fn pick(k: Int) -> Int {{\n    inc(k)\n}}\nfn main() {{\n    print(inc(3))\n    print(pick(4))\n}}\n");
    assert!(errors(&unproved).iter().any(|e| e.starts_with("E0512")), "{:?}", errors(&unproved));
    // No call at all proves nothing.
    let unused = format!("{ok}fn main() {{\n    print(1)\n}}\n");
    assert!(errors(&unused).iter().any(|e| e.starts_with("E0512")), "{:?}", errors(&unused));
    // A use as a value is a call the prover does not see.
    let value = format!("{ok}fn main() {{\n    print(inc(3))\n    print([1, 2].map(inc))\n}}\n");
    assert!(errors(&value).iter().any(|e| e.starts_with("E0512")), "{:?}", errors(&value));
    // An `ensures` alone, proved and not.
    let good = "fn top(n: Int) -> Int !nopanic\n    ensures |r| r <= 10\n{\n    n.min(10)\n}\nfn main() {\n    print(top(30))\n}\n";
    assert!(errors(good).is_empty(), "{:?}", errors(good));
    let bad = good.replace("r <= 10", "r <= 9");
    assert!(!errors(&bad).is_empty());
    let loose = "fn same(n: Int) -> Int !nopanic {\n    n\n}\nfn top(n: Int) -> Int !nopanic\n    ensures |r| r <= 10\n{\n    same(n)\n}\nfn main() {\n    print(top(3))\n}\n";
    assert!(errors(loose).iter().any(|e| e.starts_with("E0512")), "{:?}", errors(loose));
}

#[test]
fn a_call_that_can_only_fail_is_an_error() {
    let head = "fn small(n: Int) -> Int\n    requires n <= 5\n{\n    n\n}\n";
    for body in [
        "fn f(x: Int) -> Int\n    requires x > 10\n{\n    small(x)\n}\nfn main() {\n    print(f(11))\n}\n",
        "fn f(x: Int) -> Int {\n    if x > 10 {\n        return small(x)\n    }\n    x\n}\nfn main() {\n    print(f(11))\n}\n",
        "fn main() {\n    let k = 3\n    print(small(k + k))\n}\n",
    ] {
        let src = format!("{head}{body}");
        let e = errors(&src);
        assert!(e.iter().any(|e| e.starts_with("E0518") && e.contains("`small`")), "{src}{e:?}");
    }
    // Near misses: a call that some input or some path satisfies, or that the prover cannot show is reached, is left to run time.
    for body in [
        // one value of x satisfies it
        "fn f(x: Int) -> Int\n    requires x >= 5\n{\n    small(x)\n}\nfn main() {\n    print(f(5))\n}\n",
        // one path satisfies it
        "fn f(x: Int) -> Int {\n    var y = x\n    if x > 5 {\n        y = 0\n    }\n    small(y)\n}\nfn main() {\n    print(f(11))\n}\n",
        // never reached
        "fn f(x: Int) -> Int\n    requires x < 3\n{\n    if x > 10 {\n        return small(x)\n    }\n    x\n}\nfn main() {\n    print(f(1))\n}\n",
        // reached only where a condition the prover does not follow holds
        "fn f(s: Str) -> Int {\n    if s == \"no\" {\n        let k = 5\n        return small(k + k)\n    }\n    1\n}\nfn main() {\n    print(f(\"yes\"))\n}\n",
        // after a call that does not return
        "fn f() -> Int {\n    panic(\"stop\")\n    let k = 5\n    small(k + k)\n}\nfn main() {\n    if false {\n        print(f())\n    }\n}\n",
        // in a loop that may not run
        "fn f(n: Int) -> Int {\n    var t = 0\n    for i in 0..n {\n        let k = 5\n        t = small(k + k)\n        print(i)\n    }\n    t\n}\nfn main() {\n    print(f(0))\n}\n",
        // the right side of `and` that the left side never lets run
        "fn yes(n: Int) -> Bool\n    requires n <= 5\n{\n    n > 0\n}\nfn f(x: Int) -> Bool\n    requires x < 3\n{\n    x > 10 and yes(x)\n}\nfn main() {\n    print(f(1))\n}\n",
        // `mut` changes it before the call
        "fn zero(mut n: Int) {\n    n = 0\n}\nfn main() {\n    var k = 9\n    zero(mut k)\n    print(small(k))\n}\n",
        "fn main() {\n    var a = 9\n    var b = 1\n    (a, b) = (b, a)\n    print(small(a) + b)\n}\n",
    ] {
        let src = format!("{head}{body}");
        assert!(errors(&src).is_empty(), "{src}{:?}", errors(&src));
    }
    // With constant arguments it is E0435 alone.
    let e = errors(&format!("{head}fn main() {{\n    print(small(9))\n}}\n"));
    assert_eq!(e.len(), 1, "{e:?}");
    assert!(e[0].starts_with("E0435"), "{e:?}");
}

const RANGE: &str = "struct S {\n    lo: Int\n    hi: Int\n    invariant lo <= hi\n}\n";

/// How many tests of an invariant are left in the code of `src`.
fn invariant_tests(src: &str) -> usize {
    let dir = common::program("t.sq", src);
    let o = common::siq_in(&dir, &["sir", "t.sq", "--opt=none"]);
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(o.status, 0, "{src}\n{}{}", o.stdout, o.stderr);
    o.stdout.matches("invariant #1 of `S`").count()
}

#[test]
fn an_invariant_proved_at_a_literal_has_no_test_there() {
    for body in [
        "fn main() {\n    let s = S { lo: 1, hi: 2 }\n    print(s.lo)\n}\n",
        "fn f(x: Int) -> Int !nopanic {\n    if x > 0 and x < 100 {\n        let s = S { lo: 0, hi: x }\n        return s.hi\n    }\n    0\n}\nfn main() {\n    print(f(3))\n}\n",
        "fn f(x: Int) -> Int\n    requires x >= 0\n{\n    var xs: List[S] = []\n    xs.push(S { lo: 0, hi: x })\n    xs.len()\n}\nfn main() {\n    print(f(3))\n}\n",
        "fn main() {\n    var t = 0\n    for i in 0..3 {\n        let s = S { lo: i, hi: i }\n        t += s.lo\n    }\n    print(t)\n}\n",
    ] {
        let src = format!("{RANGE}{body}");
        assert_eq!(invariant_tests(&src), 0, "{src}");
        assert!(errors(&src).is_empty(), "{src}{:?}", errors(&src));
    }
}

#[test]
fn an_invariant_that_can_fail_keeps_its_test_and_stops_the_program() {
    let change = "fn drop_to(mut n: Int) -> Int {\n    n = -5\n    0\n}\n";
    for body in [
        // an input that is not known
        "fn f(x: Int) -> Int {\n    let s = S { lo: x, hi: 3 }\n    s.lo\n}\nfn main() {\n    print(f(9))\n}\n",
        // one path is fine, the other is not
        "fn f(x: Int) -> Int {\n    var y = 0\n    if x > 5 {\n        y = 9\n    }\n    let s = S { lo: y, hi: 3 }\n    s.lo\n}\nfn main() {\n    print(f(9))\n}\n",
        // changed by a `mut` argument inside what is not followed
        "fn f() -> Int {\n    var n = 1\n    print(drop_to(mut n))\n    let s = S { lo: 0, hi: n }\n    s.lo\n}\nfn main() {\n    print(f())\n}\n",
        // changed in a loop
        "fn f() -> Int {\n    var n = 1\n    var t = 0\n    for i in 0..3 {\n        let s = S { lo: 0, hi: n }\n        t += s.lo + i\n        n -= 1\n    }\n    t\n}\nfn main() {\n    print(f())\n}\n",
        // swapped
        "fn f() -> Int {\n    var a = 1\n    var b = 2\n    (a, b) = (b, a)\n    let s = S { lo: a, hi: b }\n    s.lo\n}\nfn main() {\n    print(f())\n}\n",
        // the condition of an `if` inside an argument is not known to the proof
        "fn f(x: Int) -> Int {\n    var xs: List[S] = []\n    xs.push(S { lo: x, hi: 3 })\n    xs.len()\n}\nfn main() {\n    print(f(4))\n}\n",
    ] {
        let src = format!("{RANGE}{change}{body}");
        assert_eq!(invariant_tests(&src), 1, "{src}");
        let dir = common::program("t.sq", &src);
        let o = common::siq_in(&dir, &["run", "t.sq"]);
        let _ = std::fs::remove_dir_all(&dir);
        assert!(o.status != 0 && o.stderr.contains("invariant #1 of `S` failed"), "{src}\n{}\n{}", o.stdout, o.stderr);
        // and `!nopanic` refuses it
        let bounded = src.replace("fn f(x: Int) -> Int {", "fn f(x: Int) -> Int !nopanic {").replace("fn f() -> Int {", "fn f() -> Int !nopanic {");
        assert!(errors(&bounded).iter().any(|e| e.starts_with("E0512")), "{bounded}{:?}", errors(&bounded));
    }
}

/// E0543 stays after `siq fix`: the unused binding of a mistyped arm is not offered `_name`, which would keep the arm and
/// hide the error. A constant of the same module is found in a package too.
#[test]
fn a_mistyped_arm_stays_an_error_after_fix() {
    let dir = common::scratch("mistyped-arm");
    let source = "enum Color {\n    Red,\n    Green,\n}\nfn f(c: Color) -> Int {\n    match c {\n        Red => 1,\n        green => 2,\n    }\n}\nfn main() {\n    print(f(Color.Red))\n}\n";
    std::fs::write(dir.join("a.sq"), source).unwrap();
    let _fixed = common::siq_in(&dir, &["fix", "a.sq"]);
    let o = common::siq_in(&dir, &["check", "a.sq"]);
    assert!(o.status != 0 && o.stderr.contains("E0543"), "{}{}", o.stdout, o.stderr);
    assert!(std::fs::read_to_string(dir.join("a.sq")).unwrap().contains(" green => 2"));
    std::fs::create_dir_all(dir.join("pk/src")).unwrap();
    std::fs::write(dir.join("pk/siq.toml"), "[package]\nname = \"pk\"\nversion = \"0.1.0\"\nedition = \"2027\"\n").unwrap();
    std::fs::write(dir.join("pk/src/m.sq"), "const LIMIT: Int = 5\npub fn f(n: Int) -> Int {\n    match n {\n        limi => limi,\n    }\n}\n").unwrap();
    std::fs::write(dir.join("pk/src/main.sq"), "use pkg.m\nfn main() {\n    print(m.f(1))\n}\n").unwrap();
    let o = common::siq_in(&dir, &["check", "pk"]);
    assert!(o.status != 0 && o.stderr.contains("not the constant `LIMIT`"), "{}{}", o.stdout, o.stderr);
}

/// Every form of assignment that writes a local is seen by the prover: a tuple in a tuple, straight and in loops, and an
/// assignment in a block written inside another expression. A contract that does not hold keeps its test.
#[test]
fn what_an_assignment_writes_is_never_taken_as_unchanged() {
    let nest = "    var a = 1\n    var b = 1\n    var c = 1\n";
    let set = "((a, b), c) = ((0, 0), 0)\n";
    let cases = [
        format!("fn f() -> Int\n    ensures |r| r > 0\n{{\n{nest}    {set}    a\n}}\nfn main() {{\n    print(f())\n}}\n"),
        format!("fn f() -> Int\n    ensures |r| r > 0\n{{\n{nest}    for _i in 0..3 {{\n        {set}    }}\n    b\n}}\nfn main() {{\n    print(f())\n}}\n"),
        format!("fn f() -> Int\n    ensures |r| r > 0\n{{\n{nest}    var i = 0\n    while i < 3 {{\n        {set}        i += 1\n    }}\n    c\n}}\nfn main() {{\n    print(f())\n}}\n"),
        "fn u(x: ()) {\n    x\n}\nfn f() -> Int\n    ensures |r| r > 0\n{\n    var n = 1\n    u(if n > 0 {\n        n = 0\n    })\n    n\n}\nfn main() {\n    print(f())\n}\n".to_string(),
    ];
    for src in &cases {
        let (vs, errs) = verdicts(src);
        assert_ne!(status(&vs, "f", "ensures", 1), "proved", "{src}\n{vs:?}");
        // The prover may know the value well enough to refuse the program; else the test stays and fails.
        if errs.iter().any(|e| e.starts_with("E0518")) {
            continue;
        }
        assert!(errs.is_empty(), "{src}\n{errs:?}");
        let got = common::interp(src);
        assert!(got.as_ref().is_err_and(|e| e.contains("ensures #1 of `f` failed") || e.contains("ensures #1 of f failed")), "{src}\n{got:?}");
    }
    // A swap through a tuple in a tuple is still followed.
    let swap = "fn f() -> Int\n    ensures |r| r == 6\n{\n    var a = 1\n    var b = 2\n    var c = 3\n    ((a, b), c) = ((b, a), c)\n    a + b + c\n}\nfn main() {\n    print(f())\n}\n";
    let (vs, _) = verdicts(swap);
    assert_eq!(status(&vs, "f", "ensures", 1), "proved", "{vs:?}");
}

/// What W0005, W0014, W0017 and W0018 say holds for a `mut` list, a default body of a trait and a method on shared state.
#[test]
fn the_warnings_about_empty_contracts_see_these_too() {
    let warnings = |src: &str| {
        let dir = common::program("t.sq", src);
        let o = common::siq_in(&dir, &["check", "t.sq"]);
        let _ = std::fs::remove_dir_all(&dir);
        o.stdout + &o.stderr
    };
    let got = warnings("fn a(mut xs: List[Int]) -> Int\n    requires xs.len() < 0\n    ensures |r| r == 0\n{\n    0\n}\nfn b(mut xs: List[Int]) -> Int\n    requires xs.len() >= 0\n    ensures |r| r == 0\n{\n    0\n}\nfn main() {}\n");
    assert!(got.contains("W0014") && got.contains("W0005"), "{got}");
    let got = warnings("trait T {\n    fn f(self, n: Int) -> Int\n        ensures |r| r == 1\n    {\n        self.f(n + 1)\n    }\n}\nfn main() {}\n");
    assert!(got.contains("W0017"), "{got}");
    let got = warnings("struct S {\n    sh: Shared[Int]\n}\nimpl S {\n    fn poke(self, y: Int) -> Int\n        requires y > 0\n        ensures y > 0\n    {\n        self.sh.update(|v| v + 1)\n        y\n    }\n}\nfn main() {\n    let s = S { sh: Shared.new(0) }\n    print(s.poke(2))\n}\n");
    assert!(!got.contains("W0018"), "{got}");
    // The length at the entry says nothing about the length after the list grew.
    let src = "fn f(mut xs: List[Int]) -> Int\n    requires xs.len() == 0\n    ensures |r| r == 0\n{\n    xs.push(1)\n    xs.len()\n}\nfn main() {\n    var xs: List[Int] = []\n    print(f(mut xs))\n}\n";
    let (vs, errs) = verdicts(src);
    assert!(errs.is_empty(), "{errs:?}");
    assert_ne!(status(&vs, "f", "ensures", 1), "proved", "{vs:?}");
    let got = common::interp(src);
    assert!(got.as_ref().is_err_and(|e| e.contains("failed")), "{got:?}");
}

/// A `?` is a way out of the function wherever it is written: a promise that only holds on the other way keeps its test.
#[test]
fn a_question_mark_anywhere_in_a_statement_is_a_way_out() {
    const PRE: &str = "struct P {\n    v: Int\n}\nfn parse(x: Int) -> Res[Int, Str] {\n    if x == 0 {\n        return err(\"bad\")\n    }\n    ok(x)\n}\nfn show(x: Int) {\n    print(x)\n}\nfn noop(_u: ()) {}\n";
    for stmt in [
        "xs[0] = parse(a)?",
        "xs[parse(a)?] = 1",
        "p.v = parse(a)?",
        "p.v += parse(a)?",
        "(xs[0], p.v) = (1, parse(a)?)",
        "(xs[parse(a)?], p.v) = (1, 2)",
        "show(parse(a)?)",
        "xs.push(parse(a)?)",
        "let _ys = [parse(a)?]",
        "let _s = \"{parse(a)?}\"",
        "let _q = P { v: parse(a)? }",
        "let _w = xs[parse(a)?]",
        "if a >= 0 {\n        xs[0] = parse(a)?\n    }",
        // An `if` inside an expression is not stepped through.
        "noop(if a == 0 {\n        let _z = parse(a)?\n    })",
    ] {
        let src = format!(
            "{PRE}fn f(a: Int) -> Res[Int, Str]\n    requires a >= 0 and a < 1\n    ensures |r| a > 0\n{{\n    var xs = [0, 0]\n    var p = P {{ v: 0 }}\n    {stmt}\n    assert a > 0\n    print(xs.len() + p.v)\n    ok(5)\n}}\nfn main() {{\n    print(f(0).show())\n}}\n"
        );
        let (vs, errs) = verdicts(&src);
        assert!(errs.is_empty(), "{stmt}: {errs:?}");
        assert_eq!(status(&vs, "f", "ensures", 1), "runtime", "{stmt}");
    }
}

/// An operand that may stop the program is not folded away: no W0005 (whose patch deletes the clause) for one.
#[test]
fn a_clause_that_may_trap_is_not_always_true() {
    for (clause, always) in [
        ("(1 << 100 == 0) or true", false),
        ("(1 / 0 == 0) or true", false),
        ("(9223372036854775807 + 1 > 0) or true", false),
        ("true or (1 << 100 == 0)", true),
        ("1 == 2 or true", true),
    ] {
        let src = format!("fn f() -> Int\n    requires {clause}\n{{\n    1\n}}\nfn main() {{\n    print(f())\n}}\n");
        assert_eq!(common::codes(&src).contains(&"W0005".to_string()), always, "{clause}: {:?}", common::codes(&src));
    }
}

/// The evaluator does not know the width of a constant: a clause that computes in another type than `Int` is not called true.
#[test]
fn sized_arithmetic_is_not_always_true() {
    for (clause, always) in [("A + A > 100", false), ("(A + A > 100) or true", false), ("B + 1 > 0", true), ("A > 100", true)] {
        let src = format!("const A: U8 = 200\nconst B = 7\nfn f() -> Int\n    requires {clause}\n{{\n    1\n}}\nfn main() {{\n    print(f())\n}}\n");
        assert_eq!(common::codes(&src).contains(&"W0005".to_string()), always, "{clause}: {:?}", common::codes(&src));
    }
}

/// The `requires` of a call that stands in a place or a value the prover does not follow keeps its test.
#[test]
fn a_requires_keeps_its_test_at_a_call_that_is_not_followed() {
    const PRE: &str = "struct P {\n    v: Int\n}\nfn f(n: Int) -> Int\n    requires n >= 0 and n < 1\n{\n    n\n}\n";
    for stmt in ["xs[0] = f(k)", "p.v = f(k)", "xs[f(k)] = 1"] {
        let src = format!("{PRE}fn g(k: Int) {{\n    var xs = [0]\n    var p = P {{ v: 0 }}\n    let _a = f(0)\n    {stmt}\n    print(xs[0] + p.v)\n}}\nfn main() {{\n    g(0 - 1)\n}}\n");
        let dir = common::program("t.sq", &src);
        let o = common::siq_in(&dir, &["run", "t.sq"]);
        let _ = std::fs::remove_dir_all(&dir);
        assert!(o.status == 101 && o.stderr.contains("requires"), "{stmt}: {} {}{}", o.status, o.stdout, o.stderr);
    }
}
