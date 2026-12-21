//! The negative corpus (9.633): `siq check` must refuse every program that gives a value an operation its type cannot do, and no back
//! end may be the first place that says so. Two outside runs found a safe program that `check` accepted and that then jumped to a wild
//! address (`let x=1` and `x()`), indexed an `Int`, or took `?` of one; the cause was that a variable bound only by a number literal
//! (`{integer}`) stood for "not known yet" and every operation was allowed on it.
//!
//! - The matrix: every type of the language (14 of them) crossed with every operation that needs a type to support it (call, index,
//!   `?`, field, method, tuple field, unary and binary operators, conditions, `for`, `match`, `with`, assignment, annotated `let`) in
//!   four contexts: a parameter, a `let` of a literal (the numeric variable), a `let` of a call result and a closure parameter that is
//!   bound by a later call. Each cell the type does not support is one function of one big file, and the test asks that an error lies
//!   inside that function. The cells the type does support are the positive controls: a rule that was too wide would refuse them.
//! - Probes in real programs: a statement that misuses a parameter of a function is put at the top of that function in the programs of
//!   `examples`, and every probe must be refused.
//! - The statements that need no value of a type (a struct literal of an `Int`, a missing field, arity, assigning to a literal ...).
//! - `run` and `build` of refused programs end with the error and run nothing (no output, no trap, no `E0481`).

mod common;

use std::path::Path;

/// One value type: the name in a signature, a literal of it, and whether it is a number of which a literal is `{integer}` or `{float}`.
struct Ty {
    name: &'static str,
    sig: &'static str,
    lit: &'static str,
}

const TYPES: &[Ty] = &[
    Ty { name: "Int", sig: "Int", lit: "1" },
    Ty { name: "Float", sig: "Float", lit: "1.5" },
    Ty { name: "Bool", sig: "Bool", lit: "true" },
    Ty { name: "Str", sig: "Str", lit: "\"s\"" },
    Ty { name: "Char", sig: "Char", lit: "Char.from_code(97)" },
    Ty { name: "List", sig: "List[Int]", lit: "[1, 2]" },
    Ty { name: "Tuple", sig: "(Int, Str)", lit: "(1, \"a\")" },
    Ty { name: "Opt", sig: "Opt[Int]", lit: "some(1)" },
    Ty { name: "Res", sig: "Res[Int, Str]", lit: "ok(1)" },
    Ty { name: "Unit", sig: "()", lit: "()" },
    Ty { name: "Struct", sig: "S", lit: "S{a: 1}" },
    Ty { name: "Enum", sig: "E", lit: "E.A" },
    Ty { name: "Fn", sig: "|Int| -> Int", lit: "|a| a + 1" },
    Ty { name: "Map", sig: "Map[Str, Int]", lit: "Map.new()" },
    // A value of a generic parameter and of a `dyn` type: only a parameter holds one (no literal).
    Ty { name: "Param", sig: "T", lit: "" },
    Ty { name: "Dyn", sig: "dyn Tr", lit: "" },
];

/// An operation on `v`: its lines, and the types for which it is right (the others must be refused).
struct Op {
    name: &'static str,
    body: &'static str,
    ok_for: &'static [&'static str],
    /// Contexts in which the verdict is not fixed by the type alone (a closure whose result shape is open takes the one `?` needs).
    skip_in_closure: &'static [&'static str],
}

const OPS: &[Op] = &[
    Op { name: "call0", body: "let _u = v()", ok_for: &[], skip_in_closure: &[] },
    Op { name: "call1", body: "let _u = v(1)", ok_for: &["Fn"], skip_in_closure: &[] },
    Op { name: "call2", body: "let _u = v(1, 2)", ok_for: &[], skip_in_closure: &[] },
    Op { name: "index_int", body: "let _u = v[0]", ok_for: &["List", "Str"], skip_in_closure: &[] },
    Op { name: "index_str", body: "let _u = v[\"k\"]", ok_for: &["Map"], skip_in_closure: &[] },
    Op { name: "index_range", body: "let _u = v[0..1]", ok_for: &["List", "Str"], skip_in_closure: &[] },
    Op { name: "try", body: "let _u = v?", ok_for: &[], skip_in_closure: &["Opt", "Res"] },
    Op { name: "field", body: "let _u = v.zz", ok_for: &[], skip_in_closure: &[] },
    Op { name: "method", body: "let _u = v.zz()", ok_for: &[], skip_in_closure: &[] },
    Op { name: "tuple_field", body: "let _u = v.0", ok_for: &["Tuple"], skip_in_closure: &[] },
    Op { name: "neg", body: "let _u = -v", ok_for: &["Int", "Float"], skip_in_closure: &[] },
    Op { name: "not", body: "let _u = not v", ok_for: &["Bool"], skip_in_closure: &[] },
    Op { name: "bitnot", body: "let _u = ~v", ok_for: &["Int"], skip_in_closure: &[] },
    Op { name: "add_bool", body: "let _u = v + true", ok_for: &[], skip_in_closure: &[] },
    Op { name: "sub", body: "let _u = v - v", ok_for: &["Int", "Float"], skip_in_closure: &[] },
    Op { name: "and", body: "let _u = v and true", ok_for: &["Bool"], skip_in_closure: &[] },
    Op { name: "if", body: "if v {\nprint(\"x\")\n}", ok_for: &["Bool"], skip_in_closure: &[] },
    Op { name: "while", body: "while v {\nprint(\"x\")\n}", ok_for: &["Bool"], skip_in_closure: &[] },
    Op { name: "for", body: "for _x in v {\nprint(\"x\")\n}", ok_for: &["List", "Str", "Map"], skip_in_closure: &[] },
    Op { name: "match_opt", body: "match v {\nsome(_) => print(\"x\")\nnone => print(\"y\")\n}", ok_for: &["Opt"], skip_in_closure: &[] },
    Op { name: "match_int", body: "match v {\n1 => print(\"x\")\n_ => print(\"y\")\n}", ok_for: &["Int", "Float"], skip_in_closure: &[] },
    Op { name: "assign", body: "var w = v\nw = ASSIGN", ok_for: &[], skip_in_closure: &[] },
    Op { name: "let_str", body: "let w: Str = v", ok_for: &["Str"], skip_in_closure: &[] },
    Op { name: "let_int", body: "let w: Int = v", ok_for: &["Int"], skip_in_closure: &[] },
    Op { name: "len", body: "let _u = v.len()", ok_for: &["List", "Str", "Map"], skip_in_closure: &["Opt", "Res", "Tuple"] },
    Op { name: "index_set", body: "var w = v\nw[0] = 1", ok_for: &["List"], skip_in_closure: &[] },
    Op { name: "field_set", body: "var w = v\nw.zz = 1", ok_for: &[], skip_in_closure: &[] },
    Op { name: "with", body: "with net = v {\nprint(\"x\")\n}", ok_for: &[], skip_in_closure: &[] },
];

