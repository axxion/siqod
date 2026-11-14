//! The command line of the compiler written in Siqod (`selfhost/`) against the Rust one: the same programs,
//! files and options go to `siq` and to `selfhost`, and what they print, their exit status and the files they
//! write must agree. Both print diagnostics, traps and errors on standard error and what a command is for on
//! standard output; where a test compares both streams at once, `rust_in_order` merges them the same way for both.

#![cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", target_os = "macos")))]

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
        dir.join("target").join(if cfg!(windows) { "siq.exe" } else { "siq" })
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
    if matches!(args.first(), Some(&("run" | "test" | "check" | "build" | "ctx" | "api" | "query" | "fix" | "lock" | "semver"))) {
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

/// Both streams of a `run` or `test` in one text: the diagnostics on standard error first, then standard output,
/// then the trap (`error: ...` and the functions it passed through).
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
    assert_same(&label, &rust_in_order(&want), &rust_in_order(&got));
    assert_same(&format!("{label} (standard output)"), &want.stdout, &got.stdout);
    assert_same(&format!("{label} (standard error)"), &want.stderr, &got.stderr);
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
    assert!(files.len() >= 19, "{} programs", files.len());
    let _ = std::fs::remove_dir_all(&dir);
}

/// `io.eprint` goes to standard error in both interpreters.
#[test]
fn run_in_siqod_writes_eprint_to_standard_error() {
    build();
    let dir = scratch("run-eprint");
    std::fs::write(dir.join("e.sq"), "print(1)\nio.eprint(\"to stderr {1 + 1}\")\nprint(3)\n").unwrap();
    for o in [rust(&dir, &["run", "e.sq"]), siqod(&dir, &["run", "e.sq"])] {
        assert_eq!((lines(&o.stdout), lines(&o.stderr), o.status), ("1\n3".to_string(), "to stderr 2".to_string(), 0));
    }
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
    let mut count = 0;
    for f in &files {
        same_run(&dir, f, &[], &[]);
        count += 1;
    }
    assert!(count >= 105, "{count} programs");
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
        assert_same(&format!("{cwd:?} {args:?}"), &rust_in_order(&want), &rust_in_order(&got));
        assert_eq!(want.status, got.status);
        assert_eq!(want.status, 0, "{}", want.stderr);
    }
    let got = siqod(&dir, &["run", "hello"]);
    assert_same("run hello", "hello, you\n42\n", &got.stdout);
    // No input at all.
    let want = rust(&dir, &["run"]);
    let got = siqod(&dir, &["run"]);
    assert_same("no input", &rust_in_order(&want), &rust_in_order(&got));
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
    let (w, g) = (without_times(&rust_in_order(&want)), without_times(&rust_in_order(&got)));
    assert_same(&label, &w, &g);
    assert_same(&format!("{label} (standard output)"), &without_times(&want.stdout), &without_times(&got.stdout));
    assert_same(&format!("{label} (standard error)"), &want.stderr, &got.stderr);
    assert_eq!(want.status, got.status, "{label}: the exit status differs\n{}", got.stdout);
    let _ = std::fs::remove_file(dir.join(&name));
}

/// `test std.net std.regex`: the tests inside library modules, which reach their private functions,
/// run in both compilers alike; a program using the modules does not get them.
#[test]
fn tests_of_library_modules_run_like_in_rust() {
    build();
    let dir = scratch("test-std");
    let args = ["test", "std.net", "std.regex"];
    let (want, got) = (rust(&dir, &args), siqod(&dir, &args));
    let (w, g) = (without_times(&rust_in_order(&want)), without_times(&rust_in_order(&got)));
    assert_same("test std.net std.regex", &w, &g);
    assert!(want.status == 0 && got.status == 0 && w.contains("std.net \"a DNS query") && w.contains("6 passed, 0 failed"), "{w}");
    std::fs::write(dir.join("u.sq"), "use std.net\nuse std.regex\ntest \"mine\" {\n    assert net.resolve(\"1.2.3.4\").is_ok()\n}\n").unwrap();
    for o in [rust(&dir, &["test", "u.sq"]), siqod(&dir, &["test", "u.sq"])] {
        assert!(o.stdout.contains("1 passed, 0 failed"), "{}", o.stdout);
    }
    let _ = std::fs::remove_dir_all(&dir);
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
    assert!(files.len() >= 12, "{} programs", files.len());
    // Several files in one run.
    let (a, b) = (manifest().join("tests/cli/test/basic.sq"), manifest().join("tests/cli/test/props_pass.sq"));
    std::fs::copy(&a, dir.join("basic.sq")).unwrap();
    std::fs::copy(&b, dir.join("props_pass.sq")).unwrap();
    let args = ["test", "basic.sq", "props_pass.sq"];
    let (want, got) = (rust(&dir, &args), siqod(&dir, &args));
    assert_same("test two files", &without_times(&rust_in_order(&want)), &without_times(&rust_in_order(&got)));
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
    assert_same("test selfhost", &without_times(&w), &without_times(&rust_in_order(&got)));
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
        assert_eq!(want.stdout.clone() + &want.stderr, got.stdout.clone() + &got.stderr, "explain {code}");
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
        assert_same(&format!("new {name:?}"), &(want.stdout.clone() + &want.stderr), &(got.stdout.clone() + &got.stderr));
        assert_eq!(want.status, got.status, "new {name:?}");
        assert_eq!(tree(&a), tree(&b), "new {name:?}: the files differ");
    }
    // A name that exists already, and the wrong number of arguments.
    for args in [vec!["new", "hello"], vec!["new"], vec!["new", "a", "b"]] {
        let want = rust(&a, &args);
        let got = siqod(&b, &args);
        assert_same(&format!("{args:?}"), &(want.stdout.clone() + &want.stderr), &(got.stdout.clone() + &got.stderr));
        assert_eq!(want.status, got.status, "{args:?}");
    }
    assert!(tree(&a).iter().any(|(p, _)| p == "hello/src/main.sq"));
    let _ = std::fs::remove_dir_all(&dir);
}

