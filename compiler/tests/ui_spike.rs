//! The measurement material of task 5.6b (`bench/ui/spike`): the two stub `ui` libraries and their headless drivers,
//! the 12 tasks with their scripts and expected dumps, and the 24 reference programs. Every reference, in both shapes,
//! prints exactly the task's expected dump under the task's script; the sheets' examples check and run; the task
//! texts and the sheets keep to their size limits. No model is called here (that is phase 2, `bench/ui/spike/README.md`).

mod common;

use std::path::{Path, PathBuf};

fn spike() -> PathBuf {
    common::root().join("bench/ui/spike")
}

fn read(p: &Path) -> String {
    std::fs::read_to_string(p).unwrap_or_else(|e| panic!("{}: {e}", p.display())).replace("\r\n", "\n")
}

/// A package made of the library of `shape` and `main` as its program; the directory is returned.
fn package(shape: &str, main: &str) -> PathBuf {
    let dir = common::scratch(&format!("ui-spike-{shape}"));
    std::fs::create_dir_all(dir.join("src")).unwrap();
    let common_dir = spike().join("common").to_string_lossy().replace('\\', "/");
    let toml = read(&spike().join(shape).join("siq.toml")).replace("\"../common\"", &format!("\"{common_dir}\""));
    std::fs::write(dir.join("siq.toml"), toml).unwrap();
    std::fs::write(dir.join("src/ui.sq"), read(&spike().join(shape).join("src/ui.sq"))).unwrap();
    std::fs::write(dir.join("src/main.sq"), main).unwrap();
    dir
}

fn tasks() -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(spike().join("tasks")).unwrap().map(|e| e.unwrap().path()).filter(|p| p.is_dir()).collect();
    v.sort();
    v
}

#[test]
fn the_references_print_the_expected_dumps() {
    let tasks = tasks();
    assert_eq!(tasks.len(), 12);
    let failures: Vec<String> = common::parallel(&tasks, |t| {
        let name = t.file_name().unwrap().to_string_lossy().to_string();
        let want = read(&t.join("expected.txt"));
        let script = t.join("script.txt");
        let mut bad = vec![];
        for (shape, file) in [("frame", "ref_frame.sq"), ("elm", "ref_elm.sq")] {
            let dir = package(shape, &read(&t.join(file)));
            let check = common::siq_in(&dir, &["check", "--brief"]);
            let o = common::siq_in(&dir, &["run", "--", &script.to_string_lossy()]);
            let _ = std::fs::remove_dir_all(&dir);
            if check.status != 0 || !check.stdout.trim().is_empty() && check.stdout.trim() != "ok" {
                bad.push(format!("{name} {shape}: does not check cleanly\n{}{}", check.stdout, check.stderr));
            } else if o.status != 0 {
                bad.push(format!("{name} {shape}: status {}\n{}", o.status, o.stderr));
            } else if o.stdout.trim_end() != want.trim_end() {
                bad.push(format!("{name} {shape}: the dump differs\n{}", o.stdout));
            }
        }
        bad
    })
    .into_iter()
    .flatten()
    .collect();
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn the_task_texts_are_short_and_the_scripts_exist() {
    for t in tasks() {
        let words = read(&t.join("task.md")).split_whitespace().count();
        assert!(words <= 80, "{}: {words} words", t.display());
        for f in ["script.txt", "expected.txt", "ref_frame.sq", "ref_elm.sq"] {
            assert!(t.join(f).exists(), "{}: no {f}", t.display());
        }
        // A step of the script and a section of the dump for each, and one for the start.
        let steps = read(&t.join("script.txt")).lines().filter(|l| !l.trim().is_empty() && !l.starts_with('#')).count();
        let sections = read(&t.join("expected.txt")).lines().filter(|l| l.starts_with("# ")).count();
        assert_eq!(sections, steps + 1, "{}", t.display());
    }
}

/// The ```siqod blocks of a sheet.
fn blocks(text: &str) -> Vec<String> {
    let mut out = vec![];
    let mut lines = text.lines();
    while let Some(l) = lines.next() {
        if l.trim() == "```siqod" {
            let mut body = String::new();
            for b in lines.by_ref() {
                if b == "```" {
                    break;
                }
                body.push_str(b);
                body.push('\n');
            }
            out.push(body);
        }
    }
    out
}

#[test]
fn the_sheets_check_run_and_stay_small() {
    for (shape, sheet) in [("frame", "sheet_frame.md"), ("elm", "sheet_elm.md")] {
        let text = read(&spike().join(sheet));
        assert!(text.starts_with("# Topic: ui"), "{sheet}");
        // About 1,000 tokens (`bench/ui/spike/prompt.py` counts them); here a character budget stands in.
        assert!(text.len() < 4_200, "{sheet} has grown to {} characters", text.len());
        let bs = blocks(&text);
        assert!(!bs.is_empty(), "{sheet} has no example");
        for b in bs {
            let dir = package(shape, &b);
            let check = common::siq_in(&dir, &["check", "--brief"]);
            assert!(check.status == 0 && (check.stdout.trim().is_empty() || check.stdout.trim() == "ok"), "{sheet}: {}{}\n{b}", check.stdout, check.stderr);
            // It runs, under a script that types and presses.
            let script = dir.join("script.txt");
            std::fs::write(&script, "type Name | Ada\nclick Greet\n").unwrap();
            let o = common::siq_in(&dir, &["run", "--", &script.to_string_lossy()]);
            let _ = std::fs::remove_dir_all(&dir);
            assert_eq!(o.status, 0, "{sheet}: {}", o.stderr);
            assert!(o.stdout.contains("text \"Hello, Ada\""), "{sheet}: {}", o.stdout);
        }
    }
}