/// Operations the type does support, which must be accepted (the guard against a rule that is too wide).
const CONTROLS: &[(&str, &str, &str)] = &[
    ("Int", "neg", "let _u = -v"),
    ("Int", "arith", "let _u = v * v + 1"),
    ("Int", "bitnot", "let _u = ~v"),
    ("Int", "match", "match v {\n1 => print(\"x\")\n_ => print(\"y\")\n}"),
    ("Float", "arith", "let _u = v * v - 1.5"),
    ("Float", "neg", "let _u = -v"),
    ("Bool", "cond", "if v {\nprint(\"x\")\n}"),
    ("Bool", "not", "let _u = not v and true"),
    ("Str", "index", "let _u = v[0]"),
    ("Str", "for", "for _c in v {\nprint(\"x\")\n}"),
    ("Str", "len", "let _u = v.len()"),
    ("List", "index", "let _u = v[0] + 1"),
    ("List", "for", "for x in v {\nprint(x)\n}"),
    ("List", "set", "var w = v\nw[0] = 5"),
    ("List", "slice", "let _u = v[0..1]"),
    ("Tuple", "field", "let _u = v.0 + 1"),
    ("Opt", "match", "match v {\nsome(x) => print(x)\nnone => print(0)\n}"),
    ("Fn", "call", "let _u = v(1) + 1"),
    ("Map", "index", "let _u = v[\"k\"]"),
    ("Struct", "field", "let _u = v.a + 1"),
];

fn is_ok_for(op: &Op, ty: &Ty) -> bool {
    op.ok_for.contains(&ty.name)
}

fn assign_value(ty: &Ty) -> &'static str {
    if ty.name == "Str" { "1" } else { "\"zz\"" }
}

struct Cell {
    what: String,
    lo: i64,
    hi: i64,
    refused: bool,
}

const PRELUDE: &str = "use std.net\ntrait Tr{\nfn t(self) -> Int\n}\nstruct S{\na: Int\n}\nenum E{\nA\nB\n}\nfn mkmap() -> Map[Str, Int] {\nMap.new()\n}\n";

/// The matrix as one file and its cells (line ranges, 1-based).
fn matrix() -> (String, Vec<Cell>) {
    let mut src = String::from(PRELUDE);
    let mut line = src.lines().count() as i64;
    let mut cells = vec![];
    let mut n = 0;
    let push = |src: &mut String, what: String, text: String, refused: bool, cells: &mut Vec<Cell>, line: &mut i64| {
        let count = text.lines().count() as i64;
        cells.push(Cell { what, lo: *line + 1, hi: *line + count, refused });
        *line += count;
        src.push_str(&text);
    };
    for ty in TYPES {
        for op in OPS {
            let body = op.body.replace("ASSIGN", assign_value(ty));
            let refused = !is_ok_for(op, ty);
            // 1. a parameter
            n += 1;
            let generics = if ty.name == "Param" { "[T]" } else { "" };
            let text = format!("fn m{n}{generics}(v: {}) {{\n{body}\n}}\n", ty.sig);
            push(&mut src, format!("{} / {} / parameter", ty.name, op.name), text, refused, &mut cells, &mut line);
            if ty.lit.is_empty() {
                continue;
            }
            // 2. a let of the literal: a number is still `{{integer}}` or `{{float}}` here
            n += 1;
            let text = format!("fn m{n}() {{\nlet v{} = {}\n{body}\n}}\n", if ty.name == "Map" { ": Map[Str, Int]" } else { "" }, ty.lit);
            push(&mut src, format!("{} / {} / literal", ty.name, op.name), text, refused, &mut cells, &mut line);
            // 3. the result of a call
            n += 1;
            let text = format!("fn mk{n}() -> {} {{\n{}\n}}\nfn m{n}() {{\nlet v = mk{n}()\n{body}\n}}\n", ty.sig, ty.lit);
            push(&mut src, format!("{} / {} / call result", ty.name, op.name), text, refused, &mut cells, &mut line);
            // 4. a closure parameter, bound by a later call
            if !op.skip_in_closure.contains(&ty.name) {
                n += 1;
                let text = format!("fn m{n}() {{\nlet f = |v| {{\n{body}\n}}\nf({})\n}}\n", if ty.name == "Map" { "mkmap()" } else { ty.lit });
                push(&mut src, format!("{} / {} / closure parameter", ty.name, op.name), text, refused, &mut cells, &mut line);
            }
        }
    }
    for (tyname, what, body) in CONTROLS {
        let ty = TYPES.iter().find(|t| t.name == *tyname).unwrap();
        for ctx in 0..3 {
            n += 1;
            let text = match ctx {
                0 => format!("fn m{n}(v: {}) {{\n{body}\n}}\n", ty.sig),
                1 => format!("fn m{n}() {{\nlet v = {}\n{body}\n}}\n", ty.lit),
                _ => format!("fn m{n}() {{\nlet f = |v| {{\n{body}\n}}\nf({})\n}}\n", ty.lit),
            };
            push(&mut src, format!("control {tyname} / {what} / {ctx}"), text, false, &mut cells, &mut line);
        }
    }
    (src, cells)
}

/// The lines (1-based) of the errors of `siq check --json` of the file `t.sq`, and its error codes.
fn error_lines(dir: &Path, file: &str) -> Vec<(i64, String, String)> {
    let o = common::siq_in(dir, &["check", "--json", file]);
    let v = common::json::parse(o.stdout.trim()).unwrap_or_else(|| panic!("`siq check --json` printed no JSON:\n{}{}", o.stdout, o.stderr));
    let mut out = vec![];
    for f in v.as_array().unwrap() {
        for d in f.get("diagnostics").and_then(|d| d.as_array()).unwrap_or(&[]) {
            if d.get("severity").and_then(|s| s.as_str()) != Some("error") {
                continue;
            }
            let line = d.get("at").and_then(|a| a.get("line")).and_then(|l| l.as_i64()).unwrap_or(-1);
            let s = |k: &str| d.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string();
            out.push((line, s("code"), s("msg")));
        }
    }
    out
}

fn report(problems: &[String]) {
    if !problems.is_empty() {
        panic!("{} problem(s):\n{}", problems.len(), problems.join("\n"));
    }
}

