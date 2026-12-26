//! The second authority checker (`selfhost/src/core_*.sq`, off unless `siq check --core-enforce` or `--core-cap` asks for it) decides
//! what `effects.sq` decides: the same verdict and the same errors at the same places, on the programs of `effect_values.rs` and on
//! every fixture of `tests/diag`. The report of `--core-cap` is compared too: the effects of `main`, and the errors and warnings
//! of the two with their messages, notes and fix-its. A rule changed on one side only fails here. A file the core is not built for (it does not parse) is
//! a skip, and the skips are pinned too.

mod common;

include!("effect_values/cases.rs");

/// The programs where the two differ today, each with why. One that starts to agree, or a new one, fails the test.
const DIFFER: &[&str] = &[];

/// The fixtures the core is not built for.
const SKIPPED: &[&str] = &[
    "attrs_broken.sq",
    "e0001_bidi_code.sq",
    "e0001_char.sq",
    "e0002_linefeed.sq",
    "e0002_string.sq",
    "e0003_escape.sq",
    "e0004_number.sq",
    "e0005_brace_blank_line.sq",
    "e0005_brace_by_indent.sq",
    "e0005_brackets.sq",
    "e0005_comma_line.sq",
    "e0005_else_if_chain.sq",
    "e0005_missing_last_brace.sq",
    "e0005_one_missing_depth1.sq",
    "e0005_one_missing_depth3.sq",
    "e0005_one_missing_depth9.sq",
    "e0005_open_depth1.sq",
    "e0005_open_depth3.sq",
    "e0005_open_depth9.sq",
    "e0005_open_eof_depth3.sq",
    "e0005_paren_mid_line.sq",
    "e0005_surplus_depth1.sq",
    "e0005_surplus_depth3.sq",
    "e0005_surplus_depth9.sq",
    "e0005_unclosed_generic.sq",
    "e0005_unmatched_close.sq",
    "e0006_interp.sq",
    "e0006_regex_compile.sq",
    "e0007_char.sq",
    "e0008_bidi_comment.sq",
    "e0008_bidi_string.sq",
    "e0008_char_literal.sq",
    "e0008_doc_comment.sq",
    "e0008_form_feed_code.sq",
    "e0008_invisible_comment.sq",
    "e0008_invisible_string.sq",
    "e0008_lone_cr_comment.sq",
    "e0008_tag_comment.sq",
    "e0008_tag_string.sq",
    "e0008_terminator_comment.sq",
    "e0008_terminator_string.sq",
    "e0100_else_if_after_condition.sq",
    "e0100_else_if_let.sq",
    "e0100_expected.sq",
    "e0100_format_spec.sq",
    "e0100_leading_operator.sq",
    "e0100_leading_operator_condition.sq",
    "e0100_long_line.sq",
    "e0100_open_brace_dropped.sq",
    "e0100_two_arms_one_line.sq",
    "e0100_two_fields_one_line.sq",
    "e0100_two_variants_one_line.sq",
    "e0100_var_without_value.sq",
    "e0100_variant_of.sq",
    "e0101_item.sq",
    "e0102_endline.sq",
    "e0102_main.sq",
    "e0103_in_brackets.sq",
    "e0104_chained.sq",
    "e0105_body.sq",
    "e0105_fnptr_top.sq",
    "e0107_testname.sq",
    "e0108_type.sq",
    "e0109_keyword_name.sq",
    "e0109_let_mut.sq",
    "e0109_pattern.sq",
    "e0110_generics.sq",
    "e0110_res_option_nested.sq",
    "e0111_fntype.sq",
    "e0112_closure.sq",
    "e0113_underscore.sq",
    "e0114_deep_parens.sq",
    "e0418_constructors.sq",
    "hint_arrow_lambda.sq",
    "hint_c_style_for.sq",
    "hint_const_in_impl.sq",
    "hint_foreign_fn_function.sq",
    "hint_import_from.sq",
    "hint_include_line.sq",
    "hint_postfix_increment.sq",
    "hint_rust_type_names.sq",
    "hint_rust_type_names_more.sq",
    "hint_try_catch.sq",
    "hint_use_double_colon.sq",
    "interpolation.sq",
    "keywords_as_names.sq",
    "local_items.sq",
    "recover_items.sq",
    "recover_match.sq",
    "recover_struct.sq",
    "w0007_count.sq",
];

