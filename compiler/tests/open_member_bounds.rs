//! 9.682 (F-005 and F-006 of the fourth outside review): the class, not the program. A closure whose parameter is still open
//! when it is written reaches its operand through a field, an index, a method result or a nest of them (`x.h`, `x[0]`,
//! `x.val()`, `x[0].h`, `x.l[0]`, `x.w.h`), and the type of that operand is known only when the call has given the
//! parameter its type. Every form x every operator or method that needs a bound (`==` `!=` `<` `<=` `>` `>=` `sorted` `min` `max`
//! `contains` `index_of` `Map.insert` `Set.insert` `.show()` interpolation `print`) x every element type (a number, a text, a
//! struct and an enum with and without `Eq`/`Ord`, a `Secret`, a closure) is written twice: with the parameter typed (the
//! oracle) and untyped. The untyped program must be refused (`check` fails) whenever the typed one is, and when the typed one
//! is accepted the untyped one must be too and print the same, on the interpreter, natively and natively without the
//! optimizer: never accepted-then-trap, never a build that fails on a checked program.
//!
//! The whole table is checked (refused or accepted, 2,560 `check` runs); of the accepted programs those picked by a fixed set of
//! seeds (about every fifth, by a hash of seed and index) also run on the interpreter, natively and natively without the
//! optimizer. `SIQ_OPEN_BOUNDS_SEEDS=1,2,3` takes other seeds and `SIQ_OPEN_BOUNDS_NATIVE=all` runs every accepted program (about
//! 20 minutes).

mod common;

use std::path::Path;

struct Ty {
    name: &'static str,
    sig: &'static str,
    decl: &'static str,
    v1: &'static str,
    v2: &'static str,
}

const TYPES: &[Ty] = &[
    Ty { name: "Int", sig: "Int", decl: "", v1: "3", v2: "5" },
    Ty { name: "Float", sig: "Float", decl: "", v1: "1.5", v2: "2.5" },
    Ty { name: "Str", sig: "Str", decl: "", v1: "\"a\"", v2: "\"b\"" },
    Ty { name: "StructPlain", sig: "SP", decl: "struct SP {\n    a: Int\n}\n", v1: "SP { a: 1 }", v2: "SP { a: 2 }" },
    Ty { name: "StructEq", sig: "SE", decl: "@derive(Eq, Show)\nstruct SE {\n    a: Int\n}\n", v1: "SE { a: 1 }", v2: "SE { a: 2 }" },
    Ty { name: "StructOrd", sig: "SO", decl: "@derive(Eq, Ord, Hash, Show)\nstruct SO {\n    a: Int\n}\n", v1: "SO { a: 1 }", v2: "SO { a: 2 }" },
    Ty { name: "Secret", sig: "secret.Secret[Int]", decl: "", v1: "secret.Secret.new(1)", v2: "secret.Secret.new(2)" },
    Ty { name: "Closure", sig: "|Int| -> Int", decl: "", v1: "|v: Int| v", v2: "|v: Int| v + 1" },
    Ty { name: "EnumPlain", sig: "EP", decl: "enum EP {\n    A\n    B\n}\n", v1: "EP.A", v2: "EP.B" },
    Ty { name: "EnumOrd", sig: "EO", decl: "@derive(Eq, Ord, Hash, Show)\nenum EO {\n    A\n    B\n}\n", v1: "EO.A", v2: "EO.B" },
];

/// How the operand is reached from the parameter: the text of the operand, the declarations it needs, the annotation of the
/// parameter for the oracle and how a value is built from an element.
struct Form {
    name: &'static str,
    operand: &'static str,
    decl: &'static str,
    ann: &'static str,
    build: &'static str,
}

// `T` is the element type, `V` is its value.
const FORMS: &[Form] = &[
    Form { name: "param", operand: "P", decl: "", ann: "T", build: "V" },
    Form { name: "field", operand: "P.h", decl: "struct W {\n    h: T\n}\n", ann: "W", build: "W { h: V }" },
    Form { name: "index", operand: "P[0]", decl: "", ann: "List[T]", build: "[V]" },
    Form {
        name: "method",
        operand: "P.val()",
        decl: "struct W {\n    h: T\n}\nimpl W {\n    fn val(self) -> T {\n        self.h\n    }\n}\n",
        ann: "W",
        build: "W { h: V }",
    },
    Form { name: "index_field", operand: "P[0].h", decl: "struct W {\n    h: T\n}\n", ann: "List[W]", build: "[W { h: V }]" },
    Form { name: "field_index", operand: "P.l[0]", decl: "struct L {\n    l: List[T]\n}\n", ann: "L", build: "L { l: [V] }" },
    Form { name: "field_field", operand: "P.w.h", decl: "struct W {\n    h: T\n}\nstruct X {\n    w: W\n}\n", ann: "X", build: "X { w: W { h: V } }" },
    Form {
        name: "method_field",
        operand: "P.val().h",
        decl: "struct W {\n    h: T\n}\nstruct X {\n    w: W\n}\nimpl X {\n    fn val(self) -> W {\n        self.w\n    }\n}\n",
        ann: "X",
        build: "X { w: W { h: V } }",
    },
];