#[test]
fn the_matrix_of_types_and_operations_is_refused_cell_by_cell() {
    let (src, cells) = matrix();
    let dir = common::program("t.sq", &src);
    // The checker stops reporting after a number of findings: the file is cut into pieces of whole cells.
    let _ = std::fs::remove_dir_all(&dir);
    let mut problems = vec![];
    let chunks: Vec<&[Cell]> = cells.chunks(120).collect();
    let results = common::parallel(&chunks, |chunk| {
        let lines: Vec<&str> = src.lines().collect();
        let prelude = PRELUDE.lines().count() as i64;
        let base = chunk[0].lo - 1;
        let mut text = String::from(PRELUDE);
        for l in &lines[base as usize..(chunk.last().unwrap().hi) as usize] {
            text.push_str(l);
            text.push('\n');
        }
        let shift = base - prelude;
        let dir = common::program("t.sq", &text);
        let errs = error_lines(&dir, "t.sq");
        let _ = std::fs::remove_dir_all(&dir);
        let mut local = vec![];
        for c in chunk.iter() {
            let (lo, hi) = (c.lo - shift, c.hi - shift);
            let mine: Vec<&(i64, String, String)> = errs.iter().filter(|e| e.0 >= lo && e.0 <= hi).collect();
            if c.refused && mine.is_empty() {
                local.push(format!("ACCEPTED: {} (lines {}-{} of the file)", c.what, c.lo, c.hi));
            }
            if !c.refused && !mine.is_empty() {
                local.push(format!("REFUSED a valid use: {}: {} {}", c.what, mine[0].1, mine[0].2));
            }
        }
        // Errors that belong to no cell (the prelude or a line outside the functions) are a fault of the test.
        for e in &errs {
            if !chunk.iter().any(|c| e.0 >= c.lo - shift && e.0 <= c.hi - shift) {
                local.push(format!("error outside every cell: line {} {} {}", e.0, e.1, e.2));
            }
        }
        local
    });
    for r in results {
        problems.extend(r);
    }
    report(&problems);
}

