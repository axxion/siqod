//! 9.280 and 9.279: effect variables (the lowercase generic parameters of a signature, `fn map[U, e](self, f: |T| -> U !e) -> List[U] !e`)
//! are not effect names. `compiler/tests/effpoly/*.sq` are programs with a header of `// key: value` lines:
//!
//! - `check: LINE`: what `siq check FILE --effects` prints for `main` (the one stdout line, `main: stdio`, `main: none`);
//! - `code: E0525`: the program is refused with that code (and `siq run --ceiling time,rand` does not run it either);
//! - `out: TEXT`: what the program prints (a line each), on the interpreter and as a native build;
//! - `ceiling: LIST ok` or `ceiling: LIST refused`: `siq run FILE --ceiling LIST` runs it, or refuses it before it starts;
//! - `xfail: WHY`: a known failure written before the fix (9.280): the case must still fail, so that the fix turns it green (the line is
//!   then removed). A file that has none must pass in full.
//!
//! The effect names are also tried one by one as the name of a variable: each is E0525.

mod common;

use std::path::{Path, PathBuf};

fn dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/effpoly")
}

fn cases() -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir()).unwrap().map(|e| e.unwrap().path()).filter(|p| p.extension().is_some_and(|e| e == "sq")).collect();
    v.sort();
    v
}

fn header(src: &str, key: &str) -> Vec<String> {
    let pre = format!("// {key}: ");
    src.lines().filter_map(|l| l.strip_prefix(&pre)).map(|s| s.to_string()).collect()
}

fn leaked(out: &common::Out, work: &Path) -> bool {
    out.stdout.contains("LEAK") || work.join("LEAK.txt").exists()
}

/// The ways one case differs from what its header says.
fn problems(path: &Path, work: &Path) -> Vec<String> {
    let src = std::fs::read_to_string(path).unwrap().replace("\r\n", "\n");
    let name = path.file_name().unwrap().to_string_lossy().to_string();
    std::fs::write(work.join(&name), &src).unwrap();
    let mut bad = vec![];
    let _ = std::fs::remove_file(work.join("LEAK.txt"));
    let check = common::siq_in(work, &["check", &name, "--effects"]);
    if let Some(code) = header(&src, "code").first() {
        let all = format!("{}{}", check.stdout, check.stderr);
        if check.status == 0 || !all.contains(code.as_str()) {
            bad.push(format!("check: expected {code}, got status {}:\n{all}", check.status));
        }
        // refused or not, it must not run under a narrow ceiling
        let run = common::siq_in(work, &["run", &name, "--ceiling", "time,rand"]);
        if run.status == 0 || leaked(&run, work) {
            bad.push(format!("run --ceiling time,rand: ran or was accepted (status {}):\n{}{}", run.status, run.stdout, run.stderr));
        }
        return bad;
    }
    if let Some(line) = header(&src, "check").first() {
        if check.status != 0 || check.stdout.lines().next() != Some(line.as_str()) {
            bad.push(format!("check --effects: expected `{line}`, got status {}:\n{}{}", check.status, check.stdout, check.stderr));
        }
    }
    for c in header(&src, "ceiling") {
        let (list, want) = c.rsplit_once(' ').unwrap();
        let _ = std::fs::remove_file(work.join("LEAK.txt"));
        let run = common::siq_in(work, &["run", &name, "--ceiling", list]);
        let refused = run.status == 2 && run.stderr.starts_with("refused (effects)");
        if leaked(&run, work) {
            bad.push(format!("run --ceiling {list}: the program ran its leak"));
        }
        if want == "refused" && !refused {
            bad.push(format!("run --ceiling {list}: expected a refusal, got status {}:\n{}{}", run.status, run.stdout, run.stderr));
        }
        if want == "ok" && run.status != 0 {
            bad.push(format!("run --ceiling {list}: expected to run, got status {}:\n{}{}", run.status, run.stdout, run.stderr));
        }
    }
    let out = header(&src, "out");
    if !out.is_empty() {
        let want = format!("{}\n", out.join("\n"));
        let run = common::siq_in(work, &["run", &name]);
        if run.status != 0 || run.stdout != want {
            bad.push(format!("interpreter: expected {want:?}, got status {} and {:?}\n{}", run.status, run.stdout, run.stderr));
        }
        let exe = work.join(format!("{}.exe", name.trim_end_matches(".sq")));
        let exe_s = exe.to_string_lossy().to_string();
        let build = common::siq_in(work, &["build", &name, "-o", &exe_s]);
        if build.status != 0 {
            bad.push(format!("native build failed:\n{}{}", build.stdout, build.stderr));
        } else {
            let r = common::run_exe(&exe, &[]);
            let got = common::text(&r.stdout).replace("\r\n", "\n");
            if got != want {
                bad.push(format!("native: expected {want:?}, got {got:?}"));
            }
        }
    }
    bad
}