/// Both compilers run `args` in `dir`; the output (standard output and error in the order `selfhost` prints
/// them) and the status agree.
fn same_command(dir: &Path, args: &[&str]) -> Out {
    let want = rust(dir, args);
    let got = siqod(dir, args);
    let label = args.join(" ");
    assert_same(&label, &(want.stdout.clone() + &want.stderr), &(got.stdout.clone() + &got.stderr));
    assert_same(&format!("{label} (standard error)"), &want.stderr, &got.stderr);
    assert_eq!(want.status, got.status, "{label}: the exit status differs\n{}", got.stdout);
    want
}

fn programs_in(dirs: &[&str]) -> Vec<PathBuf> {
    let mut files = vec![];
    for d in dirs {
        sources(&manifest().join(d), &mut files);
    }
    files
}

/// `siq fix` on the broken programs of `tests/diag`: the text it produces, the summary line and the file it
/// writes are the same, with and without `--all` and `--dry-run`.
#[test]
fn fix_in_siqod_repairs_what_fix_in_rust_repairs() {
    build();
    let dir = scratch("fix");
    let (a, b) = (dir.join("rust"), dir.join("siqod"));
    std::fs::create_dir_all(&a).unwrap();
    std::fs::create_dir_all(&b).unwrap();
    let files = programs_in(&["tests/diag", "tests/cli/tools"]);
    let mut changed = 0;
    for f in &files {
        let text = std::fs::read_to_string(f).unwrap();
        for flags in [vec![], vec!["--all"], vec!["--dry-run"], vec!["--all", "--dry-run"]] {
            std::fs::write(a.join("case.sq"), &text).unwrap();
            std::fs::write(b.join("case.sq"), &text).unwrap();
            let mut args = vec!["fix"];
            args.extend(flags.iter());
            args.push("case.sq");
            let (want, got) = (rust(&a, &args), siqod(&b, &args));
            let label = format!("{} {}", f.file_name().unwrap().to_string_lossy(), args.join(" "));
            // Without a final newline the dry-run text of `siq` has none either; `selfhost` adds one.
            let mut printed = want.stdout.clone();
            if !printed.is_empty() && !printed.ends_with('\n') {
                printed.push('\n');
            }
            assert_same(&label, &(printed + &want.stderr), &(got.stdout.clone() + &got.stderr));
            assert_eq!(want.status, got.status, "{label}");
            let (ta, tb) = (std::fs::read_to_string(a.join("case.sq")).unwrap(), std::fs::read_to_string(b.join("case.sq")).unwrap());
            assert_eq!(ta, tb, "{label}: the files differ");
            if ta != text {
                changed += 1;
            }
        }
    }
    assert!(files.len() >= 90 && changed >= 40, "{} programs, {changed} rewritten", files.len());
    let _ = std::fs::remove_dir_all(&dir);
}

/// Names declared by the public API text: `fn`, `struct`, `enum`, `trait` items and `Type.method`.
fn api_names(api: &str) -> Vec<String> {
    let mut out = vec![];
    let mut owner: Option<String> = None;
    for line in api.lines() {
        if let Some(rest) = line.strip_prefix("impl ") {
            let head = rest.trim_end_matches(" {").trim_end_matches(" { ... }");
            owner = Some(head.rsplit(" for ").next().unwrap().split('[').next().unwrap().trim().to_string());
            continue;
        }
        if line == "}" {
            owner = None;
            continue;
        }
        let t = line.trim_start();
        for kw in ["pub fn ", "pub struct ", "pub enum ", "pub trait ", "pub const ", "pub type "] {
            if let Some(rest) = t.strip_prefix(kw) {
                let name: String = rest.chars().take_while(|c| c.is_alphanumeric() || *c == '_').collect();
                if !name.is_empty() {
                    out.push(match (&owner, line.starts_with("    ")) {
                        (Some(o), true) => format!("{o}.{name}"),
                        _ => name,
                    });
                }
            }
        }
    }
    out
}

#[test]
fn api_ctx_and_query_in_siqod_answer_like_the_ones_in_rust() {
    build();
    let dir = scratch("queries");
    let mut rng = 0x2545F4914F6CDD1Du64;
    let mut next = |n: usize| {
        rng ^= rng << 13;
        rng ^= rng >> 7;
        rng ^= rng << 17;
        (rng % n.max(1) as u64) as usize
    };
    let files = programs_in(&["tests/cli/tools", "../examples", "tests/lib", "tests/heap"]);
    let mut asked = 0;
    for f in files.iter().take(48) {
        let name = f.file_name().unwrap().to_string_lossy().to_string();
        let text = std::fs::read_to_string(f).unwrap().replace("\r\n", "\n");
        std::fs::write(dir.join(&name), &text).unwrap();
        let api = same_command(&dir, &["api", &name]);
        let names = api_names(&api.stdout);
        for _ in 0..5.min(names.len()) {
            let n = &names[next(names.len())];
            same_command(&dir, &["ctx", &name, n]);
            same_command(&dir, &["query", "callers", &name, n]);
            asked += 2;
        }
        same_command(&dir, &["ctx", &name, "nothing_like_this"]);
        let lines: Vec<&str> = text.lines().collect();
        for _ in 0..12 {
            let l = next(lines.len().max(1));
            let c = 1 + next(lines.get(l).map_or(1, |s| s.chars().count().max(1)));
            same_command(&dir, &["query", "type", &format!("{name}:{}:{c}", l + 1)]);
            asked += 1;
        }
        let _ = std::fs::remove_file(dir.join(&name));
    }
    // Library modules.
    for m in ["core", "io", "math", "fs", "env", "time", "json", "task", "prelude", "nothing"] {
        same_command(&dir, &["api", &format!("std.{m}")]);
    }
    for args in [vec!["ctx"], vec!["api"], vec!["query"], vec!["query", "type", "x"], vec!["query", "type", "x.sq:a:b"]] {
        same_command(&dir, &args);
    }
    assert!(asked >= 300, "{asked} questions");
    let _ = std::fs::remove_dir_all(&dir);
}

