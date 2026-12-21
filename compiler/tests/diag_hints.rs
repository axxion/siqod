//! The hints of the compiler for the mistakes a model makes in first contact with Siqod (9.390 to 9.399). An outside model wrote 1,571 lines
//! of a chat service and kept a log of every diagnostic that cost it a round trip; each mistake of that log is a program of
//! `tests/outsider`, and this test asks what a model needs to get on: a fix where one is promised, that the fix leads to a program
//! that compiles, and the note that names the way out where no safe fix exists. The first lines of a fixture say what it must show:
//!
//! - `// expect: nofix`: no diagnostic carries a patch (where no patch is certain, none is offered);
//! - `// expect: fix`: the first diagnostic carries a patch, and applying the patch of the first diagnostic again and again (at most
//!   eight times) ends in a program with no errors;
//! - `// expect: note TEXT`: a note of the first diagnostic contains TEXT;
//! - `// expect: count N`: the program has N errors (one per unknown name, not one per consequence);
//! - `// expect: clean`: no diagnostic at all;
//! - `// expect: compiles`: no error (warnings are allowed): the program is right as written;
//! - `// expect: warns CODE`: a warning with that code (the compiler accepts the program and says what it would rather read).
//!
//! Also here: the mistakes that need a package of several modules (a fix goes to the file with the error, a test is shown with the
//! file that defines it), the error types of the library (every one has `text()`), and the table of effects of common calls in the
//! `errors` topic (every row is true of the signatures of the library).

mod common;

use common::json::Value;
use std::path::{Path, PathBuf};

fn outsider() -> PathBuf {
    common::root().join("compiler/tests/outsider")
}

fn diagnostics(dir: &Path, file: &str) -> Vec<Value> {
    let o = common::siq_in(dir, &["check", "--json", file]);
    let v = common::json::parse(o.stdout.trim()).unwrap_or_else(|| panic!("`siq check --json` printed no JSON:\n{}{}", o.stdout, o.stderr));
    let mut out = vec![];
    for f in v.as_array().unwrap() {
        out.extend(f.get("diagnostics").and_then(|d| d.as_array()).unwrap_or(&[]).iter().cloned());
    }
    out
}

fn errors(ds: &[Value]) -> usize {
    ds.iter().filter(|d| d.get("severity").and_then(|s| s.as_str()) == Some("error")).count()
}

/// The text with the patch of a diagnostic applied: its fixes, from the last offset to the first.
fn patched(src: &str, d: &Value) -> String {
    let mut edits: Vec<(usize, usize, String)> = d
        .get("fix")
        .and_then(|f| f.as_array())
        .unwrap_or(&[])
        .iter()
        .map(|f| (f.get("offset").and_then(|x| x.as_i64()).unwrap() as usize, f.get("len").and_then(|x| x.as_i64()).unwrap() as usize, f.get("with").and_then(|x| x.as_str()).unwrap().to_string()))
        .collect();
    edits.sort_by(|a, b| b.0.cmp(&a.0));
    let mut text = src.to_string();
    for (at, len, with) in edits {
        text.replace_range(at..at + len, &with);
    }
    text
}

fn notes(d: &Value) -> Vec<String> {
    d.get("notes").and_then(|n| n.as_array()).unwrap_or(&[]).iter().filter_map(|n| n.as_str().map(|s| s.to_string())).collect()
}

