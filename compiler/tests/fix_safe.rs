//! 9.642 (F-015): `siq fix` applies only patches that keep what the program means. The patch of W0007 (`"x{2}"` interpolates the number 2 and prints `x2`; the patch
//! made it the three characters `x{2}`) did not, and a repair loop (`siq check`, then `siq fix`) changed the output of a program that compiled and ran. Now the patch
//! is a guess (`siq fix --all`). The three tests: a program for every warning that has a safe patch, run before and after the fix with the same output; every program
//! of the diagnostic corpus (`tests/diag`) that has a safe patch, fixed, gets no error it did not have and, if it ran, prints what it printed; and the table is
//! complete (a warning of the compiler with a safe patch that is not in the table fails the test).

mod common;

use std::path::Path;

/// (code, a program that compiles and runs, and gets the warning). Each prints something that the patch would change if it did not keep the meaning.
const WARNINGS: &[(&str, &str)] = &[
    ("W0005", "fn f(x: Int) -> Int\nrequires 1 < 2\n{\n  x + 1\n}\nfn main() {\n  print(\"{f(1)}\")\n}\n"),
    ("W0006", "fn f() -> Int !stdio {\n  1\n}\nfn main() {\n  print(\"{f()}\")\n}\n"),
    ("W0008", "fn main() {\n  let c = '\\'\n  print(\"{c}\")\n}\n"),
    ("W0010", "fn main() {\n  print(\"a\\d+b\")\n}\n"),
    ("W0011", "fn main() {\n  let xs = [\"a\", \"b\"]\n  print(\"{xs.join(\\\", \\\")}\")\n}\n"),
    ("W0012", "fn main() {\n  let c = \"x\"\n  print(\"{c == \"{\"}\")\n}\n"),
    ("W0013", "fn main() {\n  print(\"{}\")\n}\n"),
    ("W0030", "fn main() {\n  let a = 1;\n  let b = a == 2 || a == 1 && !(a == 3)\n  if a == 2 {\n    print(\"two\")\n  } elif b == !false {\n    print(\"{b}\")\n  }\n}\n"),
];

/// 9.646: the patch of W0005 removes the clause (the keyword, the expression and the line), whatever the layout, and keeps the other clauses and the body.
#[test]
fn the_fix_of_an_always_true_contract_removes_the_clause() {
    let dir = common::scratch("fix-w0005");
    let cases: &[(&str, &str)] = &[
        // on a line of its own
        ("fn f(x: Int) -> Int\nrequires 1 < 2\nrequires x > 0\n{\n  x + 1\n}\nfn main() {\n  print(\"{f(1)}\")\n}\n", "fn f(x: Int) -> Int\nrequires x > 0\n{\n  x + 1\n}\nfn main() {\n  print(\"{f(1)}\")\n}\n"),
        // indented, with an `ensures` after it
        ("fn f(x: Int) -> Int\n    requires 2 > 1\n    ensures |r| r > x\n{\n  x + 1\n}\nfn main() {\n  print(\"{f(1)}\")\n}\n", "fn f(x: Int) -> Int\n    ensures |r| r > x\n{\n  x + 1\n}\nfn main() {\n  print(\"{f(1)}\")\n}\n"),
        // on the line of the signature
        ("fn f(x: Int) -> Int requires 1 < 2 {\n  x + 1\n}\nfn main() {\n  print(\"{f(1)}\")\n}\n", "fn f(x: Int) -> Int {\n  x + 1\n}\nfn main() {\n  print(\"{f(1)}\")\n}\n"),
    ];
    for (src, want) in cases {
        std::fs::write(dir.join("p.sq"), src).unwrap();
        let check = common::siq_in(&dir, &["check", "--json", "p.sq"]);
        assert!(codes_of(&check.stdout).contains(&"W0005".to_string()) && check.stdout.contains("\"safe\":true"), "{}{}", check.stdout, check.stderr);
        let before = run(&dir, "p.sq");
        assert_eq!(before.0, 0, "{}", before.1);
        let fixed = common::siq_in(&dir, &["fix", "p.sq"]);
        assert_eq!(fixed.status, 0, "{}{}", fixed.stdout, fixed.stderr);
        let after = std::fs::read_to_string(dir.join("p.sq")).unwrap().replace("\r\n", "\n");
        // (`siq fix` writes the file in its compact form: compare without the white space)
        let squeeze = |t: &str| t.split_whitespace().collect::<Vec<_>>().join("");
        assert_eq!(squeeze(&after), squeeze(want), "{after}");
        assert_eq!(run(&dir, "p.sq"), before);
        let again = common::siq_in(&dir, &["check", "--json", "p.sq"]);
        assert!(!codes_of(&again.stdout).contains(&"W0005".to_string()), "{}", again.stdout);
    }
}