// ---------------------------------------------------------------- packages

const GREET_TOML: &str = "[package]\nname = \"greet\"\nversion = \"1.4.2\"\nedition = \"2027\"\n";
const GREET_LIB: &str = "/// Says hello.\npub fn hello(who: Str) -> Str {\n    \"hello, {who}\"\n}\npub fn loud(who: Str) -> Str !io {\n    print(\"hey\")\n    who\n}\n";
const APP_TOML: &str = "[package]\nname = \"app\"\nversion = \"0.3.0\"\nedition = \"2027\"\n\n[caps]\nallow = [\"io\"]\n\n[deps]\ngreet = { path = \"../greet\", caps = [\"io\"] }\n";
const APP_MAIN: &str = "use greet\nuse pkg.util\nprint(greet.hello(\"you\"))\nprint(\"{util.twice(4)}\")\n";
const APP_UTIL: &str = "pub fn twice(n: Int) -> Int {\n    n * 2\n}\n";

fn write(dir: &Path, path: &str, text: &str) {
    let at = dir.join(path);
    std::fs::create_dir_all(at.parent().unwrap()).unwrap();
    std::fs::write(at, text).unwrap();
}

/// A directory with the two packages `app` (which depends on `greet`) and `greet`.
fn two_packages(name: &str) -> PathBuf {
    let root = scratch(name);
    for (path, text) in [("greet/siq.toml", GREET_TOML), ("greet/src/lib.sq", GREET_LIB), ("app/siq.toml", APP_TOML), ("app/src/main.sq", APP_MAIN), ("app/src/util.sq", APP_UTIL)] {
        write(&root, path, text);
    }
    root
}

/// What `siq` printed, with the directories of the test written the way `selfhost` writes paths: relative to `app`.
fn relative(o: &Out, root: &Path) -> String {
    let abs = std::fs::canonicalize(root).unwrap().to_string_lossy().replace('\\', "/");
    let abs = abs.trim_start_matches("//?/").to_string();
    let s = (o.stdout.clone() + &o.stderr).replace('\\', "/").replace("//?/", "");
    s.replace(&format!("{abs}/app/"), "").replace(&format!("{abs}/"), "../")
}

/// The commands of a package, in both compilers on copies of the same files; outputs, statuses and `siq.lock` agree.
fn same_in_packages(label: &str, commands: &[&[&str]], setup: impl Fn(&Path)) {
    let (a_root, b_root) = (two_packages(&format!("{label}-rust")), two_packages(&format!("{label}-siqod")));
    setup(&a_root);
    setup(&b_root);
    let (a, b) = (a_root.join("app"), b_root.join("app"));
    for cmd in commands {
        let want = rust(&a, cmd);
        let got = siqod(&b, cmd);
        let l = format!("{label}: {}", cmd.join(" "));
        let w = relative(&want, &a_root);
        assert_same(&l, &w, &(got.stdout.clone() + &got.stderr).replace('\\', "/"));
        assert_eq!(want.status, got.status, "{l}\n{w}\n{}", got.stdout);
        for f in ["app/siq.lock", "greet/siq.lock"] {
            assert_eq!(std::fs::read_to_string(a_root.join(f)).ok(), std::fs::read_to_string(b_root.join(f)).ok(), "{l}: {f} differs");
        }
    }
    let _ = std::fs::remove_dir_all(&a_root);
    let _ = std::fs::remove_dir_all(&b_root);
}

#[test]
fn locks_and_versions_in_siqod_work_like_the_ones_in_rust() {
    build();
    same_in_packages("base", &[&["run"], &["lock"], &["lock", "--release"], &["semver"], &["check"]], |_| {});
    // The public API changes: an item added, one removed, one changed; with and without a version bump.
    let twice = "pub fn twice(n: Int) -> Int {\n    n * 2\n}\n";
    for (label, util, version) in [
        ("added-item", format!("{twice}pub fn thrice(n: Int) -> Int {{\n    n * 3\n}}\n"), "0.3.0"),
        ("added-item-bumped", format!("{twice}pub fn thrice(n: Int) -> Int {{\n    n * 3\n}}\n"), "0.3.1"),
        ("changed", "pub fn twice(n: Int, k: Int) -> Int {\n    n * k\n}\n".to_string(), "0.3.1"),
        ("changed-bumped", "pub fn twice(n: Int, k: Int) -> Int {\n    n * k\n}\n".to_string(), "0.4.0"),
        ("removed", "fn twice(n: Int) -> Int {\n    n * 2\n}\n".to_string(), "1.0.0"),
        ("removed-minor", "fn twice(n: Int) -> Int {\n    n * 2\n}\n".to_string(), "0.3.1"),
        ("methods", format!("{twice}pub struct P {{\n    pub x: Int\n}}\nimpl P {{\n    pub fn get(self) -> Int {{\n        self.x\n    }}\n}}\n"), "0.4.0"),
    ] {
        let (a_root, b_root) = (two_packages(&format!("{label}-rust")), two_packages(&format!("{label}-siqod")));
        // The release is made with the Rust compiler in both; then the package changes and both are asked.
        for root in [&a_root, &b_root] {
            assert_eq!(rust(&root.join("app"), &["lock", "--release"]).status, 0);
            write(root, "app/src/util.sq", &util);
            write(root, "app/siq.toml", &APP_TOML.replace("0.3.0", version));
        }
        let want = rust(&a_root.join("app"), &["semver"]);
        let got = siqod(&b_root.join("app"), &["semver"]);
        assert_same(label, &(want.stdout.clone() + &want.stderr), &(got.stdout.clone() + &got.stderr));
        assert_eq!(want.status, got.status, "{label}");
        // `lock --release` writes the lock the Rust one does.
        let (ra, rb) = (rust(&a_root.join("app"), &["lock", "--release"]), siqod(&b_root.join("app"), &["lock", "--release"]));
        assert_same(label, &(ra.stdout + &ra.stderr), &(rb.stdout + &rb.stderr));
        assert_eq!(std::fs::read_to_string(a_root.join("app/siq.lock")).unwrap(), std::fs::read_to_string(b_root.join("app/siq.lock")).unwrap(), "{label}");
        let _ = std::fs::remove_dir_all(&a_root);
        let _ = std::fs::remove_dir_all(&b_root);
    }
}