/// The exit status and the errors (`place CODE`) of `siq check MODE file`.
fn verdict(dir: &std::path::Path, mode: &str, file: &str) -> (i32, Vec<String>) {
    let o = common::siq_in(dir, &["check", mode, file]);
    let text = o.stdout + &o.stderr;
    assert!(!text.lines().any(|l| l.starts_with("error: ")), "`siq check {mode} {file}` did not check:\n{text}");
    let mut errors: Vec<String> = text
        .lines()
        .filter_map(|l| {
            let mut words = l.split(' ');
            let (place, code) = (words.next()?, words.next()?);
            (code.len() == 5 && code.starts_with('E') && place.matches(':').count() >= 2).then(|| format!("{place} {code}"))
        })
        .collect();
    errors.sort();
    errors.dedup();
    (o.status, errors)
}

/// The records of the list `key` of a `--core-cap` report, sorted. Both lists are written by one function, so equal findings are
/// equal text.
fn records(report: &str, key: &str) -> Vec<String> {
    let from = report.find(&format!("\"{key}\":[")).unwrap_or_else(|| panic!("no {key} in {report}")) + key.len() + 4;
    let list = &report[from..];
    // the list ends at the next list, or at the end of the object
    let end = ["\"ast_errors\":[", "\"core_warnings\":[", "\"ast_warnings\":["].iter().filter_map(|k| list.find(k)).min();
    let list = &list[..end.unwrap_or(list.len())];
    let mut found: Vec<String> = list.split("{\"code\":").skip(1).map(|r| r.trim_end_matches(['\n', '"', '}', ',', ']']).to_string()).collect();
    found.sort();
    found
}

/// The effects of `main` in the list `key` of a `--core-cap` report.
fn main_of(report: &str, key: &str) -> String {
    let from = report.find(&format!("\"{key}\":[")).unwrap_or_else(|| panic!("no {key} in {report}"));
    report[from..].split_inclusive(']').next().unwrap().split_once(':').unwrap().1.to_string()
}

/// Compares both on `file`; records it in `differ` or `skipped`.
fn compare(dir: &std::path::Path, name: &str, file: &str, differ: &mut Vec<(String, String)>, skipped: &mut Vec<String>) {
    let audit = common::siq_in(dir, &["check", "--core-cap", file]);
    assert!(audit.status == 0 && !audit.stdout.contains("\"error\":"), "`--core-cap {file}` failed:\n{}{}", audit.stdout, audit.stderr);
    if audit.stdout.contains("\"skipped\":") {
        skipped.push(name.to_string());
    }
    let ast = verdict(dir, "--brief", file);
    let core = verdict(dir, "--core-enforce", file);
    if ast != core {
        differ.push((name.to_string(), format!("effects.sq {ast:?}\n      core {core:?}")));
    } else if !audit.stdout.contains("\"skipped\":") {
        let (a, c) = (main_of(&audit.stdout, "ast_main"), main_of(&audit.stdout, "core_main"));
        // `an_invariant` is refused (E0442) by both; only the core also charges what its invariant performs to where the struct is built.
        if name != "an_invariant" && a != c {
            differ.push((name.to_string(), format!("main: effects.sq {a}\n      core {c}")));
            return;
        }
        for kind in ["errors", "warnings"] {
            let (a, c) = (records(&audit.stdout, &format!("ast_{kind}")), records(&audit.stdout, &format!("core_{kind}")));
            if a != c {
                differ.push((name.to_string(), format!("{kind}: effects.sq {a:?}\n      core {c:?}")));
                break;
            }
        }
    }
}

fn judge(differ: Vec<(String, String)>, skipped: Vec<String>, known: &[&str], pinned: &[&str]) {
    let new: Vec<String> = differ.iter().filter(|d| !known.contains(&d.0.as_str())).map(|d| format!("{}: {}", d.0, d.1)).collect();
    assert!(new.is_empty(), "the two checkers differ:\n{}", new.join("\n"));
    let gone: Vec<&&str> = known.iter().filter(|k| !differ.iter().any(|d| d.0 == **k)).collect();
    assert!(gone.is_empty(), "these agree now, take them off the list: {gone:?}");
    assert_eq!(skipped, pinned, "the files the core is not built for changed");
}

