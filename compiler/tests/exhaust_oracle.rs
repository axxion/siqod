//! An oracle for the exhaustiveness and reachability check (`selfhost/src/exhaust.sq`, 9.24): `match` expressions over small types are
//! made at random, every value of the type is listed, and what `siq check` says is compared with the truth.
//!
//! The types are `Bool`, `I8`, an enum without fields, an enum with tuple and named variants, `Opt` nested three deep, `Res`, and tuples
//! of them. The patterns are `_`, bindings, literals, ranges, variants, tuples and or-patterns; a guarded arm (`p if k > 0`) is opaque: it
//! never covers a value but it is reachable where its pattern is. The model below shares no code with the compiler and decides:
//!   * a match is exhaustive when every value is matched by some unguarded arm;
//!   * an arm is unreachable when no value that it matches is left by the unguarded arms before it.
//! Soundness (a `FAIL`): silence on a match that misses a value; an `E0430` witness that matches nothing missed (a witness is a pattern, and
//! a pattern shown as `_` for an integer stands for some value, so it must contain a missed one); a `W0002` on an arm that can fire.
//! Imprecision (counted): a witness over integers that is covered after all (a column of ranges covers all of `I8`), a match on integers that is exhaustive and reported as not (the compiler treats integer types as unbounded, the
//! message says so), an unreachable arm over integers that is not reported (ranges are compared as wholes). Over the other types the
//! algorithm is exact and the same two cases are a `FAIL` too.
//!
//! The default run is small; `SIQ_FUZZ_RUNS=N` makes N matches and `SIQ_FUZZ_SEED=S` another start.

mod common;

use std::fmt::Write as _;

#[derive(Clone, Debug)]
enum Ty {
    Bool,
    I8,
    Color,
    Sh,
    Opt(Box<Ty>),
    Res(Box<Ty>, Box<Ty>),
    Tup(Vec<Ty>),
    List(Box<Ty>),
}

#[derive(Clone, Debug, PartialEq)]
enum V {
    B(bool),
    I(i64),
    C(usize, Vec<V>),
    T(Vec<V>),
    L(Vec<V>),
}

/// A pattern. `Rng(lo, hi, exclusive_style)` matches `lo..=hi`.
#[derive(Clone, Debug)]
enum Pt {
    Wild,
    Bind(usize),
    B(bool),
    I(i64),
    Rng(i64, i64, bool),
    Var(usize, Vec<Pt>, bool),
    Tup(Vec<Pt>),
    Or(Vec<Pt>),
    /// `[pre.., .., post..]`; without the middle (`None`) a fixed length. `Some(true)` binds the rest.
    Slice(Vec<Pt>, Option<bool>, Vec<Pt>),
}

/// The variants of an enum type: name, field types, and the field names of a named variant.
fn variants(t: &Ty) -> Vec<(&'static str, Vec<Ty>, Option<Vec<&'static str>>)> {
    match t {
        Ty::Color => vec![("R", vec![], None), ("G", vec![], None), ("B", vec![], None)],
        Ty::Sh => vec![
            ("A", vec![], None),
            ("P", vec![Ty::Color, Ty::Bool], None),
            ("Q", vec![Ty::Bool], None),
            ("S", vec![Ty::Color, Ty::Bool], Some(vec!["c", "f"])),
        ],
        Ty::Opt(a) => vec![("some", vec![(**a).clone()], None), ("none", vec![], None)],
        Ty::Res(a, b) => vec![("ok", vec![(**a).clone()], None), ("err", vec![(**b).clone()], None)],
        _ => vec![],
    }
}

fn name(t: &Ty) -> String {
    match t {
        Ty::Bool => "Bool".into(),
        Ty::I8 => "I8".into(),
        Ty::Color => "Color".into(),
        Ty::Sh => "Sh".into(),
        Ty::Opt(a) => format!("Opt[{}]", name(a)),
        Ty::Res(a, b) => format!("Res[{},{}]", name(a), name(b)),
        Ty::Tup(ts) => format!("({})", ts.iter().map(name).collect::<Vec<_>>().join(",")),
        Ty::List(a) => format!("List[{}]", name(a)),
    }
}