#[test]
fn package_problems_in_siqod_are_reported_like_the_ones_in_rust() {
    build();
    let cmds: &[&[&str]] = &[&["check"], &["run"]];
    // The lock catches a dependency that changed.
    same_in_packages("lock-then-run", &[&["run"], &["run"], &["lock"], &["run"]], |_| {});
    same_in_packages("tampered-dep", &[&["lock"], &["run"]], |root| write(root, "greet/src/lib.sq", &format!("{GREET_LIB}pub fn extra() -> Int {{\n    1\n}}\n")));
    same_in_packages("lock-with-wrong-hash", cmds, |root| write(root, "app/siq.lock", "dep greet 1.4.2 0000000000000000000000000000000000000000000000000000000000000000\n"));
    same_in_packages("lock-missing-dep", cmds, |root| write(root, "app/siq.lock", "# empty\n"));
    same_in_packages("lock-garbage", cmds, |root| write(root, "app/siq.lock", "nonsense\n"));
    same_in_packages("lock-bad-dep", cmds, |root| write(root, "app/siq.lock", "dep greet 1.4.2\n"));
    // Capabilities.
    same_in_packages("not-granted", cmds, |root| write(root, "app/siq.toml", &APP_TOML.replace(", caps = [\"io\"]", "")));
    same_in_packages("granted-too-much", cmds, |root| write(root, "app/siq.toml", &APP_TOML.replace("[\"io\"] }", "[\"io\", \"fs\"] }")));
    same_in_packages("grant-beyond-own", cmds, |root| write(root, "app/siq.toml", &APP_TOML.replace("allow = [\"io\"]", "allow = []")));
    same_in_packages("extern-in-dep", cmds, |root| write(root, "greet/src/lib.sq", &format!("{GREET_LIB}extern \"c\" {{\n    fn abs(n: I32) -> I32\n}}\n")));
    // Versions.
    same_in_packages("version-ok", cmds, |root| write(root, "app/siq.toml", &APP_TOML.replace("path = \"../greet\"", "path = \"../greet\", version = \"1.4\"")));
    same_in_packages("version-mismatch", cmds, |root| write(root, "app/siq.toml", &APP_TOML.replace("path = \"../greet\"", "path = \"../greet\", version = \"2\"")));
    same_in_packages("version-only", cmds, |root| write(root, "app/siq.toml", &APP_TOML.replace("{ path = \"../greet\", caps = [\"io\"] }", "\"1.4\"")));
    same_in_packages("version-bad", cmds, |root| write(root, "app/siq.toml", &APP_TOML.replace("path = \"../greet\"", "path = \"../greet\", version = \"1.x\"")));
    // Import cycles and missing modules.
    same_in_packages("cycle", cmds, |root| {
        write(root, "app/src/util.sq", "use pkg.other\npub fn twice(n: Int) -> Int {\n    other.back(n)\n}\n");
        write(root, "app/src/other.sq", "use pkg.util\npub fn back(n: Int) -> Int {\n    util.twice(n)\n}\n");
    });
    same_in_packages("long-cycle", cmds, |root| {
        write(root, "app/src/util.sq", "use pkg.a\npub fn twice(n: Int) -> Int {\n    a.f(n)\n}\n");
        write(root, "app/src/a.sq", "use pkg.b\npub fn f(n: Int) -> Int {\n    b.g(n)\n}\n");
        write(root, "app/src/b.sq", "use pkg.util\npub fn g(n: Int) -> Int {\n    util.twice(n)\n}\n");
    });
    same_in_packages("self-import", cmds, |root| write(root, "app/src/util.sq", "use pkg.util\npub fn twice(n: Int) -> Int {\n    n * 2\n}\n"));
    same_in_packages("missing-module", cmds, |root| write(root, "app/src/main.sq", &format!("use pkg.nothing\n{APP_MAIN}")));
    // Manifests.
    let head = "[package]\nname = \"app\"\nversion = \"0.3.0\"\nedition = \"2027\"\n";
    for (label, toml) in [
        ("no-edition", "[package]\nname = \"app\"\nversion = \"0.3.0\"\n".to_string()),
        ("bad-edition", head.replace("2027", "1999")),
        ("bad-version", head.replace("0.3.0", "0.3")),
        ("bad-name", head.replace("\"app\"", "\"App\"")),
        ("std-name", head.replace("\"app\"", "\"core\"")),
        ("unknown-key", format!("{head}flavor = \"x\"\n")),
        ("unknown-table", format!("{head}[extra]\nx = 1\n")),
        ("bad-cap", format!("{head}[caps]\nallow = [\"teleport\"]\n")),
        ("not-a-string", head.replace("\"app\"", "3")),
        ("no-package", "[caps]\nallow = []\n".to_string()),
        ("syntax", "[package\nname = \"app\"\n".to_string()),
        ("no-equals", "[package]\nname \"app\"\n".to_string()),
        ("twice", format!("{head}name = \"b\"\n")),
        ("dep-no-path", format!("{head}[deps]\ngreet = \"1\"\n")),
        ("dep-empty", format!("{head}[deps]\ngreet = {{}}\n")),
        ("dep-bad-setting", format!("{head}[deps]\ngreet = {{ path = \"../greet\", color = \"red\" }}\n")),
        ("dep-bad-name", format!("{head}[deps]\nstd = {{ path = \"../greet\" }}\n")),
        ("dep-missing-dir", format!("{head}[deps]\nghost = {{ path = \"../ghost\" }}\n")),
        ("dep-wrong-name", format!("{head}[deps]\nother = {{ path = \"../greet\" }}\n")),
        ("array-value", format!("{head}[caps]\nallow = [\"io\", 3]\n")),
        ("unterminated", format!("{head}[caps]\nallow = [\"io\n")),
        ("comments-and-spaces", "# my app\n[package]   # head\nname   =   \"app\"   # n\nversion = \"0.3.0\"\nedition=\"2027\"\n\n[caps]\nallow = [ \"io\" , ]\n".to_string()),
    ] {
        same_in_packages(label, cmds, |root| write(root, "app/siq.toml", &toml));
    }
    same_in_packages("dependency-cycle", cmds, |root| write(root, "greet/siq.toml", &format!("{GREET_TOML}\n[deps]\napp = {{ path = \"../app\" }}\n")));
    same_in_packages("two-roots", cmds, |root| {
        write(root, "other/greet/siq.toml", GREET_TOML);
        write(root, "other/greet/src/lib.sq", GREET_LIB);
        write(root, "mid/siq.toml", "[package]\nname = \"mid\"\nversion = \"0.1.0\"\nedition = \"2027\"\n[caps]\nallow = [\"io\"]\n[deps]\ngreet = { path = \"../other/greet\", caps = [\"io\"] }\n");
        write(root, "mid/src/lib.sq", "pub fn m() -> Int {\n    1\n}\n");
        write(root, "app/siq.toml", &APP_TOML.replace("[deps]\n", "[deps]\nmid = { path = \"../mid\" }\n"));
    });
}

