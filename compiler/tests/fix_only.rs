//! Fix classes and a selection by code (9.226): every diagnostic that carries a patch says how certain it is (`applicability`: `machine`,
//! `guess`, `placeholders`), consistent with `safe` and `holes`; `siq fix --only CODE[,CODE]` (the `fix` tool: `only`) applies the patches of
//! those codes only.

mod common;

use std::path::Path;

/// The two rules on every record of `siq check --json`: the records of the programs of `tests/diag`.
#[test]
fn every_record_with_a_patch_says_how_certain_it_is() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/diag");
    let (mut patched, mut kinds) = (0, std::collections::BTreeSet::new());
    for entry in std::fs::read_dir(&dir).unwrap() {
        let path = entry.unwrap().path();
        if !path.extension().is_some_and(|e| e == "sq") {
            continue;
        }
        let src = std::fs::read_to_string(&path).unwrap().replace("\r\n", "\n");
        for d in common::check_json(&src) {
            let code = d.get("code").and_then(|c| c.as_str()).unwrap().to_string();
            let has_fix = d.get("fix").and_then(|f| f.as_array()).is_some_and(|f| !f.is_empty());
            let got = d.get("applicability").and_then(|a| a.as_str()).map(str::to_string);
            let safe = d.get("safe") == Some(&common::json::Value::Bool(true));
            let holes = d.get("holes").and_then(|h| h.as_array()).is_some_and(|h| !h.is_empty());
            let want = has_fix.then(|| if holes { "placeholders" } else if safe { "machine" } else { "guess" }.to_string());
            assert_eq!(got, want, "{}: {code}", path.display());
            if has_fix {
                patched += 1;
                kinds.insert(got.unwrap());
            }
        }
    }
    assert!(patched >= 50 && kinds.len() == 3, "{patched} records with a patch, {kinds:?}");
}

/// Two safe patches of different codes, both warnings: an unused binding (W0001) and a backslash that starts no escape (W0010). A third
/// program has a stray `;` (E0103), which stops the checker before it reports the unused binding.
const TWO: &str = "fn main() {\n    let spare = 3\n    print(\"a\\d\")\n}\n";
const SEMI: &str = "fn main() {\n    let spare = 3\n    print(1);\n}\n";

fn run_on(src: &str, args: &[&str]) -> (String, String, i32) {
    let dir = common::program("t.sq", src);
    let mut all = vec!["fix"];
    all.extend_from_slice(args);
    all.push("t.sq");
    let o = common::siq_in(&dir, &all);
    let text = std::fs::read_to_string(dir.join("t.sq")).unwrap().replace("\r\n", "\n");
    let _ = std::fs::remove_dir_all(&dir);
    (text, o.stderr, o.status)
}

fn run(args: &[&str]) -> (String, String, i32) {
    run_on(TWO, args)
}

#[test]
fn only_applies_the_patches_of_the_codes_given() {
    let used = TWO.replace("let spare", "let _spare");
    let escaped = TWO.replace("a\\d", "a\\\\d");
    let (text, said, _) = run(&["--only", "W0001"]);
    assert_eq!(text, used, "{said}");
    let (text, said, _) = run(&["--only=W0010"]);
    assert_eq!(text, escaped, "{said}");
    let (text, said, _) = run(&["--only", "W0001,W0010"]);
    assert_eq!(text, escaped.replace("let spare", "let _spare"), "{said}");
    // The `;` goes, and what the checker reports afterwards (the unused binding) is not one of the codes asked for.
    let (text, said, _) = run_on(SEMI, &["--only", "E0103"]);
    assert_eq!(text, SEMI.replace("print(1);", "print(1)"), "{said}");
}

#[test]
fn a_code_with_no_patch_changes_nothing_and_says_so() {
    let (text, said, _) = run(&["--only", "E0200"]);
    assert_eq!(text, TWO);
    assert!(said.contains("no safe fix for E0200 here; nothing changed"), "{said}");
    let (text, said, status) = run(&["--only", "E9999"]);
    assert_eq!((text.as_str(), status), (TWO, 2), "{said}");
    assert!(said.contains("not a diagnostic code"), "{said}");
}
