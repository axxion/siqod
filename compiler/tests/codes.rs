//! 9.684 (R34 audit S1): the diagnostic codes, the sheets that quote them and the fixtures that make the compiler print them.
//!
//! - Every code that a sheet under `spec/` (the core, the llms layer, the topics) quotes is a code `siq explain` knows: a sheet that names `E0515` while the explanation table
//!   has no such code was wrong once (found by this test), and a code that is renamed or removed leaves the sheets that name it behind.
//! - Every code in the table is printed by at least one fixture: it appears in a file of `tests/expect` (the recordings of what the compiler printed for the broken programs of
//!   `tests/diag` and `tests/comptime_err`, and for the commands of the other recordings) that is not the listing of `siq explain` itself. The codes that have none are listed in
//!   `tests/codes_without_fixture.txt`, a ratchet: a new code without a fixture fails, a code in the list that has one (or is no code) fails until it is removed from the list,
//!   so the list only gets shorter. To take a code off it, add a program to `tests/diag` and record it (`SIQ_BLESS=1 cargo test --test expect`).

mod common;

use std::collections::BTreeSet;
use std::path::Path;

/// The codes in `text`: `E` or `W` and four digits, not part of a longer word or a number (`U+E0000` is a code point).
fn codes_in(text: &str) -> BTreeSet<String> {
    let b = text.as_bytes();
    let mut out = BTreeSet::new();
    let mut i = 0;
    while i + 5 <= b.len() {
        if (b[i] == b'E' || b[i] == b'W') && b[i + 1..i + 5].iter().all(u8::is_ascii_digit) {
            let before = i == 0 || !(b[i - 1].is_ascii_alphanumeric() || b[i - 1] == b'+' || b[i - 1] == b'_');
            let after = i + 5 == b.len() || !(b[i + 5].is_ascii_alphanumeric() || b[i + 5] == b'_');
            if before && after {
                out.insert(text[i..i + 5].to_string());
            }
            i += 5;
        } else {
            i += 1;
        }
    }
    out
}

/// Every file with the extension `ext` under `dir`.
fn files(dir: &Path, ext: &str, out: &mut Vec<std::path::PathBuf>) {
    for e in std::fs::read_dir(dir).unwrap() {
        let p = e.unwrap().path();
        if p.is_dir() {
            files(&p, ext, out);
        } else if p.extension().is_some_and(|x| x == ext) {
            out.push(p);
        }
    }
}

/// The codes of the explanation table: what `siq explain` lists (the table of `selfhost/src/codes.sq` and the explanations of the edition rules).
fn table() -> BTreeSet<String> {
    let o = common::siq_in(&common::root(), &["explain"]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    let out: BTreeSet<String> = o.stdout.lines().filter_map(|l| l.split("  ").next()).filter(|c| codes_in(c).len() == 1 && c.len() == 5).map(String::from).collect();
    assert!(out.len() > 150, "{} codes", out.len());
    out
}

#[test]
fn every_code_a_sheet_quotes_is_a_code_of_the_table() {
    let table = table();
    let mut sheets = vec![];
    files(&common::root().join("spec"), "md", &mut sheets);
    assert!(sheets.len() > 100, "{} sheets", sheets.len());
    let mut missing = vec![];
    let mut quoted = BTreeSet::new();
    for s in &sheets {
        for c in codes_in(&std::fs::read_to_string(s).unwrap()) {
            if !table.contains(&c) {
                missing.push(format!("{} quotes {c}", s.file_name().unwrap().to_string_lossy()));
            }
            quoted.insert(c);
        }
    }
    assert!(missing.is_empty(), "a sheet quotes a code that `siq explain` does not know (add it to selfhost/src/codes.sq or fix the sheet):\n{}", missing.join("\n"));
    assert!(quoted.len() > 60, "{} codes quoted: the scan found too few", quoted.len());
}

#[test]
fn every_code_is_printed_by_a_fixture_or_is_on_the_list_that_only_shrinks() {
    let table = table();
    let mut recordings = vec![];
    files(&common::root().join("compiler/tests/expect"), "txt", &mut recordings);
    let mut printed = BTreeSet::new();
    for r in &recordings {
        // the listing of `siq explain` names every code: it shows nothing about a fixture
        if r.ends_with("cli/explain.txt") {
            continue;
        }
        printed.extend(codes_in(&std::fs::read_to_string(r).unwrap()));
    }
    assert!(printed.len() > 120, "{} codes printed: the recordings moved", printed.len());
    let listed: BTreeSet<String> = std::fs::read_to_string(common::root().join("compiler/tests/codes_without_fixture.txt")).unwrap().lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')).map(String::from).collect();
    let without: BTreeSet<String> = table.iter().filter(|c| !printed.contains(*c)).cloned().collect();
    let new: Vec<&String> = without.difference(&listed).collect();
    assert!(new.is_empty(), "a code with no fixture that is not on the list: write a program that makes the compiler print it in tests/diag and record it (SIQ_BLESS=1 cargo test --test expect): {new:?}");
    let stale: Vec<&String> = listed.difference(&without).collect();
    assert!(stale.is_empty(), "these codes have a fixture now (or are no code): take them off tests/codes_without_fixture.txt: {stale:?}");
}
