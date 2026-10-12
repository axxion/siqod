//! The command line of the compiler written in Siqod (`selfhost/`) against the Rust one: the same programs,
//! files and options go to `siq` and to `selfhost`, and what they print, their exit status and the files they
//! write must agree. Diagnostics and traps are printed by `selfhost` on standard output where `siq` uses
//! standard error; the helpers below put the Rust streams back in the order the commands print them.

#![cfg(all(target_arch = "x86_64", any(windows, target_os = "linux")))]

use std::path::{Path, PathBuf};
use std::process::Command;

fn manifest() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn std_dir() -> PathBuf {
    manifest().join("std")
}

/// Build the `selfhost` package into an executable (once per test run) and return its path.
fn build() -> PathBuf {
    static EXE: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
    EXE.get_or_init(|| {
        let dir = manifest().join("../selfhost");
        let out = Command::new(env!("CARGO_BIN_EXE_siq")).current_dir(&dir).arg("build").output().unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        dir.join("target").join(if cfg!(windows) { "selfhost.exe" } else { "selfhost" })
    })
    .clone()
}

struct Out {
    stdout: String,
    stderr: String,
    status: i32,
}

fn text(b: &[u8]) -> String {
    String::from_utf8_lossy(b).replace("\r\n", "\n")
}

fn finish(mut cmd: Command) -> Out {
    let o = cmd.output().unwrap();
    Out { stdout: text(&o.stdout), stderr: text(&o.stderr), status: o.status.code().unwrap_or(-1) }
}

fn rust(dir: &Path, args: &[&str]) -> Out {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_siq"));
    cmd.current_dir(dir).args(args).env("SIQOD_CLI_TEST", "present");
    finish(cmd)
}

/// `selfhost` with the same arguments; the library directory is given for commands that compile.
fn siqod(dir: &Path, args: &[&str]) -> Out {
    let mut cmd = Command::new(build());
    let mut all: Vec<String> = args.iter().map(|a| a.to_string()).collect();
    if matches!(args.first(), Some(&("run" | "test" | "check" | "build" | "ctx" | "api" | "query" | "fix"))) {
        // Before the program's own arguments.
        let at = all.iter().position(|a| a == "--").unwrap_or(all.len());
        all.splice(at..at, ["--std".to_string(), std_dir().to_string_lossy().to_string()]);
    }
    cmd.current_dir(dir).args(&all).env("SIQOD_CLI_TEST", "present");
    finish(cmd)
}

/// Without blank lines and trailing blanks: `selfhost` trims the diagnostics it prints.
fn lines(s: &str) -> String {
    s.lines().map(|l| l.trim_end()).filter(|l| !l.is_empty()).collect::<Vec<_>>().join("\n")
}

/// The output of `siq run` or `siq test` as `selfhost` prints it: the diagnostics `siq` writes to standard error
/// first, then standard output, then the trap (`error: ...` and the functions it passed through).
fn rust_in_order(o: &Out) -> String {
    let mut head = String::new();
    let mut tail = String::new();
    let mut in_tail = false;
    for l in o.stderr.lines() {
        if l.starts_with("error: ") {
            in_tail = true;
        }
        let part = if in_tail { &mut tail } else { &mut head };
        part.push_str(l);
        part.push('\n');
    }
    format!("{head}{}{tail}", o.stdout)
}

fn first_difference(want: &str, got: &str) -> String {
    let (w, g): (Vec<&str>, Vec<&str>) = (want.lines().collect(), got.lines().collect());
    let at = w.iter().zip(&g).position(|(a, b)| a != b).unwrap_or(w.len().min(g.len()));
    let lo = at.saturating_sub(3);
    format!("first difference at line {at}\n--- rust\n{}\n--- siqod\n{}", w[lo..(at + 4).min(w.len())].join("\n"), g[lo..(at + 4).min(g.len())].join("\n"))
}

fn assert_same(label: &str, want: &str, got: &str) {
    assert!(lines(want) == lines(got), "{label}: the outputs differ\n{}", first_difference(&lines(want), &lines(got)));
}

