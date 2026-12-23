//! Every item of `docs/tasks.md` has one number. Agents that work in parallel have taken the same
//! next number twice (9.633 and 9.634, found 2026-12-17) and a merge has written whole items twice
//! (9.547 to 9.551, 9.596); a reference such as "9.633" is then ambiguous. This test reads the
//! item lines (`- [ ]` or `- [x]` at any indent, then an id such as `9.633` or `9.400a`) and fails
//! when an id is defined twice.

use std::collections::HashMap;
use std::path::Path;

/// Ids that may be defined twice, each with its reason. The audit of 2026-12-17 renumbered or
/// removed every clash of the 9.x items and the copies a merge wrote twice (7.10, 7.11, 9.547 to
/// 9.551, 9.596). These are older clashes of two different items, kept because their ids are cited
/// in the Log, in code comments and in test names and a renumbering would make those ambiguous in
/// the other direction. Add an id here only with a reason beside it; a new item takes a new number.
const ALLOWED_DUPLICATES: &[&str] = &[
    "5.11",  // the game art track and the bootable example of the machine: two items of Phase 5
    "6.1g",  // a sub-item of 6.1f (library gaps) and the first-try friction item
    "6.6f",  // HTTP/2 and SQLite files, under two different parents of 6.6
    "6.6f1", // what HTTP/2 left and the SQL on top of the reader
    "6.6g1", // the peer address of a request and arithmetic coding in the JPEG decoder
];

/// The id of an item line, or `None` for any other line.
fn item_id(line: &str) -> Option<&str> {
    let rest = line.trim_start();
    let rest = rest.strip_prefix("- [")?;
    let mut chars = rest.chars();
    let mark = chars.next()?;
    if mark != ' ' && mark != 'x' {
        return None;
    }
    let rest = chars.as_str().strip_prefix("] ")?;
    let end = rest
        .find(|c: char| !(c.is_ascii_alphanumeric() || c == '.' || c == '-'))
        .unwrap_or(rest.len());
    let id = rest[..end].trim_end_matches('.');
    let (head, tail) = id.split_once('.')?;
    let tail_digits = tail.chars().take_while(|c| c.is_ascii_digit()).count();
    if head.is_empty() || !head.chars().all(|c| c.is_ascii_digit()) || tail_digits == 0 {
        return None;
    }
    Some(id)
}

#[test]
fn no_item_number_is_defined_twice() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/tasks.md");
    // The task list is a working file outside the repository: a clone does not have it.
    if !path.exists() {
        eprintln!("skipped: docs/tasks.md is not here");
        return;
    }
    let bytes = std::fs::read(&path).expect("docs/tasks.md");
    let text: String = bytes.iter().map(|&b| b as char).collect(); // Latin-1: the file keeps bytes above 127
    let mut seen: HashMap<&str, usize> = HashMap::new();
    let mut clashes = Vec::new();
    let mut items = 0;
    for (n, line) in text.lines().enumerate() {
        let Some(id) = item_id(line) else { continue };
        items += 1;
        if let Some(first) = seen.insert(id, n + 1) {
            if !ALLOWED_DUPLICATES.contains(&id) {
                clashes.push(format!("{id}: lines {first} and {}", n + 1));
            }
        }
    }
    assert!(
        items > 500,
        "only {items} item lines found: the parser no longer reads the file"
    );
    assert!(
        clashes.is_empty(),
        "item numbers defined twice in docs/tasks.md (take the next free number, after `git pull --rebase`):\n{}",
        clashes.join("\n")
    );
}

#[test]
fn the_id_reader_knows_the_forms_of_the_file() {
    assert_eq!(item_id("- [ ] 9.633 text"), Some("9.633"));
    assert_eq!(item_id("- [x] 9.400a `ws.Conn`"), Some("9.400a"));
    assert_eq!(item_id("  - [x] 7.9d2 nested"), Some("7.9d2"));
    assert_eq!(item_id("- [ ] 10.2. dotted"), Some("10.2"));
    assert_eq!(item_id("- [ ] P.12c letters first"), None);
    assert_eq!(item_id("- 2026-12-17 9.633 a log line"), None);
    assert_eq!(item_id("### Item 9.633: heading"), None);
}