#[test]
fn the_core_agrees_on_the_values_of_listed_function_types() {
    let (mut differ, mut skipped) = (Vec::new(), Vec::new());
    for (name, body) in REFUSED.iter().chain(ACCEPTED) {
        let file = format!("{name}.sq");
        let dir = common::program(&file, &format!("{HEAD}{body}\n"));
        compare(&dir, name, &file, &mut differ, &mut skipped);
    }
    judge(differ, skipped, &[], &[]);
}

/// Programs whose function values pass through a local, a branch, a field or an invariant on their way: the Core IR leaves out
/// variables and branches that no check reads, and none of these may be among them.
const PASSED_ON: &[(&str, &str)] = &[
    (
        "a_method_value_under_a_fake",
        r#"use std.fs

struct Box {
    name: Str
}

impl Box {
    fn written(self) -> Bool !fs {
        fs.exists(self.name)
    }
}

fn main() {
    let b = Box { name: "n" }
    var g: || -> Bool = || false
    with fs = fs.memory() {
        g = b.written
    }
    print(g())
}
"#,
    ),
    (
        "a_local",
        r#"use std.fs

fn make() -> || -> Bool !fs {
    || fs.exists("x")
}

fn apply[e](f: || -> Bool !e) -> Bool !e {
    f()
}

pub fn caller() -> Bool {
    let g = make()
    apply(g)
}

fn main() {
    print(caller())
}
"#,
    ),
    (
        "an_if",
        r#"use std.fs

fn make() -> || -> Bool !fs {
    || fs.exists("x")
}

fn apply[e](f: || -> Bool !e) -> Bool !e {
    f()
}

pub fn caller(c: Bool) -> Bool {
    apply(if c { make() } else { make() })
}

fn main() {
    print(caller(true))
}
"#,
    ),
    (
        "a_match",
        r#"use std.fs

fn apply[e](f: || -> Bool !e) -> Bool !e {
    f()
}

fn disk() -> Bool !fs {
    fs.exists("x")
}

pub fn caller(c: Bool) -> Bool {
    let g = match c {
        true => disk,
        false => disk,
    }
    apply(g)
}

fn main() {
    print(caller(true))
}
"#,
    ),
    (
        "a_local_spawned",
        r#"use std.task

fn main() {
    let f = || {
        task.yield_now()
        1
    }
    let t = task.spawn_thread(f)
    print(t.join())
}
"#,
    ),
    (
        "a_result_spawned",
        r#"use std.task

fn waits() -> Int !async {
    task.yield_now()
    1
}

fn main() {
    let make = || waits
    let t = task.spawn_thread(make())
    print(t.join())
}
"#,
    ),
    (
        "an_invariant",
        r#"use std.fs

fn holds(f: || -> Bool) -> Bool {
    f()
}

struct Named {
    name: Str
    invariant holds(|| fs.exists("x"))
}

fn main() {
    print(Named { name: "a" }.name)
}
"#,
    ),
    (
        "a_local_from_a_field",
        r#"use std.fs

struct Holder {
    run: || -> Bool !fs
}

fn disk() -> Bool !fs {
    fs.exists("x")
}

fn apply[e](f: || -> Bool !e) -> Bool !e {
    f()
}

pub fn caller() -> Bool {
    let h = Holder { run: disk }
    let r = h.run
    apply(r)
}

fn main() {
    print(caller())
}
"#,
    ),
];

#[test]
fn the_core_agrees_where_a_function_value_is_passed_on() {
    let (mut differ, mut skipped) = (Vec::new(), Vec::new());
    for (name, src) in PASSED_ON {
        let file = format!("{name}.sq");
        let dir = common::program(&file, src);
        compare(&dir, name, &file, &mut differ, &mut skipped);
    }
    judge(differ, skipped, &[], &[]);
}

/// The places of the `W0019` warnings of the two checkers on `file`, from the report of `--core-cap`.
fn w0019_places(dir: &std::path::Path, file: &str) -> (Vec<String>, Vec<String>) {
    let o = common::siq_in(dir, &["check", "--core-cap", file]);
    let places = |key: &str| {
        let from = o.stdout.find(key).unwrap_or_else(|| panic!("no {key} in {}", o.stdout)) + key.len();
        // each list of warnings ends at the next key or at the end of the object
        let list = &o.stdout[from..];
        let list = &list[..list.find("\"ast_warnings\":").unwrap_or(list.len())];
        let mut found: Vec<String> = list.split("{\"code\":\"W0019\",\"lo\":").skip(1).map(|r| r.split(',').next().unwrap().to_string()).collect();
        found.sort();
        found
    };
    (places("\"core_warnings\":"), places("\"ast_warnings\":"))
}

