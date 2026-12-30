//! 9.583: `@no_mangle` and `@section(name)` were listed as known attributes and changed no byte of any image. They are refused now (E0531), with the
//! fix that removes them: every image this compiler writes is linked, with no object file or symbol table to keep a name in (a name that C code or a loader
//! looks up is an `@export(c)` function), and no program names a section of an image. `siq explain` and the sheets say the same, and nothing of the
//! repository (the tests, the examples, the corpus, the library) uses either.

mod common;

#[test]
fn each_attribute_is_refused_with_a_fix_that_removes_it() {
    let cases = [
        ("@no_mangle", "does nothing here", "@export(c)"),
        ("@section(\".boot\")", "does nothing here", "the day an image of this compiler has a section of its own"),
    ];
    for (attr, head, text) in cases {
        let src = format!("{attr}\npub fn start() -> Int {{\n    1\n}}\n\nfn main() {{\n    print(\"{{start()}}\")\n}}\n");
        let (ok, err) = common::check(&src);
        assert!(!ok && err.contains("E0531") && err.contains(head) && err.contains(text), "{attr}: {err}");
        assert!(err.contains("fix (guess): replace"), "{attr}: a fix line: {err}");
        // The fix is the removal: with the attribute gone the program checks.
        let findings = common::check_json(&src);
        let d = findings.iter().find(|d| d.get("code").and_then(|c| c.as_str()) == Some("E0531")).expect("E0531");
        let with = d.get("fix").and_then(|f| f.as_array()).and_then(|f| f.first()).and_then(|f| f.get("with")).and_then(|w| w.as_str()).expect("a fix");
        assert_eq!(with, "", "{attr}: the fix removes the attribute");
        let fixed = format!("\npub fn start() -> Int {{\n    1\n}}\n\nfn main() {{\n    print(\"{{start()}}\")\n}}\n");
        let (ok, err) = common::check(&fixed);
        assert!(ok, "{err}");
    }
}

#[test]
fn explain_and_the_sheets_say_the_same() {
    let dir = common::scratch("refused-attrs");
    let e531 = common::siq_in(&dir, &["explain", "E0531"]).stdout;
    assert!(e531.contains("@no_mangle") && e531.contains("@section") && e531.contains("@export(c)"), "{e531}");
    // The list of known attributes of E0207 no longer has them.
    let e207 = common::siq_in(&dir, &["explain", "E0207"]).stdout;
    assert!(e207.contains("@interrupt") && !e207.contains("@no_mangle") && !e207.contains("@section"), "{e207}");
    let ffi = common::siq_in(&dir, &["topic", "ffi"]).stdout;
    assert!(ffi.contains("`@no_mangle` and `@section` are refused, E0531"), "{ffi}");
    let targets = common::siq_in(&dir, &["topic", "targets"]).stdout;
    assert!(targets.contains("`@section` and `@no_mangle` are refused (E0531)"), "{targets}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// Nothing of the repository writes either attribute (the sources a program is written from: the library, the examples, the corpus and the
/// programs of the tests); the compiler's own text and the notes that explain the refusal are the places that name them.
#[test]
fn nothing_in_the_repository_uses_them() {
    fn walk(dir: &std::path::Path, hits: &mut Vec<String>) {
        for e in std::fs::read_dir(dir).unwrap() {
            let p = e.unwrap().path();
            let name = p.file_name().unwrap().to_string_lossy().to_string();
            if p.is_dir() {
                // `tests/diag/` holds one program for each code of the compiler, and the one of E0531 is the refused attribute itself.
                if matches!(name.as_str(), "target" | ".git" | "node_modules") || (name == "diag" && dir.ends_with("tests")) {
                    continue;
                }
                walk(&p, hits);
            } else if p.extension().is_some_and(|x| x == "sq") {
                let Ok(text) = std::fs::read_to_string(&p) else { continue };
                for (n, l) in text.lines().enumerate() {
                    let t = l.trim_start();
                    if t.starts_with("@no_mangle") || t.starts_with("@section") {
                        hits.push(format!("{}:{}", p.display(), n + 1));
                    }
                }
            }
        }
    }
    let root = common::root();
    let mut hits = vec![];
    for d in ["compiler/std", "compiler/tests", "examples", "corpus", "bench", "os"] {
        let p = root.join(d);
        if p.exists() {
            walk(&p, &mut hits);
        }
    }
    // `selfhost/src` has them only inside the strings of the refusal and of the texts of the codes (not at the start of a line), and the files that
    // the compiler generates from the library.
    assert!(hits.is_empty(), "programs that write a refused attribute: {hits:?}");
}
