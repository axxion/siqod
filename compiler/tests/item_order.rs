//! The order of the items of a file decides nothing: not what is accepted, not what is said. A type that is inferred once and read by several items is the danger (`const XS = [1, 2]`
//! had an open element type that the first function checked fixed for all others). The items of the programs of `tests/diag` and of drawn programs full of constants, closures and
//! integer parameters are shuffled, and the diagnostics are compared, each by its item and its place in it.

mod common;

use common::json::{parse, Value};
use std::collections::BTreeMap;
use std::path::Path;

/// The top-level items of a file, each with the attributes and comments before it (none: it has something else at the top, or a text this splitter does not read).
fn items(src: &str) -> Option<Vec<String>> {
    if src.contains('\r') || src.contains("\"\"\"") {
        return None;
    }
    let b = src.as_bytes();
    // What the scanner is in: `None` a text, `Some(n)` code of an interpolation with `n` open braces.
    let mut inside: Vec<Option<i32>> = vec![];
    let (mut depth, mut i, mut from) = (0i32, 0, 0);
    let mut pieces: Vec<&str> = vec![];
    while i < b.len() {
        if let Some(None) = inside.last() {
            match b[i] {
                b'\\' => i += 1,
                b'"' => drop(inside.pop()),
                b'{' => inside.push(Some(0)),
                _ => {}
            }
            i += 1;
            continue;
        }
        match b[i] {
            b'"' => inside.push(None),
            b'\'' => {
                // A character literal (never a quote of a comment: those are skipped below).
                let end = (i + 2..(i + 14).min(b.len())).find(|&k| b[k] == b'\'' && !(k == i + 2 && b[i + 1] == b'\\'))?;
                i = end;
            }
            b'/' if b.get(i + 1) == Some(&b'/') => {
                while i < b.len() && b[i] != b'\n' {
                    i += 1;
                }
                continue;
            }
            b'{' | b'(' | b'[' => match inside.last_mut() {
                Some(Some(n)) => *n += 1,
                _ => depth += 1,
            },
            b'}' if inside.last() == Some(&Some(0)) => drop(inside.pop()),
            b'}' | b')' | b']' => match inside.last_mut() {
                Some(Some(n)) => *n -= 1,
                _ => depth -= 1,
            },
            b'\n' if inside.is_empty() && depth == 0 => {
                pieces.push(&src[from..=i]);
                from = i + 1;
            }
            _ => {}
        }
        i += 1;
    }
    if !inside.is_empty() || depth != 0 {
        return None;
    }
    let last = format!("{}\n", &src[from..]);
    if from < b.len() {
        pieces.push(&last);
    }
    let (mut out, mut before) = (vec![], String::new());
    for p in pieces {
        before += p;
        let word: String = p.chars().take_while(|c| c.is_ascii_alphanumeric()).collect();
        let whole = ["pub", "priv", "fn", "const", "struct", "enum", "impl", "trait", "test", "prop", "fuzz", "bench", "type", "use", "extern", "unsafe"].contains(&word.as_str());
        if whole || p.starts_with('@') && ["fn ", "struct ", "enum ", "impl ", "const ", "trait "].iter().any(|k| p.contains(k)) {
            out.push(std::mem::take(&mut before));
        } else if !(p.trim().is_empty() || p.starts_with("//") || p.starts_with('@')) {
            return None;
        }
    }
    if !before.is_empty() {
        out.push(before);
    }
    Some(out)
}

struct Rng(u64);

impl Rng {
    fn below(&mut self, n: usize) -> usize {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        ((self.0 >> 33) % n as u64) as usize
    }
    fn pick<'a>(&mut self, xs: &[&'a str]) -> &'a str {
        xs[self.below(xs.len())]
    }
}