#[test]
fn the_core_warns_w0019_where_effects_does() {
    let src = r#"use std.fs
use std.io

struct Box {
    name: Str
}

impl Box {
    fn read_it(self) -> Str {
        io.read_line().unwrap_or(self.name)
    }

    fn exists(self) -> Bool {
        fs.exists(self.name)
    }

    fn written(self) -> Bool !fs {
        fs.exists(self.name)
    }
}

fn helper() -> Str {
    io.read_line().unwrap_or("")
}

fn deeper() -> Str !stdio {
    helper()
}

fn own_fake() -> Str {
    with io = io.input("a\n") {
        helper()
    }
}

fn main() {
    var f: || -> Str = || ""
    var g: || -> Bool = || false
    let b = Box { name: "n" }
    with io = io.input("x\n") {
        f = || helper()
    }
    with io = io.input("x\n") {
        f = || deeper()
    }
    with io = io.input("x\n") {
        f = || b.read_it()
    }
    with io = io.input("x\n") {
        f = b.read_it
    }
    with io = io.input("x\n") {
        f = || own_fake()
    }
    with fs = fs.memory() {
        g = b.exists
    }
    with fs = fs.memory() {
        g = b.written
    }
    print(f())
    print(g())
}
"#;
    let dir = common::program("helpers.sq", src);
    let (core, ast) = w0019_places(&dir, "helpers.sq");
    assert_eq!(ast.len(), 6, "{ast:?}");
    assert_eq!(core, ast);
    let dir = common::root().join("compiler/tests/diag");
    let (core, ast) = w0019_places(&dir, "w0019_fake_left_behind.sq");
    assert!(!ast.is_empty());
    assert_eq!(core, ast);
}

/// An element of a list written in place is one of those written, for both.
#[test]
fn the_core_agrees_on_an_element_of_a_written_list() {
    let src = "fn run(f: || -> () !fs) !fs {\n    f()\n}\n\nfn main() {\n    run([|| {\n        let _p = fs.exists(\"x\")\n    }][0])\n}\n";
    let dir = common::program("element.sq", src);
    let (mut differ, mut skipped) = (Vec::new(), Vec::new());
    compare(&dir, "element", "element.sq", &mut differ, &mut skipped);
    judge(differ, skipped, &[], &[]);
    assert_eq!(verdict(&dir, "--core-enforce", "element.sq").0, 0);
}

/// A half of `fs` granted to a dependency: a closure it returns, and a method of its trait whose `impl` is the program's.
#[test]
fn the_core_holds_a_dependency_to_its_half_of_fs() {
    let trait_ = "pub trait Wipe {\n    fn wipe(self) !fs\n}\n\n";
    let own = "use dep\nuse std.fs\n\nstruct W {}\n\nimpl dep.Wipe for W {\n    fn wipe(self) !fs {\n        let _ = fs.remove(\"a\")\n    }\n}\n\nfn main() {\n    dep.go(W{})\n}\n";
    for (name, lib, main) in [
        ("closure", "use std.fs\n\npub fn go() -> (|| -> () !fs) {\n    || {\n        let _ = fs.remove(\"a\")\n    }\n}\n".to_string(), "use dep\n\nfn main() {\n    dep.go()()\n}\n"),
        ("generic", format!("{trait_}pub fn go[T: Wipe](w: T) !fs {{\n    w.wipe()\n}}\n"), own),
    ] {
        let dir = common::scratch(&format!("core-half-{name}"));
        for d in ["app/src", "dep/src"] {
            std::fs::create_dir_all(dir.join(d)).unwrap();
        }
        let head = |n: &str| format!("[package]\nname = \"{n}\"\nversion = \"0.1.0\"\nedition = \"2027\"\n");
        std::fs::write(dir.join("app/siq.toml"), format!("{}\n[caps]\nallow = [\"io\"]\n\n[deps]\ndep = {{ path = \"../dep\", caps = [\"fs:read\"] }}\n", head("app"))).unwrap();
        std::fs::write(dir.join("dep/siq.toml"), head("dep")).unwrap();
        std::fs::write(dir.join("dep/src/lib.sq"), lib).unwrap();
        std::fs::write(dir.join("app/src/main.sq"), main).unwrap();
        let ast = verdict(&dir, "--brief", "app");
        assert!(ast.0 != 0 && ast.1.iter().any(|l| l.contains("E0214")), "{name}: {ast:?}");
        assert_eq!(verdict(&dir, "--core-enforce", "app"), ast, "{name}");
    }
}

