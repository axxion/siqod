//! The VS Code extension in `editors/vscode` is declarative (JSON only). Its checks are a standard-library Python script
//! (`editors/vscode/tests/check_grammar.py`): every keyword, attribute, effect and builtin type of the compiler must be in the
//! TextMate grammar, every regular expression compiles, a subset engine tokenizes `examples/` and `corpus/`, and the problem
//! matchers read the real `siq check --brief` lines. The test is skipped, with a note, where there is no Python.

mod common;

use std::process::Command;

#[test]
fn the_vscode_grammar_follows_the_compiler() {
    let python = ["python", "python3"].iter().find(|p| Command::new(p).arg("-c").arg("pass").output().is_ok_and(|o| o.status.success()));
    let Some(python) = python else {
        eprintln!("no python: the grammar check is skipped");
        return;
    };
    let script = common::root().join("editors/vscode/tests/check_grammar.py");
    let out = Command::new(python).arg("-I").arg(&script).output().unwrap();
    let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    assert!(out.status.success(), "{text}");
    assert!(text.trim_end().ends_with("ok"), "{text}");
}