#[test]
fn each_mistake_of_the_outside_model_has_the_hint_it_needs() {
    let mut names: Vec<PathBuf> = std::fs::read_dir(outsider()).unwrap().map(|e| e.unwrap().path()).filter(|p| p.extension().is_some_and(|e| e == "sq")).collect();
    names.sort();
    assert!(names.len() >= 8, "the mini corpus is missing: {names:?}");
    let mut failures = vec![];
    for path in names {
        let name = path.file_name().unwrap().to_string_lossy().to_string();
        let src = std::fs::read_to_string(&path).unwrap().replace("\r\n", "\n");
        let expects: Vec<String> = src.lines().take_while(|l| l.starts_with("// expect:")).map(|l| l["// expect:".len()..].trim().to_string()).collect();
        assert!(!expects.is_empty(), "{name} says nothing about what it must show");
        let dir = common::program("t.sq", &src);
        let first = diagnostics(&dir, "t.sq");
        let mut why = vec![];
        for e in &expects {
            if e == "clean" {
                if !first.is_empty() {
                    why.push(format!("expected no diagnostic, found {}", first.iter().map(|d| d.get("code").and_then(|c| c.as_str()).unwrap_or("?").to_string()).collect::<Vec<_>>().join(" ")));
                }
            } else if e == "compiles" {
                if errors(&first) != 0 {
                    why.push(format!("expected a program that compiles, found {:?}", first.iter().map(|d| d.get("code").and_then(|c| c.as_str()).unwrap_or("?").to_string()).collect::<Vec<_>>()));
                }
            } else if let Some(c) = e.strip_prefix("warns ") {
                if !first.iter().any(|d| d.get("code").and_then(|x| x.as_str()) == Some(c.trim()) && d.get("severity").and_then(|x| x.as_str()) == Some("warning")) {
                    why.push(format!("no warning {c}: {:?}", first.iter().map(|d| d.get("code").and_then(|c| c.as_str()).unwrap_or("?").to_string()).collect::<Vec<_>>()));
                }
            } else if let Some(n) = e.strip_prefix("count ") {
                let want: usize = n.trim().parse().unwrap();
                if errors(&first) != want {
                    why.push(format!("expected {want} errors, found {}: {:?}", errors(&first), first.iter().map(|d| d.get("code").and_then(|c| c.as_str()).unwrap_or("?").to_string()).collect::<Vec<_>>()));
                }
            } else if let Some(t) = e.strip_prefix("note ") {
                match first.first() {
                    Some(d) if notes(d).iter().any(|n| n.contains(t)) => {}
                    Some(d) => why.push(format!("no note of the first diagnostic contains `{t}`: {:?}", notes(d))),
                    None => why.push("no diagnostic".to_string()),
                }
            } else if e == "nofix" {
                if first.iter().any(|d| d.get("fix").and_then(|f| f.as_array()).is_some_and(|f| !f.is_empty())) {
                    why.push(format!("a fix is offered where none is certain: {:?}", first.iter().map(|d| d.to_json()).collect::<Vec<_>>()));
                }
            } else if e == "fix" {
                let mut text = src.clone();
                let mut ds = first.clone();
                let mut rounds = 0;
                while !ds.is_empty() && rounds < 8 {
                    let d = &ds[0];
                    if d.get("fix").and_then(|f| f.as_array()).is_none_or(|f| f.is_empty()) {
                        why.push(format!("the first diagnostic of round {rounds} has no fix: {}", d.to_json()));
                        break;
                    }
                    if d.get("fix").and_then(|f| f.as_array()).unwrap().iter().any(|f| f.get("file").is_some()) {
                        why.push(format!("a fix of round {rounds} is in another file: {}", d.to_json()));
                        break;
                    }
                    text = patched(&text, d);
                    rounds += 1;
                    std::fs::write(dir.join("t.sq"), &text).unwrap();
                    ds = diagnostics(&dir, "t.sq");
                }
                if rounds == 0 {
                    why.push("no diagnostic to fix".to_string());
                } else if errors(&ds) > 0 {
                    why.push(format!("after {rounds} fixes the program still has errors:\n{text}\n{:?}", ds.iter().map(|d| d.to_json()).collect::<Vec<_>>()));
                }
            } else {
                why.push(format!("unknown expectation `{e}`"));
            }
        }
        let _ = std::fs::remove_dir_all(&dir);
        if !why.is_empty() {
            failures.push(format!("{name}: {}", why.join("; ")));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// A package of the modules `files` (name under `src/`, text), in a new directory.
fn package(files: &[(&str, &str)]) -> PathBuf {
    let dir = common::scratch("outsider-pkg");
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::write(dir.join("siq.toml"), "[package]\nname = \"relay\"\nversion = \"0.1.0\"\nedition = \"2027\"\n\n[caps]\nallow = [\"io\", \"fs\", \"time\", \"async\"]\n").unwrap();
    for (name, text) in files {
        std::fs::write(dir.join("src").join(name), text).unwrap();
    }
    dir
}

const PROTOCOL: &str = "@derive(Eq)\npub enum Cmd {\n    Ping\n    Msg(Str)\n}\n\npub fn parse(s: Str) -> Cmd {\n    if s == \"ping\" { Cmd.Ping } else { Cmd.Msg(s) }\n}\n\ntest \"parse\" {\n    assert(parse(\"ping\") == Cmd.Ping)\n}\n";

const AUTH: &str = "pub fn load() -> Int {\n    1\n}\n\ntest \"load\" {\n    assert(load() == 1)\n}\n";

#[test]
fn a_module_exports_the_type_that_use_did_not_bring() {
    // Two files import the module `protocol` and write its names bare (the second file is not the root of the package).
    let main = "use pkg.protocol
use pkg.auth
use pkg.server

fn process(cmd: Cmd) -> Int {
    match cmd {
        Cmd.Ping => 1
        Cmd.Msg(_) => 2
    }
}

fn main() {
    print(process(protocol.parse(\"ping\")))
    print(auth.load())
    print(server.run(\"x\"))
}
";
    let server = "use pkg.protocol

pub fn run(s: Str) -> Int {
    match parse(s) {
        Cmd.Ping => 1
        Cmd.Msg(_) => 2
    }
}
";
    let dir = package(&[("main.sq", main), ("protocol.sq", PROTOCOL), ("auth.sq", AUTH), ("server.sq", server)]);
    let ds = diagnostics(&dir, "src/main.sq");
    let shown: Vec<(String, String, String, bool)> = ds
        .iter()
        .map(|d| {
            let s = |v: Option<&Value>| v.and_then(|x| x.as_str()).unwrap_or("").to_string();
            (s(d.get("at").and_then(|a| a.get("file"))), s(d.get("code")), common::first_fix(d), d.get("safe") == Some(&Value::Bool(true)))
        })
        .collect();
    // One report per unknown name: the type of the parameter, the two arms, and the same in the other file, no E0409 for the arms. The types
    // and variants are certain; `parse` may be a typo of a local, so its patch is a guess.
    let want = [
        ("src/main.sq", "E0202", "protocol.Cmd", true),
        ("src/main.sq", "E0200", "protocol.Cmd", true),
        ("src/main.sq", "E0200", "protocol.Cmd", true),
        ("src/server.sq", "E0200", "protocol.parse", false),
        ("src/server.sq", "E0200", "protocol.Cmd", true),
        ("src/server.sq", "E0200", "protocol.Cmd", true),
    ];
    let want: Vec<(String, String, String, bool)> = want.iter().map(|w| (w.0.to_string(), w.1.to_string(), w.2.to_string(), w.3)).collect();
    assert_eq!(shown, want, "{shown:?}");
    // `siq fix --all` applies them, and the package compiles; its tests are shown with the file that defines them.
    let fixed = common::siq_in(&dir, &["fix", "--all"]);
    let checked = common::siq_in(&dir, &["check"]);
    assert_eq!(checked.status, 0, "{}{}{}{}", fixed.stdout, fixed.stderr, checked.stdout, checked.stderr);
    let tested = common::siq_in(&dir, &["test"]);
    assert_eq!(tested.status, 0, "{}{}", tested.stdout, tested.stderr);
    assert!(tested.stdout.contains("src/protocol.sq \"parse\""), "{}", tested.stdout);
    assert!(tested.stdout.contains("src/auth.sq \"load\""), "{}", tested.stdout);
    assert!(!tested.stdout.contains("src/main.sq \"parse\"") && !tested.stdout.contains("src/main.sq \"load\""), "{}", tested.stdout);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_missing_use_is_inserted_in_the_file_with_the_error() {
    let main = "use pkg.auth

fn main() {
    print(auth.load())
}
";
    // `ws` is a module that the text alone does not link: the name `ws.Msg` is unknown without `use std.ws`.
    let auth = "// no import here
pub fn load() -> Int {
    let m = ws.Msg.Text(\"x\")
    m.show().len()
}
";
    let dir = package(&[("main.sq", main), ("auth.sq", auth)]);
    let ds = diagnostics(&dir, "src/main.sq");
    let d = ds.iter().find(|d| d.get("code").and_then(|c| c.as_str()) == Some("E0200")).unwrap_or_else(|| panic!("{ds:?}"));
    assert_eq!(d.get("at").and_then(|a| a.get("file")).and_then(|f| f.as_str()), Some("src/auth.sq"), "{}", d.to_json());
    let fix = &d.get("fix").and_then(|f| f.as_array()).unwrap()[0];
    // A fix in the file of the error says nothing of its file; one in another file names it (the old fix named `src/main.sq`).
    assert!(fix.get("file").is_none(), "the fix is for another file than the error's: {}", d.to_json());
    assert_eq!(fix.get("with").and_then(|w| w.as_str()), Some("use std.ws
"));
    assert_eq!(fix.get("offset").and_then(|w| w.as_i64()), Some(0));
    assert_eq!(fix.get("line").and_then(|w| w.as_i64()), Some(1));
    let human = common::siq_in(&dir, &["check", "src/main.sq"]);
    let said = format!("{}{}", human.stdout, human.stderr);
    assert!(said.contains("= fix: insert `use std.ws\\n` at 1:1"), "{said}");
    assert!(!said.contains("src/main.sq:1:1"), "{said}");
    // The patch is applied to the file with the error, and the package builds.
    let main_before = std::fs::read_to_string(dir.join("src/main.sq")).unwrap();
    let fixed = common::siq_in(&dir, &["fix"]);
    assert_eq!(std::fs::read_to_string(dir.join("src/main.sq")).unwrap(), main_before, "{}{}", fixed.stdout, fixed.stderr);
    assert!(std::fs::read_to_string(dir.join("src/auth.sq")).unwrap().starts_with("use std.ws
"), "{}{}", fixed.stdout, fixed.stderr);
    let checked = common::siq_in(&dir, &["check"]);
    assert_eq!(checked.status, 0, "{}{}", checked.stdout, checked.stderr);
    let _ = std::fs::remove_dir_all(&dir);
}

/// Every `pub` error type of the library, as (module, type): an enum or a struct whose name ends in `Err` or `Error`.
fn library_error_types() -> Vec<(String, String)> {
    let mut out = vec![];
    let mut files: Vec<PathBuf> = std::fs::read_dir(common::root().join("compiler/std")).unwrap().map(|e| e.unwrap().path()).filter(|p| p.extension().is_some_and(|e| e == "sq")).collect();
    files.sort();
    for f in files {
        let module = f.file_stem().unwrap().to_string_lossy().to_string();
        for line in std::fs::read_to_string(&f).unwrap().lines() {
            let rest = line.strip_prefix("pub enum ").or_else(|| line.strip_prefix("pub struct "));
            if let Some(rest) = rest {
                let name: String = rest.chars().take_while(|c| c.is_alphanumeric() || *c == '_').collect();
                if (name.ends_with("Err") || name.ends_with("Error")) && rest[name.len()..].starts_with('{') {
                    out.push((module.clone(), name));
                }
            }
        }
    }
    out
}

#[test]
fn every_error_type_of_the_library_has_text() {
    let types = library_error_types();
    assert!(types.len() >= 25, "the library lost error types, or the scan is wrong: {types:?}");
    let mut src = String::new();
    let mut modules: Vec<&String> = types.iter().map(|t| &t.0).collect();
    modules.dedup();
    for m in modules {
        // The types of `core` (`AllocErr`, `Utf8Err`) are in every program and are named without a module.
        if m != "core" {
            src.push_str(&format!("use std.{m}\n"));
        }
    }
    src.push('\n');
    for (k, (m, t)) in types.iter().enumerate() {
        let named = if m == "core" { t.clone() } else { format!("{m}.{t}") };
        src.push_str(&format!("fn text_{k}(e: {named}) -> Str {{\n    e.text()\n}}\n\n"));
    }
    src.push_str("fn main() {}\n");
    let dir = common::program("t.sq", &src);
    let o = common::siq_in(&dir, &["check", "t.sq"]);
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(o.status, 0, "an error type of the library has no `text()`:\n{}{}\nthe types: {types:?}", o.stdout, o.stderr);
}

/// The rows of the table of the `errors` topic that says what common calls need: (calls, effect).
fn effect_rows() -> Vec<(Vec<String>, String)> {
    let text = std::fs::read_to_string(common::root().join("spec/topics/errors.md")).unwrap().replace("\r\n", "\n");
    let mut lines = text.lines().skip_while(|l| !l.starts_with("| Calls | Effect |"));
    assert!(lines.next().is_some(), "the table of effects of common calls is gone from the errors topic");
    let _ = lines.next(); // |---|---|
    let mut rows = vec![];
    for l in lines.take_while(|l| l.starts_with('|')) {
        let cells: Vec<&str> = l.trim_matches('|').split('|').collect();
        assert_eq!(cells.len(), 2, "{l}");
        let spans = |c: &str| -> Vec<String> { c.split('`').enumerate().filter(|(i, _)| i % 2 == 1).map(|(_, s)| s.to_string()).collect() };
        let calls = spans(cells[0]);
        let eff = spans(cells[1]);
        assert_eq!(eff.len(), 1, "{l}");
        rows.push((calls, eff[0].trim_start_matches('!').to_string()));
    }
    rows
}

#[test]
fn the_table_of_effects_is_what_the_signatures_say() {
    let rows = effect_rows();
    assert!(rows.len() >= 8, "{rows:?}");
    let mut wrong = vec![];
    let mut checked = 0;
    for (calls, eff) in rows {
        for call in calls {
            let call = call.split('(').next().unwrap().to_string();
            let (module, name) = match call.split_once('.') {
                Some((m, n)) => (m.to_string(), n.to_string()),
                None => ("prelude".to_string(), call.clone()),
            };
            let file = common::root().join("compiler/std").join(format!("{module}.sq"));
            let text = std::fs::read_to_string(&file).unwrap_or_else(|_| panic!("the table names `{call}`, and there is no module {module}"));
            let heads: Vec<&str> = text.lines().filter(|l| l.starts_with(&format!("pub fn {name}(")) || l.starts_with(&format!("pub fn {name}["))).collect();
            if heads.is_empty() {
                wrong.push(format!("`{call}` is not a function of {module}"));
            }
            for h in heads {
                // The effect as the signature writes it: `!fs`, not the start of another name (`!env` is not `!env:args`).
                let key = format!("!{eff}");
                let found = h.match_indices(&key).any(|(i, _)| !h[i + key.len()..].starts_with(|c: char| c.is_alphanumeric() || c == '_' || c == ':'));
                if !found {
                    wrong.push(format!("`{call}` is listed as `!{eff}`, the signature says: {h}"));
                }
            }
            checked += 1;
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    assert!(checked >= 20, "{checked}");
}

#[test]
fn a_regex_count_is_written_with_an_escaped_brace() {
    // `{4}` unescaped is the number 4 in the text (so the pattern is `\d4-x`); `\{4}` is the count.
    let escaped = "fn main() {\n    match regex.compile(\"\\\\d\\{4}-x\") {\n        ok(r) => print(\"{r.matches(\"2024-x\")} {r.matches(\"24-x\")}\")\n        err(e) => print(e)\n    }\n}\n";
    assert_eq!(common::interp(escaped).unwrap(), "true false\n");
    assert!(common::codes(escaped).is_empty(), "{:?}", common::codes(escaped));
    let plain = escaped.replace("\\{4}", "{4}");
    // In the text given to `regex.compile` it is an error (external evaluation run 1: the model ignored the warning and matched `\d4`); elsewhere the warning stays.
    assert_eq!(common::codes(&plain), ["E0006"]);
    let elsewhere = "fn main() {
    let label = \"x{4}\"
    print(label)
}
";
    assert_eq!(common::codes(elsewhere), ["W0007"]);
    // `\d` with one backslash passes through (with the warning) and means the same.
    let single = escaped.replace("\\\\d", "\\d");
    assert_eq!(common::interp(&single).unwrap(), "true false\n");
    assert_eq!(common::codes(&single), ["W0010"]);
}

/// A narrow integer wanted as an `Int` (`a + b` of two `U8` as the result of a function returning `Int`): the patch converts each operand,
/// because a sum converted at its end has trapped on overflow already (an outside run: `200 + 100` as a `U8`); the note says it. `Bytes`
/// where a `Buf[U8]` is wanted is `.to_buf()`, the other way `.to_bytes()`.
#[test]
fn a_narrow_sum_is_widened_operand_by_operand_and_bytes_name_to_buf() {
    let src = "fn add(a: U8, b: U8) -> Int {\n    a + b\n}\nfn main() {\n    print(add(200, 100))\n}\n";
    let ds = common::check_json(src);
    let d = ds.iter().find(|d| !d.get("fix").and_then(|f| f.as_array()).unwrap_or(&[]).is_empty()).expect("a diagnostic with a patch");
    let fixed = patched(src, d);
    assert!(fixed.contains("a.to[Int]() + b.to[Int]()"), "{fixed}");
    assert_eq!(common::interp(&fixed).unwrap(), "300\n");
    assert!(notes(d).iter().any(|n| n.contains("widen the operands first")), "{:?}", notes(d));
    // Converting the sum at its end is what the old patch did: it still traps.
    let late = src.replace("a + b", "(a + b).to[Int]()");
    assert!(common::interp(&late).unwrap_err().contains("does not fit in U8"));
    for (src, want, with) in [
        ("fn f(b: Bytes) -> Buf[U8] {\n    b\n}\n", "to_buf", ".to_buf()"),
        ("fn f(b: Buf[U8]) -> Bytes {\n    b\n}\n", "to_bytes", ".to_bytes()"),
    ] {
        let ds = common::check_json(src);
        let d = &ds[0];
        assert!(notes(d).iter().any(|n| n.contains(want)), "{:?}", notes(d));
        assert!(patched(src, d).contains(&format!("b{with}")), "{}", patched(src, d));
    }
}

/// The regression corpus of the first mistakes (`outsider/first_*.sq`, 9.657 to 9.660): where a fixture promises a patch (`// expect: fix`),
/// `siq fix` (with `--all`, for the patches that are guesses) turns the program into one that checks, in at most three passes.
#[test]
fn siq_fix_repairs_the_first_mistakes_of_the_outside_runs() {
    let mut names: Vec<PathBuf> = std::fs::read_dir(outsider())
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "sq") && p.file_name().unwrap().to_string_lossy().starts_with("first_"))
        .collect();
    names.sort();
    assert!(names.len() >= 10, "the corpus of the first mistakes is missing: {names:?}");
    let mut failures = vec![];
    let mut repaired = 0;
    for path in names {
        let name = path.file_name().unwrap().to_string_lossy().to_string();
        let src = std::fs::read_to_string(&path).unwrap().replace("\r\n", "\n");
        if !src.lines().take_while(|l| l.starts_with("// expect:")).any(|l| l.trim() == "// expect: fix") {
            continue;
        }
        let dir = common::program("t.sq", &src);
        for _ in 0..3 {
            let _ = common::siq_in(&dir, &["fix", "--all", "t.sq"]);
        }
        let o = common::siq_in(&dir, &["check", "t.sq"]);
        if o.status != 0 {
            failures.push(format!("{name}: after `siq fix --all` the program does not check:\n{}\n{}{}", std::fs::read_to_string(dir.join("t.sq")).unwrap(), o.stdout, o.stderr));
        } else {
            repaired += 1;
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    assert!(repaired >= 8, "only {repaired} fixtures were repaired");
}

/// 9.861: E0200 for an unimported module of the own package hints `use pkg.lib` both for `siq check` on the package and on a single file.
#[test]
fn own_package_module_e0200_hints_use_pkg() {
    let main = "fn main() {\n    print(lib.helper())\n}\n";
    let lib = "pub fn helper() -> Int {\n    42\n}\n";
    let dir = package(&[("main.sq", main), ("lib.sq", lib)]);
    for args in [vec!["check", "--json"], vec!["check", "--json", "src/main.sq"]] {
        let o = common::siq_in(&dir, &args);
        assert_eq!(o.status, 1, "{args:?}:\n{}{}", o.stdout, o.stderr);
        let v = common::json::parse(o.stdout.trim()).expect("valid json");
        let mut ds = vec![];
        for f in v.as_array().unwrap() {
            ds.extend(f.get("diagnostics").and_then(|d| d.as_array()).unwrap_or(&[]).iter().cloned());
        }
        let d = ds.iter().find(|d| d.get("code").and_then(|c| c.as_str()) == Some("E0200")).expect("E0200");
        assert!(notes(d).iter().any(|n| n.contains("use pkg.lib")), "{args:?}: {:?}", notes(d));
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// 9.861: `todo()` compiles as a polymorphic placeholder, traps when executed, and is rejected in `!nopanic`.
#[test]
fn todo_placeholder_compiles_traps_and_is_not_nopanic() {
    let ok_branch = "fn f(x: Int) -> Int {\n    if x > 0 { x } else { todo() }\n}\nfn main() {\n    print(f(7))\n}\n";
    assert_eq!(common::interp(ok_branch).unwrap(), "7\n");
    let hit = "fn f() -> Int {\n    todo()\n}\nfn main() {\n    print(f())\n}\n";
    let err = common::interp(hit).unwrap_err();
    assert!(err.contains("not yet implemented"), "{err}");
    let nopanic = "pub fn f() -> Int !nopanic {\n    todo()\n}\n";
    assert_eq!(common::codes(nopanic), ["E0512"]);
}

/// 9.861: `siq explain` stays in sync with the new hints on E0200, E0400, E0433, E0489.
#[test]
fn explain_texts_cover_new_hints() {
    for (code, needle) in [
        ("E0200", "use pkg.lib"),
        ("E0400", "time.Duration.from_millis"),
        ("E0400", "parse_int()"),
        ("E0433", "parse_int()"),
        ("E0489", "names the expression"),
    ] {
        let o = common::siq_in(&common::root(), &["explain", code]);
        assert_eq!(o.status, 0, "{code}: {}", o.stderr);
        assert!(o.stdout.contains(needle), "{code}: {}", o.stdout);
    }
}