/// An operation on the operands `A` and `B`: the body of the closure, whose value `main` prints.
struct Op {
    name: &'static str,
    body: &'static str,
}

const OPS: &[Op] = &[
    Op { name: "eq", body: "A == B" },
    Op { name: "ne", body: "A != B" },
    Op { name: "lt", body: "A < B" },
    Op { name: "le", body: "A <= B" },
    Op { name: "gt", body: "A > B" },
    Op { name: "ge", body: "A >= B" },
    Op { name: "sorted", body: "[A, B].sorted().len()" },
    Op { name: "min", body: "[A, B].min().is_some()" },
    Op { name: "max", body: "[A, B].max().is_some()" },
    Op { name: "contains", body: "[A].contains(B)" },
    Op { name: "index_of", body: "[A].index_of(B).is_some()" },
    Op { name: "map_insert", body: "var m = Map.new()\n    m.insert(A, 1)\n    m.insert(B, 2)\n    m.len()" },
    Op { name: "set_insert", body: "var s = Set.new()\n    s.insert(A)\n    s.insert(B)\n    s.len()" },
    Op { name: "show", body: "A.show()" },
    Op { name: "interp", body: "\"{A}{B}\"" },
    Op { name: "print", body: "print(A)\n    0" },
];

fn program(form: &Form, ty: &Ty, op: &Op, typed: bool) -> String {
    let with_ty = |s: &str| {
        // `T` stands for the element type in the declarations of a form (the capital letters of the other names are not touched).
        let mut out = String::new();
        let cs: Vec<char> = s.chars().collect();
        for (i, c) in cs.iter().enumerate() {
            let before = if i == 0 { ' ' } else { cs[i - 1] };
            let after = cs.get(i + 1).copied().unwrap_or(' ');
            if *c == 'T' && !before.is_alphanumeric() && !after.is_alphanumeric() && before != '_' && after != '_' {
                out.push_str(ty.sig);
            } else {
                out.push(*c);
            }
        }
        out
    };
    let value = |v: &str| form.build.replace('V', v);
    let operand = |p: &str| form.operand.replace('P', p);
    let body = op.body.replace('A', &operand("x")).replace('B', &operand("y"));
    let ann = with_ty(form.ann);
    let params = if typed { format!("x: {ann}, y: {ann}") } else { "x, y".to_string() };
    format!(
        "use std.secret\n{}{}fn main() {{\n    let f = |{params}| {{\n    {body}\n    }}\n    print(\"{{f({}, {})}}\")\n}}\n",
        ty.decl,
        with_ty(form.decl),
        value(ty.v1),
        value(ty.v2),
    )
}

struct Checked {
    refused: bool,
    errors: String,
}

fn check(dir: &Path, file: &str) -> Checked {
    let o = common::siq_in(dir, &["check", file]);
    Checked { refused: o.status != 0, errors: o.stderr.lines().filter(|l| l.starts_with("error")).collect::<Vec<_>>().join(" | ") }
}

fn native(dir: &Path, file: &str, flags: &[&str]) -> Result<String, String> {
    let exe = dir.join("t.exe");
    let exe_s = exe.to_string_lossy().to_string();
    let mut args = vec!["build", file, "-o", exe_s.as_str()];
    args.extend_from_slice(flags);
    let o = common::siq_in(dir, &args);
    if o.status != 0 {
        return Err(format!("native build failed: {}{}", o.stdout, o.stderr));
    }
    let r = common::run_exe(&exe, &[]);
    let _ = std::fs::remove_file(&exe);
    if !r.status.success() {
        return Err(format!("native run failed ({:?}): {}", r.status.code(), String::from_utf8_lossy(&r.stderr)));
    }
    Ok(String::from_utf8_lossy(&r.stdout).into_owned())
}

fn interp(dir: &Path, file: &str) -> Result<String, String> {
    let o = common::siq_in(dir, &["run", file]);
    if o.status == 0 { Ok(o.stdout) } else { Err(format!("interpreter ended with {}: {}", o.status, o.stderr.lines().filter(|l| l.starts_with("error")).collect::<Vec<_>>().join(" | "))) }
}

fn seeds() -> Vec<u64> {
    match std::env::var("SIQ_OPEN_BOUNDS_SEEDS") {
        Ok(v) => v.split(',').map(|x| x.parse().unwrap()).collect(),
        Err(_) => vec![1, 2],
    }
}

