//! Every place of the syntax tree that can hold code is either charged to what runs it, refused, or never run. The list of places is
//! read from `selfhost/src/ast.sq`: a new kind of node that carries expressions fails here until it has a program that shows which.

mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::process::Command;

/// The members of `ast.sq` whose type reaches `Expr` or `Block`, as `Type.member`. Types and patterns do not pass it on: the few places
/// inside them that hold an expression are members of their own.
fn carriers() -> BTreeSet<String> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../selfhost/src/ast.sq");
    let source = std::fs::read_to_string(path).unwrap().replace('\r', "");
    let mut types: BTreeMap<String, Vec<(String, String)>> = BTreeMap::new();
    let mut open: Option<(String, bool)> = None;
    for line in source.lines().map(str::trim) {
        if let Some(rest) = line.strip_prefix("pub struct ").or_else(|| line.strip_prefix("pub enum ")) {
            let name = rest.trim_end_matches('{').to_string();
            types.insert(name.clone(), Vec::new());
            open = Some((name, line.starts_with("pub struct ")));
        } else if line == "}" {
            open = None;
        } else if let Some((name, is_struct)) = &open {
            if line.is_empty() || line.starts_with("//") || line.starts_with('@') {
                continue;
            }
            let member = if *is_struct { line.strip_prefix("pub ").unwrap() } else { line };
            let end = member.find(|c: char| !(c.is_alphanumeric() || c == '_')).unwrap_or(member.len());
            types.get_mut(name).unwrap().push((member[..end].to_string(), member[end..].to_string()));
        }
    }
    let stop = ["Type", "TypeKind", "Pat", "PatKind", "Module"];
    let mut carrying: BTreeSet<String> = ["Expr", "Block"].iter().map(|s| s.to_string()).collect();
    let holds = |ty: &str, set: &BTreeSet<String>| ty.split(|c: char| !c.is_alphanumeric()).any(|word| set.contains(word));
    loop {
        let more: Vec<String> = types
            .iter()
            .filter(|(name, members)| !carrying.contains(*name) && !stop.contains(&name.as_str()) && members.iter().any(|m| holds(&m.1, &carrying)))
            .map(|(name, _)| name.clone())
            .collect();
        if more.is_empty() {
            break;
        }
        carrying.extend(more);
    }
    types
        .iter()
        .filter(|(name, _)| *name != "Module")
        .flat_map(|(name, members)| members.iter().filter(|m| holds(&m.1, &carrying)).map(move |m| format!("{name}.{}", m.0)))
        .collect()
}

/// Members that only lead to other members of the list.
const LINKS: &[&str] = &[
    "Item.kind", "ItemKind.Fn", "ItemKind.Struct", "ItemKind.Enum", "ItemKind.Trait", "ItemKind.Impl", "ItemKind.Const", "ItemKind.Test",
    "ItemKind.Extern", "FnDecl.params", "FnDecl.ens", "StructDecl.fields", "VariantKind.Struct", "Variant.kind", "EnumDecl.variants",
    "ImplDecl.items", "ExternBlock.items", "TestDecl.params", "TypeKind.Path", "Block.stmts", "Stmt.kind", "Expr.kind",
];

/// Run only by `siq test`, `siq bench` and `siq fuzz`, which give a block every effect.
const TESTS_ONLY: &[&str] = &["TestDecl.body"];