fn has_int(t: &Ty) -> bool {
    match t {
        Ty::I8 => true,
        Ty::Opt(a) => has_int(a),
        Ty::Res(a, b) => has_int(a) || has_int(b),
        Ty::Tup(ts) => ts.iter().any(has_int),
        Ty::List(a) => has_int(a),
        _ => false,
    }
}

fn values(t: &Ty) -> Vec<V> {
    match t {
        Ty::Bool => vec![V::B(false), V::B(true)],
        Ty::I8 => (-128..=127).map(V::I).collect(),
        // The patterns name at most three elements, so lists of up to five stand for every longer one.
        Ty::List(a) => {
            let vs = values(a);
            let mut all = vec![V::L(vec![])];
            let mut last: Vec<Vec<V>> = vec![vec![]];
            for _ in 0..5 {
                last = last.into_iter().flat_map(|p| vs.iter().map(move |v| [p.clone(), vec![v.clone()]].concat())).collect();
                all.extend(last.iter().cloned().map(V::L));
            }
            all
        }
        Ty::Tup(ts) => {
            let mut out = vec![vec![]];
            for t in ts {
                let vs = values(t);
                out = out.into_iter().flat_map(|p| vs.iter().map(move |v| [p.clone(), vec![v.clone()]].concat())).collect();
            }
            out.into_iter().map(V::T).collect()
        }
        _ => {
            let mut out = vec![];
            for (i, (_, fs, _)) in variants(t).iter().enumerate() {
                let mut args = vec![vec![]];
                for f in fs {
                    let vs = values(f);
                    args = args.into_iter().flat_map(|p| vs.iter().map(move |v| [p.clone(), vec![v.clone()]].concat())).collect();
                }
                out.extend(args.into_iter().map(|a| V::C(i, a)));
            }
            out
        }
    }
}

fn matches(p: &Pt, v: &V) -> bool {
    match (p, v) {
        (Pt::Wild | Pt::Bind(_), _) => true,
        (Pt::B(a), V::B(b)) => a == b,
        (Pt::I(a), V::I(b)) => a == b,
        (Pt::Rng(lo, hi, _), V::I(b)) => lo <= b && b <= hi,
        (Pt::Var(i, ps, _), V::C(j, vs)) => i == j && ps.len() == vs.len() && ps.iter().zip(vs).all(|(p, v)| matches(p, v)),
        (Pt::Tup(ps), V::T(vs)) => ps.iter().zip(vs).all(|(p, v)| matches(p, v)),
        (Pt::Or(ps), v) => ps.iter().any(|p| matches(p, v)),
        (Pt::Slice(pre, rest, post), V::L(vs)) => {
            let fits = if rest.is_some() { vs.len() >= pre.len() + post.len() } else { vs.len() == pre.len() };
            fits && pre.iter().zip(vs).all(|(p, v)| matches(p, v)) && post.iter().rev().zip(vs.iter().rev()).all(|(p, v)| matches(p, v))
        }
        _ => false,
    }
}