/// The statements that name no value of a type: each must be refused.
const STATEMENTS: &[(&str, &str)] = &[
    ("struct literal of Int", "let _u = Int{a: 1}"),
    ("struct literal, unknown field", "let _u = S{a: 1, b: 2}"),
    ("struct literal, missing field", "let _u = S{}"),
    ("struct literal, field of the wrong type", "let _u = S{a: \"x\"}"),
    ("unknown variant", "let _u = E.C"),
    ("variant of a struct", "let _u = S.A"),
    ("wrong arity, too many", "let _u = f1(1, 2)"),
    ("wrong arity, none", "let _u = f1()"),
    ("wrong argument type", "let _u = f1(\"s\")"),
    ("closure with too few arguments", "let f = |a, b| a + b\nlet _u = f(1)"),
    ("closure with too many arguments", "let f = |a| a + 1\nlet _u = f(1, 2)"),
    ("assign to a literal", "1 = 2"),
    ("assign to a call", "f1(1) = 2"),
    ("assign to an operator", "var x = 1\nx + 1 = 2"),
    ("assign to a parameter's field of an Int", "var x = 1\nx.y = 2"),
    ("destructure an Int as a tuple", "let (a, b) = 1\nprint(a)"),
    ("destructure an Int as a list", "let [a, b] = 1\nprint(a)"),
    ("destructure a struct as another", "let S{z} = S{a: 1}\nprint(z)"),
    ("match a Str against an Int pattern", "let s = \"a\"\nmatch s {\n1 => print(1)\n_ => print(2)\n}"),
    ("match an Int against a Str pattern", "let s = 1\nmatch s {\n\"a\" => print(1)\n_ => print(2)\n}"),
    ("match an Int against some", "let s = 1\nmatch s {\nsome(a) => print(a)\nnone => print(0)\n}"),
    ("call of a field that is an Int", "let s = S{a: 1}\ns.a()"),
    ("index of a field that is an Int", "let s = S{a: 1}\nlet _u = s.a[0]"),
    ("? on a field that is an Int", "let s = S{a: 1}\nlet _u = s.a?"),
    ("call of a struct", "let s = S{a: 1}\ns()"),
    ("for over a struct", "let s = S{a: 1}\nfor _x in s {\nprint(1)\n}"),
    ("call of the result of a call", "let _u = f1(1)()"),
    ("index of the result of a call", "let _u = f1(1)[0]"),
    ("? on the result of a call", "let _u = f1(1)?"),
    ("tuple field of the result of a call", "let _u = f1(1).0"),
    ("call of a literal", "1()"),
    ("call of a float literal", "1.5()"),
    ("call of a text", "\"a\"()"),
    ("index of a literal", "let _u = 1[0]"),
    ("index of a float literal", "let _u = 1.5[0]"),
    ("? on a literal", "let _u = 1?"),
    ("? on a float literal", "let _u = 1.5?"),
    ("? on a text", "let _u = \"a\"?"),
    ("for over a literal", "for _x in 1 {\nprint(1)\n}"),
    ("method of a literal", "let _u = 1.zz()"),
    ("neg of a text", "let _u = -\"a\""),
    ("neg of a bool", "let _u = -true"),
    ("bitnot of a float", "let _u = ~1.5"),
    ("not of an Int", "let _u = not 1"),
    ("Int plus text", "let _u = 1 + \"a\""),
    ("Float plus Int", "let _u = 1.5 + 1"),
    ("Bool in arithmetic", "let _u = true * 2"),
    ("Text in a condition", "if \"a\" {\nprint(1)\n}"),
    ("Int in a condition", "if 1 {\nprint(1)\n}"),
    ("Int in a while", "while 1 {\nprint(1)\n}"),
    ("and of Ints", "let _u = 1 and 2"),
    ("or of Ints", "let _u = 1 or 2"),
    ("compare an Int with a text", "let _u = 1 < \"a\""),
    ("equal Int and Bool", "let _u = 1 == true"),
    ("range of texts", "let _u = \"a\"..\"c\""),
    ("range of a bool", "for _x in true..false {\nprint(1)\n}"),
    ("Opt arithmetic", "let _u = some(1) + 1"),
    ("unwrap of an Int", "let _u = 1.unwrap()"),
    ("len of an Int", "let _u = 1.len()"),
    ("len of a bool", "let _u = true.len()"),
    ("push on an Int", "var x = 1\nx.push(2)"),
    ("push of the wrong type", "var x = [1]\nx.push(\"a\")"),
    ("assign the wrong type", "var x = 1\nx = \"a\""),
    ("compound assign the wrong type", "var x = 1\nx += \"a\""),
    ("compound assign on a bool", "var x = true\nx += 1"),
    ("annotation mismatch", "let x: Str = 1"),
    ("annotation mismatch, list", "let x: List[Str] = [1]"),
    ("return a value from a unit function", "return 1"),
    ("await of an Int", "let _u = 1.await"),
    ("with of an Int", "with net = 1 {\nprint(1)\n}"),
    ("with of a text", "with net = \"a\" {\nprint(1)\n}"),
    ("spawn of an Int in a scope", "task.scope(|s| {\nlet _h = s.spawn(1)\n})"),
    ("spawn of a call with an argument", "task.scope(|s| {\nlet _h = s.spawn(|a| a)\n})"),
    ("index with a bool", "let xs = [1]\nlet _u = xs[true]"),
    ("index with a text", "let xs = [1]\nlet _u = xs[\"a\"]"),
    ("index of an index", "let xs = [1]\nlet _u = xs[0][0]"),
    ("field of a list element", "let xs = [1]\nlet _u = xs[0].zz"),
    ("method of a list element", "let xs = [1]\nlet _u = xs[0].zz()"),
    ("call of a list element", "let xs = [1]\nlet _u = xs[0]()"),
    ("? of a list element", "let xs = [1]\nlet _u = xs[0]?"),
    ("for over a list element", "let xs = [1]\nfor _x in xs[0] {\nprint(1)\n}"),
    ("tuple field out of range", "let t = (1, 2)\nlet _u = t.5"),
    ("tuple index", "let t = (1, 2)\nlet _u = t[0]"),
    ("call of a tuple", "let t = (1, 2)\nt()"),
    ("a cast of an Int to Str with as", "let _u = 1 as Str"),
    ("a closure called as a field", "let f = |a| a\nlet _u = f.zz"),
    ("a closure indexed", "let f = |a| a\nlet _u = f[0]"),
    ("a closure with ?", "let f = |a| a\nlet _u = f?"),
    ("a function value called with the wrong type", "let f = f1\nlet _u = f(\"s\")"),
    ("a function value indexed", "let f = f1\nlet _u = f[0]"),
    ("a function name in arithmetic", "let _u = f1 + 1"),
    ("a function name in a condition", "if f1 {\nprint(1)\n}"),
    ("none called", "let x = none\nx()"),
    ("none indexed", "let x = none\nlet _u = x[0]"),
    ("an empty list called", "let x = []\nx()"),
    ("an empty list's element called", "let x = []\nlet _u = x[0]()"),
    ("a number through a branch", "let x = if true { 1 } else { 2 }\nx()"),
    ("a number through a block", "let x = {\n1\n}\nlet _u = x[0]"),
    ("a number through a match", "let x = match 1 {\n1 => 2\n_ => 3\n}\nlet _u = x?"),
    ("a number through a loop", "var x = 0\nloop {\nx = 1\nbreak\n}\nx()"),
    ("a number through arithmetic", "let x = 1 + 2\nx()"),
    ("a number through an unary", "let x = -1\nlet _u = x[0]"),
    ("a number through a cast", "let x = 1.to[Float]()\nx()"),
    ("a number through a method", "let x = 1.abs()\nx()"),
    ("a number through min", "let x = min(1, 2)\nlet _u = x?"),
    ("a number through a tuple", "let (a, b) = (1, 2)\na()"),
    ("a number through a list", "let xs = [1, 2]\nlet x = xs[0]\nx()"),
    ("a number through a for", "for x in [1, 2] {\nx()\n}"),
    ("a number through a range", "for x in 0..3 {\nlet _u = x[0]\n}"),
    ("a number through a closure result", "let f = |a| a + 1\nlet x = f(1)\nx()"),
    ("a number through a struct field", "let s = S{a: 1}\nlet x = s.a\nx()"),
    ("a number in a closure called later", "let f = |a| a()\nlet _u = f(1)"),
    ("a number in a closure called later, index", "let f = |a| a[0]\nlet _u = f(1)"),
    ("a number in a closure called later, ?", "let f = |a| a?\nlet _u = f(1)"),
    ("a number in a closure called later, for", "let f = |a| {\nfor _x in a {\nprint(1)\n}\n}\nf(1)"),
    ("a text in a closure called later, neg", "let f = |a| -a\nlet _u = f(\"s\")"),
    ("a text in a closure called later, bitnot", "let f = |a| ~a\nlet _u = f(\"s\")"),
    ("a bool in a closure called later, neg", "let f = |a| -a\nlet _u = f(true)"),
    ("a struct in a closure called later, neg", "let f = |a| -a\nlet _u = f(S{a: 1})"),
    ("an Int in a closure called later, not", "let f = |a| not a\nlet _u = f(1)"),
    ("a closure that is passed a function of the wrong arity", "let _u = [1, 2].map(|a, b| a + b)"),
    ("a closure that is passed an Int where a function is wanted", "let _u = [1, 2].map(1)"),
    ("a function that is passed an Int where a function is wanted", "let _u = apply(1)"),
    ("a function that is passed a function of the wrong arity", "let _u = apply(|a, b| a)"),
];

fn statement_program(body: &str) -> String {
    let mut s = String::from("use std.net\nuse std.task\nstruct S{\na: Int\n}\nenum E{\nA\nB\n}\nfn f1(a: Int) -> Int {\na\n}\nfn apply(f: fn(Int) -> Int) -> Int {\nf(1)\n}\nfn main() {\n");
    s.push_str(body);
    s.push_str("\n}\n");
    s
}

#[test]
fn statements_that_need_no_typed_value_are_refused() {
    let progs: Vec<(String, String)> = STATEMENTS.iter().map(|(w, b)| (w.to_string(), statement_program(b))).collect();
    let results = common::parallel(&progs, |(what, src)| {
        let dir = common::program("t.sq", src);
        let errs = error_lines(&dir, "t.sq");
        let _ = std::fs::remove_dir_all(&dir);
        if errs.is_empty() { Some(format!("ACCEPTED: {what}")) } else { None }
    });
    report(&results.into_iter().flatten().collect::<Vec<_>>());
}

/// The programs of `examples` that are one file: a statement that misuses a parameter is put first in a function, one per function.
#[test]
fn probes_in_real_programs_are_refused() {
    let mut files = vec![];
    for sub in ["examples", "corpus/examples", "corpus/library"] {
        collect(&common::root().join(sub), &mut files);
    }
    files.sort();
    let results = common::parallel(&files, |path| probe_file(path));
    let mut problems = vec![];
    let mut probes = 0;
    for (n, p) in results {
        probes += n;
        problems.extend(p);
    }
    assert!(probes >= 40, "only {probes} probes were made: the examples changed shape");
    report(&problems);
}