fn picked(i: usize, seeds: &[u64]) -> bool {
    if std::env::var("SIQ_OPEN_BOUNDS_NATIVE").is_ok_and(|v| v == "all") {
        return true;
    }
    seeds.iter().any(|s| (s.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ (i as u64).wrapping_mul(0xBF58_476D_1CE4_E5B9)).rotate_left(17) % 5 == 0)
}

/// One cell: the problem it shows, if any.
fn cell(i: usize, form: &Form, ty: &Ty, op: &Op, seeds: &[u64]) -> Option<String> {
    let name = format!("{}/{}/{}", form.name, op.name, ty.name);
    let open = program(form, ty, op, false);
    let typed = program(form, ty, op, true);
    let file = format!("ob{i}.sq");
    let dir = common::program(&file, &open);
    let tdir = common::program(&format!("ot{i}.sq"), &typed);
    let o = check(&dir, &file);
    let t = check(&tdir, &format!("ot{i}.sq"));
    let result = (|| {
        if t.refused {
            if !o.refused {
                return Some(format!("{name}: ACCEPTED through the open parameter, refused when it is typed ({})\n{open}", t.errors));
            }
            return None;
        }
        if o.refused {
            return Some(format!("{name}: refused through the open parameter ({}) and accepted when it is typed\n{open}", o.errors));
        }
        if !picked(i, seeds) {
            return None;
        }
        let want = match interp(&tdir, &format!("ot{i}.sq")) {
            Ok(w) => w,
            Err(e) => return Some(format!("{name}: the typed program traps: {e}\n{typed}")),
        };
        let got = match interp(&dir, &file) {
            Ok(g) => g,
            Err(e) => return Some(format!("{name}: accepted by `check`, then {e}\n{open}")),
        };
        if got != want {
            return Some(format!("{name}: the interpreter prints {got:?} through the open parameter and {want:?} when it is typed\n{open}"));
        }
        for flags in [&[][..], &["--no-opt"][..]] {
            match native(&dir, &file, flags) {
                Ok(n) if n == want => {}
                Ok(n) => return Some(format!("{name}: native {flags:?} prints {n:?}, the interpreter {want:?}\n{open}")),
                Err(e) => return Some(format!("{name}: {e}\n{open}")),
            }
        }
        None
    })();
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(&tdir);
    result
}

#[test]
fn every_receiver_form_operator_and_element_type_is_refused_or_agrees() {
    let seeds = seeds();
    let mut cells = vec![];
    for f in FORMS {
        for o in OPS {
            for t in TYPES {
                cells.push((f, t, o));
            }
        }
    }
    let idx: Vec<usize> = (0..cells.len()).collect();
    let problems: Vec<String> = common::parallel(&idx, |&i| cell(i, cells[i].0, cells[i].1, cells[i].2, &seeds)).into_iter().flatten().collect();
    assert!(problems.is_empty(), "{} of {} cells:\n{}", problems.len(), cells.len(), problems.join("\n---\n"));
}

/// The two programs of the report, and their kin through a method result and a tuple: a refusal each, or the same value.
#[test]
fn the_reported_programs() {
    let secret = "use std.secret\nstruct W {\n    s: secret.Secret[Str]\n}\nfn main() {\n    let f = |x, y| x.s == y.s\n    let a = W { s: secret.Secret.new(\"a\") }\n    let b = W { s: secret.Secret.new(\"b\") }\n    print(\"{f(a, b)}\")\n}\n";
    assert!(common::codes(secret).contains(&"E0428".to_string()), "F-005: a Secret compared through the field of an open parameter");
    let idx = "struct W {\n    s: Int\n}\nfn main() {\n    let f = |x| x[0].s == x[1].s\n    print(\"{f([W { s: 1 }, W { s: 2 }])}\")\n}\n";
    assert_eq!(common::interp(idx).unwrap(), "false\n", "F-006");
    let no_eq = "struct P {\n    v: Int\n}\nfn main() {\n    let f = |x| x[0].v == x[1].v\n    let g = |x| x[0] == x[1]\n    print(\"{f([P { v: 1 }, P { v: 2 }])}\")\n    print(\"{g([P { v: 1 }, P { v: 2 }])}\")\n}\n";
    let c = common::codes(no_eq);
    assert_eq!(c.iter().filter(|c| *c == "E0428").count(), 1, "a struct with no Eq compared as a whole through an index (the field compare is fine): {c:?}");
    let tuple = "fn main() {\n    let f = |x| x.0 == x.1\n    print(\"{f((|v: Int| v, |v: Int| v))}\")\n}\n";
    assert!(common::codes(tuple).contains(&"E0428".to_string()), "two closures compared through a tuple");
}
