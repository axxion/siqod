//! 9.376: the public words match the evidence, and the closed holes are listed.
//!
//! `SECURITY.md`, `docs/design.md` and the sheets `start` and `packages` say what a ceiling refuses and what it does not claim. A later edit must not drift to
//! 'sandboxed', 'secure by default' or 'prevents supply-chain attacks' next to the ceiling, and the sentences that keep the claim honest stay. `docs/verification.md` lists
//! the holes of the checker that were found and closed, with the date, the class and the test that pins each; every test it names exists.

use std::path::PathBuf;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..")
}

fn read(rel: &str) -> String {
    std::fs::read_to_string(root().join(rel)).unwrap_or_else(|e| panic!("{rel}: {e}"))
}

const PUBLIC: &[&str] = &["SECURITY.md", "docs/design.md", "spec/topics/start.md", "spec/topics/packages.md"];

#[test]
fn the_words_never_to_use_are_not_used() {
    let never = ["secure by default", "prompt-injection proof", "prevents data exfiltration", "prevents supply-chain", "supply-chain attacks need a capability", "programs are safe to run", "zero trust"];
    for f in PUBLIC {
        let text = read(f).to_lowercase();
        for w in never {
            assert!(!text.contains(w), "{f} says `{w}`");
        }
        // A sentence that speaks of the ceiling is never `secure` or `sandboxed`, unless it denies it.
        for sentence in text.split(|c| c == '.' || c == '\n') {
            if sentence.contains("ceiling") {
                for w in ["sandboxed", " secure ", "a sandbox"] {
                    if sentence.contains(w) {
                        assert!(sentence.contains("not a sandbox") || sentence.contains("never a sandbox") || sentence.contains("is not ") || sentence.contains("no sandbox"), "{f}: a sentence about the ceiling says `{w}`: {sentence}");
                    }
                }
            }
        }
    }
}

#[test]
fn the_sentences_that_keep_the_claim_honest_stay() {
    let security = read("SECURITY.md");
    for s in ["as strong as the effect checker and no stronger", "not a sandbox", "virtual machine", "`siq build` is not gated", "Memory and the number of processes are not limited", "timing and side channels", "with any arguments", "every socket the host has", "one note on the error stream for each", "can only narrow"] {
        assert!(security.contains(s), "SECURITY.md lost `{s}`");
    }
    let start = read("spec/topics/start.md");
    for s in ["not a sandbox", "virtual machine", "`build` is not gated", "not an operating-system boundary", "`fs` with `net`", "A second `siq mcp` that a program starts"] {
        assert!(start.contains(s), "the start sheet lost `{s}`");
    }
    let packages = read("spec/topics/packages.md");
    for s in ["with any arguments", "is every socket the host has, not a list of hosts", "resolved address"] {
        assert!(packages.contains(s), "the packages sheet lost `{s}`");
    }
    let design = read("docs/design.md");
    assert!(design.contains("A dependency is held to the capabilities its manifest grants, and the lock records grants and used effects"));
    assert!(design.contains("The effect of a primitive names its resource"));
}

/// Every row of the table of closed holes names a test that exists, and the rows are dated.
#[test]
fn the_table_of_closed_holes_names_tests_that_exist() {
    let text = read("docs/verification.md");
    let start = text.find("## Holes of the effect checker, found and closed").expect("the section is in docs/verification.md");
    let section = &text[start..];
    let mut rows = 0;
    let mut all = String::new();
    for e in std::fs::read_dir(root().join("compiler/tests")).unwrap() {
        let p = e.unwrap().path();
        if p.extension().map(|x| x == "rs").unwrap_or(false) {
            all.push_str(&std::fs::read_to_string(&p).unwrap());
        }
    }
    for line in section.lines().filter(|l| l.starts_with("| 20")) {
        let cells: Vec<&str> = line.split('|').map(|c| c.trim()).collect();
        // | date | item | class | hole | test |
        assert!(cells.len() >= 6, "a row of five cells: {line}");
        for name in cells[5].split(',').map(|n| n.trim().trim_matches('`')).filter(|n| !n.is_empty()) {
            assert!(all.contains(&format!("fn {name}(")), "`{name}` is named by `{line}` and is no test");
        }
        rows += 1;
    }
    assert!(rows >= 8, "the table has {rows} rows");
}