fn show(p: &Pt, t: &Ty) -> String {
    match p {
        Pt::Wild => "_".into(),
        Pt::Bind(n) => format!("b{n}"),
        Pt::B(b) => b.to_string(),
        Pt::I(i) => i.to_string(),
        Pt::Rng(lo, hi, excl) => {
            if *excl {
                format!("{lo}..{}", hi + 1)
            } else {
                format!("{lo}..={hi}")
            }
        }
        Pt::Var(i, ps, dots) => {
            let (n, fs, named) = &variants(t)[*i];
            match named {
                Some(names) => {
                    let parts: Vec<String> = (0..ps.len())
                        .filter(|&k| !(*dots && matches!(ps[k], Pt::Wild)))
                        .map(|k| format!("{}:{}", names[k], show(&ps[k], &fs[k])))
                        .collect();
                    let tail = if *dots { if parts.is_empty() { ".." } else { ",.." } } else { "" };
                    format!("{n}{{{}{tail}}}", parts.join(","))
                }
                None if ps.is_empty() => n.to_string(),
                None => format!("{n}({})", ps.iter().zip(fs).map(|(p, t)| show(p, t)).collect::<Vec<_>>().join(",")),
            }
        }
        Pt::Tup(ps) => {
            let Ty::Tup(ts) = t else { panic!("tuple pattern on {t:?}") };
            format!("({})", ps.iter().zip(ts).map(|(p, t)| show(p, t)).collect::<Vec<_>>().join(","))
        }
        Pt::Or(ps) => ps.iter().map(|p| show(p, t)).collect::<Vec<_>>().join("|"),
        Pt::Slice(pre, rest, post) => {
            let Ty::List(e) = t else { panic!("list pattern on {t:?}") };
            let mut parts: Vec<String> = pre.iter().map(|p| show(p, e)).collect();
            if let Some(bind) = rest {
                parts.push(if *bind { format!("..r{}", pre.len() * 3 + post.len()) } else { "..".into() });
            }
            parts.extend(post.iter().map(|p| show(p, e)));
            format!("[{}]", parts.join(","))
        }
    }
}

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 >> 11
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
    fn chance(&mut self, percent: usize) -> bool {
        self.below(100) < percent
    }
}

const INTS: [i64; 8] = [-128, -1, 0, 1, 2, 5, 100, 127];

fn gen_ty(r: &mut Rng, depth: usize) -> Ty {
    let k = r.below(if depth > 1 { 6 } else { 15 });
    match k {
        0 => Ty::Bool,
        1 => Ty::I8,
        2 => Ty::Color,
        3 => Ty::Sh,
        4 => Ty::Opt(Box::new(if depth < 3 { gen_ty(r, depth + 1) } else { Ty::Bool })),
        5 => Ty::Res(Box::new(Ty::Bool), Box::new(Ty::Color)),
        6 | 7 => Ty::Tup(vec![gen_ty(r, depth + 2), gen_ty(r, depth + 2)]),
        8 => Ty::Tup(vec![Ty::Bool, Ty::Bool, Ty::Bool]),
        9 => Ty::Opt(Box::new(Ty::Opt(Box::new(Ty::Opt(Box::new(Ty::Bool)))))),
        10 => Ty::Tup(vec![Ty::Color, Ty::Sh]),
        12 => Ty::List(Box::new(Ty::Bool)),
        13 => Ty::Opt(Box::new(Ty::List(Box::new(Ty::Color)))),
        14 => Ty::Tup(vec![Ty::List(Box::new(Ty::Bool)), Ty::Bool]),
        _ => Ty::Opt(Box::new(Ty::Sh)),
    }
}

fn gen_pat(r: &mut Rng, t: &Ty, depth: usize, in_or: bool, binds: &mut usize) -> Pt {
    if depth >= 4 || r.chance(22) {
        return Pt::Wild;
    }
    if !in_or && r.chance(6) {
        *binds += 1;
        return Pt::Bind(*binds);
    }
    if r.chance(14) {
        let n = 2 + r.below(2);
        return Pt::Or((0..n).map(|_| gen_pat(r, t, depth + 1, true, binds)).collect());
    }
    match t {
        Ty::Bool => Pt::B(r.chance(50)),
        Ty::I8 => {
            if r.chance(50) {
                Pt::I(INTS[r.below(INTS.len())])
            } else {
                let (a, b) = (r.below(INTS.len()), r.below(INTS.len()));
                let (lo, hi) = if INTS[a] <= INTS[b] { (INTS[a], INTS[b]) } else { (INTS[b], INTS[a]) };
                if lo == hi {
                    Pt::I(lo)
                } else {
                    Pt::Rng(lo, hi, hi < 127 && r.chance(40))
                }
            }
        }
        Ty::Tup(ts) => Pt::Tup(ts.iter().map(|t| gen_pat(r, t, depth + 1, in_or, binds)).collect()),
        Ty::List(e) => {
            let dots = r.chance(55);
            let (a, b) = if dots { (r.below(3), r.below(3)) } else { (r.below(4), 0) };
            let pre = (0..a).map(|_| gen_pat(r, e, depth + 1, true, binds)).collect();
            let post = (0..b).map(|_| gen_pat(r, e, depth + 1, true, binds)).collect();
            // A rest that binds is a name: not inside an or-pattern, whose sides must bind the same names.
            Pt::Slice(pre, dots.then(|| !in_or && r.chance(20)), post)
        }
        _ => {
            let vs = variants(t);
            let i = r.below(vs.len());
            let args = vs[i].1.iter().map(|t| gen_pat(r, t, depth + 1, in_or, binds)).collect();
            Pt::Var(i, args, vs[i].2.is_some() && r.chance(50))
        }
    }
}