fn collect(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd {
        let p = e.unwrap().path();
        if p.is_dir() {
            if !p.ends_with("target") {
                collect(&p, out);
            }
        } else if p.extension().is_some_and(|x| x == "sq") {
            out.push(p);
        }
    }
}

/// What can be done wrong with a parameter of this declared type, one statement each.
fn misuses(ty: &str) -> Vec<&'static str> {
    match ty {
        "Int" => vec!["let _p = P()", "let _p = P[0]", "let _p = P?", "let _p = P.zz", "let _p = P.0", "let _p = not P", "let _p = P + \"s\"", "if P {\nprint(\"p\")\n}", "for _p in P {\nprint(\"p\")\n}"],
        "Str" => vec!["let _p = P()", "let _p = P?", "let _p = -P", "let _p = P.zz", "let _p = P.0", "let _p = not P", "let _p = P - P", "if P {\nprint(\"p\")\n}", "let _p: Int = P"],
        "Bool" => vec!["let _p = P()", "let _p = P[0]", "let _p = P?", "let _p = P + 1", "let _p = -P", "for _p in P {\nprint(\"p\")\n}"],
        "Float" => vec!["let _p = P()", "let _p = P[0]", "let _p = P?", "let _p = ~P", "let _p: Int = P"],
        _ => vec![],
    }
}

fn probe_file(path: &Path) -> (usize, Vec<String>) {
    let src = std::fs::read_to_string(path).unwrap();
    let name = path.file_name().unwrap().to_string_lossy().to_string();
    // The unchanged program must be clean, or the probes prove nothing.
    let dir0 = common::program(&name, &src);
    let base = error_lines(&dir0, &name);
    let _ = std::fs::remove_dir_all(&dir0);
    if !base.is_empty() {
        return (0, vec![]);
    }
    let mut out: Vec<String> = vec![];
    let mut probes: Vec<(usize, String)> = vec![]; // (line index in the new file, what)
    let mut pick = 0usize;
    for line in src.lines() {
        out.push(line.to_string());
        let t = line.trim_start();
        let top = !line.starts_with(' ') && !line.starts_with('\t');
        if !(top && (t.starts_with("fn ") || t.starts_with("pub fn "))) || !t.ends_with('{') || t.contains("->") && t.contains("where") {
            continue;
        }
        // The first parameter with a plain declared type.
        let open = match t.find('(') {
            Some(i) => i,
            None => continue,
        };
        let close = match t.rfind(')') {
            Some(i) if i > open => i,
            _ => continue,
        };
        let params = &t[open + 1..close];
        if params.contains('(') || params.contains('[') {
            continue;
        }
        for p in params.split(',') {
            let p = p.trim();
            let (pn, pt) = match p.split_once(':') {
                Some((a, b)) => (a.trim(), b.trim()),
                None => continue,
            };
            if pn.is_empty() || !pn.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') || pn.starts_with("mut ") {
                continue;
            }
            let ms = misuses(pt);
            if ms.is_empty() {
                continue;
            }
            let m = ms[pick % ms.len()];
            pick += 1;
            // Insert the statement after the header: the whole statement on the lines that follow it.
            let text = m.replace('P', pn);
            probes.push((out.len() + 1, format!("{name}: `{}` of a `{pt}` parameter `{pn}`", text.replace('\n', " "))));
            for l in text.lines() {
                out.push(l.to_string());
            }
            // The function may use `pn` from here on: the probe is the first statement, so nothing is shadowed.
            break;
        }
    }
    if probes.is_empty() {
        return (0, vec![]);
    }
    let text = out.join("\n") + "\n";
    let dir = common::program(&name, &text);
    let errs = error_lines(&dir, &name);
    let _ = std::fs::remove_dir_all(&dir);
    let mut problems = vec![];
    for (i, (line, what)) in probes.iter().enumerate() {
        let next = probes.get(i + 1).map(|p| p.0 as i64).unwrap_or(i64::MAX);
        let line = *line as i64;
        // An error reported at the probe's statements (they are lines `line` up to the next function's header at most).
        if !errs.iter().any(|e| e.0 >= line && e.0 < line + 3 && e.0 < next) {
            problems.push(format!("ACCEPTED: {what} (line {line})"));
        }
    }
    (probes.len(), problems)
}