/// A program of constants without a type that read each other in any order, and functions that read them as this type or that.
fn drawn(r: &mut Rng) -> Vec<String> {
    let n = 3 + r.below(5);
    let mut out = vec![
        "fn ints(xs: List[Int]) -> Int {\n    xs.len()\n}\n".to_string(),
        "fn floats(xs: List[Float]) -> Int {\n    xs.len()\n}\n".to_string(),
        "fn words(xs: List[Str]) -> Int {\n    xs.len()\n}\n".to_string(),
        "fn maybe(x: Opt[Int]) -> Int {\n    x.unwrap_or(0)\n}\n".to_string(),
        "fn two[T](x: T) -> List[T] {\n    [x, x]\n}\n".to_string(),
        "fn say(n: Int) -> Int {\n    print(n)\n    n\n}\n".to_string(),
        "struct V[const N: Int] {\n    x: Int\n}\n".to_string(),
        "fn wide[const N: Int](v: V[N]) -> Int where N >= 4 {\n    v.x + N\n}\n".to_string(),
    ];
    // Every other program is one that is accepted: each constant reads those of a lower number only, and has a type its readers take (its kind: number, ints, floats, option, closure).
    if r.below(2) == 0 {
        let mut kinds: Vec<usize> = vec![];
        for k in 0..n {
            let of = |r: &mut Rng, kind: usize| {
                let fit: Vec<usize> = (0..k).filter(|&j| kinds[j] == kind).collect();
                if fit.is_empty() { ["3", "[4, 5]", "[0.5]", "some(6)", ""][kind].to_string() } else { format!("C{}", fit[r.below(fit.len())]) }
            };
            let kind = r.below(5);
            let (a, b, c, d) = (of(r, 0), of(r, 1), of(r, 2), of(r, 3));
            let init = match kind {
                0 => r.pick(&["a + 1", "b.len()", "d.unwrap_or(0)", "two(a).len()", "wide(V[5] { x: a })"]),
                1 => r.pick(&["[a, 2]", "b + [1]", "two(a)", "b.map(|v| v * 2)", "[[], b][1]"]),
                2 => r.pick(&["[1, 2.5]", "c + [1]", "two(2.5)", "[1.5, a.to[Float]()]"]),
                3 => r.pick(&["some(a)", "[none, d][1]", "d.map(|v| v + 1)"]),
                _ => r.pick(&["|x: Int| x + a", "|x: Int| x + b.len()"]),
            };
            // (the letters are names of their own in the text above)
            let mut text = String::new();
            let cs: Vec<char> = init.chars().collect();
            for (i, &ch) in cs.iter().enumerate() {
                let alone = !(i > 0 && (cs[i - 1].is_alphanumeric() || cs[i - 1] == '.' || cs[i - 1] == '_')) && !cs.get(i + 1).is_some_and(|x| x.is_alphanumeric() || *x == '_');
                match ch {
                    'a' if alone => text += &a,
                    'b' if alone => text += &b,
                    'c' if alone => text += &c,
                    'd' if alone => text += &d,
                    _ => text.push(ch),
                }
            }
            out.push(format!("const C{k} = {text}\n"));
            let read = ["C# + 1", "ints(C#)", "floats(C#)", "maybe(C#)", "C#(2)"][kind].replace('#', &k.to_string());
            out.push(format!("fn r{k}() -> Int {{\n    {read}\n}}\n"));
            // (a function that waits is taken apart by a pass that holds the constant to the type its value has)
            out.push(format!("fn w{k}() -> Int !async {{\n    task.yield_now()\n    let f = || {read}\n    task.scope(|s| s.spawn(|| {read}).join()) + f()\n}}\n"));
            kinds.push(kind);
        }
        out.push(format!("fn main() !async {{\n    print(r0() + {})\n}}\n", (0..n).map(|k| format!("w{k}()")).collect::<Vec<_>>().join(" + ")));
        out.insert(0, "use std.task\n".to_string());
        return out;
    }
    for k in 0..n {
        let c = format!("C{}", r.below(n));
        let init = r
            .pick(&[
                "1", "2.5", "[1, 2]", "[1, 2.5]", "[]", "none", "some(3)", "Map.new()", "Map.of([(\"a\", 1)])", "(1, [2])", "|x| x + 1", "|x| x", "|x| x.len()", "|s: Str| s.len()", "ok(1)",
                "two(1)", "two([])", "two(2.0)", "[[], [1]]", "[@]", "(@, 1)", "two(@)", "some(@)", "@", "@.len()", "@ + 1", "[@, 1]", "V[4] { x: 1 }", "V[2] { x: 1 }", "Ptr.null()", "\"a\"",
                "[1, 2].map(|v| v * 2)", "@.map(|v| v)", "|n: Int| say(n)", "say", "r0", "r0()",
            ])
            .replace('@', &c);
        let ty = if r.below(8) == 0 { r.pick(&[": List[Float]", ": Int", ": Opt[Int]"]) } else { "" };
        out.push(format!("const C{k}{ty} = {init}\n"));
    }
    for k in 0..2 + r.below(4) {
        let c = format!("C{}", r.below(n));
        let body = r.pick(&["ints(@)", "floats(@)", "words(@)", "maybe(@)", "@.len()", "@(1)", "@(\"a\")", "wide(@)", "ints(@) + floats(@)", "@", "two(@).len()", "@.0", "say(@)", "r0()", "r1() + @"]).replace('@', &c);
        if r.below(4) == 0 {
            out.push(format!("test \"t{k}\" {{\n    assert {body} >= 0\n}}\n"));
        } else {
            // (a `pub` function says its effects, a private one has them inferred)
            let vis = r.pick(&["", "", "pub "]);
            out.push(format!("{vis}fn r{k}() -> Int {{\n    {body}\n}}\n"));
        }
    }
    out.push("fn main() {\n    print(r0())\n}\n".to_string());
    out
}