/// Warnings whose patch is a guess (`--all` only), with a program, and the reason: what the patch would change.
const GUESSES: &[(&str, &str, &str)] = &[
    ("W0003", "enum Dir {\n  North\n  East\n  West\n}\nfn name(d: Dir) -> Str {\n  match d {\n    Dir.North => \"n\"\n    _ => \"other\"\n  }\n}\nfn main() {\n  print(\"{name(Dir.North)} {name(Dir.East)} {name(Dir.West)}\")\n}\n", "a variant added since would take the old arm without anybody looking, and the warning is gone"),
    ("W0007", "fn main() {\n  print(\"x{2}\")\n}\n", "`\"x{2}\"` interpolates the number: `x2`; the patch makes it `x{2}`"),
    ("W0002", "fn pick(n: Int) -> Str {\n  match n {\n    1 => \"one\"\n    _ => \"many\"\n    2 => \"two\"\n  }\n}\nfn main() {\n  print(\"{pick(1)} {pick(2)}\")\n}\n", "the arm may be meant to run: moving it above the one that covers it is the other repair"),
    ("W0009", "fn main() {\n  let by_len = 1\n  let byLen = 2\n  print(\"{by_len} {byLen}\")\n}\n", "the new name may be taken by another variable"),
];

/// What a program does that a patch must not change: the status and standard output (the warnings go to standard error and are what the patch removes).
fn run(dir: &Path, file: &str) -> (i32, String) {
    let o = common::siq_in(dir, &["run", file]);
    (o.status, o.stdout)
}

fn codes_of(json: &str) -> Vec<String> {
    let mut out = vec![];
    let mut rest = json;
    while let Some(i) = rest.find("\"code\":\"") {
        rest = &rest[i + 8..];
        out.push(rest[..rest.find('"').unwrap()].to_string());
    }
    out
}

#[test]
fn a_safe_fix_of_a_warning_keeps_the_output() {
    let dir = common::scratch("fix-safe");
    for (code, src) in WARNINGS {
        std::fs::write(dir.join("p.sq"), src).unwrap();
        let check = common::siq_in(&dir, &["check", "--json", "p.sq"]);
        assert!(codes_of(&check.stdout).contains(&code.to_string()), "{code}: the program does not give the warning:\n{}{}", check.stdout, check.stderr);
        assert!(check.stdout.contains("\"safe\":true"), "{code}: the patch is not safe (a safe one is in this table)\n{}", check.stdout);
        let human = common::siq_in(&dir, &["check", "p.sq"]);
        assert!(human.stderr.contains("= fix:"), "{code}: safe fix should render as `= fix:`:\n{}", human.stderr);
        assert!(!human.stderr.contains("= fix (guess):"), "{code}: safe fix should not render as guess:\n{}", human.stderr);
        let before = run(&dir, "p.sq");
        assert_eq!(before.0, 0, "{code}: {}", before.1);
        let fixed = common::siq_in(&dir, &["fix", "p.sq"]);
        assert_eq!(fixed.status, 0, "{code}: {}{}", fixed.stdout, fixed.stderr);
        let after_text = std::fs::read_to_string(dir.join("p.sq")).unwrap();
        assert_ne!(&after_text, src, "{code}: the fix changed nothing");
        let after = run(&dir, "p.sq");
        assert_eq!(before, after, "{code}: the output changed by the fix\n{after_text}");
        let again = common::siq_in(&dir, &["check", "--json", "p.sq"]);
        assert!(!codes_of(&again.stdout).contains(&code.to_string()), "{code}: still there after the fix\n{after_text}");
    }
}

