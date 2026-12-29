//! `e.text()` of every public error type of std: one line that says what is wrong, not the variant's name (the `Show` text,
//! which `"{e}"` writes), with the text of an error the value holds and with what else it holds. The program `err_text/every.sq`
//! makes a value of each variant; this file reads the sources of std, so that a new type or variant is not left out.

mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::process::Command;

/// Types with no line in the program, and why.
const NOT_MADE: [(&str, &str); 1] = [("uefi.Status", "`std.uefi` is refused on every target but the firmware")];

/// Lines whose text may be the same as the `Show` text, and why.
const SAME_AS_SHOW: [(&str, &str); 1] = [("template.Err", "a struct whose `Show` is the sentence: `line:column: why`")];

/// The public error types of std and their variants (none for a struct): every `pub enum` or `pub struct` whose name ends in
/// `Err` or `Error`, and every type that a public function answers `err` with.
fn declared() -> BTreeMap<String, Vec<(String, String)>> {
    let mut types: BTreeMap<String, Vec<(String, String)>> = BTreeMap::new();
    let mut answered: BTreeSet<String> = BTreeSet::new();
    for entry in std::fs::read_dir(common::root().join("compiler/std")).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_none_or(|x| x != "sq") {
            continue;
        }
        let module = path.file_stem().unwrap().to_string_lossy().into_owned();
        let source = std::fs::read_to_string(&path).unwrap().replace("\r\n", "\n");
        let mut lines = source.lines();
        while let Some(line) = lines.next() {
            if line.starts_with("pub fn ") || line.starts_with("pub mut fn ") {
                answered.extend(err_types(line));
            }
            let (is_enum, rest) = match (line.strip_prefix("pub enum "), line.strip_prefix("pub struct ")) {
                (Some(r), _) => (true, r),
                (_, Some(r)) => (false, r),
                _ => continue,
            };
            let name: String = rest.chars().take_while(|c| c.is_alphanumeric() || *c == '_').collect();
            let mut variants = Vec::new();
            for body in lines.by_ref().take_while(|l| !l.starts_with('}')) {
                let body = body.trim();
                if is_enum && body.starts_with(|c: char| c.is_ascii_uppercase()) {
                    let (v, held) = body.split_once('(').unwrap_or((body, ""));
                    variants.push((v.to_string(), held.trim_end_matches(')').to_string()));
                }
            }
            let full = if module == "core" { name } else { format!("{module}.{name}") };
            types.insert(full, variants);
        }
    }
    types.retain(|name, _| name.ends_with("Err") || name.ends_with("Error") || answered.contains(name));
    types
}

/// The `E` of every `Res[T,E]` of a signature that is written as a type of a module (`net.Err`).
fn err_types(signature: &str) -> Vec<String> {
    let mut found = Vec::new();
    for (at, _) in signature.match_indices("Res[") {
        let mut depth = 1;
        let mut comma = None;
        for (i, c) in signature[at + 4..].char_indices() {
            match c {
                '[' | '(' => depth += 1,
                ']' | ')' => depth -= 1,
                ',' if depth == 1 => comma = Some(at + 4 + i),
                _ => {}
            }
            if depth == 0 {
                if let Some(comma) = comma {
                    let e = signature[comma + 1..at + 4 + i].trim();
                    if e.contains('.') && !e.contains('[') {
                        found.push(e.to_string());
                    }
                }
                break;
            }
        }
    }
    found
}

fn check(out: &str, what: &str) {
    let types = declared();
    assert!(types.len() > 40, "the sources of std were not read: {types:?}");
    let mut made = BTreeSet::new();
    let mut wrong = Vec::new();
    for line in out.replace("\r\n", "\n").lines() {
        let fields: Vec<&str> = line.split('\t').collect();
        let [name, show, text, held] = fields[..] else {
            wrong.push(format!("not one line of four fields (a text of more than one line?): {line}"));
            continue;
        };
        made.insert(name.to_string());
        let same = SAME_AS_SHOW.iter().any(|(n, _)| *n == name);
        if text.trim().is_empty() || (text == show && !same) {
            wrong.push(format!("{name}: `text()` is no sentence: {text}"));
        }
        if !text.contains(held) {
            wrong.push(format!("{name}: `text()` does not pass on the text of the error it holds ({held}): {text}"));
        }
        if show.contains("PAYLOAD") && !text.contains("PAYLOAD") {
            wrong.push(format!("{name}: `text()` leaves out what the value holds: {text}"));
        }
        let holds_error = name.rsplit_once('.').is_some_and(|(t, v)| {
            types.get(t).is_some_and(|vs| vs.iter().any(|(n, args)| n == v && args.split(',').any(|a| types.contains_key(a.trim()))))
        });
        if holds_error && held.is_empty() {
            wrong.push(format!("{name}: holds an error, and the program does not say its text"));
        }
    }
    for (name, variants) in &types {
        if NOT_MADE.iter().any(|(n, _)| n == name) {
            continue;
        }
        if variants.is_empty() && !made.contains(name) {
            wrong.push(format!("{name}: no value of it in err_text/every.sq"));
        }
        for (v, _) in variants {
            if !made.contains(&format!("{name}.{v}")) {
                wrong.push(format!("{name}.{v}: no value of it in err_text/every.sq"));
            }
        }
    }
    assert!(wrong.is_empty(), "{what}:\n{}", wrong.join("\n"));
}

#[test]
fn every_error_of_std_has_a_sentence_on_the_interpreter() {
    let program = common::root().join("compiler/tests/err_text/every.sq");
    let dir = common::scratch("err-text-run");
    let o = common::siq_in(&dir, &["run", &program.to_string_lossy()]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""));
    check(&o.stdout, "interpreter");
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn every_error_of_std_has_a_sentence_natively() {
    let program = common::root().join("compiler/tests/err_text/every.sq");
    let dir = common::scratch("err-text-native");
    let exe = dir.join(if cfg!(windows) { "every.exe" } else { "every" });
    let o = common::siq_in(&dir, &["build", &program.to_string_lossy(), "-o", &exe.to_string_lossy(), "--check-leaks"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    let ran = common::output_within(&mut Command::new(&exe)).unwrap();
    assert_eq!((ran.status.code(), String::from_utf8_lossy(&ran.stderr).into_owned()), (Some(0), String::new()));
    check(&common::text(&ran.stdout), "native");
    let _ = std::fs::remove_dir_all(&dir);
}