/// Two items are the same thing twice, or a circle: which of them is named goes by the order, and what follows from it too. That the file is refused does not.
const WHICH: [&str; 4] = ["E0201", "E0306", "E0424", "E0444"];
/// One finding stands for all the places with the same message, and it stands at the first.
const FIRST: [&str; 2] = ["E0405", "E0428"];

type Said = BTreeMap<String, usize>;

fn text(d: &Value, k: &str) -> String {
    d.get(k).and_then(|v| v.as_str()).unwrap_or("").to_string()
}

/// The diagnostics of a file of `len` bytes whose items start at `starts` (offset, number of the item), without what the order of the items may change.
fn said(file: &Value, len: usize, starts: &[(usize, usize)]) -> (bool, Said) {
    let place = |at: i64| {
        // (code the compiler made, for a shader, stands behind the text of the file)
        if at as usize >= len {
            return "made".to_string();
        }
        let (start, item) = *starts.iter().rev().find(|s| s.0 as i64 <= at).unwrap();
        format!("{item}+{}", at - start as i64)
    };
    let (mut refused, mut which, mut out) = (false, false, Said::new());
    for d in file.get("diagnostics").and_then(|d| d.as_array()).unwrap() {
        let code = text(d, "code");
        refused |= code.starts_with('E');
        which |= WHICH.contains(&code.as_str());
        // (the name of a compiled closure or loop holds its offset: `f@426`)
        let mut msg = String::new();
        let mut skip = false;
        for c in text(d, "msg").chars() {
            skip = c == '@' || skip && c.is_ascii_digit();
            if !skip {
                msg.push(c);
            }
        }
        let mut line = format!("{code} {msg}");
        if !FIRST.contains(&code.as_str()) {
            line += &format!(" at {}", place(d.get("at").and_then(|a| a.get("offset")).and_then(|o| o.as_i64()).unwrap()));
        }
        let mut fixes: Vec<String> =
            d.get("fix").and_then(|f| f.as_array()).unwrap_or(&[]).iter().map(|f| format!("{} {}", f.get("offset").and_then(|o| o.as_i64()).map_or(String::new(), place), text(f, "with"))).collect();
        fixes.sort();
        *out.entry(format!("{line} fix {fixes:?}")).or_insert(0) += 1;
    }
    (refused, if which { Said::new() } else { out })
}

