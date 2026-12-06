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

fn generate(r: &mut Rng) -> Gen {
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
        match r.below(10) {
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
        (proved, vs.len(), failed_with_check, bad.len(), cex_checked, plain.len(), plain.iter().filter(|(_, p)| p.ok).count())
    });
    let proved: usize = results.iter().map(|r| r.0).sum();
    let total: usize = results.iter().map(|r| r.1).sum();
    let failing: usize = results.iter().map(|r| r.2).sum();
    let disproved: usize = results.iter().map(|r| r.3).sum();
    let cex: usize = results.iter().map(|r| r.4).sum();
    let runs: usize = results.iter().map(|r| r.5).sum();
    let passing: usize = results.iter().map(|r| r.6).sum();
    eprintln!("contracts differential: {total} contracts, {proved} proved, {disproved} functions disproved ({cex} counterexamples run), {runs} test runs, {passing} pass, {failing} end in a failed check");
    assert!(proved > 20, "too few proofs to say anything: {proved} of {total}");
    assert!(total - proved > 20, "no near misses: {proved} of {total} proved");
    assert!(failing > 20, "the inputs never fail a check: nothing was tested");
    assert!(passing > 100, "the inputs pass too seldom to reach the code: {passing} of {runs}");
    assert!(disproved > 0 && cex > 0, "no disproved contract in the sample");
}

