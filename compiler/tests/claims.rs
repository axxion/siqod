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

/// 9.522: `Secret` is explicit secrecy, not noninterference. The word is not used for the language in a claim until a core calculus with a proof or a
/// machine-checked model exists; a sentence of the public text that has it must deny it. The words of the guarantee stay: what `Secret` is, what it does
/// not cover, and that a release is counted and never a machine fix.
#[test]
fn the_word_noninterference_is_never_a_claim() {
    let mut files: Vec<String> = vec!["README.md", "SECURITY.md", "llms.txt", "docs/design.md", "docs/verification.md", "spec/core.md", "spec/siqod.llms.md"].into_iter().map(String::from).collect();
    for e in std::fs::read_dir(root().join("spec/topics")).unwrap() {
        files.push(format!("spec/topics/{}", e.unwrap().file_name().to_string_lossy()));
    }
    let mut seen = 0;
    for f in &files {
        let Ok(text) = std::fs::read_to_string(root().join(f)) else { continue };
        for sentence in text.to_lowercase().split(|c| c == '.' || c == '\n') {
            if sentence.contains("noninterference") || sentence.contains("non-interference") {
                seen += 1;
                let denies = ["not noninterference", "not non-interference", "no proof", "is not used", "not used", "no core calculus", "until one does", "the word"].iter().any(|d| sentence.contains(d));
                assert!(denies, "{f} uses the word in a claim: {sentence}");
            }
        }
    }
    assert!(seen >= 2, "the public text no longer says that `Secret` is not noninterference ({seen} sentences)");
    let security = read("SECURITY.md");
    for s in ["explicit secrecy", "Schoepe, Balliu, Pierce and Sabelfeld, 2016", "A branch on the value, its length, a trap the value causes and the time a computation takes are not covered", "`siq fix` never writes one"] {
        assert!(security.contains(s), "SECURITY.md lost `{s}`");
    }
    let verification = read("docs/verification.md");
    for s in ["Explicit secrecy, in the sense of the literature on taint tracking", "A release is counted and is never a machine fix (9.520)", "What a record file may hold (9.521"] {
        assert!(verification.contains(s), "docs/verification.md lost `{s}`");
    }
    assert!(read("spec/topics/start.md").contains("\"releases\":{\"count\":N"));
    assert!(read("spec/topics/secret.md").contains("\"releases\":{\"count\":N"));
}