/// Checks every program in `orders` orders (its own first) and returns the differences, and how many programs were accepted and refused.
fn compare(tag: &str, programs: &[(String, Vec<String>)], orders: usize, r: &mut Rng) -> (Vec<String>, usize, usize) {
    let dir = common::scratch(tag);
    let mut starts = vec![];
    for (k, (_, its)) in programs.iter().enumerate() {
        for o in 0..orders {
            let mut idx: Vec<usize> = (0..its.len()).collect();
            if o == 1 {
                idx.reverse();
            } else if o > 1 {
                for i in (1..idx.len()).rev() {
                    idx.swap(i, r.below(i + 1));
                }
            }
            // The imports stay in front.
            idx.sort_by_key(|&i| !its[i].lines().any(|l| l.starts_with("use ")));
            let (mut src, mut at) = (String::new(), vec![]);
            for i in idx {
                at.push((src.len(), i));
                src += &its[i];
            }
            std::fs::write(dir.join(format!("p{k}_{o}.sq")), src).unwrap();
            starts.push((k, o, at));
        }
    }
    let results: Vec<(usize, usize, (bool, Said))> = std::thread::scope(|s| {
        let runs: Vec<_> = starts.chunks(starts.len().div_ceil(4)).map(|part| s.spawn(|| check(&dir, part))).collect();
        runs.into_iter().flat_map(|h| h.join().unwrap()).collect()
    });
    let mut first: BTreeMap<usize, &(bool, Said)> = BTreeMap::new();
    let (mut differ, mut accepted, mut refused) = (vec![], 0, 0);
    for (k, o, got) in &results {
        if *o == 0 {
            first.insert(*k, got);
            if got.0 {
                refused += 1;
            } else {
                accepted += 1;
            }
        }
    }
    for (k, o, got) in &results {
        if got != first[k] {
            let file = std::fs::read_to_string(dir.join(format!("p{k}_{o}.sq"))).unwrap();
            differ.push(format!("{}, order {o}:\n  own order: {:?}\n  this order: {got:?}\n{file}", programs[*k].0, first[k]));
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
    (differ, accepted, refused)
}

type Start = (usize, usize, Vec<(usize, usize)>);

fn check(dir: &Path, part: &[Start]) -> Vec<(usize, usize, (bool, Said))> {
    let mut out = vec![];
    for files in part.chunks(50) {
        let names: Vec<String> = files.iter().map(|f| format!("p{}_{}.sq", f.0, f.1)).collect();
        let mut args = vec!["check", "--json"];
        args.extend(names.iter().map(|n| n.as_str()));
        let o = common::siq_in(dir, &args);
        let v = parse(o.stdout.trim()).unwrap_or_else(|| panic!("`siq check --json` printed no JSON: {}", o.stderr));
        for f in files {
            let name = format!("p{}_{}.sq", f.0, f.1);
            let file = v.as_array().unwrap().iter().find(|x| text(x, "file").ends_with(&name)).unwrap_or_else(|| panic!("{name} is not in the report"));
            out.push((f.0, f.1, said(file, std::fs::metadata(dir.join(&name)).unwrap().len() as usize, &f.2)));
        }
    }
    out
}

#[test]
fn the_order_of_the_items_of_the_diagnostic_programs_changes_nothing() {
    let mut programs = vec![];
    for e in std::fs::read_dir(common::root().join("compiler/tests/diag")).unwrap() {
        let p = e.unwrap().path();
        let name = p.file_name().unwrap().to_string_lossy().to_string();
        // (`embed` names the directory of the file, which is another one here)
        if p.extension().is_some_and(|x| x == "sq") && !name.contains("embed") {
            if let Some(its) = std::fs::read_to_string(&p).ok().and_then(|s| items(&s)).filter(|i| i.len() > 1) {
                programs.push((name, its));
            }
        }
    }
    programs.sort();
    assert!(programs.len() > 150, "only {} programs are read", programs.len());
    // A check takes a quarter of a second, so a run takes every third program (`SIQOD_ORDER_ALL=1`: all).
    if std::env::var_os("SIQOD_ORDER_ALL").is_none() {
        programs = programs.into_iter().step_by(3).collect();
    }
    let (differ, _, refused) = compare("order_diag", &programs, 2, &mut Rng(7));
    assert!(differ.is_empty(), "{} differ:\n{}", differ.len(), differ[..differ.len().min(5)].join("\n"));
    assert!(refused * 2 > programs.len(), "only {refused} are refused");
}

#[test]
fn the_order_of_the_items_of_drawn_programs_changes_nothing() {
    let seed = std::env::var("SIQOD_ORDER_SEED").ok().and_then(|s| s.parse().ok()).unwrap_or(1);
    let count = std::env::var("SIQOD_ORDER_COUNT").ok().and_then(|s| s.parse().ok()).unwrap_or(40);
    let mut r = Rng(seed);
    let programs: Vec<(String, Vec<String>)> = (0..count).map(|k| (format!("drawn {k}"), drawn(&mut r))).collect();
    let (differ, accepted, refused) = compare("order_drawn", &programs, 3, &mut r);
    assert!(differ.is_empty(), "{} differ:\n{}", differ.len(), differ[..differ.len().min(5)].join("\n"));
    println!("{accepted} accepted, {refused} refused");
    // No type is left open in what an accepted program is made into.
    let dir = common::scratch("order_sir");
    let mut made = 0;
    for (name, its) in &programs {
        std::fs::write(dir.join("p.sq"), its.concat()).unwrap();
        let o = common::siq_in(&dir, &["sir", "p.sq", "--opt=none", "--verify"]);
        assert!(!format!("{}{}", o.stdout, o.stderr).contains("E0900"), "{name}: {}{}\n{}", o.stdout, o.stderr, its.concat());
        if o.status == 0 {
            made += 1;
            assert!(!common::has_open_type(&o.stdout), "{name}: {}\n{}", o.stdout, its.concat());
        }
    }
    assert_eq!(made, accepted);
    let _ = std::fs::remove_dir_all(&dir);
    assert!(accepted * 4 > count && refused * 4 > count, "{accepted} accepted, {refused} refused");
}