/// The pattern that matches exactly `v`.
fn value_pat(v: &V) -> Pt {
    match v {
        V::B(b) => Pt::B(*b),
        V::I(i) => Pt::I(*i),
        V::C(i, a) => Pt::Var(*i, a.iter().map(value_pat).collect(), false),
        V::T(a) => Pt::Tup(a.iter().map(value_pat).collect()),
        V::L(a) => Pt::Slice(a.iter().map(value_pat).collect(), None, vec![]),
    }
}

struct Case {
    ty: Ty,
    arms: Vec<(Pt, bool)>,
}

fn gen_case(r: &mut Rng) -> Case {
    let ty = gen_ty(r, 0);
    let mut binds = 0;
    let mut arms: Vec<(Pt, bool)> = vec![];
    let vals = values(&ty);
    if !has_int(&ty) && vals.len() <= 40 && r.chance(30) {
        // One arm for each value, in a random order, and one of them missing half of the time.
        let mut vs = vals.clone();
        for i in (1..vs.len()).rev() {
            let j = r.below(i + 1);
            vs.swap(i, j);
        }
        if r.chance(50) {
            vs.pop();
        }
        arms = vs.iter().map(|v| (value_pat(v), r.chance(8))).collect();
    } else {
        for _ in 0..1 + r.below(7) {
            if !arms.is_empty() && r.chance(12) {
                let i = r.below(arms.len());
                arms.push((arms[i].0.clone(), r.chance(20)));
            } else {
                arms.push((gen_pat(r, &ty, 0, false, &mut binds), r.chance(15)));
            }
        }
        if r.chance(35) {
            arms.push((Pt::Wild, false));
        }
    }
    if arms.is_empty() {
        arms.push((Pt::Wild, false));
    }
    Case { ty, arms }
}

/// What the model says: whether the match is exhaustive, and for each arm whether it can fire.
fn truth(c: &Case) -> (bool, Vec<bool>) {
    let vals = values(&c.ty);
    let covered = |v: &V| c.arms.iter().any(|(p, g)| !g && matches(p, v));
    let exhaustive = vals.iter().all(covered);
    let live: Vec<bool> = (0..c.arms.len())
        .map(|i| vals.iter().any(|v| matches(&c.arms[i].0, v) && !c.arms[..i].iter().any(|(p, g)| !g && matches(p, v))))
        .collect();
    (exhaustive, live)
}

/// A witness as the compiler shows it, read back as a pattern of type `t`.
struct Parser<'a> {
    s: &'a [u8],
    i: usize,
}

