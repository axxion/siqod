//! 9.685 (R34 audit S2): `spec/trace.tsv`, a map from the rules of `spec/core.md` to the tests that exercise them, with no id and no byte added to the sheet (the core is at its limit).
//!
//! One row for each rule (a sentence or a clause of a bullet, or a line of the library listing): `id`, `anchor`, `tests`, separated by tabs. The anchor is a piece of the sheet's own text that
//! occurs exactly once in `core.md`: an edit of that text breaks the row, and a new line in the core that no anchor lies in fails too, so the sheet cannot drift from the map without a test
//! saying so. `tests` is a list separated by spaces, each of
//!
//! - `FILE.rs::NAME`: the function `NAME` in `compiler/tests/FILE.rs`;
//! - `diag/NAME.sq`: a program of `compiler/tests/diag` that has a recording in `compiler/tests/expect/diag` (what the compiler prints for it);
//! - `core#N`: the Nth ` ```siqod ` block of the core, which `spec.rs` checks (and runs when it says `run`);
//! - `-`: no test exercises the rule yet.
//!
//! The rows with `-` are a ratchet: `spec/trace.floor` holds their number, which may only fall (a fall without a new floor fails too, so the floor stays true). The sheet is not changed by
//! any of this. A mapped test is not proof that the test checks the sentence in full: it is the place to look, and an unmapped rule is a rule to write a test for.

mod common;

use std::collections::BTreeSet;

struct Row {
    id: String,
    anchor: String,
    tests: Vec<String>,
}

fn rows() -> Vec<Row> {
    let text = std::fs::read_to_string(common::root().join("spec/trace.tsv")).unwrap().replace("\r\n", "\n");
    let mut out = vec![];
    for (n, line) in text.lines().enumerate() {
        if line.starts_with('#') || line.trim().is_empty() {
            continue;
        }
        let cols: Vec<&str> = line.split('\t').collect();
        assert_eq!(cols.len(), 3, "spec/trace.tsv line {}: id, anchor and tests separated by tabs", n + 1);
        out.push(Row { id: cols[0].to_string(), anchor: cols[1].to_string(), tests: cols[2].split(' ').map(String::from).collect() });
    }
    out
}

fn core() -> String {
    std::fs::read_to_string(common::root().join("spec/core.md")).unwrap().replace("\r\n", "\n")
}

/// The number of ` ```siqod ` blocks of the core.
fn blocks(core: &str) -> usize {
    core.lines().filter(|l| l.starts_with("```siqod")).count()
}

#[test]
fn every_anchor_occurs_once_in_the_core_and_every_rule_line_has_one() {
    let core = core();
    let rows = rows();
    assert!(rows.len() >= 50, "{} rows", rows.len());
    let mut ids = BTreeSet::new();
    for r in &rows {
        assert!(ids.insert(r.id.clone()), "the id {} is used twice", r.id);
        assert!(!r.anchor.is_empty(), "{}: an empty anchor", r.id);
        let n = core.matches(&r.anchor).count();
        assert_eq!(n, 1, "{}: the anchor `{}` occurs {n} times in spec/core.md (it must occur once: the sheet changed, or the anchor is too short)", r.id, r.anchor);
    }
    // every line of the rules (not a heading, not inside a ```siqod block, which `core#N` covers) has an anchor in it: a new rule needs a row
    let mut fenced = false;
    let mut bare = vec![];
    for line in core.lines() {
        if line.starts_with("```siqod") {
            fenced = true;
            continue;
        }
        if line.starts_with("```") {
            // the end of a block, or the start of the untagged block of the library listing, whose lines are rules
            fenced = false;
            continue;
        }
        if fenced || line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        if !rows.iter().any(|r| line.contains(&r.anchor)) {
            bare.push(line);
        }
    }
    assert!(bare.is_empty(), "lines of spec/core.md with no row in spec/trace.tsv (add a row whose anchor is in the line):\n{}", bare.join("\n"));
}

#[test]
fn every_mapped_test_exists() {
    let tests = common::root().join("compiler/tests");
    let blocks = blocks(&core());
    assert!(blocks >= 1);
    let mut problems = vec![];
    for r in rows() {
        assert!(!r.tests.is_empty(), "{}: no tests column (write `-` for none)", r.id);
        if r.tests == ["-"] {
            continue;
        }
        for t in &r.tests {
            let found = if let Some(n) = t.strip_prefix("core#") {
                n.parse::<usize>().is_ok_and(|n| n >= 1 && n <= blocks)
            } else if let Some(name) = t.strip_prefix("diag/") {
                let stem = name.strip_suffix(".sq").unwrap_or(name);
                tests.join("diag").join(name).is_file() && tests.join("expect/diag").join(format!("{stem}.txt")).is_file()
            } else if let Some((file, name)) = t.split_once("::") {
                std::fs::read_to_string(tests.join(file)).is_ok_and(|s| s.contains(&format!("fn {name}(")))
            } else {
                false
            };
            if !found {
                problems.push(format!("{}: `{t}` is not a test that exists", r.id));
            }
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

#[test]
fn the_rules_without_a_test_are_no_more_than_the_floor() {
    let rows = rows();
    let unmapped = rows.iter().filter(|r| r.tests == ["-"]).count();
    let floor: usize = std::fs::read_to_string(common::root().join("spec/trace.floor")).unwrap().trim().parse().unwrap();
    let pct = 100.0 * (rows.len() - unmapped) as f64 / rows.len() as f64;
    eprintln!("spec/core.md: {} rules, {} with a test ({pct:.1}%), {unmapped} without", rows.len(), rows.len() - unmapped);
    assert!(unmapped <= floor, "{unmapped} rules without a test, the floor is {floor}: a rule was added with no test, or a test was dropped from the map");
    assert!(unmapped >= floor, "{unmapped} rules without a test, the floor is {floor}: lower spec/trace.floor to {unmapped}");
}