#[test]
fn a_fix_that_may_change_the_meaning_is_a_guess() {
    let dir = common::scratch("fix-guess");
    for (code, src, why) in GUESSES {
        std::fs::write(dir.join("p.sq"), src).unwrap();
        let check = common::siq_in(&dir, &["check", "--json", "p.sq"]);
        assert!(codes_of(&check.stdout).contains(&code.to_string()), "{code}: {}{}", check.stdout, check.stderr);
        assert!(!check.stdout.contains("\"safe\":true"), "{code}: the patch is safe, and it {why}");
        let human = common::siq_in(&dir, &["check", "p.sq"]);
        assert!(human.stderr.contains("= fix (guess):"), "{code}: guess fix should render as `= fix (guess):`:\n{}", human.stderr);
        assert!(!human.stderr.contains("= fix:"), "{code}: guess fix should not render as `= fix:`:\n{}", human.stderr);
        let before = run(&dir, "p.sq");
        assert_eq!(before.0, 0, "{code}: {}", before.1);
        // `siq fix` leaves a program that compiles and has only this warning as it is, byte by byte.
        let fixed = common::siq_in(&dir, &["fix", "p.sq"]);
        assert_eq!(fixed.status, 0, "{code}: {}{}", fixed.stdout, fixed.stderr);
        assert_eq!(&std::fs::read_to_string(dir.join("p.sq")).unwrap(), src, "{code}: `siq fix` changed the program ({why})");
        assert_eq!(run(&dir, "p.sq"), before, "{code}");
        // `--all` applies it, and that is what the name says.
        let all = common::siq_in(&dir, &["fix", "--all", "p.sq"]);
        assert_eq!(all.status, 0, "{code}: {}{}", all.stdout, all.stderr);
        assert_ne!(&std::fs::read_to_string(dir.join("p.sq")).unwrap(), src, "{code}: `--all` changed nothing");
    }
}