impl Parser<'_> {
    fn ws(&mut self) {
        while self.i < self.s.len() && self.s[self.i] == b' ' {
            self.i += 1;
        }
    }
    fn eat(&mut self, c: u8) -> bool {
        self.ws();
        if self.s.get(self.i) == Some(&c) {
            self.i += 1;
            true
        } else {
            false
        }
    }
    fn ident(&mut self) -> String {
        self.ws();
        let st = self.i;
        while self.i < self.s.len() && (self.s[self.i].is_ascii_alphanumeric() || self.s[self.i] == b'_') {
            self.i += 1;
        }
        String::from_utf8_lossy(&self.s[st..self.i]).into_owned()
    }
    fn pat(&mut self, t: &Ty) -> Result<Pt, String> {
        if self.eat(b'(') {
            let Ty::Tup(ts) = t else { return Err(format!("a tuple witness for {t:?}")) };
            let mut ps = vec![];
            for (k, t) in ts.iter().enumerate() {
                if k > 0 && !self.eat(b',') {
                    return Err("a comma".into());
                }
                ps.push(self.pat(t)?);
            }
            return if self.eat(b')') { Ok(Pt::Tup(ps)) } else { Err("a closing parenthesis".into()) };
        }
        if self.eat(b'[') {
            let Ty::List(e) = t else { return Err(format!("a list witness for {t:?}")) };
            let (mut pre, mut post, mut rest) = (vec![], vec![], None);
            loop {
                if self.eat(b']') {
                    return Ok(Pt::Slice(pre, rest, post));
                }
                if self.eat(b',') {
                    continue;
                }
                if self.eat(b'.') {
                    self.eat(b'.');
                    rest = Some(false);
                    continue;
                }
                let p = self.pat(e)?;
                if rest.is_some() {
                    post.push(p);
                } else {
                    pre.push(p);
                }
            }
        }
        let id = self.ident();
        match id.as_str() {
            "_" => return Ok(Pt::Wild),
            "true" => return Ok(Pt::B(true)),
            "false" => return Ok(Pt::B(false)),
            _ => {}
        }
        let vs = variants(t);
        let Some(i) = vs.iter().position(|v| v.0 == id) else { return Err(format!("`{id}` is no variant of {t:?}")) };
        let (_, fs, named) = &vs[i];
        let mut args = vec![Pt::Wild; fs.len()];
        if self.eat(b'(') {
            for (k, t) in fs.iter().enumerate() {
                if k > 0 && !self.eat(b',') {
                    return Err("a comma".into());
                }
                args[k] = self.pat(t)?;
            }
            if !self.eat(b')') {
                return Err("a closing parenthesis".into());
            }
        } else if self.eat(b'{') {
            let names = named.clone().ok_or("braces on a variant without names")?;
            loop {
                if self.eat(b'}') {
                    break;
                }
                if self.eat(b'.') {
                    self.eat(b'.');
                    continue;
                }
                if self.eat(b',') {
                    continue;
                }
                let f = self.ident();
                let k = names.iter().position(|n| *n == f).ok_or(format!("no field `{f}`"))?;
                if !self.eat(b':') {
                    return Err("a colon".into());
                }
                args[k] = self.pat(&fs[k])?;
            }
        }
        Ok(Pt::Var(i, args, false))
    }
}

/// The diagnostics of one `siq check`: (code, line, message).
fn diagnostics(text: &str) -> Vec<(String, usize, String)> {
    let mut out = vec![];
    let mut cur: Option<(String, String)> = None;
    for l in text.lines() {
        if let Some(rest) = l.strip_prefix("error[").or_else(|| l.strip_prefix("warning[")) {
            let (code, msg) = rest.split_once("]: ").unwrap_or((rest, ""));
            cur = Some((code.to_string(), msg.to_string()));
        } else if let Some(at) = l.trim_start().strip_prefix("--> ") {
            if let Some((code, msg)) = cur.take() {
                let line: usize = at.rsplitn(3, ':').nth(1).and_then(|n| n.parse().ok()).unwrap_or(0);
                out.push((code, line, msg));
            }
        }
    }
    out
}

const HEAD: &str = "enum Color{\nR\nG\nB\n}\nenum Sh{\nA\nP(Color,Bool)\nQ(Bool)\nS{c:Color,f:Bool}\n}\nfn main(){\n}\n";