#[derive(Clone, Copy, PartialEq, Debug)]
enum Is {
    /// It runs, and `main` shows the effect.
    Charged,
    /// The program does not build, for the reason the code names.
    Refused(&'static str),
    /// It builds and the code never runs.
    NeverRun,
}
use Is::*;

/// `print` stands for any effect; `e()`, `b()` and `o()` perform it.
const HELPERS: &str = "fn e() -> Int {\n    print(\"RAN\")\n    1\n}\nfn b() -> Bool {\n    print(\"RAN\")\n    true\n}\n";

/// (member, what it is, declarations, body of `main`)
const PROGRAMS: &[(&str, Is, &str, &str)] = &[
    ("StmtKind.Let", Charged, "", "let _x = e()"),
    ("StmtKind.Var", Charged, "", "var _x = e()"),
    ("StmtKind.Assign", Charged, "", "var a = [0]\na[e() - 1] = 1"),
    ("StmtKind.Assign", Charged, "", "var x = 0\nx = e()\nlet _y = x"),
    ("StmtKind.Defer", Charged, "", "defer print(\"RAN\")"),
    ("StmtKind.Assert", Charged, "", "assert b()"),
    ("StmtKind.ExprStmt", Charged, "", "e()"),
    ("StrPart.PartExpr", Charged, "", "let _s = \"{e()}\""),
    ("ExprKind.StrLit", Charged, "", "let _s = \"a {e()}\""),
    ("ExprKind.TupleLit", Charged, "", "let _t = (e(), 1)"),
    ("ExprKind.ListLit", Charged, "", "let _l = [e()]"),
    ("ExprKind.StructLit", Charged, "struct P {\n    x: Int\n}\n", "let _p = P { x: e() }"),
    ("FieldInit.value", Charged, "struct P {\n    x: Int\n}\n", "let _p = P { x: e() }"),
    ("ExprKind.Unary", Charged, "", "let _x = -e()"),
    ("ExprKind.Binary", Charged, "", "let _x = 1 + e()"),
    ("ExprKind.Range", Charged, "", "for _i in e()..3 {}"),
    ("ExprKind.Call", Charged, "fn pick() -> || -> Int {\n    || e()\n}\n", "let _x = pick()()"),
    ("Arg.expr", Charged, "fn id(x: Int) -> Int {\n    x\n}\n", "let _x = id(e())"),
    ("ExprKind.Index", Charged, "", "let _x = [1, 2][e()]"),
    ("ExprKind.Field", Charged, "struct P {\n    x: Int\n}\n", "let _x = P { x: e() }.x"),
    ("ExprKind.TupleField", Charged, "", "let _x = (e(), 2).0"),
    ("ExprKind.Try", Charged, "fn t() -> Opt[Int] {\n    let v = some(e())?\n    some(v)\n}\n", "let _x = t()"),
    ("ExprKind.If", Charged, "", "if b() {}"),
    ("ExprKind.Match", Charged, "", "match e() {\n    _ => {}\n}"),
    ("Arm.guard", Charged, "", "match 1 {\n    _ if b() => {}\n    _ => {}\n}"),
    ("Arm.body", Charged, "", "match 1 {\n    _ => print(\"RAN\"),\n}"),
    ("ExprKind.For", Charged, "", "for _i in 0..1 {\n    e()\n}"),
    ("ExprKind.While", Charged, "", "var n = 0\nwhile n < e() {\n    n += 1\n}"),
    ("ExprKind.Loop", Charged, "", "loop {\n    e()\n    break\n}"),
    ("ExprKind.BlockExpr", Charged, "", "let _x = {\n    e()\n}"),
    ("ExprKind.Closure", Charged, "", "let f = || e()\nlet _x = f()"),
    ("ExprKind.Return", Charged, "fn r() -> Int {\n    return e()\n}\n", "let _x = r()"),
    ("ExprKind.Break", Charged, "", "let _x = loop {\n    break e()\n}"),
    ("ExprKind.Comptime", Refused("E0443"), "", "let _x = comptime e()"),
    ("ExprKind.Unsafe", Charged, "", "let _x = unsafe {\n    e()\n}"),
    ("ExprKind.With", Charged, "use std.rand\n", "with rand = rand.seeded(e()) {}"),
    ("FnDecl.body", Charged, "", "e()"),
    ("TraitDecl.items", Charged, "trait T {\n    fn go(self) !stdio {\n        print(\"RAN\")\n    }\n}\nimpl T for Int {}\n", "1.go()"),
    ("FnDecl.reqs", Refused("E0442"), "fn g() -> Int\n    requires b()\n{\n    1\n}\n", "let _x = g()"),
    ("Ensures.cond", Refused("E0442"), "fn g() -> Int\n    ensures b()\n{\n    1\n}\n", "let _x = g()"),
    ("FnDecl.wheres", Refused("E0520"), "fn g[const N: Int]() -> Int\n    where e() == 1\n{\n    N\n}\n", "let _x = g[1]()"),
    ("ConstDecl.value", Refused("E0442"), "const C: Int = e()\n", "let _x = C"),
    ("StructDecl.invariants", Refused("E0442"), "struct S {\n    x: Int\n    invariant b()\n}\n", "let _s = S { x: 1 }"),
    ("PatKind.Lit", Refused("E0409"), "", "match 1 {\n    e() => {}\n    _ => {}\n}"),
    ("PatKind.Range", Refused("E0100"), "", "match 1 {\n    e()..=5 => {}\n    _ => {}\n}"),
    ("TypeArg.TypeArgConst", Refused("E0100"), "fn g(a: Array[Int, e()]) {}\n", ""),
    ("Attr.args", NeverRun, "@layout(e())\nstruct S {\n    x: Int\n}\n", "let _s = S { x: 1 }"),
    ("Item.attrs", NeverRun, "@layout(e())\nstruct S {\n    x: Int\n}\n", "let _s = S { x: 1 }"),
    ("Field.attrs", NeverRun, "struct S {\n    @location(e())\n    x: Int\n}\n", "let _s = S { x: 1 }"),
    ("Param.attrs", NeverRun, "fn g(@group(e()) x: Int) -> Int {\n    x\n}\n", "let _x = g(1)"),
];

#[test]
fn every_member_that_holds_code_has_a_program() {
    let listed: BTreeSet<String> = PROGRAMS.iter().map(|p| p.0).chain(LINKS.iter().copied()).chain(TESTS_ONLY.iter().copied()).map(String::from).collect();
    let found = carriers();
    let missing: Vec<_> = found.difference(&listed).collect();
    let stale: Vec<_> = listed.difference(&found).collect();
    assert!(missing.is_empty() && stale.is_empty(), "no program for {missing:?}; no such member: {stale:?}");
}

#[test]
fn no_place_runs_an_effect_it_is_not_charged_with() {
    let dir = common::tmp_base().join(format!("siqod-pos-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut wrong = Vec::new();
    for (i, (member, is, decls, body)) in PROGRAMS.iter().enumerate() {
        let file = format!("p{i}.sq");
        std::fs::write(dir.join(&file), format!("{HELPERS}{decls}fn main() {{\n{body}\n}}\n")).unwrap();
        let siq = |args: &[&str]| {
            let out = Command::new(common::siq()).current_dir(&dir).args(args).arg(&file).output().unwrap();
            (out.status.success(), String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr))
        };
        let (builds, checked) = siq(&["check", "--effects"]);
        let (_, ran) = siq(&["run"]);
        let (_, held) = siq(&["run", "--ceiling", "none"]);
        let printed = |text: &str| text.lines().any(|l| l == "RAN");
        let charged = checked.lines().any(|l| l.starts_with("main:") && l.split_whitespace().any(|w| w == "stdio"));
        let ok = !printed(&held)
            && match is {
                Charged => builds && printed(&ran) && charged,
                Refused(code) => !builds && !printed(&ran) && checked.contains(&format!("error[{code}]")),
                NeverRun => builds && !printed(&ran),
            };
        if !ok {
            wrong.push(format!("{member} ({is:?}):\n{checked}\nrun:\n{ran}"));
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
    assert!(wrong.is_empty(), "{}", wrong.join("\n---\n"));
}