fn sources(dir: &Path, out: &mut Vec<PathBuf>) {
    let mut entries: Vec<PathBuf> = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().path()).collect();
    entries.sort();
    for p in entries {
        if p.is_dir() {
            if !p.ends_with("target") {
                sources(&p, out);
            }
        } else if p.extension().is_some_and(|e| e == "sq") {
            out.push(p);
        }
    }
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("siqod-cli-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// `run` of `file` (copied into `dir`) in both compilers; the output, the status and the files left in `dir` agree.
fn same_run(dir: &Path, file: &Path, extra: &[&str], program_args: &[&str]) {
    let name = file.file_name().unwrap().to_string_lossy().to_string();
    std::fs::copy(file, dir.join(&name)).unwrap();
    let mut args = vec!["run", name.as_str()];
    args.extend_from_slice(extra);
    if !program_args.is_empty() {
        args.push("--");
        args.extend_from_slice(program_args);
    }
    let want = rust(dir, &args);
    let got = siqod(dir, &args);
    let label = format!("run {name} {}", extra.join(" "));
    assert_same(&label, &rust_in_order(&want), &got.stdout);
    assert_eq!(want.status, got.status, "{label}: the exit status differs\n{}", got.stdout);
    let _ = std::fs::remove_file(dir.join(&name));
}

#[test]
fn run_in_siqod_prints_what_run_in_rust_prints_on_hand_written_programs() {
    build();
    let dir = scratch("run-hand");
    let mut files = vec![];
    sources(&manifest().join("tests/cli/run"), &mut files);
    for f in &files {
        same_run(&dir, f, &[], &["x", "y z"]);
        same_run(&dir, f, &["--no-opt"], &[]);
    }
    assert!(files.len() >= 14, "{} programs", files.len());
    let _ = std::fs::remove_dir_all(&dir);
}

/// Programs written for the compiler's other tests: heap values, the library, the optimizer.
#[test]
fn run_in_siqod_prints_what_run_in_rust_prints_on_the_programs_of_the_repository() {
    build();
    let dir = scratch("run-repo");
    let mut files = vec![];
    for d in ["tests/heap", "tests/lib", "tests/opt", "tests/opt_traps", "tests/comptime", "tests/comptime_err"] {
        sources(&manifest().join(d), &mut files);
    }
    // Tasks need a scheduler (not in the Siqod interpreter yet).
    files.retain(|f| !std::fs::read_to_string(f).unwrap().contains("std.task"));
    let mut count = 0;
    for f in &files {
        same_run(&dir, f, &[], &[]);
        count += 1;
    }
    assert!(count >= 100, "{count} programs");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn run_in_siqod_runs_a_package_directory_like_run_in_rust() {
    build();
    let dir = scratch("run-package");
    let pkg = dir.join("hello");
    std::fs::create_dir_all(pkg.join("src")).unwrap();
    std::fs::write(pkg.join("siq.toml"), "[package]\nname = \"hello\"\nversion = \"0.1.0\"\nedition = \"2027\"\n").unwrap();
    std::fs::write(pkg.join("src/main.sq"), "use pkg.util\nprint(util.greet(\"you\"))\nprint(\"{util.twice(21)}\")\n").unwrap();
    std::fs::write(pkg.join("src/util.sq"), "pub fn greet(who:Str)->Str{\n\"hello, {who}\"\n}\npub fn twice(n:Int)->Int{\nn*2\n}\n").unwrap();
    // From the package directory, from below it, and by naming the directory.
    for (cwd, args) in [(pkg.clone(), vec!["run"]), (pkg.join("src"), vec!["run"]), (dir.clone(), vec!["run", "hello/src/main.sq"])] {
        let want = rust(&cwd, &args);
        let got = siqod(&cwd, &args);
        assert_same(&format!("{cwd:?} {args:?}"), &rust_in_order(&want), &got.stdout);
        assert_eq!(want.status, got.status);
        assert_eq!(want.status, 0, "{}", want.stderr);
    }
    let got = siqod(&dir, &["run", "hello"]);
    assert_same("run hello", "hello, you\n42\n", &got.stdout);
    // No input at all.
    let want = rust(&dir, &["run"]);
    let got = siqod(&dir, &["run"]);
    assert_same("no input", &rust_in_order(&want), &got.stdout);
    assert_eq!(want.status, got.status);
    let _ = std::fs::remove_dir_all(&dir);
}

/// The times a test run reports differ from run to run: `(12 us)` and `"micros":12` become `T`.
fn without_times(s: &str) -> String {
    let mut out = String::new();
    for line in s.lines() {
        let mut l = line.to_string();
        if l.ends_with(" us)")
            && let Some(open) = l.rfind('(')
        {
            let inner = &l[open + 1..l.len() - 4];
            let (cases, _) = inner.rsplit_once(", ").map_or(("", inner), |(c, t)| (c, t));
            let head = if inner.contains(", ") { format!("{cases}, ") } else { String::new() };
            l = format!("{}({head}T us)", &l[..open]);
        }
        let mut from = 0;
        while let Some(found) = l[from..].find("\"micros\":") {
            let start = from + found + "\"micros\":".len();
            let end = l[start..].find(|c: char| !c.is_ascii_digit()).map_or(l.len(), |e| start + e);
            l = format!("{}T{}", &l[..start], &l[end..]);
            from = start + 1;
        }
        out.push_str(&l);
        out.push('\n');
    }
    out
}

/// `test` of `file` in both compilers, in the form and with the options given.
fn same_test(dir: &Path, file: &Path, extra: &[&str]) {
    let name = file.file_name().unwrap().to_string_lossy().to_string();
    std::fs::copy(file, dir.join(&name)).unwrap();
    let mut args = vec!["test", name.as_str()];
    args.extend_from_slice(extra);
    let want = rust(dir, &args);
    let got = siqod(dir, &args);
    let label = format!("test {name} {}", extra.join(" "));
    let (w, g) = (without_times(&rust_in_order(&want)), without_times(&got.stdout));
    assert_same(&label, &w, &g);
    assert_eq!(want.status, got.status, "{label}: the exit status differs\n{}", got.stdout);
    let _ = std::fs::remove_file(dir.join(&name));
}

#[test]
fn test_in_siqod_prints_what_test_in_rust_prints() {
    build();
    let dir = scratch("test-hand");
    let mut files = vec![];
    sources(&manifest().join("tests/cli/test"), &mut files);
    sources(&manifest().join("../examples"), &mut files);
    for f in &files {
        same_test(&dir, f, &[]);
        same_test(&dir, f, &["--json"]);
        same_test(&dir, f, &["--no-opt"]);
    }
    assert!(files.len() >= 11, "{} programs", files.len());
    // Several files in one run.
    let (a, b) = (manifest().join("tests/cli/test/basic.sq"), manifest().join("tests/cli/test/props_pass.sq"));
    std::fs::copy(&a, dir.join("basic.sq")).unwrap();
    std::fs::copy(&b, dir.join("props_pass.sq")).unwrap();
    let args = ["test", "basic.sq", "props_pass.sq"];
    let (want, got) = (rust(&dir, &args), siqod(&dir, &args));
    assert_same("test two files", &without_times(&rust_in_order(&want)), &without_times(&got.stdout));
    let _ = std::fs::remove_dir_all(&dir);
}

/// The tests of the compiler written in Siqod run on its own interpreter.
#[test]
fn test_in_siqod_runs_the_tests_of_a_package_like_test_in_rust() {
    build();
    let pkg = manifest().join("../selfhost");
    let want = rust(&pkg, &["test"]);
    let got = siqod(&pkg, &["test"]);
    // `siq` names the program's file by its absolute path.
    let root = std::fs::canonicalize(&pkg).unwrap().to_string_lossy().replace('\\', "/");
    let root = root.trim_start_matches("//?/").to_string();
    let w = rust_in_order(&want).replace(&format!("{root}/"), "");
    assert_same("test selfhost", &without_times(&w), &without_times(&got.stdout));
    assert_eq!(want.status, got.status);
    assert!(got.stdout.contains(" passed, 0 failed"), "{}", got.stdout);
}

/// Every file below `dir`, relative, with its contents.
fn tree(dir: &Path) -> Vec<(String, String)> {
    fn walk(base: &Path, dir: &Path, out: &mut Vec<(String, String)>) {
        let Ok(rd) = std::fs::read_dir(dir) else { return };
        let mut entries: Vec<PathBuf> = rd.map(|e| e.unwrap().path()).collect();
        entries.sort();
        for p in entries {
            let rel = p.strip_prefix(base).unwrap().to_string_lossy().replace('\\', "/");
            if p.is_dir() {
                out.push((format!("{rel}/"), String::new()));
                walk(base, &p, out);
            } else {
                out.push((rel, std::fs::read_to_string(&p).unwrap().replace("\r\n", "\n")));
            }
        }
    }
    let mut out = vec![];
    walk(dir, dir, &mut out);
    out
}

#[test]
fn explain_in_siqod_prints_what_explain_in_rust_prints() {
    build();
    let dir = scratch("explain");
    let all = rust(&dir, &["explain"]);
    assert!(all.stdout.lines().count() > 90);
    assert_eq!(all.stdout, siqod(&dir, &["explain"]).stdout);
    for code in all.stdout.lines().map(|l| l.split(' ').next().unwrap().to_string()).chain(["e0430".to_string(), "E9999".to_string(), "nonsense".to_string(), "".to_string()]) {
        let (want, got) = (rust(&dir, &["explain", &code]), siqod(&dir, &["explain", &code]));
        assert_eq!(want.stdout.clone() + &want.stderr, got.stdout, "explain {code}");
        assert_eq!(want.status, got.status, "explain {code}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn new_in_siqod_creates_what_new_in_rust_creates() {
    build();
    let dir = scratch("new");
    let (a, b) = (dir.join("rust"), dir.join("siqod"));
    std::fs::create_dir_all(&a).unwrap();
    std::fs::create_dir_all(&b).unwrap();
    let names = ["hello", "my_pkg2", "nested/deep/proj", "trailing/", "Bad", "1st", "has space", "std", "core", "pkg", "io", "x-y", "", "a.b", "two words/ok"];
    for name in names {
        let want = rust(&a, &["new", name]);
        let got = siqod(&b, &["new", name]);
        assert_same(&format!("new {name:?}"), &(want.stdout.clone() + &want.stderr), &got.stdout);
        assert_eq!(want.status, got.status, "new {name:?}");
        assert_eq!(tree(&a), tree(&b), "new {name:?}: the files differ");
    }
    // A name that exists already, and the wrong number of arguments.
    for args in [vec!["new", "hello"], vec!["new"], vec!["new", "a", "b"]] {
        let want = rust(&a, &args);
        let got = siqod(&b, &args);
        assert_same(&format!("{args:?}"), &(want.stdout.clone() + &want.stderr), &got.stdout);
        assert_eq!(want.status, got.status, "{args:?}");
    }
    assert!(tree(&a).iter().any(|(p, _)| p == "hello/src/main.sq"));
    let _ = std::fs::remove_dir_all(&dir);
}
