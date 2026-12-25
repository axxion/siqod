//! A `Res` that is thrown away (9.213): no patch hides it, it is found inside a container, and `.ok()` or
//! `.unwrap_or(x)` of one as a statement warns. The note of E0432 names the variants that make `?` ambiguous.

mod common;

const SAVE: &str = "fn save() -> Res[(), Str] {\n    err(\"disk full\")\n}\n\n";

/// `siq fix` leaves the discarded `Res` of a function that returns no `Res` as it is, also with `--all`: the program
/// that lost its write does not start to print "saved" with a clean check.
#[test]
fn no_patch_discards_a_res() {
    let src = format!("{SAVE}fn main() {{\n    save()\n    print(\"saved\")\n}}\n");
    for args in [&["fix", "t.sq"][..], &["fix", "--all", "t.sq"]] {
        let dir = common::program("t.sq", &src);
        common::siq_in(&dir, args);
        let after = std::fs::read_to_string(dir.join("t.sq")).unwrap();
        assert!(!after.contains("let _"), "{args:?} wrote:\n{after}");
        assert_eq!(common::siq_in(&dir, &["check", "t.sq"]).status, 1, "{args:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }
    let dir = common::program("t.sq", &src);
    let json = common::siq_in(&dir, &["check", "--json", "t.sq"]).stdout;
    assert!(json.contains("\"fix\":[]"), "{json}");
    assert!(json.contains("\"safe\":false"), "{json}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A function that returns a `Res` keeps the patch that propagates the error.
#[test]
fn a_res_function_still_gets_the_question_mark() {
    let src = format!("{SAVE}fn run() -> Res[(), Str] {{\n    save()\n    ok(())\n}}\n\nfn main() {{\n    print(run().show())\n}}\n");
    let dir = common::program("t.sq", &src);
    common::siq_in(&dir, &["fix", "t.sq"]);
    let after = std::fs::read_to_string(dir.join("t.sq")).unwrap();
    assert!(after.contains("save()?"), "{after}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_res_inside_a_discarded_value_is_reported() {
    let decls = format!(
        "{SAVE}struct Inner {{\n    last: Opt[Res[(), Str]]\n}}\n\nstruct Report {{\n    name: Str\n    inner: Inner\n}}\n\nstruct Box[T] {{\n    v: T\n}}\n\nenum Job {{\n    Done(Res[(), Str])\n    Idle\n}}\n\n"
    );
    let values = [
        ("fn make() -> List[Res[(), Str]] {\n    [save()]\n}\n", "make()"),
        ("fn make() -> (Int, Res[(), Str]) {\n    (1, save())\n}\n", "make()"),
        ("fn make() -> Opt[Res[(), Str]] {\n    some(save())\n}\n", "make()"),
        ("fn make() -> Report {\n    Report { name: \"a\", inner: Inner { last: some(save()) } }\n}\n", "make()"),
        ("fn make() -> Box[Res[(), Str]] {\n    Box { v: save() }\n}\n", "make()"),
        ("fn make() -> Box[Box[List[(Int, Res[(), Str])]]] {\n    Box { v: Box { v: [(1, save())] } }\n}\n", "make()"),
        ("fn make() -> Job {\n    Job.Done(save())\n}\n", "make()"),
        ("fn make() -> Map[Str, Res[(), Str]] {\n    Map.new()\n}\n", "make()"),
    ];
    for (make, call) in values {
        let src = format!("{decls}{make}\nfn main() {{\n    {call}\n}}\n");
        let found = common::findings(&src);
        assert_eq!(found.iter().map(|f| f.0.as_str()).collect::<Vec<_>>(), ["E0437"], "{make}{found:?}");
        assert!(found[0].1.contains("holds a `Res`"), "{found:?}");
    }
    // In a branch, an arm and a closure body as well.
    let src = format!("{SAVE}fn main() {{\n    let xs = [1]\n    if xs.len() > 0 {{\n        [save()]\n    }}\n    match xs.len() {{\n        0 => (save(), 1)\n        _ => print(\"x\")\n    }}\n    xs.for_each(|_x| some(save()))\n}}\n");
    assert_eq!(common::codes(&src), ["E0437", "E0437", "E0437"]);
}

/// What holds no `Res` that dropping it would lose: kept with `let _`, a function value, a `Shared`, a type that
/// only names `Res` in an empty position.
#[test]
fn what_holds_no_res_is_not_reported() {
    let src = format!("{SAVE}struct Tree {{\n    kids: List[Tree]\n}}\n\nfn tree() -> Tree {{\n    Tree {{ kids: [] }}\n}}\n\nfn f() -> || -> Res[(), Str] {{\n    save\n}}\n\nfn main() {{\n    tree()\n    f()\n    Shared.new(save())\n    let _ = [save()]\n    let _ = save().ok()\n    let _ = save().unwrap_or(())\n}}\n");
    assert_eq!(common::codes(&src), Vec::<String>::new());
}

#[test]
fn a_swallowed_error_warns() {
    let src = format!("{SAVE}fn main() {{\n    save().ok()\n    save().unwrap_or(())\n    let r = save()\n    if r.is_ok() {{\n        r.ok()\n    }}\n}}\n");
    assert_eq!(common::codes(&src), ["W0020", "W0020", "W0020"]);
    // A method of the program that happens to be called `ok` is its own affair, and so is one of an `Opt`.
    let src = "struct S {\n    n: Int\n}\n\nimpl S {\n    fn ok(self) -> Int {\n        self.n\n    }\n}\n\nfn main() {\n    let s = S { n: 1 }\n    s.ok()\n    \"1\".parse_int().unwrap_or(0)\n}\n";
    assert_eq!(common::codes(src), Vec::<String>::new());
}

#[test]
fn an_ambiguous_conversion_says_so() {
    let src = "enum E {\n    Read(Str)\n    Write(Str)\n}\n\nfn load() -> Res[Int, Str] {\n    ok(1)\n}\n\nfn run() -> Res[Int, E] {\n    ok(load()?)\n}\n\nfn main() {\n    print(run().is_ok())\n}\n";
    let dir = common::program("t.sq", src);
    let out = common::siq_in(&dir, &["check", "t.sq"]).stderr;
    assert!(out.contains("more than one variant of `E` holds `Str` (`Read`, `Write`)"), "{out}");
    assert!(!out.contains("add a variant"), "{out}");
    // What the note says to write checks.
    let fixed = src.replace("load()?", "load().map_err(|e| E.Read(e))?");
    assert_eq!(common::codes(&fixed), Vec::<String>::new());
    let _ = std::fs::remove_dir_all(&dir);
}

/// A deferred expression is thrown away at the end of its block: the same reports as for a statement.
#[test]
fn a_deferred_res_is_reported() {
    let src = format!("{SAVE}fn main() {{\n    defer save()\n    defer save().ok()\n    defer save().ok().unwrap_or(())\n    save().ok().unwrap_or(())\n    print(\"x\")\n}}\n");
    assert_eq!(common::codes(&src), ["E0437", "W0020", "W0020", "W0020"]);
    let src = format!("{SAVE}fn main() {{\n    defer {{\n        save()\n    }}\n    defer print(\"bye\")\n    let _ = 1\n}}\n");
    assert_eq!(common::codes(&src), ["E0437"]);
}

/// `?` cannot leave a function from a `defer`, so `siq fix` offers no `?` there.
#[test]
fn a_deferred_res_is_not_given_the_question_mark() {
    let src = format!("{SAVE}fn run() -> Res[(), Str] {{\n    defer save()\n    ok(())\n}}\n\nfn main() {{\n    print(run().is_ok())\n}}\n");
    let dir = common::program("t.sq", &src);
    common::siq_in(&dir, &["fix", "--all", "t.sq"]);
    let after = std::fs::read_to_string(dir.join("t.sq")).unwrap();
    assert!(!after.contains("save()?") && !after.contains("let _"), "{after}");
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(common::codes(&src.replace("defer save()", "defer save()?")), ["E0432"]);
}

/// The note on a deferred `close()` leads to a way that keeps its error: `with` for a type that is a `Scope`, else `close()` as the last step. No `let _`.
#[test]
fn a_deferred_close_is_led_to_with() {
    let note = |src: &str| {
        let d = common::check_json(src);
        assert_eq!(d.len(), 1, "{d:?}");
        common::check(src).1
    };
    let file = note("use std.fs\n\nfn save() -> Res[(), fs.Err] !fs {\n    let f = fs.create(\"d.tmp\")?\n    defer f.close()\n    ok(())\n}\n\nfn main() {\n    print(save().is_ok())\n}\n");
    assert!(file.contains("`with name = ..") && !file.contains("let _"), "{file}");
    let own = note("struct Door {\n    name: Str\n}\n\nimpl Door {\n    fn close(self) -> Res[(), Str] {\n        err(self.name)\n    }\n}\n\nfn main() {\n    let d = Door { name: \"d\" }\n    defer {\n        d.close()\n    }\n}\n");
    assert!(own.contains("as the last step") && !own.contains("`with") && !own.contains("let _"), "{own}");
}

/// W0028 is silent once the name may hold another file: assigned, alone or in a tuple, or passed `mut`, on every way or in a branch.
#[test]
fn a_file_opened_again_is_not_called_closed() {
    let src = |again: &str| format!("use std.fs\n\npub fn reopen(mut f: fs.File) -> Res[(), fs.Err] !fs {{\n    f = fs.open(\"a\")?\n    ok(())\n}}\n\nfn run(c: Bool) -> Res[(), fs.Err] !fs !stdio {{\n    var f = fs.open(\"a\")?\n    var n = 0\n    f.close()?\n    {again}\n    f.read(1)?\n    print(\"{{n}} {{c}}\")\n    ok(())\n}}\n\nfn main() {{\n    print(run(true).is_ok())\n}}\n");
    for again in ["reopen(mut f)?", "(f, n) = (fs.open(\"a\")?, 1)", "if c {{\n        reopen(mut f)?\n    }}", "if c {{\n        (f, n) = (fs.open(\"a\")?, 1)\n    }}"] {
        let again = again.replace("{{", "{").replace("}}", "}");
        assert_eq!(common::codes(&src(&again)), Vec::<String>::new(), "{again}");
    }
    assert_eq!(common::codes(&src("n = 1")), ["W0028"]);
}