/// A package with no file a program starts at is not audited through another of its files.
#[test]
fn a_package_without_a_root_file_is_refused_by_name() {
    let dir = common::scratch("core-no-root");
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::write(dir.join("siq.toml"), "[package]\nname = \"noroot\"\nversion = \"0.1.0\"\nedition = \"2027\"\n").unwrap();
    std::fs::write(dir.join("src/a.sq"), "pub fn quiet() -> Int {\n    1\n}\n").unwrap();
    std::fs::write(dir.join("src/z.sq"), "use std.fs\n\npub fn loud() -> Bool {\n    fs.exists(\"x\")\n}\n").unwrap();
    for mode in [&["check", "--core-enforce", "."][..], &["check", "--core-enforce", "--effects", "."]] {
        let o = common::siq_in(&dir, mode);
        assert!(o.status != 0 && o.stderr.contains("no `src/main.sq`, `main.sq` or `src/lib.sq`"), "{mode:?}: {} {}{}", o.status, o.stdout, o.stderr);
    }
    let o = common::siq_in(&dir, &["check", "--core-cap", "."]);
    assert!(o.stdout.contains("\"error\":\"no `src/main.sq`"), "{}{}", o.stdout, o.stderr);
}

#[test]
fn the_core_agrees_on_the_diagnostic_fixtures() {
    let dir = common::root().join("compiler/tests/diag");
    let mut files: Vec<String> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|f| f.ends_with(".sq"))
        .collect();
    files.sort();
    assert!(files.len() > 250, "only {} fixtures", files.len());
    // Each fixture on its own, a few at a time (they are only read); what they found is put together in the order of the files.
    let found = common::parallel(&files, |f| {
        let (mut differ, mut skipped) = (Vec::new(), Vec::new());
        compare(&dir, f, f, &mut differ, &mut skipped);
        (differ, skipped)
    });
    let (differ, skipped): (Vec<_>, Vec<_>) = found.into_iter().unzip();
    judge(differ.concat(), skipped.concat(), DIFFER, SKIPPED);
}

/// `--core-enforce --effects` prints the errors itself: one record for each cause there too, as `--brief` has it.
#[test]
fn the_core_gathers_repeated_errors_where_it_prints_the_effects() {
    let dir = common::root().join("compiler/tests/diag");
    let ast = common::siq_in(&dir, &["check", "--brief", "e0405_local_copy.sq"]);
    let core = common::siq_in(&dir, &["check", "--core-enforce", "--effects", "e0405_local_copy.sq"]);
    assert!(ast.stderr.contains("E0405"), "{}{}", ast.stdout, ast.stderr);
    assert_eq!((core.status, core.stderr), (ast.status, ast.stderr));
}

/// Values that are made by a `with` block or an operator and go into a function type that lists its effects, `comptime` in a
/// test and a waiting closure in a test: each was seen by one of the two checkers only.
#[test]
fn the_core_agrees_on_values_that_blocks_and_operators_make() {
    let head = r#"use std.fs
use std.http
use std.net
use std.task

fn wrap[e](f: || -> () !e) -> (|| -> () !e) {
    f
}

fn hidden() {
    let _p = net.connect("127.0.0.1", 1)
}

fn all() -> List[|| -> ()] {
    [hidden]
}

fn count() -> Int {
    rand.int(1, 6)
}

fn pause() {
    task.sleep(1)
}

"#;
    let cases = [
        ("of_a_block", "E0488", "fn t() -> || -> () !fs {\n    let g = with net = net.fake([]) {\n        wrap(hidden)\n    }\n    g\n}\n\nfn main() {\n    t()()\n}\n"),
        ("of_a_sum", "E0488", "fn t() -> List[|| -> () !fs] {\n    let g = [hidden] + all()\n    g\n}\n\nfn main() {\n    print(t().len())\n}\n"),
        ("of_a_product", "E0488", "fn t() -> List[|| -> () !fs] {\n    all() * 2\n}\n\nfn main() {\n    print(t().len())\n}\n"),
        ("of_a_tuple", "E0488", "fn t(f: || -> () !fs) !fs {\n    f()\n}\n\nfn main() {\n    var f = || {}\n    var n = 0\n    (f, n) = (hidden, 1)\n    t(f)\n    print(n)\n}\n"),
        ("comptime_in_a_returned_closure", "E0443", "fn t() -> || -> Int !fs {\n    || comptime count()\n}\n\nfn main() {\n    print(t()())\n}\n"),
        ("comptime_in_a_test", "E0443", "fn main() {\n    print(count())\n}\n\ntest \"t\" {\n    let x = comptime count()\n    assert x > 0\n}\n"),
        (
            "a_wait_in_a_test",
            "E0485",
            "fn main() {\n    pause()\n}\n\ntest \"t\" {\n    var n = 0\n    match http.listen(\"127.0.0.1\", 0) {\n        ok(server) => {\n            let _ = server.serve(|req| {\n                n += 1\n                pause()\n                http.reply(200, req.path)\n            })\n        }\n        err(_) => {}\n    }\n    assert n == 0\n}\n",
        ),
    ];
    let (mut differ, mut skipped) = (Vec::new(), Vec::new());
    for (name, code, body) in cases {
        let file = format!("{name}.sq");
        let dir = common::program(&file, &format!("{head}{body}"));
        compare(&dir, name, &file, &mut differ, &mut skipped);
        let ast = verdict(&dir, "--brief", &file);
        assert!(ast.0 != 0 && ast.1.iter().any(|l| l.contains(code)), "{name}: {ast:?}");
    }
    judge(differ, skipped, &[], &[]);
}

