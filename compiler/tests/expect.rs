//! Recorded expectations: what the compiler of record prints for the broken programs of `tests/diag` (`siq check`
//! with its three renderings) and `tests/comptime_err` (`siq build`), kept in `tests/expect/NAME.txt`. They are the
//! oracle once the Rust compiler no longer is (R.2e): `selfhost.rs` compares the two compilers on these programs
//! today, these files keep the comparison when only one compiler is left.
//!
//! `SIQ_BLESS=1 cargo test --release --test expect` writes the files from the compiler under test; review the
//! difference before committing it.

mod common;

use std::path::{Path, PathBuf};

fn cases() -> Vec<(String, PathBuf)> {
    let mut out = vec![];
    for dir in ["diag", "comptime_err"] {
        let mut files: Vec<PathBuf> = std::fs::read_dir(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join(dir)).unwrap().map(|e| e.unwrap().path()).filter(|p| p.extension().is_some_and(|e| e == "sq")).collect();
        files.sort();
        out.extend(files.into_iter().map(|f| (dir.to_string(), f)));
    }
    out
}

/// What the compiler under test prints for the program `file`, in the format of the expectation files: one
/// section per command, its standard output and standard error, and its status.
fn record(dir: &str, file: &Path) -> String {
    let name = file.file_name().unwrap().to_string_lossy().to_string();
    let src = std::fs::read_to_string(file).unwrap().replace("\r\n", "\n");
    let work = common::program(&name, &src);
    let commands: Vec<Vec<&str>> = if dir == "diag" {
        vec![vec!["check", &name], vec!["check", "--json", &name], vec!["check", "--brief", &name]]
    } else {
        vec![vec!["build", &name, "-o", "out.bin"]]
    };
    let mut text = String::new();
    for args in commands {
        let o = common::siq_in(&work, &args);
        text.push_str(&format!("== siq {} (status {})\n", args.join(" "), o.status));
        if !o.stdout.is_empty() {
            text.push_str("-- standard output\n");
            text.push_str(o.stdout.trim_end());
            text.push('\n');
        }
        if !o.stderr.is_empty() {
            text.push_str("-- standard error\n");
            // `wrote out.bin (123 bytes)` depends on the code, not on the diagnostics.
            for l in o.stderr.trim_end().lines() {
                text.push_str(if l.starts_with("wrote ") { "wrote ..." } else { l });
                text.push('\n');
            }
        }
    }
    let _ = std::fs::remove_dir_all(&work);
    text
}

#[test]
fn diagnostics_are_what_was_recorded() {
    let expect = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/expect");
    let bless = std::env::var_os("SIQ_BLESS").is_some_and(|v| !v.is_empty());
    let mut failures = vec![];
    let mut compared = 0;
    for (dir, file) in cases() {
        let stem = file.file_stem().unwrap().to_string_lossy().to_string();
        let path = expect.join(&dir).join(format!("{stem}.txt"));
        let got = record(&dir, &file);
        if bless {
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, &got).unwrap();
            continue;
        }
        let want = std::fs::read_to_string(&path).map(|t| t.replace("\r\n", "\n")).unwrap_or_else(|_| format!("(no file {})\n", path.display()));
        if want != got {
            let (w, g): (Vec<&str>, Vec<&str>) = (want.lines().collect(), got.lines().collect());
            let at = w.iter().zip(&g).position(|(a, b)| a != b).unwrap_or(w.len().min(g.len()));
            failures.push(format!("{dir}/{stem}: line {}\n  want: {}\n  got:  {}", at + 1, w.get(at).unwrap_or(&"(end)"), g.get(at).unwrap_or(&"(end)")));
        }
        compared += 1;
    }
    assert!(failures.is_empty(), "{} of {compared} differ from tests/expect (SIQ_BLESS=1 records the new output):\n{}", failures.len(), failures.join("\n"));
    assert!(bless || compared >= 110, "{compared} programs");
}