#[derive(Default, Debug)]
struct Stats {
    matches: usize,
    exhaustive: usize,
    non_exhaustive: usize,
    witnesses: usize,
    arms: usize,
    unreachable: usize,
    guarded: usize,
    int_not_exhaustive: usize,
    int_unreachable_missed: usize,
    int_false_witness: usize,
}

/// Makes `n` matches from `seed`, checks them in one program, and returns the failures.
fn run_chunk(seed: u64, n: usize, stats: &mut Stats) -> Vec<String> {
    let mut r = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
    let mut src = String::from(HEAD);
    let mut line = HEAD.lines().count();
    // (case, line of the first arm, line of each arm)
    let mut cases: Vec<(Case, usize, Vec<usize>)> = vec![];
    for k in 0..n {
        let c = gen_case(&mut r);
        writeln!(src, "fn f{k}(x:{},k:Int)->Int{{\nmatch x{{", name(&c.ty)).unwrap();
        line += 2;
        let first = line + 1;
        let mut lines = vec![];
        for (i, (p, g)) in c.arms.iter().enumerate() {
            let pat = show(p, &c.ty);
            writeln!(src, "{pat}{}=>{i}", if *g { " if k>0" } else { "" }).unwrap();
            line += 1;
            lines.push(line);
        }
        src.push_str("}\n}\n");
        line += 2;
        cases.push((c, first, lines));
    }
    let dir = common::scratch("exhoracle");
    let file = dir.join("m.sq");
    std::fs::write(&file, &src).unwrap();
    let o = common::siq_in(&dir, &["check", "m.sq"]);
    let diags = diagnostics(&format!("{}{}", o.stdout, o.stderr));
    let mut fails = vec![];
    // Anything but the two diagnostics under test (and warnings) is a fault of the generator or of the compiler.
    for (code, l, msg) in &diags {
        if code != "E0430" && !code.starts_with('W') {
            fails.push(format!("unexpected {code} at line {l}: {msg}"));
        }
    }
    if !fails.is_empty() {
        let keep = &fails.len().min(5);
        fails.truncate(*keep);
        return fails;
    }
    for (c, first, lines) in cases.iter() {
        let (exhaustive, live) = truth(c);
        let ints = has_int(&c.ty);
        let desc = || {
            let arms: Vec<String> = c.arms.iter().map(|(p, g)| format!("{}{}", show(p, &c.ty), if *g { " if k>0" } else { "" })).collect();
            format!("match on {}: {}", name(&c.ty), arms.join(" ; "))
        };
        stats.matches += 1;
        stats.arms += c.arms.len();
        stats.guarded += c.arms.iter().filter(|a| a.1).count();
        // E0430 sits on the first arm.
        let missing = diags.iter().find(|d| d.0 == "E0430" && d.1 == *first);
        match (missing, exhaustive) {
            (None, true) => stats.exhaustive += 1,
            (None, false) => {
                stats.non_exhaustive += 1;
                fails.push(format!("SOUNDNESS: not reported as non-exhaustive although a value reaches no arm: {}", desc()));
            }
            (Some(d), true) => {
                stats.exhaustive += 1;
                if ints {
                    stats.int_not_exhaustive += 1;
                } else {
                    fails.push(format!("exhaustive match reported as non-exhaustive ({}): {}", d.2, desc()));
                }
            }
            (Some(d), false) => {
                stats.non_exhaustive += 1;
                let segs: Vec<&str> = d.2.split('`').collect();
                let wits: Vec<&str> = segs.iter().skip(3).step_by(2).copied().collect();
                if wits.is_empty() {
                    fails.push(format!("a non-exhaustive match with no witness ({}): {}", d.2, desc()));
                }
                let vals = values(&c.ty);
                for w in wits {
                    stats.witnesses += 1;
                    let mut p = Parser { s: w.as_bytes(), i: 0 };
                    match p.pat(&c.ty) {
                        Ok(wp) => {
                            let missed = vals.iter().any(|v| matches(&wp, v) && !c.arms.iter().any(|(p, g)| !g && matches(p, v)));
                            if !missed && ints {
                                // The integer types are unbounded to the check: a column of ranges that covers all of `I8` still leaves a
                                // value in its eyes, and the witness shows it (known, counted).
                                stats.int_false_witness += 1;
                            } else if !missed {
                                fails.push(format!("the witness `{w}` matches no missed value: {}", desc()));
                            }
                        }
                        Err(e) => fails.push(format!("the witness `{w}` cannot be read ({e}): {}", desc())),
                    }
                }
            }
        }
        for (i, l) in lines.iter().enumerate() {
            let warned = diags.iter().any(|d| d.0 == "W0002" && d.1 == *l);
            if !live[i] {
                stats.unreachable += 1;
            }
            match (warned, live[i]) {
                (true, true) => fails.push(format!("SOUNDNESS: arm {i} can fire and is reported unreachable: {}", desc())),
                (false, false) if ints => stats.int_unreachable_missed += 1,
                (false, false) => fails.push(format!("unreachable arm {i} not reported: {}", desc())),
                _ => {}
            }
        }
    }
    fails
}

