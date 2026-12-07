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
fn d4(x: Int) -> Int
    ensures |r| r * 2 == x
{
    x / 2
}
fn d5(x: Int) -> Int
    ensures |r| r >= 0
{
    x / 2
}
fn d6(x: Int) -> Int
    ensures |r| r == x
{
    x / 2 * 2
}
fn d7(x: Int, y: Int) -> Int
    ensures |r| r >= 0
{
    x / y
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
fn d10(x: Int) -> Int
    ensures |r| r >= 0
{
    x % 5
}
fn main() {
    print(\"{d1(9)} {d2(0 - 7)} {d3(0 - 9)} {d4(4)} {d5(4)} {d6(4)} {d7(9, 2)} {d8(3)} {d9(0 - 8)} {d10(3)}\")
}
";
    let (vs, errs) = verdicts(src);
    assert!(errs.is_empty(), "{errs:?}");
    for (f, want) in [
        ("d1", "proved"),
        ("d2", "proved"),
        ("d3", "proved"),
        // False for odd `x`, for negative `x`, and `x / 2 * 2` is `x` only for even `x`: never proved.
        ("d4", "runtime"),
        ("d5", "runtime"),
        ("d6", "runtime"),
        ("d7", "runtime"),
        ("d8", "proved"),
        ("d9", "proved"),
        // `-3 % 5` is `-3`.
        ("d10", "runtime"),
    ] {
        assert_eq!(status(&vs, f, "ensures", 1), want, "ensures of {f}: {vs:?}");
    }
    let (out, _) = common::interp_full(src, &[]).unwrap();
    assert_eq!(out.trim(), "4 3 -4 2 2 4 4 4 -3 3");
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
    requires x.abs() > 0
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
        let t = match r.below(5) {
            0 => format!("2 * {v}"),
            1 => format!("(0 - {v})"),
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
    for _ in 0..r.below(4) {
        match r.below(15) {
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

#[test]
fn proved_contracts_never_fail_and_kept_tests_change_nothing() {
    const KEEP_ALL: [&str; 1] = ["--opt=fold,params,branch,cfg,dce,sroa,loop,pure,memo,keep_contracts"];
    let seeds: Vec<u64> = (1..=10).collect();
    let results = common::parallel(&seeds, |&seed| {
        let mut r = Rng(seed * 7919 + 17);
        let gens: Vec<Gen> = (0..30).map(|_| generate(&mut r)).collect();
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
        let src = program_of(&gens, &keep, &inputs);
        let (vs, errs) = verdicts(&src);
        assert!(errs.is_empty(), "seed {seed}: {errs:?}\n{src}");
        let plain = run_tests(&src, &[]);
        let kept = run_tests(&src, &KEEP_ALL);
        assert_eq!(plain.len(), kept.len());
        let proved = vs.iter().filter(|v| v.status == "proved").count();
        // How many proved contracts are of functions that use each new form.
        let mut forms = [0usize; 4];
        for v in vs.iter().filter(|v| v.status == "proved" && v.kind == "ensures") {
            if let Some(k) = v.f.strip_prefix('f').and_then(|n| n.parse::<usize>().ok()) {
                let b = &gens[k].body;
                for (i, pat) in ["match ", " / ", "break", " % "].iter().enumerate() {
                    if b.contains(pat) {
                        forms[i] += 1;
                    }
                }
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
                let vals = cex_values(&v.why, &g.params);
                let mut t = String::from("fn id(x: Int) -> Int {\n    x\n}\n");
                t.push_str(&format!("fn nc({}) -> Int {{\n{}}}\n", params_text(g), g.body));
                let lets: String = g.params.iter().zip(vals.iter()).map(|(p, x)| format!("    let {p} = id({x})\n")).collect();
                let reqs: String = g.reqs.iter().map(|q| format!("    assert {q}\n")).collect();
                let args = g.params.join(", ");
                t.push_str(&format!("test \"body\" {{\n{lets}    let _r = nc({args})\n}}\n"));
                t.push_str(&format!("test \"breaks\" {{\n{lets}{reqs}    let r = nc({args})\n    assert not ({})\n}}\n", g.ens[(v.index - 1) as usize]));
                let ran = run_tests(&t, &[]);
                let body = &ran[0].1;
                let breaks = &ran[1].1;
                assert!(body.ok, "seed {seed}: the body traps on the counterexample `{}` of f{k}: {}\n{t}", v.why, body.error);
                assert!(breaks.ok || breaks.error.contains("overflow") || breaks.error.contains("assert"), "seed {seed}: `{}` does not break f{k}: {}\n{t}", v.why, breaks.error);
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
    let forms: Vec<usize> = (0..4).map(|i| results.iter().map(|r| r.7[i]).sum()).collect();
    eprintln!("proved `ensures` of functions with match, `/`, break, `%`: {forms:?}");
    assert!(forms.iter().all(|&n| n > 0), "a form the prover follows is never proved in the sample: {forms:?}");
    eprintln!("contracts differential: {total} contracts, {proved} proved, {disproved} functions disproved ({cex} counterexamples run), {runs} test runs, {passing} pass, {failing} end in a failed check");
    assert!(proved > 20, "too few proofs to say anything: {proved} of {total}");
    assert!(total - proved > 20, "no near misses: {proved} of {total} proved");
    assert!(failing > 20, "the inputs never fail a check: nothing was tested");
    assert!(passing > 100, "the inputs pass too seldom to reach the code: {passing} of {runs}");
    assert!(disproved > 0 && cex > 0, "no disproved contract in the sample");
}