/// A function value that reaches the real system is not answered by the `with` block it is called in, wherever it was made (O6): both checkers charge `main` for it, and
/// for the same program with a value that the replacement answers neither does.
#[test]
fn the_core_agrees_on_function_values_that_no_replacement_answers() {
    let head = "use std.fs\nuse std.net\n\ntrait R {\n    fn rd(self, p: Str) -> Str !fs\n}\n\nstruct A {\n    v: Int\n}\n\nimpl R for A {\n    fn rd(self, p: Str) -> Str !fs {\n        READ\n    }\n}\n\n\
        struct Box {\n    f: |Str| -> Str !fs\n}\n\nimpl Box {\n    fn go(self, p: Str) -> Str !fs {\n        (self.f)(p)\n    }\n}\n\n\
        fn apply(f: |Str| -> Str !fs, p: Str) -> Str !fs {\n    f(p)\n}\n\nfn each[e](h: |Str| -> Str !e, p: Str) -> Str !e {\n    h(p)\n}\n\n\
        fn keep(r: dyn R) -> |Str| -> Str !fs {\n    |p| r.rd(p)\n}\n\nfn mk() -> |Str| -> Str !fs {\n    |p| READ\n}\n\nfn named(p: Str) -> Str !fs {\n    READ\n}\n\nfn mk2() -> |Str| -> Str !fs {\n    named\n}\n\n";
    let bodies = [
        "let f = mk()\n        print(f(\"x\"))",
        "print(mk2()(\"x\"))",
        "print(apply(mk(), \"x\"))",
        "print(each(mk2(), \"x\"))",
        "print([\"x\"].map(mk())[0])",
        "let l = [mk()]\n        print(l[0](\"x\"))",
        "print(Box { f: mk() }.go(\"x\"))",
        "let b = Box { f: mk() }\n        print((b.f)(\"x\"))",
        "let a: dyn R = A { v: 1 }.to[dyn R]()\n        print(a.rd(\"x\"))",
        "let a: dyn R = A { v: 1 }.to[dyn R]()\n        print(apply(keep(a), \"x\"))",
    ];
    let (mut differ, mut skipped) = (Vec::new(), Vec::new());
    for (read, charged) in [("net.sys_file(p).1", true), ("fs.read_text(p).unwrap_or(p)", false)] {
        for (k, body) in bodies.iter().enumerate() {
            let src = format!("{}fn main() {{\n    with fs = fs.memory() {{\n        {body}\n    }}\n}}\n", head.replace("READ", read));
            let name = format!("{}{k}", if charged { "raw" } else { "faked" });
            let file = format!("{name}.sq");
            let dir = common::program(&file, &src);
            compare(&dir, &name, &file, &mut differ, &mut skipped);
            let audit = common::siq_in(&dir, &["check", "--core-cap", &file]);
            assert_eq!(main_of(&audit.stdout, "core_main").contains("\"fs\""), charged, "{src}\n{}", audit.stdout);
        }
    }
    judge(differ, skipped, &[], &[]);
}