#[test]
fn effect_variables_are_not_effect_names() {
    let work = common::scratch("effpoly");
    let mut failures = vec![];
    for path in cases() {
        let src = std::fs::read_to_string(&path).unwrap();
        let name = path.file_name().unwrap().to_string_lossy().to_string();
        let bad = problems(&path, &work);
        let xfail = header(&src, "xfail");
        match (xfail.first(), bad.is_empty()) {
            (None, false) => failures.push(format!("{name}:\n{}", bad.join("\n"))),
            (Some(why), true) => failures.push(format!("{name}: marked as a known failure ({why}) and it passes now: remove the xfail line")),
            _ => {}
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}

/// Every name of an effect (and of a bound) is refused as the name of an effect variable, in a function, a method, a trait, a struct and an alias: the variable
/// would shadow the effect (9.279). The program must not run, and a ceiling that excludes the effect does not let it by.
#[test]
fn no_effect_name_is_a_variable_name() {
    let work = common::scratch("effpoly-names");
    let names = ["fs", "net", "env", "proc", "time", "rand", "stdio", "io", "alloc", "async", "panic", "unsafe", "ffi", "ui", "web", "audio", "gpu", "noalloc", "nopanic"];
    let mut failures = vec![];
    for n in names {
        let shapes = [
            format!("pub fn f[{n}](g: || -> Int !{n}) -> Int !{n} {{\n    g()\n}}\nfn main() {{\n}}\n"),
            format!("fn f[{n}](g: || -> Int) -> Int {{\n    g()\n}}\nfn main() {{\n}}\n"),
            format!("struct S[{n}] {{\n    g: || -> Int !{n}\n}}\nfn main() {{\n}}\n"),
            format!("type H[{n}] = |Int| -> () !{n}\nfn main() {{\n}}\n"),
            format!("trait T {{\n    fn v[{n}](self, f: |Int| -> () !{n}) !{n}\n}}\nfn main() {{\n}}\n"),
            format!("struct S {{\n    k: Int\n}}\nimpl S {{\n    fn v[{n}](self, f: || -> Int !{n}) -> Int !{n} {{\n        f()\n    }}\n}}\nfn main() {{\n}}\n"),
        ];
        for (i, src) in shapes.iter().enumerate() {
            std::fs::write(work.join("n.sq"), src).unwrap();
            let o = common::siq_in(&work, &["check", "n.sq"]);
            let all = format!("{}{}", o.stdout, o.stderr);
            if o.status == 0 {
                failures.push(format!("`{n}` shape {i}: accepted as the name of a variable"));
            } else if !all.contains("E0525") && !all.contains("error[E0") && !all.contains("error: ") {
                failures.push(format!("`{n}` shape {i}: refused without a code:\n{all}"));
            } else if !all.contains("E0525") {
                // a word the parser reads as a keyword is refused earlier: fine, it is not a variable either
                if !matches!(n, "async" | "unsafe" | "panic" | "alloc" | "ffi") {
                    failures.push(format!("`{n}` shape {i}: not E0525:\n{all}"));
                }
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