/// Every program of the diagnostic corpus that has a safe patch: after `siq fix` no new error code appears, and a program that ran prints what it printed.
#[test]
fn every_safe_fix_of_the_diagnostic_corpus_keeps_the_program() {
    let dir = common::scratch("fix-corpus");
    let src_dir = common::root().join("compiler/tests/diag");
    let mut names: Vec<_> = std::fs::read_dir(&src_dir).unwrap().map(|e| e.unwrap().path()).filter(|p| p.extension().map(|x| x == "sq").unwrap_or(false)).collect();
    names.sort();
    let mut bad = vec![];
    let mut tried = 0;
    for p in names {
        let name = p.file_name().unwrap().to_string_lossy().to_string();
        std::fs::copy(&p, dir.join("p.sq")).unwrap();
        let check = common::siq_in(&dir, &["check", "--json", "p.sq"]);
        if !check.stdout.contains("\"safe\":true") {
            continue;
        }
        tried += 1;
        let ran = check.status == 0;
        let before = if ran { Some(run(&dir, "p.sq")) } else { None };
        let was = codes_of(&check.stdout);
        let _ = common::siq_in(&dir, &["fix", "p.sq"]);
        let after_check = common::siq_in(&dir, &["check", "--json", "p.sq"]);
        for c in codes_of(&after_check.stdout) {
            if c.starts_with('E') && !was.contains(&c) {
                bad.push(format!("{name}: the fix brought {c}"));
            }
        }
        if let Some(b) = before {
            let a = run(&dir, "p.sq");
            if a != b {
                bad.push(format!("{name}: the output changed by the fix:\n{b:?}\n{a:?}"));
            }
        }
    }
    assert!(tried > 20, "the corpus has {tried} programs with a safe patch");
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// A warning of the compiler that is given a patch (`d.fix(..)`, which `siq fix` applies; `guess_fix` is for `--all`) is in `WARNINGS`: a new one must come with a program.
#[test]
fn every_warning_with_a_safe_patch_has_a_program() {
    let mut found: Vec<String> = vec![];
    for e in std::fs::read_dir(common::root().join("selfhost/src")).unwrap() {
        let p = e.unwrap().path();
        if p.extension().map(|x| x != "sq").unwrap_or(true) {
            continue;
        }
        let text = String::from_utf8_lossy(&std::fs::read(&p).unwrap()).to_string();
        let lines: Vec<&str> = text.lines().collect();
        for (i, l) in lines.iter().enumerate() {
            if let Some(at) = l.find("diag.warning(\"W") {
                let code = &l[at + 14..at + 19];
                // The lines of the warning's own block: up to the next diagnostic that is made.
                let mut end = i + 1;
                while end < lines.len() && end < i + 14 && !lines[end].contains("diag.warning(\"") && !lines[end].contains("diag.error(\"") {
                    end += 1;
                }
                let window = lines[i..end].join("\n");
                if window.contains(".fix(") && !window.contains("guess_fix(") {
                    found.push(code.to_string());
                }
            }
        }
    }
    found.sort();
    found.dedup();
    let known: Vec<&str> = WARNINGS.iter().map(|w| w.0).collect();
    for c in &found {
        assert!(known.contains(&c.as_str()), "{c} has a patch that `siq fix` applies, and no program in WARNINGS (a patch that may change the meaning is `guess_fix`)");
    }
    for k in &known {
        assert!(found.iter().any(|c| c == k), "{k} is in WARNINGS and the compiler has no patch for it");
    }
}

/// 9.644 (F-005 and F-007 of the second review): a rename is a patch that must not meet another name. `_x` for an unused `x` where `_x` is already a name, and `my_point` to `MyPoint`
/// where `MyPoint` is a parameter (the rename is by spelling, not by scope), are guesses: `siq fix` leaves the program as it is.
#[test]
fn a_rename_that_meets_another_name_is_a_guess() {
    let dir = common::scratch("fix-rename");
    let cases = [
        ("W0001", "fn main() {\n  let _x = 10\n  let x = 5\n  let f = || _x\n  print(\"{f()}\")\n}\n"),
        ("E0210", "struct my_point {\n  x: Int\n}\nfn f(MyPoint: Int) -> Int {\n  var my_point = 1\n  MyPoint + my_point\n}\nfn main() {\n  print(\"{f(10)}\")\n}\n"),
    ];
    for (code, src) in cases {
        std::fs::write(dir.join("p.sq"), src).unwrap();
        let before = common::siq_in(&dir, &["run", "p.sq"]);
        let _ = common::siq_in(&dir, &["fix", "p.sq"]);
        assert_eq!(std::fs::read_to_string(dir.join("p.sq")).unwrap(), src, "{code}: `siq fix` changed the program");
        let after = common::siq_in(&dir, &["run", "p.sq"]);
        assert_eq!((before.status, before.stdout), (after.status, after.stdout), "{code}");
    }
}

/// The `(line, column)` of every edit of the patch of each diagnostic of `check --json`, with `safe`, for the diagnostics of the code `code`.
fn patches_of(json: &str, code: &str) -> Vec<(bool, Vec<(i64, i64)>, String)> {
    let v: Vec<&str> = json.split("{\"code\":\"").skip(1).filter(|d| d.starts_with(code)).collect();
    v.iter()
        .map(|d| {
            let safe = d.contains("\"safe\":true");
            let fix = &d[d.find("\"fix\":[").unwrap_or(0)..];
            let fix = &fix[..fix.find("],\"safe\"").unwrap_or(fix.len())];
            let mut at = vec![];
            for part in fix.split("{\"line\":").skip(1) {
                let line: i64 = part[..part.find(',').unwrap()].parse().unwrap();
                let col = &part[part.find("\"col\":").unwrap() + 6..];
                at.push((line, col[..col.find(',').unwrap()].parse().unwrap()));
            }
            let notes = &d[d.find("\"notes\":[").unwrap_or(0)..];
            (safe, at, notes[..notes.find("],\"explain\"").unwrap_or(notes.len())].to_string())
        })
        .collect()
}

/// 9.706 (F-008 of the fourth review): the rename of a naming rule follows the resolution, not the spelling. A type `myType` and a local `myType` are two declarations: the patch of the
/// type renames the type and every use that the resolver bound to it, and leaves the local (the old patch renamed both and left `let MyType = 1` where a type stands: E0409, E0411
/// in a phase that the check of the patch did not look at). `siq check --json` gives the whole patch and says `safe`, and `siq fix` does what it says.
#[test]
fn a_rename_follows_the_resolution_and_not_the_spelling() {
    let dir = common::scratch("fix-resolve");
    let src = "struct myType{\nx:Int\n}\nfn f()->Int{\nlet myType=1\nmyType+2\n}\nfn main(){\nprint(\"{f()}\")\n}\n";
    std::fs::write(dir.join("p.sq"), src).unwrap();
    // (a name that breaks the naming rule is an error: the program runs only after the fix, and must print what it means)
    let check = common::siq_in(&dir, &["check", "--json", "p.sq"]);
    let e = patches_of(&check.stdout, "E0210");
    assert_eq!(e.len(), 1, "{}", check.stdout);
    assert!(e[0].0 && e[0].1 == vec![(1, 8)], "the patch of the type is safe and renames the type only: {:?}", e);
    let w = patches_of(&check.stdout, "W0009");
    assert!(!w[0].0 && w[0].1 == vec![(5, 5), (6, 1)], "the patch of the local is a guess and renames the local and its use only: {:?}", w);
    let fixed = common::siq_in(&dir, &["fix", "p.sq"]);
    assert_eq!(fixed.status, 0, "{}{}", fixed.stdout, fixed.stderr);
    let text = std::fs::read_to_string(dir.join("p.sq")).unwrap();
    assert_eq!(text, src.replace("struct myType", "struct MyType"), "{text}");
    let after = common::siq_in(&dir, &["run", "p.sq"]);
    assert_eq!((after.status, after.stdout.as_str()), (0, "3\n"), "{}", after.stderr);
    // every kind of declaration, with its uses in types, patterns and values: the program prints the same after the fix
    let src = "@derive(Default)\nstruct myType{\npub myField:Int\nother:Int\n}\nimpl myType{\nfn get(self)->Int{\nself.myField+self.other\n}\n}\nenum myEnum{\nAa\nBb(myType)\n}\nfn take(a:myType,b:List[myType])->myType{\na\n}\nfn make()->myType{\nmyType.default()\n}\nfn en()->Int{\nlet e=myEnum.Bb(make())\nmatch e{\nmyEnum.Aa=>0\nmyEnum.Bb(t)=>t.get()\n}\n}\nconst maxVal=5\nfn useit()->Int{\nmaxVal+1\n}\nfn main(){\nlet myLocal:myType=make()\nprint(\"{take(myLocal,[]).get()} {en()} {useit()} {myLocal.myField}\")\n}\n";
    std::fs::write(dir.join("q.sq"), src).unwrap();
    let fixed = common::siq_in(&dir, &["fix", "--all", "q.sq"]);
    assert_eq!(fixed.status, 0, "{}{}", fixed.stdout, fixed.stderr);
    let after = common::siq_in(&dir, &["run", "q.sq"]);
    assert_eq!((after.status, after.stdout.as_str()), (0, "0 0 6 0\n"), "{}", after.stderr);
    let text = std::fs::read_to_string(dir.join("q.sq")).unwrap();
    for gone in ["myType", "myEnum", "maxVal", "myField", "myLocal"] {
        assert!(!text.contains(gone), "`{gone}` is still there:\n{text}");
    }
}

/// 9.706 (F-009): `pub`, `pub(pkg)` and `@export` names are named from outside the file (another module, a package that uses it, a C symbol): their rename is a guess with the reason in its
/// notes, in `check --json` and in `siq fix`, and a package whose module uses the name is not broken by `siq fix`.
#[test]
fn the_rename_of_a_name_that_is_named_from_outside_is_a_guess() {
    let dir = common::scratch("fix-outside");
    let src = "@export(c)\nfn exportedFn(x:Int)->Int{\nx+1\n}\npub fn pubFn(x:Int)->Int{\nx\n}\npub(pkg) fn pkgFn(x:Int)->Int{\nx\n}\nstruct P{\npub pubField:Int\n}\nfn main(){\nlet p=P{pubField:1}\nprint(\"{exportedFn(1)} {pubFn(1)} {pkgFn(2)} {p.pubField}\")\n}\n";
    std::fs::write(dir.join("p.sq"), src).unwrap();
    let check = common::siq_in(&dir, &["check", "--json", "p.sq"]);
    let e = patches_of(&check.stdout, "E0210");
    assert_eq!(e.len(), 4, "{}", check.stdout);
    for (safe, at, notes) in &e {
        assert!(!safe, "{at:?} {notes}");
    }
    assert!(e[0].2.contains("@export") && e[1].2.contains("`pub`") && e[2].2.contains("`pub(pkg)`") && e[3].2.contains("`pub`"), "{e:?}");
    let fixed = common::siq_in(&dir, &["fix", "p.sq"]);
    assert_eq!(std::fs::read_to_string(dir.join("p.sq")).unwrap(), src, "{}{}", fixed.stdout, fixed.stderr);
    // a package: the module that is used by another one is not renamed by `siq fix`, and the package still checks
    let pkg = dir.join("pkg");
    std::fs::create_dir_all(pkg.join("src")).unwrap();
    std::fs::write(pkg.join("siq.toml"), "[package]\nname = \"p\"\nversion = \"0.1.0\"\nedition = \"2027\"\n").unwrap();
    std::fs::write(pkg.join("src/other.sq"), "pub(pkg) fn fooBar(x:Int)->Int{\nx+1\n}\n").unwrap();
    std::fs::write(pkg.join("src/main.sq"), "use pkg.other\nfn main(){\nprint(\"{other.fooBar(1)}\")\n}\n").unwrap();
    let fixed = common::siq_in(&pkg, &["fix"]);
    assert_eq!(std::fs::read_to_string(pkg.join("src/other.sq")).unwrap(), "pub(pkg) fn fooBar(x:Int)->Int{\nx+1\n}\n", "{}{}", fixed.stdout, fixed.stderr);
    let check = common::siq_in(&pkg, &["check"]);
    assert!(!check.stderr.contains("E0209"), "{}", check.stderr);
    // a name nobody names from outside is still renamed, safely
    std::fs::write(pkg.join("src/other.sq"), "fn fooBar(x:Int)->Int{\nx+1\n}\npub fn go(x:Int)->Int{\nfooBar(x)\n}\n").unwrap();
    std::fs::write(pkg.join("src/main.sq"), "use pkg.other\nfn main(){\nprint(\"{other.go(1)}\")\n}\n").unwrap();
    let fixed = common::siq_in(&pkg, &["fix"]);
    assert_eq!(fixed.status, 0, "{}{}", fixed.stdout, fixed.stderr);
    assert!(std::fs::read_to_string(pkg.join("src/other.sq")).unwrap().contains("fn foo_bar(x:Int)->Int{") );
    let after = common::siq_in(&pkg, &["run"]);
    assert_eq!((after.status, after.stdout.as_str()), (0, "2\n"), "{}", after.stderr);
}

fn syntax_codes(json: &str) -> usize {
    codes_of(json).iter().filter(|c| c.starts_with("E00") || c.starts_with("E01")).count()
}

/// The patch of a diagnostic of a `--json` check (offset, length, text of each edit), applied to `src` from the last edit to the first.
fn apply(src: &str, fixes: &[(usize, usize, String)]) -> String {
    let mut edits = fixes.to_vec();
    edits.sort_by(|a, b| b.0.cmp(&a.0));
    let mut text = src.to_string();
    for (at, len, with) in edits {
        text.replace_range(at..at + len, &with);
    }
    text
}

/// T10-17: a patch marked `safe` is applied alone (no other patch, no second round) and the result is read again: it has no more lexer and parser errors (`E00xx`, `E01xx`) than the program had before (a patch for such an error may
/// leave others of the same kind, as the repair of one `<` of a series does). The class that was missed: the first patch of `if let .. else if let ..` still held an `if let`, the patch of `(a +\n b).to_string()` put a line break in a string literal (E0002).
#[test]
fn a_safe_patch_alone_leaves_no_syntax_error() {
    let dir = common::scratch("fix-alone");
    let mut names: Vec<_> = std::fs::read_dir(common::root().join("compiler/tests/diag")).unwrap().map(|e| e.unwrap().path()).filter(|p| p.extension().is_some_and(|e| e == "sq")).collect();
    names.sort();
    let mut patches = 0;
    for p in names {
        let src = std::fs::read_to_string(&p).unwrap();
        std::fs::write(dir.join("p.sq"), &src).unwrap();
        let o = common::siq_in(&dir, &["check", "--json", "p.sq"]);
        let Some(v) = common::json::parse(o.stdout.trim()) else { continue };
        let before = syntax_codes(&o.stdout);
        for d in v.as_array().unwrap().iter().flat_map(|f| f.get("diagnostics").and_then(|d| d.as_array()).unwrap_or(&[]).iter()) {
            if d.get("safe") != Some(&common::json::Value::Bool(true)) {
                continue;
            }
            let fixes: Vec<(usize, usize, String)> = d
                .get("fix")
                .and_then(|f| f.as_array())
                .unwrap_or(&[])
                .iter()
                .map(|f| (f.get("offset").and_then(|x| x.as_i64()).unwrap() as usize, f.get("len").and_then(|x| x.as_i64()).unwrap() as usize, f.get("with").and_then(|x| x.as_str()).unwrap().to_string()))
                .collect();
            if fixes.is_empty() {
                continue;
            }
            let code = d.get("code").and_then(|c| c.as_str()).unwrap_or("");
            let text = apply(&src, &fixes);
            std::fs::write(dir.join("p.sq"), &text).unwrap();
            let after = common::siq_in(&dir, &["check", "--json", "p.sq"]);
            let n = syntax_codes(&after.stdout);
            assert!(n <= before, "{}: the safe patch of {code} leaves {n} syntax errors (had {before}):\n{text}\n{}", p.display(), after.stdout);
            patches += 1;
        }
    }
    assert!(patches > 20, "only {patches} safe patches were tried");
}

/// T10-17: the first patch of `if let .. else if let ..` is a whole `match` of the chain (the nested `if let` is in it as a `match`), alone: it leaves a program with no finding, which prints what the chain meant.
#[test]
fn the_first_patch_of_an_else_if_let_chain_is_whole_in_itself() {
    let dir = common::scratch("fix-else-if-let");
    for (file, want) in [("e0100_else_if_let.sq", "1\n"), ("e0100_else_if_after_condition.sq", "1\n")] {
        let src = std::fs::read_to_string(common::root().join("compiler/tests/diag").join(file)).unwrap();
        std::fs::write(dir.join("p.sq"), &src).unwrap();
        let o = common::siq_in(&dir, &["check", "--json", "p.sq"]);
        let v = common::json::parse(o.stdout.trim()).unwrap();
        let d = &v.as_array().unwrap()[0].get("diagnostics").and_then(|d| d.as_array()).unwrap()[0];
        assert_eq!(d.get("code").and_then(|c| c.as_str()), Some("E0100"));
        let fixes: Vec<(usize, usize, String)> = d
            .get("fix")
            .and_then(|f| f.as_array())
            .unwrap()
            .iter()
            .map(|f| (f.get("offset").and_then(|x| x.as_i64()).unwrap() as usize, f.get("len").and_then(|x| x.as_i64()).unwrap() as usize, f.get("with").and_then(|x| x.as_str()).unwrap().to_string()))
            .collect();
        let text = apply(&src, &fixes);
        assert!(!text.contains("if let"), "{file}: the patch still has an `if let`:\n{text}");
        std::fs::write(dir.join("p.sq"), &text).unwrap();
        let after = common::siq_in(&dir, &["check", "p.sq"]);
        assert!(after.status == 0 && !after.stderr.contains("error") && !after.stderr.contains("warning"), "{file}: {}\n{text}", after.stderr);
        let ran = run(&dir, "p.sq");
        assert_eq!(ran, (0, want.to_string()), "{file}:\n{text}");
    }
}

/// T10-17: the patch of `x.to_string()` is certain when the receiver is on one line (`"{x}"`), and a guess when it spans lines: the quote and the brace around a receiver on two lines is a string with a line break in it.
#[test]
fn a_to_string_patch_with_a_receiver_on_several_lines_is_a_guess() {
    let dir = common::scratch("fix-to-string-lines");
    let one = "fn main() {\n    let s = (1 + 2).to_string()\n    print(s)\n}\n";
    std::fs::write(dir.join("p.sq"), one).unwrap();
    let o = common::siq_in(&dir, &["check", "--json", "p.sq"]);
    assert!(o.stdout.contains("\"safe\":true"), "{}", o.stdout);
    let multi = "fn main() {\n    let s = (1 +\n        2).to_string()\n    print(s)\n}\n";
    std::fs::write(dir.join("p.sq"), multi).unwrap();
    let o = common::siq_in(&dir, &["check", "--json", "p.sq"]);
    assert!(o.stdout.contains("E0425") && !o.stdout.contains("\"safe\":true"), "{}", o.stdout);
    // `siq fix` leaves it alone, and `siq fix --all` is the guess
    let f = common::siq_in(&dir, &["fix", "p.sq"]);
    assert_eq!(std::fs::read_to_string(dir.join("p.sq")).unwrap(), multi, "{}{}", f.stdout, f.stderr);
}

/// `siq fix` of a module of a package sees what `siq check` sees: an effect performed by a call into another module is not removed as unused.
#[test]
fn a_fix_of_a_module_keeps_the_effects_of_calls_into_the_package() {
    let dir = common::scratch("fix-module-effects");
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::write(dir.join("siq.toml"), "[package]\nname = \"p\"\nversion = \"0.1.0\"\nedition = \"2027\"\n[caps]\nallow = [\"io\", \"rand\"]\n").unwrap();
    std::fs::write(dir.join("src/x.sq"), "pub fn g() -> Int !rand {\n  rand.int(0, 5)\n}\n").unwrap();
    let main = "use pkg.x\npub fn f() -> Int !rand {\n  x.g()\n}\nfn main() {\n  print(\"{f()}\")\n}\n";
    std::fs::write(dir.join("src/main.sq"), main).unwrap();
    for (from, file) in [("", "src/main.sq"), ("", "src/x.sq"), ("src", "main.sq")] {
        let fixed = common::siq_in(&dir.join(from), &["fix", file]);
        assert_eq!(fixed.status, i32::from(!from.is_empty()), "{file}: {}{}", fixed.stdout, fixed.stderr);
        assert_eq!(std::fs::read_to_string(dir.join("src/main.sq")).unwrap(), main, "{file}");
        let checked = common::siq_in(&dir, &["check", "--json"]);
        assert!(checked.status == 0 && codes_of(&checked.stdout).is_empty(), "{file}: {}{}", checked.stdout, checked.stderr);
    }
}

/// With a call that could not be resolved an effect is not known to be unused: no W0006, so no patch that removes it. And the names reached
/// through an import that names no module are not reported after its E0212.
#[test]
fn nothing_is_concluded_from_what_could_not_be_resolved() {
    let dir = common::scratch("fix-unresolved");
    let cases: &[(&str, &str, &[&str])] = &[
        ("import", "use pkg.x\npub fn f() -> Int !rand {\n  x.g()\n}\nfn main() {\n  print(\"{f()}\")\n}\n", &["E0212"]),
        ("literal", "use pkg.x\nfn main() {\n  let p = x.P { a: 1 }\n  let q = x.E.V { a: 2 }\n  match q {\n    x.E.V { a } => print(\"{a}\")\n    _ => print(\"{p.a}\")\n  }\n}\n", &["E0212"]),
        ("name", "pub fn f() -> Int !rand {\n  nothere()\n}\nfn main() {\n  print(\"{f()}\")\n}\n", &["E0200"]),
        ("through", "fn h() -> Int {\n  nothere()\n}\npub fn f() -> Int !rand {\n  h()\n}\nfn main() {\n  print(\"{f()}\")\n}\n", &["E0200"]),
        ("method", "pub fn f(x: Int) -> Int !rand {\n  x.nothere()\n}\nfn main() {\n  print(\"{f(1)}\")\n}\n", &["E0425"]),
        ("comptime", "use std.rand\npub fn f() -> Int !rand {\n  comptime for _x in 0..3 {\n    let _a = rand.int(0, 5)\n  }\n  0\n}\nfn main() !rand !io {\n  print(\"{f()}\")\n}\n", &["E0443"]),
        // a type error and an effect error leave the calls known: the unused effect is still told
        ("types", "pub fn f() !net {\n  let n: Int = \"x\"\n  let _m = n\n}\nfn main() !net {\n  f()\n}\n", &["E0400", "W0006"]),
        ("effects", "pub fn f() !net {\n  print(\"x\")\n}\nfn main() {\n  f()\n}\n", &["E0440", "W0006"]),
    ];
    for (name, src, want) in cases {
        let file = format!("{name}.sq");
        std::fs::write(dir.join(&file), src).unwrap();
        let checked = common::siq_in(&dir, &["check", "--json", &file]);
        let mut codes = codes_of(&checked.stdout);
        codes.sort();
        assert_eq!(&codes, want, "{name}: {}", checked.stdout);
        if !want.contains(&"W0006") {
            let fixed = common::siq_in(&dir, &["fix", &file]);
            assert!(fixed.status == 1 && fixed.stderr.contains("0 fixes applied, 1 error left"), "{name}: {}", fixed.stderr);
            assert_eq!(std::fs::read_to_string(dir.join(&file)).unwrap(), *src, "{name}: `fix` changed the file");
        }
    }
}