#[test]
fn the_exhaustiveness_check_agrees_with_every_value_of_small_types() {
    let total: usize = std::env::var("SIQ_FUZZ_RUNS").ok().and_then(|v| v.parse().ok()).unwrap_or(900);
    let seed: u64 = std::env::var("SIQ_FUZZ_SEED").ok().and_then(|v| v.parse().ok()).unwrap_or(1);
    let chunk = 100;
    let chunks: Vec<u64> = (0..total.div_ceil(chunk) as u64).map(|i| seed * 1000 + i).collect();
    let results = common::parallel(&chunks, |s| {
        let mut st = Stats::default();
        let f = run_chunk(*s, chunk, &mut st);
        (st, f)
    });
    let mut all = Stats::default();
    let mut fails = vec![];
    for (st, f) in results {
        all.matches += st.matches;
        all.exhaustive += st.exhaustive;
        all.non_exhaustive += st.non_exhaustive;
        all.witnesses += st.witnesses;
        all.arms += st.arms;
        all.unreachable += st.unreachable;
        all.guarded += st.guarded;
        all.int_not_exhaustive += st.int_not_exhaustive;
        all.int_unreachable_missed += st.int_unreachable_missed;
        all.int_false_witness += st.int_false_witness;
        fails.extend(f);
    }
    eprintln!("{all:?}");
    assert!(fails.is_empty(), "{} failures, the first ones:\n{}\n{all:?}", fails.len(), fails.iter().take(12).cloned().collect::<Vec<_>>().join("\n"));
    // Both answers, redundant arms, guards and witnesses must all have occurred, or the run proves nothing.
    assert!(all.matches >= total, "{all:?}");
    assert!(all.exhaustive * 10 >= all.matches, "{all:?}");
    assert!(all.non_exhaustive * 10 >= all.matches, "{all:?}");
    assert!(all.witnesses >= all.non_exhaustive, "{all:?}");
    assert!(all.unreachable * 20 >= all.arms, "{all:?}");
    assert!(all.guarded * 20 >= all.arms, "{all:?}");
    // The imprecision over integers stays what it is (0.1 to 0.2 percent of the matches, 0.05 to 0.08 percent of the arms in 100,000
    // matches). A `covers` that forgets the end of a range doubles the count of missed unreachable arms (67 to 135 in 20,000 matches), which
    // only a larger run (`SIQ_FUZZ_RUNS=20000`) can tell from noise: the default run of 900 has a handful.
    assert!(all.int_not_exhaustive * 100 <= all.matches + 100, "{all:?}");
    assert!(all.int_unreachable_missed * 1000 <= all.arms + 5000, "{all:?}");
    assert!(all.int_false_witness * 100 <= all.matches + 100, "{all:?}");
}