/// A refused program is refused first by `check`: `run` and `build` end with the same error, run nothing and name no back end.
#[test]
fn run_and_build_refuse_what_check_refuses() {
    let cases = [
        ("let x=1\nx()\n", "E0416"),
        ("print(1[0])\n", "E0417"),
        ("let x=1\nprint(x?)\n", "E0414"),
        ("let x=1\nprint(x.0)\n", "E0406"),
        ("let x=1\nfor i in x {\nprint(i)\n}\n", "E0419"),
        ("let f=|a|-a\nprint(f(\"s\"))\n", "E0401"),
    ];
    for (src, code) in cases {
        let dir = common::program("t.sq", src);
        let c = common::siq_in(&dir, &["check", "t.sq"]);
        assert_eq!(c.status, 1, "check of {src:?}: {}{}", c.stdout, c.stderr);
        assert!(c.stderr.contains(code), "check of {src:?} should say {code}: {}", c.stderr);
        for args in [vec!["run", "t.sq"], vec!["build", "t.sq", "-o", "t.out"]] {
            let o = common::siq_in(&dir, &args);
            assert!(o.status != 0, "{args:?} of {src:?} ended well: {}{}", o.stdout, o.stderr);
            assert!(o.stdout.is_empty(), "{args:?} of {src:?} ran: {}", o.stdout);
            assert!(o.stderr.contains(code), "{args:?} of {src:?} should say {code}: {}", o.stderr);
            for bad in ["E0481", "invalid memory access", "non-function", "cannot index", "not supported natively"] {
                assert!(!o.stderr.contains(bad), "{args:?} of {src:?} reached a back end ({bad}): {}", o.stderr);
            }
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// 9.634 (F-008 of round 2 of an independent review): `==`, `!=`, `<`, `contains`, `sorted`, a `Map` key and a `Set` element take the
/// bounds of the `impl` they use (`impl[T: Eq] Eq for List[T]` is no `Eq` for a list of something with no `Eq`), so a `Secret` (which
/// nothing compares) is not compared inside a list, an `Opt`, a tuple, a struct or a map either, and a function has no `==`.
#[test]
fn comparison_takes_the_bounds_of_the_impl_it_uses() {
    let prelude = "use std.secret\nstruct P {\n    a: Int\n}\nstruct W {\n    s: secret.Secret[Str]\n}\nfn main() {\n";
    let bodies = [
        "let _u = [secret.Secret.new(\"a\")] == [secret.Secret.new(\"b\")]",
        "let _u = some(secret.Secret.new(\"a\")) == some(secret.Secret.new(\"b\"))",
        "let _u = (secret.Secret.new(\"a\"), 1) == (secret.Secret.new(\"b\"), 1)",
        "let _u = W { s: secret.Secret.new(\"a\") } == W { s: secret.Secret.new(\"b\") }",
        "var m: Map[Str, secret.Secret[Str]] = Map.new()\nvar n: Map[Str, secret.Secret[Str]] = Map.new()\nlet _u = m == n",
        "let _u = [secret.Secret.new(\"a\")].contains(secret.Secret.new(\"a\"))",
        "let _u = secret.Secret.new(\"a\") == secret.Secret.new(\"b\")",
        "let _u = [P { a: 1 }] == [P { a: 1 }]",
        "let _u = [P { a: 1 }] != [P { a: 1 }]",
        "let _u = [[P { a: 1 }]] == [[P { a: 1 }]]",
        "let _u = [P { a: 1 }] < [P { a: 2 }]",
        "let _u = [P { a: 1 }].contains(P { a: 1 })",
        "let _u = [P { a: 1 }].sorted()",
        "let _u = [P { a: 1 }].max()",
        "let _u = [P { a: 1 }].index_of(P { a: 1 })",
        "let _u = ok(P { a: 1 }) == ok(P { a: 1 })",
        "var m: Map[P, Int] = Map.new()\nm.insert(P { a: 1 }, 1)",
        "var m: Set[P] = Set.new()\nm.insert(P { a: 1 })",
        "let f = |a: Int| a\nlet _u = f == f",
        "let f = |a: Int| a\nlet _u = [f] == [f]",
        "let f = |a: Int| a\nlet _u = some(f) == some(f)",
    ];
    let progs: Vec<String> = bodies.iter().map(|b| format!("{prelude}{b}\n}}\n")).collect();
    let results = common::parallel(&progs, |src| {
        let dir = common::program("t.sq", src);
        let errs = error_lines(&dir, "t.sq");
        let _ = std::fs::remove_dir_all(&dir);
        if errs.iter().any(|e| e.1 == "E0428") { None } else { Some(format!("ACCEPTED (no E0428): {}", src.lines().nth(8).unwrap_or(""))) }
    });
    report(&results.into_iter().flatten().collect::<Vec<_>>());
}

/// 9.673 (F-019 and F-022 of the third review): a bound written while a type is still open (the parameter of a closure that is called later, the element of `[x]`)
/// is checked when the type is known, so every context of 9.634 is refused through an open closure parameter too, with `Secret` (no `Eq`, no `Ord`) and a function among the types.
#[test]
fn comparison_bounds_hold_through_open_closure_parameters() {
    let prelude = "use std.secret\nstruct P {\n    a: Int\n}\n@derive(Eq, Ord, Hash)\nstruct Q {\n    a: Int\n}\nfn main() {\n";
    let refused = [
        "let f = |x, y| x == y\nlet _u = f(P { a: 1 }, P { a: 1 })",
        "let f = |x, y| x != y\nlet _u = f(P { a: 1 }, P { a: 1 })",
        "let f = |x, y| x < y\nlet _u = f(P { a: 1 }, P { a: 2 })",
        "let f = |x, y| x >= y\nlet _u = f(P { a: 1 }, P { a: 2 })",
        "let f = |x, y| x == y\nlet _u = f(secret.Secret.new(\"a\"), secret.Secret.new(\"b\"))",
        "let f = |x, y| x < y\nlet _u = f(secret.Secret.new(\"a\"), secret.Secret.new(\"b\"))",
        "let a = |v: Int| v\nlet b = |v: Int| v + 1\nlet f = |x, y| x == y\nlet _u = f(a, b)",
        "let f = |x, y| [x] == [y]\nlet _u = f(P { a: 1 }, P { a: 1 })",
        "let f = |x| [x].sorted()\nlet _u = f(P { a: 1 })",
        "let f = |x| [x].max()\nlet _u = f(P { a: 1 })",
        "let f = |x, y| [x].contains(y)\nlet _u = f(P { a: 1 }, P { a: 1 })",
        "let f = |x, y| [x].index_of(y)\nlet _u = f(secret.Secret.new(\"a\"), secret.Secret.new(\"b\"))",
        "let f = |x, y| {\n    var m = Map.new()\n    m.insert(x, 1)\n    m.insert(y, 2)\n    m.len()\n}\nlet _u = f(P { a: 1 }, P { a: 2 })",
        "let f = |x| {\n    var s = Set.new()\n    s.insert(x)\n    s.len()\n}\nlet _u = f(P { a: 1 })",
        "let f = |x| some(x) == some(x)\nlet _u = f(P { a: 1 })",
        "let g = |h| |x, y| h(x) == h(y)\nlet k = g(|v| v)\nlet _u = k(P { a: 1 }, P { a: 1 })",
    ];
    let progs: Vec<String> = refused.iter().map(|b| format!("{prelude}{b}\n}}\n")).collect();
    let results = common::parallel(&progs, |src| {
        let dir = common::program("t.sq", src);
        let errs = error_lines(&dir, "t.sq");
        let _ = std::fs::remove_dir_all(&dir);
        if errs.iter().any(|e| e.1 == "E0428") { None } else { Some(format!("ACCEPTED (no E0428): {}", src.lines().skip(9).collect::<Vec<_>>().join(" / "))) }
    });
    report(&results.into_iter().flatten().collect::<Vec<_>>());
    // What has the bound is still accepted through an open parameter.
    let ok = [
        "let f = |x, y| x == y\nlet _u = f(Q { a: 1 }, Q { a: 1 })",
        "let f = |x, y| x < y\nlet _u = f(1, 2)",
        "let f = |x| [x].sorted()\nlet _u = f(Q { a: 1 })",
        "let f = |x, y| [x].contains(y)\nlet _u = f(\"a\", \"b\")",
        "let f = |x| {\n    var m = Map.new()\n    m.insert(x, 1)\n    m.len()\n}\nlet _u = f(Q { a: 1 })",
        "let f = |x| [x]\nlet _u = f(P { a: 1 })",
    ];
    let progs: Vec<String> = ok.iter().map(|b| format!("{prelude}{b}\n}}\n")).collect();
    let results = common::parallel(&progs, |src| {
        let dir = common::program("t.sq", src);
        let errs = error_lines(&dir, "t.sq");
        let _ = std::fs::remove_dir_all(&dir);
        if errs.is_empty() { None } else { Some(format!("REFUSED {:?}: {}", errs, src.lines().skip(9).collect::<Vec<_>>().join(" / "))) }
    });
    report(&results.into_iter().flatten().collect::<Vec<_>>());
}

/// 9.682 (F-005 of the fourth review): the bounds of `==`, `<`, `sorted`, `contains`, `Map.insert` ... applied to the field, the element or the result of a method of an open closure parameter
/// are judged when the parameter has its type, as they are for the parameter itself (the access was a fresh variable that nothing tied back, and its bounds were dropped at the end of the function).
/// The matrix of every form, operator and element type is `open_member_bounds.rs`.
#[test]
fn comparison_bounds_hold_through_a_field_an_index_and_a_method_of_an_open_parameter() {
    let prelude = "use std.secret\nstruct P {\n    a: Int\n}\nstruct W {\n    s: secret.Secret[Str]\n    p: P\n    l: List[P]\n}\nimpl W {\n    fn val(self) -> P {\n        self.p\n    }\n}\nfn main() {\n    let a = W { s: secret.Secret.new(\"a\"), p: P { a: 1 }, l: [P { a: 1 }] }\n    let b = W { s: secret.Secret.new(\"b\"), p: P { a: 2 }, l: [P { a: 2 }] }\n";
    let refused = [
        "let f = |x, y| x.s == y.s\n    let _u = f(a, b)",
        "let f = |x, y| x.s < y.s\n    let _u = f(a, b)",
        "let f = |x, y| x.p == y.p\n    let _u = f(a, b)",
        "let f = |x, y| x.val() == y.val()\n    let _u = f(a, b)",
        "let f = |x, y| x.val() < y.val()\n    let _u = f(a, b)",
        "let f = |x, y| x.l[0] == y.l[0]\n    let _u = f(a, b)",
        "let f = |x| x[0].p == x[1].p\n    let _u = f([a, b])",
        "let f = |x| x[0].s == x[1].s\n    let _u = f([a, b])",
        "let f = |x| [x.p, x.p].sorted()\n    let _u = f(a)",
        "let f = |x, y| [x.p].contains(y.p)\n    let _u = f(a, b)",
        "let f = |x, y| [x.val()].index_of(y.val())\n    let _u = f(a, b)",
        "let f = |x| {\n        var m = Map.new()\n        m.insert(x.p, 1)\n        m.len()\n    }\n    let _u = f(a)",
        "let f = |x| {\n        var s = Set.new()\n        s.insert(x.l[0])\n        s.len()\n    }\n    let _u = f(a)",
        "let f = |x| x.0 == x.1\n    let _u = f((|v: Int| v, |v: Int| v + 1))",
        "let f = |x| x.0.p == x.1.p\n    let _u = f((a, b))",
    ];
    let progs: Vec<String> = refused.iter().map(|b| format!("{prelude}    {b}\n}}\n")).collect();
    let results = common::parallel(&progs, |src| {
        let dir = common::program("t.sq", src);
        let errs = error_lines(&dir, "t.sq");
        let _ = std::fs::remove_dir_all(&dir);
        if errs.iter().any(|e| e.1 == "E0428") { None } else { Some(format!("ACCEPTED (no E0428): {}", src.lines().skip(16).collect::<Vec<_>>().join(" / "))) }
    });
    report(&results.into_iter().flatten().collect::<Vec<_>>());
}

/// 9.682 (F-006 of the fourth review): `x[0].s` on an open parameter was accepted and then had no type for the lowering (`field:s` is not available yet, E0481 natively).
#[test]
fn the_field_of_an_index_of_an_open_parameter_runs() {
    let src = "struct W {\n    s: Int\n}\nfn main() {\n    let f = |x| x[0].s == x[1].s\n    let g = |x| x[0].s + x[1].s\n    let h = |x| x.0.s + x.1[0]\n    print(\"{f([W { s: 1 }, W { s: 2 }])} {g([W { s: 1 }, W { s: 2 }])} {h((W { s: 3 }, [4]))}\")\n}\n";
    assert_eq!(common::interp(src).unwrap(), "false 3 7\n");
}

/// 9.674 (F-016 of the third review): a field or method that a `Shared`, an `Atomic` or a `Ptr` does not have is refused, written directly or through an open closure parameter (it was accepted and trapped at run time).
#[test]
fn a_member_that_a_library_type_lacks_is_refused_also_through_an_open_parameter() {
    let types = [("Shared[Int]", "Shared.new(1)"), ("Atomic[Int]", "Atomic.new(1)")];
    let mut progs = vec![];
    for (ty, make) in types {
        progs.push(format!("fn main() {{\n  let s: {ty} = {make}\n  let _v = s.nonexistent_field\n}}\n"));
        progs.push(format!("fn main() {{\n  let s: {ty} = {make}\n  let _v = s.nonexistent_method()\n}}\n"));
        progs.push(format!("fn main() {{\n  let f = |x| x.nonexistent_field\n  let s: {ty} = {make}\n  let _v: Int = f(s)\n}}\n"));
        progs.push(format!("fn main() {{\n  let f = |x| x.nonexistent_method()\n  let s: {ty} = {make}\n  let _v: Int = f(s)\n}}\n"));
    }
    let results = common::parallel(&progs, |src| {
        let dir = common::program("t.sq", src);
        let errs = error_lines(&dir, "t.sq");
        let _ = std::fs::remove_dir_all(&dir);
        if errs.iter().any(|e| e.1 == "E0425") { None } else { Some(format!("ACCEPTED (no E0425): {}", src.replace('\n', " / "))) }
    });
    report(&results.into_iter().flatten().collect::<Vec<_>>());
}

/// 9.718 (finding 002 of the outside fuzz campaign): the name of a built-in type or of a type of a library module, written where a
/// value is wanted, is E0411 like the name of a type of the program (it was accepted by `check` and then ended in "value:Int is not
/// available yet" or E0481). The legal forms that start with a type name stay valid: a variant, an associated function, the type
/// arguments of an associated call.
#[test]
fn a_type_name_where_a_value_is_wanted_is_e0411() {
    let uses = "use std.json\nuse std.time\nuse std.fixint\n";
    let bad = [
        "Int", "Float", "Str", "Char", "Bool", "Bytes", "List", "Opt", "Res", "Buf", "Array", "Shared", "Atomic", "Map", "Order", "Ref", "Range",
        "U8", "F32", "Buf[U32]", "json.Value", "time.Duration", "fixint.U4",
    ];
    let mut progs = vec![];
    for t in bad {
        progs.push((format!("let x = {t}\nprint(\"{{x}}\")"), true));
        progs.push((format!("print({t})"), true));
        progs.push((format!("let f = |a: Int| a\nlet _y = f({t})"), true));
    }
    let good = [
        "Order.Less", "Buf[U32].new(3)", "List[Int].with_capacity(3)", "Ptr.null()", "time.Duration.from_secs(2)", "json.Value.Null",
        "Str.from_c(Ptr.null())", "Map[Str, Int].new()", "Set[Int].new()", "OrdMap[Int, Str].new()",
    ];
    for t in good {
        progs.push((format!("let x = {t}\nprint(\"{{x}}\")"), false));
    }
    let results = common::parallel(&progs, |(body, refused)| {
        let src = format!("{uses}fn main() {{\n{body}\n}}\n");
        let dir = common::program("t.sq", &src);
        let errs = error_lines(&dir, "t.sq");
        let _ = std::fs::remove_dir_all(&dir);
        if *refused {
            if errs.iter().any(|e| e.1 == "E0411") { None } else { Some(format!("ACCEPTED or another code: {}", body.replace('\n', " / "))) }
        } else if errs.is_empty() {
            None
        } else {
            Some(format!("REFUSED a valid use: {}: {} {}", body.replace('\n', " / "), errs[0].1, errs[0].2))
        }
    });
    report(&results.into_iter().flatten().collect::<Vec<_>>());
}

/// 9.747: a generic library struct (`Map`, `Set`, `OrdMap`) or a generic struct of the program named with its arguments takes an associated call
/// like `Map.new()` with the types taken from use; the arguments are checked (a different `Map[Int, Str]` is E0400), and the note of E0411
/// no longer offers `Int { ... }` or `Int.new(...)` for a type that has neither.
#[test]
fn an_associated_call_on_a_generic_struct_names_its_arguments() {
    let src = "struct Stack[T] { items: List[T] }\nimpl[T] Stack[T] {\n    fn new() -> Stack[T] { Stack { items: [] } }\n    fn add(mut self, x: T) { self.items.push(x) }\n}\nfn main() {\n    var m = Map[Str, Int].new()\n    m[\"a\"] = 1\n    var s = Set[Int].new()\n    s.insert(4)\n    var st = Stack[Int].new()\n    st.add(3)\n    let n: Int = m[\"a\"] + st.items[0]\n    print(\"{n} {s.len()}\")\n}\n";
    let dir = common::program("t.sq", src);
    assert!(error_lines(&dir, "t.sq").is_empty());
    let run = common::siq_in(&dir, &["run", "t.sq"]);
    assert_eq!((run.status, run.stdout.as_str()), (0, "4 1\n"), "{}", run.stderr);
    let _ = std::fs::remove_dir_all(&dir);
    let dir = common::program("t.sq", "fn main() {\n    let _a: Map[Str, Int] = Map[Int, Str].new()\n    let _b = Int\n}\n");
    let out = common::siq_in(&dir, &["check", "t.sq"]);
    let _ = std::fs::remove_dir_all(&dir);
    assert!(out.stderr.contains("E0400") && out.stderr.contains("expected `Map[Str, Int]`, found `Map[Int, Str]`"), "{}", out.stderr);
    assert!(out.stderr.contains("E0411") && !out.stderr.contains("`Int { ... }`") && !out.stderr.contains("`Int.new(...)`"), "{}", out.stderr);
}

/// 9.719 (finding 001 of the outside fuzz campaign, recorded as by design): a plain `let name = ...` that its own function changes is a
/// `var` (6.1l; `spec/core.md`: "a changed one is a `var`"), so these are valid. What the rule does not reach stays E0408 or E0426: a
/// parameter, a `for` variable, a `match` binding and a destructuring `let`. `siq explain` says so for both codes (9.862 a).
#[test]
fn a_changed_let_is_a_var_and_the_other_bindings_stay_immutable() {
    for code in ["E0408", "E0426"] {
        let out = common::siq_in(&common::root(), &["explain", code]);
        assert!(out.stdout.contains("that its own function changes is already a `var`"), "{code}: {}", out.stdout);
    }
    let valid = [
        "let x = 1\nx = 2\nprint(\"{x}\")",
        "let xs: List[Int] = []\nxs.push(1)\nprint(\"{xs.len()}\")",
        "let y = 1\nbump(mut y)\nprint(\"{y}\")",
        "let n = 0\n[1, 2].for_each(|x| {\nn += x\n})\nprint(\"{n}\")",
    ];
    let refused = [
        ("a parameter", "fn p(a: Int) {\na = 2\nprint(\"{a}\")\n}\nfn main() {\np(1)\n}"),
        ("a for variable", "fn main() {\nfor i in 0..3 {\ni = 2\nprint(\"{i}\")\n}\n}"),
        ("a match binding", "fn main() {\nmatch some(1) {\nsome(v) => {\nv = 2\nprint(\"{v}\")\n}\nnone => {}\n}\n}"),
        ("a destructured let", "fn main() {\nlet (a, b) = (1, 2)\na = 3\nprint(\"{a}{b}\")\n}"),
    ];
    let mut progs = vec![];
    for b in valid {
        progs.push(("valid".to_string(), format!("fn bump(mut n: Int) {{\nn += 1\n}}\nfn main() {{\n{b}\n}}\n"), false));
    }
    for (w, s) in refused {
        progs.push((w.to_string(), format!("fn bump(mut n: Int) {{\nn += 1\n}}\n{s}\n"), true));
    }
    let results = common::parallel(&progs, |(what, src, refused)| {
        let dir = common::program("t.sq", src);
        let errs = error_lines(&dir, "t.sq");
        let _ = std::fs::remove_dir_all(&dir);
        if *refused {
            if errs.iter().any(|e| e.1 == "E0408" || e.1 == "E0426") { None } else { Some(format!("ACCEPTED: {what}")) }
        } else if errs.is_empty() {
            None
        } else {
            Some(format!("REFUSED a valid use: {}: {} {}", src.replace('\n', " / "), errs[0].1, errs[0].2))
        }
    });
    report(&results.into_iter().flatten().collect::<Vec<_>>());
}