// ---------------------------------------------------------------- the language server

use std::io::{BufRead, BufReader, Read, Write};
use std::process::{Child, ChildStdin, ChildStdout, Stdio};

/// A language server process, driven over standard input and output.
struct Server {
    child: Child,
    stdin: ChildStdin,
    out: BufReader<ChildStdout>,
}

impl Server {
    fn start(mut cmd: Command) -> Server {
        let mut child = cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
        let stdin = child.stdin.take().unwrap();
        let out = BufReader::new(child.stdout.take().unwrap());
        Server { child, stdin, out }
    }

    fn send(&mut self, body: &str) {
        write!(self.stdin, "Content-Length: {}\r\n\r\n{}", body.len(), body).unwrap();
        self.stdin.flush().unwrap();
    }

    fn read(&mut self) -> String {
        let mut length = 0;
        loop {
            let mut line = String::new();
            assert!(self.out.read_line(&mut line).unwrap() > 0, "the server ended");
            let line = line.trim_end();
            if line.is_empty() {
                break;
            }
            if let Some(n) = line.strip_prefix("Content-Length:") {
                length = n.trim().parse().unwrap();
            }
        }
        let mut body = vec![0; length];
        self.out.read_exact(&mut body).unwrap();
        String::from_utf8(body).unwrap()
    }
}

fn quote(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Both servers get the same messages; every reply must be the same text.
struct Pair {
    rust: Server,
    siqod: Server,
    next_id: i64,
    replies: usize,
}

impl Pair {
    fn start() -> Pair {
        let mut a = Command::new(env!("CARGO_BIN_EXE_siq"));
        a.arg("lsp");
        let mut b = Command::new(build());
        b.arg("lsp").arg("--std").arg(std_dir());
        Pair { rust: Server::start(a), siqod: Server::start(b), next_id: 1, replies: 0 }
    }

    fn both_send(&mut self, body: &str) {
        self.rust.send(body);
        self.siqod.send(body);
    }

    /// Read one message from each and compare them.
    fn same_reply(&mut self, what: &str) -> String {
        let (a, b) = (self.rust.read(), self.siqod.read());
        assert_eq!(a, b, "{what}: the replies differ");
        self.replies += 1;
        a
    }

    fn request(&mut self, method: &str, params: &str) -> String {
        let id = self.next_id;
        self.next_id += 1;
        self.both_send(&format!("{{\"jsonrpc\":\"2.0\",\"id\":{id},\"method\":\"{method}\",\"params\":{params}}}"));
        self.same_reply(&format!("{method} {params}"))
    }

    /// A notification after which each server publishes one message.
    fn notify_reply(&mut self, method: &str, params: &str) -> String {
        self.both_send(&format!("{{\"jsonrpc\":\"2.0\",\"method\":\"{method}\",\"params\":{params}}}"));
        self.same_reply(method)
    }

    fn notify(&mut self, method: &str, params: &str) {
        self.both_send(&format!("{{\"jsonrpc\":\"2.0\",\"method\":\"{method}\",\"params\":{params}}}"));
    }

    fn open(&mut self, uri: &str, text: &str) -> String {
        self.notify_reply("textDocument/didOpen", &format!("{{\"textDocument\":{{\"uri\":{},\"languageId\":\"siqod\",\"version\":1,\"text\":{}}}}}", quote(uri), quote(text)))
    }

    fn change(&mut self, uri: &str, text: &str) -> String {
        self.notify_reply("textDocument/didChange", &format!("{{\"textDocument\":{{\"uri\":{},\"version\":2}},\"contentChanges\":[{{\"text\":{}}}]}}", quote(uri), quote(text)))
    }

    fn at(&mut self, method: &str, uri: &str, line: u32, character: u32) -> String {
        self.request(method, &format!("{{\"textDocument\":{{\"uri\":{}}},\"position\":{{\"line\":{line},\"character\":{character}}}}}", quote(uri)))
    }

    fn finish(mut self, shutdown: bool) {
        if shutdown {
            self.request("shutdown", "null");
        }
        self.notify("exit", "null");
        let (a, b) = (self.rust.child.wait().unwrap(), self.siqod.child.wait().unwrap());
        assert_eq!(a.success(), b.success());
        assert_eq!(a.success(), shutdown);
    }
}

const LSP_PROJECT: &str = "use std.fs\nuse std.math\n\n/// A point.\nstruct Point {\n    x: Int\n    y: Int\n}\n\nenum Shape {\n    Dot\n    Circle(Float)\n}\n\nimpl Point {\n    fn norm(self) -> Int {\n        self.x + self.y\n    }\n}\n\nfn total(xs: List[Int]) -> Int {\n    xs.sum()\n}\n\npub fn main() !fs {\n    let p = Point { x: 1, y: 2 }\n    let n = p.norm()\n    let ys = [n, 3]\n    let _t = total(ys)\n    let _s = Shape.Dot\n    let _e = fs.exists(\"x\")\n    let _m = math.max(1, 2)\n}\n";

#[test]
fn the_language_server_in_siqod_answers_like_the_one_in_rust() {
    build();
    let mut c = Pair::start();
    let init = c.request("initialize", "{\"capabilities\":{}}");
    assert!(init.contains("\"hoverProvider\":true"), "{init}");
    c.notify("initialized", "{}");

    // Diagnostics, their fixes and edits, hover, formatting, closing, unknown requests.
    let uri = "file:///t.sq";
    let broken = "fn total(xs: List[Int]) -> Int {\n    xs.sum()\n}\npub fn main() {\n    let _t = totl([1, 2])\n}\n";
    let n = c.open(uri, broken);
    assert!(n.contains("E0200"), "{n}");
    let fixed = broken.replace("totl", "total");
    assert!(c.change(uri, &fixed).contains("\"diagnostics\":[]"));
    for (l, ch) in [(4, 13), (4, 5), (0, 3), (1, 6), (40, 0), (4, 1000), (2, 0)] {
        c.at("textDocument/hover", uri, l, ch);
    }
    c.open("file:///m.sq", "fn  f( ) ->Int{\n 1\n}\n");
    c.request("textDocument/formatting", "{\"textDocument\":{\"uri\":\"file:///m.sq\"},\"options\":{}}");
    c.open("file:///ok.sq", "fn f()->Int{\n1\n}\n");
    c.request("textDocument/formatting", "{\"textDocument\":{\"uri\":\"file:///ok.sq\"},\"options\":{}}");
    c.request("textDocument/formatting", "{\"textDocument\":{\"uri\":\"file:///nothing.sq\"},\"options\":{}}");
    c.notify_reply("textDocument/didClose", "{\"textDocument\":{\"uri\":\"file:///m.sq\"}}");
    c.request("textDocument/nonsense", "{}");
    c.request("textDocument/hover", "{}");
    // Syntax errors and positions in UTF-16 units.
    c.open("file:///u.sq", "pub fn main() {\n    let _s = \"\u{1F600}\" +\n}\n");
    c.open("file:///w.sq", "pub fn main() {\n    let _s = \"\u{e9}\u{1F600}x\"\n    let _t: Int = 1.5\n}\n");
    c.at("textDocument/hover", "file:///w.sq", 1, 16);
    c.at("textDocument/hover", "file:///w.sq", 2, 20);

    // Definitions and symbols.
    assert!(c.open("file:///p.sq", LSP_PROJECT).contains("\"diagnostics\":[]"));
    let p = "file:///p.sq";
    let line_of = |needle: &str| LSP_PROJECT.lines().position(|l| l.contains(needle)).unwrap() as u32;
    let call = line_of("let _t = total(ys)");
    let norm = line_of("let n = p.norm()");
    let lit = line_of("let p = Point");
    let exists = line_of("fs.exists");
    for (l, ch) in [(call, 15), (call, 21), (norm, 16), (lit, 14), (exists, 20), (exists, 24), (call, 4), (0, 0), (lit, 0)] {
        c.at("textDocument/definition", p, l, ch);
    }
    c.request("textDocument/documentSymbol", &format!("{{\"textDocument\":{{\"uri\":{}}}}}", quote(p)));

    // Code actions.
    let f = "file:///f.sq";
    let text = "fn total(xs: List[Int]) -> Int {\n    xs.sum()\n}\npub fn main() {\n    let _t = totl([1])\n    let unused = 1\n}\n";
    assert_eq!(c.open(f, text).matches("\"code\"").count(), 2);
    for (l1, c1, l2, c2) in [(4, 15, 4, 15), (0, 0, 7, 0), (5, 8, 5, 8), (1, 0, 1, 2), (3, 0, 3, 3)] {
        c.request("textDocument/codeAction", &format!("{{\"textDocument\":{{\"uri\":{}}},\"range\":{{\"start\":{{\"line\":{l1},\"character\":{c1}}},\"end\":{{\"line\":{l2},\"character\":{c2}}}}},\"context\":{{\"diagnostics\":[]}}}}", quote(f)));
    }

    // Completion of names and members: each step edits a fresh copy of the project.
    let cu = "file:///c.sq";
    c.open(cu, LSP_PROJECT);
    let line_in = |text: &str, needle: &str| text.lines().position(|l| l.contains(needle)).unwrap() as u32;
    for (from, to, col) in [
        ("let _e = fs.exists(\"x\")", "let _e = fs.re", 18),
        ("let _e = fs.exists(\"x\")", "let _e = fs.", 16),
        ("let _s = Shape.Dot", "let _s = Shape.", 19),
        ("let n = p.norm()", "let n = p.", 14),
        ("let n = p.norm()", "let n = p.no", 16),
        ("let _t = total(ys)", "let _t = ys.pu", 18),
        ("let _t = total(ys)", "let _t = ys.", 16),
        ("let _m = math.max(1, 2)", "let _m = math.", 18),
        ("let _m = math.max(1, 2)", "let _m = Point.", 19),
        ("let _m = math.max(1, 2)", "let _m = to", 14),
        ("let _m = math.max(1, 2)", "let _m = ", 13),
        ("let _m = math.max(1, 2)", "let _m = n.", 15),
    ] {
        let text = LSP_PROJECT.replace(from, to);
        c.change(cu, &text);
        c.at("textDocument/completion", cu, line_in(&text, to), col);
    }
    c.open("file:///n.sq", "use std.fs\nfn alpha() -> Int {\n    1\n}\npub fn main() {\n    let apple = alpha()\n    let _b = a\n}\n");
    c.at("textDocument/completion", "file:///n.sq", 6, 14);
    c.at("textDocument/completion", "file:///n.sq", 6, 0);
    assert!(c.replies > 60, "{} replies compared", c.replies);
    c.finish(true);
}

#[test]
fn the_language_server_in_siqod_exits_with_an_error_without_shutdown() {
    build();
    let mut c = Pair::start();
    c.request("initialize", "{}");
    c.open("file:///u.sq", "pub fn main() {\n    let _s = 1 +\n}\n");
    c.finish(false);
}

#[test]
fn errors_in_a_library_module_are_reported() {
    let exe = build();
    let dir = scratch("broken-std");
    let lib = dir.join("std");
    std::fs::create_dir_all(&lib).unwrap();
    for e in std::fs::read_dir(std_dir()).unwrap() {
        let p = e.unwrap().path();
        std::fs::copy(&p, lib.join(p.file_name().unwrap())).unwrap();
    }
    let csv = std::fs::read_to_string(std_dir().join("csv.sq")).unwrap();
    std::fs::write(dir.join("p.sq"), "use std.csv\npub fn main() {\n    print(csv.write([]))\n}\n").unwrap();
    // A syntax error, a type that does not exist, and a place passed `mut` and read in one call (the ownership
    // checks run over the library too, as in the Rust compiler).
    let exclusive = format!("{csv}fn shared(mut a:Str,b:Str){{\n}}\nfn both(){{\nvar s=\"a\"\ncsv.shared(mut s,s)\n}}\n");
    let line = csv.lines().count() + 5;
    for (broken, what) in [(csv.replacen("pub fn ", "pub fn (", 1), "csv.sq:4:".to_string()), (csv.replacen("Res[List[List[Str]],Str]", "Res[List[List[Nope]],Str]", 1), "csv.sq:4:".to_string()), (exclusive, format!("csv.sq:{line}:"))] {
        std::fs::write(lib.join("csv.sq"), broken).unwrap();
        let o = Command::new(&exe).current_dir(&dir).args(["check", "p.sq", "--std"]).arg(&lib).output().unwrap();
        let out = text(&o.stdout) + &text(&o.stderr);
        assert_ne!(o.status.code(), Some(0), "{out}");
        assert!(out.contains("error[E0217]: the standard library does not compile: ") && out.contains(&what), "{out}");
    }
}

/// `fmt` in place and with `--check`, on formatted, unformatted and broken files: what both print, their status
/// and the files they leave agree.
#[test]
fn fmt_in_siqod_formats_like_fmt_in_rust() {
    build();
    let dir = scratch("fmt");
    let (a, b) = (dir.join("rust"), dir.join("siqod"));
    std::fs::create_dir_all(&a).unwrap();
    std::fs::create_dir_all(&b).unwrap();
    let files = programs_in(&["../examples", "tests/diag", "tests/cli/tools", "tests/heap"]);
    let mut changed = 0;
    for f in &files {
        let text = std::fs::read_to_string(f).unwrap();
        // The same text with its layout spoiled: indentation and the blanks after commas gone.
        let spoiled = text.lines().map(|l| l.trim_start().replace(", ", ",")).collect::<Vec<_>>().join("\n") + "\n";
        for (variant, body) in [("as is", &text), ("spoiled", &spoiled)] {
            for flags in [vec!["--check"], vec![]] {
                std::fs::write(a.join("case.sq"), body).unwrap();
                std::fs::write(b.join("case.sq"), body).unwrap();
                let mut args = vec!["fmt"];
                args.extend(flags.iter());
                args.push("case.sq");
                let (want, got) = (rust(&a, &args), siqod(&b, &args));
                let label = format!("{} ({variant}) {}", f.file_name().unwrap().to_string_lossy(), args.join(" "));
                assert_same(&format!("{label} (standard output)"), &want.stdout, &got.stdout);
                assert_same(&format!("{label} (standard error)"), &want.stderr, &got.stderr);
                assert_eq!(want.status, got.status, "{label}");
                let (ta, tb) = (std::fs::read_to_string(a.join("case.sq")).unwrap(), std::fs::read_to_string(b.join("case.sq")).unwrap());
                assert_eq!(ta, tb, "{label}: the files differ");
                if ta != *body {
                    changed += 1;
                }
            }
        }
    }
    assert!(changed >= 20, "{changed} files formatted");
    // Several files, and one that does not exist.
    for args in [vec!["fmt", "x.sq", "y.sq"], vec!["fmt", "--check", "x.sq", "y.sq"], vec!["fmt", "x.sq", "missing.sq"]] {
        for d in [&a, &b] {
            std::fs::write(d.join("x.sq"), "fn main(){\nprint(1)\n}\n").unwrap();
            std::fs::write(d.join("y.sq"), "fn main() {\n    print(2)\n}\n").unwrap();
        }
        same_command_files(&a, &b, &args, &["x.sq", "y.sq"]);
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// `args` in `a` (Rust) and `b` (Siqod): the same output on each stream, the same status, the same `files`.
fn same_command_files(a: &Path, b: &Path, args: &[&str], files: &[&str]) {
    let (want, got) = (rust(a, args), siqod(b, args));
    let label = args.join(" ");
    assert_same(&format!("{label} (standard output)"), &want.stdout, &got.stdout);
    assert_same(&format!("{label} (standard error)"), &without_system_words(&want.stderr), &got.stderr);
    assert_eq!(want.status, got.status, "{label}");
    for f in files {
        assert_eq!(std::fs::read_to_string(a.join(f)).ok(), std::fs::read_to_string(b.join(f)).ok(), "{label}: {f} differs");
    }
}

/// `error: cannot read `x`: <what the system says>` as the Siqod compiler prints it, without the system's words.
fn without_system_words(s: &str) -> String {
    s.lines().map(|l| if l.starts_with("error: cannot read `") { l.split("`:").next().unwrap().to_string() + "`" } else { l.to_string() }).collect::<Vec<_>>().join("\n")
}

/// `version`, `help`, no command at all, a command that does not exist, and missing or wrong arguments.
#[test]
fn the_command_line_of_siqod_answers_like_the_one_of_rust() {
    build();
    let dir = scratch("usage");
    std::fs::write(dir.join("x.sq"), "print(1)\n").unwrap();
    for args in [vec![], vec!["version"], vec!["--version"], vec!["-V"], vec!["help"], vec!["--help"], vec!["-h"], vec!["bogus"], vec!["sir"], vec!["lex"], vec!["run", "--opt=nonsense", "x.sq"]] {
        let (want, got) = (rust(&dir, &args), siqod(&dir, &args));
        let label = format!("{args:?}");
        assert_eq!(want.stdout, got.stdout, "{label} (standard output)");
        assert_eq!(want.stderr, got.stderr, "{label} (standard error)");
        assert_eq!(want.status, got.status, "{label}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// The developer dumps in the spelling of `siq` (`siq sir FILE --lowered`, without a library directory): the same
/// text as the Rust ones, on programs of the repository.
#[test]
fn dumps_in_siqod_print_what_the_dumps_in_rust_print() {
    let exe = build();
    let mut files = programs_in(&["../examples", "tests/heap"]);
    files.extend(programs_in(&["tests/lib"]).into_iter().filter(|f| f.file_name().unwrap().to_string_lossy().starts_with("task")).take(4));
    let commands: &[&[&str]] = &[&["sir"], &["sir", "--lowered"], &["sir", "--lowered", "--rc"], &["sir", "--async"], &["sir", "--no-opt"], &["code"], &["code", "--rt"], &["lex"], &["resolve"], &["types"], &["typeck"], &["effects"], &["ownership"]];
    let mut compared = 0;
    for f in &files {
        let path = f.to_string_lossy().replace('\\', "/");
        for c in commands {
            let mut args = vec![c[0], path.as_str()];
            args.extend_from_slice(&c[1..]);
            let want = rust(&manifest(), &args);
            if want.status != 0 {
                continue;
            }
            let got = finish({
                let mut cmd = Command::new(&exe);
                cmd.current_dir(manifest()).args(&args);
                cmd
            });
            let label = args.join(" ");
            assert!(want.stdout == got.stdout, "{label}: the dumps differ\n{}", first_difference(&want.stdout, &got.stdout));
            assert_eq!(want.status, got.status, "{label}");
            compared += 1;
        }
    }
    assert!(compared >= 300, "{compared} dumps compared");
}

/// The library inside the Siqod compiler (`selfhost/src/stdsrc.sq`) is `compiler/std` as it is now: run
/// `selfhost stdsrc compiler/std selfhost/src/stdsrc.sq` after changing the library. Without `--std` the compiler
/// uses it.
#[test]
fn the_library_inside_the_siqod_compiler_is_current() {
    let exe = build();
    let dir = scratch("stdsrc");
    let out = dir.join("stdsrc.sq");
    let o = Command::new(&exe).arg("stdsrc").arg(std_dir()).arg(&out).output().unwrap();
    assert!(o.status.success(), "{}", text(&o.stderr));
    let want = std::fs::read_to_string(&out).unwrap();
    let have = std::fs::read_to_string(manifest().join("../selfhost/src/stdsrc.sq")).unwrap().replace("\r\n", "\n");
    assert!(want == have, "selfhost/src/stdsrc.sq is not the library in compiler/std; run `selfhost stdsrc compiler/std selfhost/src/stdsrc.sq`");
    // No `--std`: the library comes from inside the compiler, in any directory.
    std::fs::write(dir.join("m.sq"), "use std.math\nuse std.json\nprint(math.sqrt(16.0))\nprint(json.parse(\"[1, 2]\").is_ok())\ntest \"t\" {\n    assert math.sqrt(4.0) == 2.0\n}\n").unwrap();
    for args in [&["run", "m.sq"][..], &["check", "m.sq"], &["test", "m.sq"], &["api", "std.csv"]] {
        let want = rust(&dir, args);
        let got = finish({
            let mut cmd = Command::new(&exe);
            cmd.current_dir(&dir).args(args);
            cmd
        });
        assert_same(&format!("{args:?} (standard output)"), &without_times(&want.stdout), &without_times(&got.stdout));
        assert_same(&format!("{args:?} (standard error)"), &want.stderr, &got.stderr);
        assert_eq!(want.status, got.status, "{args:?}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// On Linux and macOS, `build` writes executables that can be run (SH.9d).
#[cfg(unix)]
#[test]
fn executables_built_by_siqod_can_be_run() {
    use std::os::unix::fs::PermissionsExt;
    let exe = build();
    let dir = scratch("exec-bit");
    std::fs::write(dir.join("hi.sq"), "print(\"hi\")\n").unwrap();
    let o = Command::new(&exe).current_dir(&dir).args(["build", "hi.sq", "-o", "it's here"]).output().unwrap();
    assert!(o.status.success(), "{}", text(&o.stderr));
    let file = dir.join("it's here");
    assert_eq!(std::fs::metadata(&file).unwrap().permissions().mode() & 0o777, 0o755);
    let run = Command::new(&file).output().unwrap();
    assert_eq!(text(&run.stdout), "hi\n");
    let _ = std::fs::remove_dir_all(&dir);
}
