//! The command line of the compiler of record against recorded outputs (`tests/expect/cli/*.txt`): `run` and
//! `test` on the programs of the repository, `fix`, `fmt`, `ctx`, `api`, `query`, `explain`, `new`, `lock`,
//! `semver`, the problems of packages and a language server conversation. Each command's standard output, standard
//! error and exit status (and the files it writes) must be what was recorded; the directories of the test are
//! written `$DIR`. `SIQ_BLESS=1 cargo test --release --test cli` records the outputs of the compiler under test.

#![cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]

mod common;

use common::record::{Recording, without_dirs};
use std::path::{Path, PathBuf};
use std::process::Command;

fn manifest() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn std_dir() -> PathBuf {
    manifest().join("std")
}

struct Out {
    stdout: String,
    stderr: String,
    status: i32,
}

fn text(b: &[u8]) -> String {
    String::from_utf8_lossy(b).replace("\r\n", "\n")
}

/// A program of the repository that hangs fails its test instead of the suite (`common::output_within`, `SIQ_TEST_LIMIT`).
fn finish(mut cmd: Command) -> Out {
    let o = common::output_within(&mut cmd).unwrap();
    Out { stdout: text(&o.stdout), stderr: text(&o.stderr), status: o.status.code().unwrap_or(-1) }
}

/// The compiler under test with `args` in `dir`.
fn siq(dir: &Path, args: &[&str]) -> Out {
    let mut cmd = Command::new(common::siq());
    cmd.current_dir(dir).args(args).env("SIQOD_CLI_TEST", "present").env("SIQ_CACHE_DIR", common::cache_dir());
    finish(cmd)
}

/// A command's output as it is recorded: the status, then each stream that printed something.
fn shown(o: &Out) -> String {
    let mut s = format!("status {}\n", o.status);
    for (name, t) in [("standard output", &o.stdout), ("standard error", &o.stderr)] {
        if !t.is_empty() {
            s.push_str(&format!("-- {name}\n{t}"));
            if !t.ends_with('\n') {
                s.push_str("\n-- (no line break at the end)\n");
            }
        }
    }
    s
}

/// `shown` with the directory `dir` written `$DIR`.
fn shown_in(o: &Out, dir: &Path) -> String {
    without_dirs(&shown(o), &[(dir, "$DIR")])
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

fn programs_in(dirs: &[&str]) -> Vec<PathBuf> {
    let mut files = vec![];
    for d in dirs {
        sources(&manifest().join(d), &mut files);
    }
    files
}

fn scratch(name: &str) -> PathBuf {
    common::scratch(&format!("cli-{name}"))
}

fn name_of(file: &Path) -> String {
    file.file_name().unwrap().to_string_lossy().to_string()
}

/// The program's path below the repository, for labels.
fn rel(file: &Path) -> String {
    let root = std::fs::canonicalize(manifest().join("..")).unwrap();
    let f = std::fs::canonicalize(file).unwrap();
    f.strip_prefix(&root).unwrap().to_string_lossy().replace('\\', "/")
}

/// `run` of each file (copied into a directory of its own) with each variant of options and program arguments: output and status. The
/// programs are independent, so they run in parallel; the answers are compared in the order of the files.
fn record_runs(rec: &mut Recording, tag: &str, files: &[PathBuf], variants: &[(&[&str], &[&str])]) {
    let answers = common::parallel(files, |file| {
        let dir = scratch(tag);
        let name = name_of(file);
        std::fs::copy(file, dir.join(&name)).unwrap();
        let mut out = vec![];
        for (extra, program_args) in variants {
            let mut args = vec!["run", name.as_str()];
            args.extend_from_slice(extra);
            if !program_args.is_empty() {
                args.push("--");
                args.extend_from_slice(program_args);
            }
            let o = siq(&dir, &args);
            out.push((format!("{} {}", rel(file), args[2..].join(" ")).trim_end().to_string(), shown_in(&o, &dir)));
        }
        let _ = std::fs::remove_dir_all(&dir);
        out
    });
    for (label, shown) in answers.into_iter().flatten() {
        rec.check(&label, &shown);
    }
}

#[test]
fn run_prints_what_was_recorded_on_hand_written_programs() {
    let mut rec = Recording::open("cli/run_hand");
    let files = programs_in(&["tests/cli/run"]);
    record_runs(&mut rec, "run-hand", &files, &[(&[], &["x", "y z"]), (&["--no-opt"], &[])]);
    assert!(files.len() >= 19, "{} programs", files.len());
    rec.finish();
}

/// `io.eprint` goes to standard error.
#[test]
fn run_writes_eprint_to_standard_error() {
    let dir = scratch("run-eprint");
    std::fs::write(dir.join("e.sq"), "print(1)\nio.eprint(\"to stderr {1 + 1}\")\nprint(3)\n").unwrap();
    let o = siq(&dir, &["run", "e.sq"]);
    assert_eq!((o.stdout.as_str(), o.stderr.as_str(), o.status), ("1\n3\n", "to stderr 2\n", 0));
    let _ = std::fs::remove_dir_all(&dir);
}

/// Programs written for the compiler's other tests: heap values, the library, the optimizer, `comptime`.
#[test]
fn run_prints_what_was_recorded_on_the_programs_of_the_repository() {
    let mut rec = Recording::open("cli/run_repo");
    let files = programs_in(&["tests/heap", "tests/lib", "tests/opt", "tests/opt_traps", "tests/comptime", "tests/comptime_err"]);
    // A program that asks of the machine what it does not hold (a listen backlog above the system's limit: macOS keeps 128) is not run here.
    let (left, run): (Vec<PathBuf>, Vec<PathBuf>) = files.into_iter().partition(|f| common::left_out_here(f));
    for f in &left {
        rec.leave_out(&rel(f));
    }
    let files = run;
    record_runs(&mut rec, "run-repo", &files, &[(&[], &[])]);
    assert!(files.len() >= 105, "{} programs", files.len());
    rec.finish();
}

#[test]
fn run_runs_a_package_directory() {
    let mut rec = Recording::open("cli/run_package");
    let dir = scratch("run-package");
    let pkg = dir.join("hello");
    std::fs::create_dir_all(pkg.join("src")).unwrap();
    std::fs::write(pkg.join("siq.toml"), "[package]\nname = \"hello\"\nversion = \"0.1.0\"\nedition = \"2027\"\n").unwrap();
    std::fs::write(pkg.join("src/main.sq"), "use pkg.util\nprint(util.greet(\"you\"))\nprint(\"{util.twice(21)}\")\n").unwrap();
    std::fs::write(pkg.join("src/util.sq"), "pub fn greet(who:Str)->Str{\n\"hello, {who}\"\n}\npub fn twice(n:Int)->Int{\nn*2\n}\n").unwrap();
    // From the package directory, from below it, by naming the file and the directory, and without input.
    for (cwd, sub, args) in [(pkg.clone(), "hello", vec!["run"]), (pkg.join("src"), "hello/src", vec!["run"]), (dir.clone(), ".", vec!["run", "hello/src/main.sq"]), (dir.clone(), ".", vec!["run", "hello"]), (dir.clone(), ".", vec!["run"])] {
        let o = siq(&cwd, &args);
        rec.check(&format!("in {sub}: {}", args.join(" ")), &shown_in(&o, &dir));
    }
    assert_eq!(siq(&dir, &["run", "hello"]).stdout, "hello, you\n42\n");
    rec.finish();
    let _ = std::fs::remove_dir_all(&dir);
}

/// 9.745: `--` ends the options. For `run` the rest is the program's own arguments, with a file, a directory or nothing before it (in a package directory `siq run -- 3 16 0 18 44`
/// runs `src/main.sq` with those five); for `check` and `build` the rest is paths, so `--` itself is never read as a file.
#[test]
fn a_double_dash_ends_the_options_of_run_check_and_build() {
    let dir = scratch("double-dash");
    let pkg = dir.join("pk");
    std::fs::create_dir_all(pkg.join("src")).unwrap();
    std::fs::write(pkg.join("siq.toml"), "[package]\nname = \"pk\"\nversion = \"0.1.0\"\nedition = \"2027\"\n").unwrap();
    std::fs::write(pkg.join("src/main.sq"), "use std.env\nfn main() !io !env {\n    io.print(env.args().join(\",\"))\n}\n").unwrap();
    for (cwd, args) in [
        (pkg.clone(), vec!["run", "--", "3", "16", "0", "18", "44"]),
        (pkg.join("src"), vec!["run", "--", "3", "16", "0", "18", "44"]),
        (pkg.clone(), vec!["run", ".", "--", "3", "16", "0", "18", "44"]),
        (dir.clone(), vec!["run", "pk/src/main.sq", "--", "3", "16", "0", "18", "44"]),
        (dir.clone(), vec!["run", "pk", "--", "3", "16", "0", "18", "44"]),
    ] {
        let o = siq(&cwd, &args);
        assert_eq!((o.status, o.stdout.as_str()), (0, "3,16,0,18,44\n"), "{args:?}: {}{}", o.stdout, o.stderr);
    }
    // `check` and `build` have no program arguments: what follows `--` is a path, and `--` is no file.
    let o = siq(&pkg, &["check", "--", "src/main.sq"]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    let o = siq(&pkg, &["check", "--", "src/none.sq"]);
    assert!(o.status != 0 && o.stderr.contains("cannot read `src/none.sq`") && !o.stderr.contains("`--`"), "{}{}", o.stdout, o.stderr);
    let o = siq(&pkg, &["build", "-o", "out.bin", "--", "src/main.sq"]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    assert!(pkg.join("out.bin").exists() || pkg.join("out.bin.exe").exists() || pkg.join("out.exe").exists(), "{}{}", o.stdout, o.stderr);
    let _ = std::fs::remove_dir_all(&dir);
}

/// The times a test run reports differ from run to run: `(12 us)` and `"micros":12` become `T` (the trace hash of a `--sim` line stays).
fn without_times(s: &str) -> String {
    let mut out = String::new();
    for line in s.lines() {
        let mut l = line.to_string();
        // `--sim` adds the trace hash after the time: `(100 seeds, 12 us, trace 3fa9c1d27be04e55)`; the time is masked, the hash is kept.
        let mut hash = String::new();
        if let Some(p) = l.rfind(" us, trace ") {
            hash = l[p + 3..].to_string();
            l = format!("{} us)", &l[..p]);
        }
        if l.ends_with(" us)")
            && let Some(open) = l.rfind('(')
        {
            let inner = &l[open + 1..l.len() - 4];
            let (cases, _) = inner.rsplit_once(", ").map_or(("", inner), |(c, t)| (c, t));
            let head = if inner.contains(", ") { format!("{cases}, ") } else { String::new() };
            l = format!("{}({head}T us)", &l[..open]);
        }
        if !hash.is_empty() {
            l = format!("{}{hash}", &l[..l.len() - 1]);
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

/// A test run as it is recorded: `shown`, without the times.
fn shown_test(o: &Out, dir: &Path) -> String {
    // `note: test ... is still running after 10 s` on standard error is a time as well: a slow machine prints it, a fast one does not.
    let kept = |l: &&str| !(l.starts_with("note: test \"") && l.contains(" is still running after "));
    let err: String = o.stderr.split_inclusive('\n').filter(kept).collect();
    let o = Out { status: o.status, stdout: o.stdout.clone(), stderr: err };
    without_times(&shown_in(&o, dir))
}

/// `test std.net std.regex`: the tests inside library modules, which reach their private functions; a program
/// using the modules does not get them.
#[test]
fn tests_of_library_modules_run() {
    let mut rec = Recording::open("cli/test_std");
    let dir = scratch("test-std");
    let o = siq(&dir, &["test", "std.net", "std.regex"]);
    assert!(o.status == 0 && o.stdout.contains("std.net \"a DNS query") && o.stdout.contains("21 passed, 0 failed"), "{}", o.stdout);
    rec.check("test std.net std.regex", &shown_test(&o, &dir));
    std::fs::write(dir.join("u.sq"), "use std.net\nuse std.regex\ntest \"mine\" {\n    assert net.resolve(\"1.2.3.4\").is_ok()\n}\n").unwrap();
    let o = siq(&dir, &["test", "u.sq"]);
    assert!(o.stdout.contains("1 passed, 0 failed"), "{}", o.stdout);
    rec.finish();
    let _ = std::fs::remove_dir_all(&dir);
}

/// `test std.crypto std.tls` (6.4): the S-box circuit against FIPS 197's table and GHASH against its definition, then
/// the protocol of `std.tls` against the RFC 8448 trace and the conformance checks of `slow/tls_conf.sq.in` (malformed and
/// misplaced records and messages, the alert each must get), which join a copy of `std/tls.sq` so that they reach the
/// private `Session`.
#[test]
fn crypto_and_tls_tests_of_the_library_run() {
    let dir = scratch("test-tls-conf");
    let o = siq(&dir, &["test", "std.crypto"]);
    assert!(o.status == 0 && o.stdout.contains("3 passed, 0 failed"), "{}{}", o.stdout, o.stderr);
    let copy = dir.join("std");
    std::fs::create_dir_all(&copy).unwrap();
    for e in std::fs::read_dir(std_dir()).unwrap() {
        let p = e.unwrap().path();
        if p.is_file() {
            std::fs::copy(&p, copy.join(p.file_name().unwrap())).unwrap();
        }
    }
    let mut tls = std::fs::read_to_string(copy.join("tls.sq")).unwrap();
    tls.push_str(&std::fs::read_to_string(manifest().join("tests/slow/tls_conf.sq.in")).unwrap());
    std::fs::write(copy.join("tls.sq"), tls).unwrap();
    let o = siq(&dir, &["test", "std.tls", "--std", &copy.to_string_lossy()]);
    assert!(o.status == 0 && o.stdout.contains("57 passed, 0 failed"), "{}{}", o.stdout, o.stderr);
    let _ = std::fs::remove_dir_all(&dir);
}

/// The corpus of certificate paths of `std.tls` (9.275): `slow/tls_certpath.sq.in` (made by `slow/tls_certpath_gen.py`: chains with name
/// constraints, policies, path lengths, key usages, dates, a wrong order, loops) joins a copy of `std/tls.sq`, a program that prints
/// `tls.cp_main()` is built against it and run natively (the interpreter needs a second for each case), and every category must
/// report no case wrong: each chain is accepted, or refused with the error the corpus names.
#[test]
fn certificate_paths_of_the_corpus_are_judged_as_expected() {
    let dir = scratch("certpath");
    let copy = dir.join("std");
    std::fs::create_dir_all(&copy).unwrap();
    for e in std::fs::read_dir(std_dir()).unwrap() {
        let p = e.unwrap().path();
        if p.is_file() {
            std::fs::copy(&p, copy.join(p.file_name().unwrap())).unwrap();
        }
    }
    let mut tls = std::fs::read_to_string(copy.join("tls.sq")).unwrap();
    tls.push_str(&std::fs::read_to_string(manifest().join("tests/slow/tls_certpath.sq.in")).unwrap());
    std::fs::write(copy.join("tls.sq"), tls).unwrap();
    std::fs::write(dir.join("drv.sq"), "use std.tls\nprint(tls.cp_main())\n").unwrap();
    let exe = if cfg!(windows) { "drv.exe" } else { "drv" };
    let o = siq(&dir, &["build", "drv.sq", "--std", &copy.to_string_lossy(), "-o", exe]);
    assert!(o.status == 0, "{}{}", o.stdout, o.stderr);
    let run = common::run_exe(&dir.join(exe), &[]);
    let stdout = text(&run.stdout);
    assert_eq!(run.status.code(), Some(0), "{}{}", stdout, text(&run.stderr));
    let lines: Vec<&str> = stdout.lines().filter(|l| !l.is_empty()).collect();
    let total = lines.last().copied().unwrap_or("");
    assert!(lines.iter().all(|l| l.ends_with(" 0 wrong")), "{}", stdout);
    assert!(lines.len() >= 10, "{}", stdout);
    let n: usize = total.strip_prefix("total ").and_then(|t| t.split(' ').next()).and_then(|t| t.parse().ok()).unwrap_or(0);
    assert!(n >= 200, "{total}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The text of a certificate time is digits and a final `Z`, nothing else (a time read with `.int()` of garbage was year 2000):
/// `slow/tls_time.sq.in` joins a copy of `std/tls.sq` and `tls.ct_main()` is run natively.
#[test]
fn certificate_times_are_digits_only() {
    let dir = scratch("certtime");
    let copy = dir.join("std");
    std::fs::create_dir_all(&copy).unwrap();
    for e in std::fs::read_dir(std_dir()).unwrap() {
        let p = e.unwrap().path();
        if p.is_file() {
            std::fs::copy(&p, copy.join(p.file_name().unwrap())).unwrap();
        }
    }
    let mut tls = std::fs::read_to_string(copy.join("tls.sq")).unwrap();
    tls.push_str(&std::fs::read_to_string(manifest().join("tests/slow/tls_time.sq.in")).unwrap());
    std::fs::write(copy.join("tls.sq"), tls).unwrap();
    std::fs::write(dir.join("drv.sq"), "use std.tls\nprint(tls.ct_main())\n").unwrap();
    let exe = if cfg!(windows) { "drv.exe" } else { "drv" };
    let o = siq(&dir, &["build", "drv.sq", "--std", &copy.to_string_lossy(), "-o", exe]);
    assert!(o.status == 0, "{}{}", o.stdout, o.stderr);
    let run = common::run_exe(&dir.join(exe), &[]);
    let stdout = text(&run.stdout);
    assert_eq!(run.status.code(), Some(0), "{}{}", stdout, text(&run.stderr));
    assert_eq!(stdout.trim(), "times wrong 0", "{}", stdout);
    let _ = std::fs::remove_dir_all(&dir);
}

/// The x509-limbo corpus of C2SP (9.439) through `verify_chain`: `slow/tls_limbo.sq.in` joins a copy of `std/tls.sq`, a program that prints
/// `tls.lb_main(path, false, "")` is built against it and run natively. The corpus is not in the repository (`limbo.json`, 41 MB, Apache-2.0):
/// `SIQ_LIMBO_JSON` names it, and the test is skipped with a message when that is not set or the file is not there. Every case of the kind
/// SERVER that the run covers must agree, or be one of the differences judged in the Log (`lb_known`), and none may be unexpected.
#[test]
fn x509_limbo_cases_are_judged_as_in_the_log() {
    let json = match std::env::var("SIQ_LIMBO_JSON") {
        Ok(p) if Path::new(&p).is_file() => p,
        _ => {
            eprintln!("skipped: SIQ_LIMBO_JSON does not name the x509-limbo limbo.json (it is not in the repository)");
            return;
        }
    };
    let dir = scratch("limbo");
    let copy = dir.join("std");
    std::fs::create_dir_all(&copy).unwrap();
    for e in std::fs::read_dir(std_dir()).unwrap() {
        let p = e.unwrap().path();
        if p.is_file() {
            std::fs::copy(&p, copy.join(p.file_name().unwrap())).unwrap();
        }
    }
    let mut tls = std::fs::read_to_string(copy.join("tls.sq")).unwrap();
    tls.push_str(&std::fs::read_to_string(manifest().join("tests/slow/tls_limbo.sq.in")).unwrap());
    std::fs::write(copy.join("tls.sq"), tls).unwrap();
    std::fs::write(
        dir.join("drv.sq"),
        "use std.env\nuse std.fs\nuse std.json\nuse std.tls\nprint(tls.lb_main(env.get(\"SIQ_LIMBO_JSON\").unwrap_or(\"\"), false, \"\"))\n",
    )
    .unwrap();
    let exe = if cfg!(windows) { "drv.exe" } else { "drv" };
    let o = siq(&dir, &["build", "drv.sq", "--std", &copy.to_string_lossy(), "-o", exe]);
    assert!(o.status == 0, "{}{}", o.stdout, o.stderr);
    let mut cmd = std::process::Command::new(dir.join(exe));
    cmd.env("SIQ_LIMBO_JSON", &json);
    let run = cmd.output().unwrap();
    let stdout = text(&run.stdout);
    assert_eq!(run.status.code(), Some(0), "{}{}", stdout, text(&run.stderr));
    let total = stdout.lines().rev().find(|l| l.starts_with("total ")).unwrap_or("");
    assert!(total.ends_with(", unexpected 0"), "{stdout}");
    let run_n: usize = total.split("run ").nth(1).and_then(|t| t.split(':').next()).and_then(|t| t.parse().ok()).unwrap_or(0);
    assert!(run_n >= 5000, "{total}");
    assert!(!stdout.contains("UNEXPECTED"), "{stdout}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn test_prints_what_was_recorded() {
    let mut rec = Recording::open("cli/test");
    let dir = scratch("test-hand");
    let mut files = programs_in(&["tests/cli/test", "../examples"]);
    files.sort_by_key(|f| rel(f));
    // The programs are independent: each in a directory of its own, eight at a time, the answers compared in the order of the files.
    let answers = common::parallel(&files, |f| {
        let own = scratch("test-hand");
        let name = name_of(f);
        std::fs::copy(f, own.join(&name)).unwrap();
        let mut out = vec![];
        for extra in [&[][..], &["--json"], &["--no-opt"]] {
            // `--no-save`: a failing property would leave its input for the next run here to replay (8.10).
            let mut args = vec!["test", name.as_str(), "--no-save"];
            args.extend_from_slice(extra);
            let o = siq(&own, &args);
            out.push((format!("{} {}", rel(f), extra.join(" ")).trim_end().to_string(), shown_test(&o, &own)));
        }
        let _ = std::fs::remove_dir_all(&own);
        out
    });
    for (label, shown) in answers.into_iter().flatten() {
        rec.check(&label, &shown);
    }
    assert!(files.len() >= 12, "{} programs", files.len());
    // Several files in one run.
    let (a, b) = (manifest().join("tests/cli/test/basic.sq"), manifest().join("tests/cli/test/props_pass.sq"));
    std::fs::copy(&a, dir.join("basic.sq")).unwrap();
    std::fs::copy(&b, dir.join("props_pass.sq")).unwrap();
    let o = siq(&dir, &["test", "basic.sq", "props_pass.sq"]);
    rec.check("test basic.sq props_pass.sq", &shown_test(&o, &dir));
    // 9.5: a failed test shows what it printed (also under `--sim`), a passing one only with `--show-output`.
    std::fs::copy(manifest().join("tests/cli/test/output.sq"), dir.join("output.sq")).unwrap();
    for extra in [&["--show-output"][..], &["--sim"], &["--sim", "--show-output", "--sim-runs", "3"], &["--jobs", "2", "--show-output"]] {
        let mut args = vec!["test", "output.sq"];
        args.extend_from_slice(extra);
        let o = siq(&dir, &args);
        rec.check(&format!("test output.sq {}", extra.join(" ")), &shown_test(&o, &dir));
    }
    rec.finish();
    let _ = std::fs::remove_dir_all(&dir);
}

/// The tests of the compiler written in Siqod run on its own interpreter.
#[test]
fn test_runs_the_tests_of_the_siqod_compiler() {
    let o = siq(&manifest().join("../selfhost"), &["test"]);
    assert!(o.status == 0 && o.stdout.contains(" passed, 0 failed"), "{}{}", o.stdout, o.stderr);
    let passed: usize = o.stdout.lines().find_map(|l| l.strip_suffix(" failed")).and_then(|l| l.split(' ').next()).and_then(|n| n.parse().ok()).unwrap_or(0);
    assert!(passed >= 5, "only {passed} tests ran:\n{}", o.stdout);
}

/// Every file below `dir`, relative, with its contents.
fn tree(dir: &Path) -> String {
    fn walk(base: &Path, dir: &Path, out: &mut String) {
        let Ok(rd) = std::fs::read_dir(dir) else { return };
        let mut entries: Vec<PathBuf> = rd.map(|e| e.unwrap().path()).collect();
        entries.sort();
        for p in entries {
            let rel = p.strip_prefix(base).unwrap().to_string_lossy().replace('\\', "/");
            if p.is_dir() {
                out.push_str(&format!("{rel}/\n"));
                walk(base, &p, out);
            } else {
                out.push_str(&format!("{rel}:\n{}", std::fs::read_to_string(&p).unwrap().replace("\r\n", "\n")));
            }
        }
    }
    let mut out = String::new();
    walk(dir, dir, &mut out);
    out
}

#[test]
fn explain_prints_what_was_recorded() {
    let mut rec = Recording::open("cli/explain");
    let dir = scratch("explain");
    let all = siq(&dir, &["explain"]);
    assert!(all.stdout.lines().count() > 90);
    rec.check("explain", &shown(&all));
    for code in all.stdout.lines().map(|l| l.split(' ').next().unwrap().to_string()).chain(["e0430".to_string(), "E9999".to_string(), "nonsense".to_string(), "".to_string()]) {
        rec.check(&format!("explain {code:?}"), &shown(&siq(&dir, &["explain", &code])));
    }
    rec.finish();
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn new_creates_what_was_recorded() {
    let mut rec = Recording::open("cli/new");
    let dir = scratch("new");
    let names = ["hello", "my_pkg2", "nested/deep/proj", "trailing/", "Bad", "1st", "has space", "std", "core", "pkg", "io", "x-y", "", "a.b", "two words/ok"];
    for name in names {
        let o = siq(&dir, &["new", name]);
        rec.check(&format!("new {name:?}"), &format!("{}{}", shown_in(&o, &dir), tree(&dir)));
    }
    // A name that exists already, and the wrong number of arguments.
    for args in [vec!["new", "hello"], vec!["new"], vec!["new", "a", "b"]] {
        let o = siq(&dir, &args);
        rec.check(&format!("{args:?}"), &format!("{}{}", shown_in(&o, &dir), tree(&dir)));
    }
    assert!(dir.join("hello/src/main.sq").exists());
    rec.finish();
    let _ = std::fs::remove_dir_all(&dir);
}

/// `siq fix` on the broken programs of `tests/diag`: the text it produces, the summary line and the file it
/// writes, with and without `--all` and `--dry-run`.
#[test]
fn fix_repairs_what_was_recorded() {
    let mut rec = Recording::open("cli/fix");
    let dir = scratch("fix");
    let files = programs_in(&["tests/diag", "tests/cli/tools"]);
    // The programs are independent: each in a directory of its own, eight at a time, the answers compared in the order of the files.
    let answers = common::parallel(&files, |f| {
        let own = scratch("fix");
        let text = std::fs::read_to_string(f).unwrap().replace("\r\n", "\n");
        let mut out = vec![];
        for flags in [vec![], vec!["--all"], vec!["--dry-run"], vec!["--all", "--dry-run"]] {
            std::fs::write(own.join("case.sq"), &text).unwrap();
            let mut args = vec!["fix"];
            args.extend(flags.iter());
            args.push("case.sq");
            let o = siq(&own, &args);
            let after = std::fs::read_to_string(own.join("case.sq")).unwrap();
            let (file, was_changed) = if after == text { ("-- the file is unchanged\n".to_string(), false) } else { (format!("-- the file\n{after}"), true) };
            out.push((format!("{} {}", rel(f), args.join(" ")), format!("{}{file}", shown_in(&o, &own)), was_changed));
        }
        let _ = std::fs::remove_dir_all(&own);
        out
    });
    let mut changed = 0;
    for (label, shown, was_changed) in answers.into_iter().flatten() {
        changed += was_changed as usize;
        rec.check(&label, &shown);
    }
    assert!(files.len() >= 90 && changed >= 40, "{} programs, {changed} rewritten", files.len());
    rec.finish();
    let _ = std::fs::remove_dir_all(&dir);
}

/// The error codes `siq check` reports for the program, with how often each (one `error[CODE]` line each).
fn error_codes(o: &Out) -> Vec<String> {
    let mut codes: Vec<String> = o.stdout.lines().chain(o.stderr.lines()).filter_map(|l| l.strip_prefix("error[")).filter_map(|l| l.split(']').next()).map(str::to_string).collect();
    codes.sort();
    codes
}

/// A patch that `siq fix` applies must never make a program worse: on every broken program of `tests/diag`, the program
/// after `fix` has no error code that the original did not have, and no more errors; and `fix`
/// reaches a fixpoint (the file does not change any more) within three rounds, so it never oscillates.
#[test]
fn fix_never_makes_a_program_worse_and_converges() {
    let files = programs_in(&["tests/diag", "tests/cli/tools"]);
    let problems = common::parallel(&files, |f| {
        let own = scratch("fixlaw");
        let text = std::fs::read_to_string(f).unwrap().replace("
", "
");
        let mut bad = vec![];
        std::fs::write(own.join("case.sq"), &text).unwrap();
        let before = error_codes(&siq(&own, &["check", "case.sq"]));
        for flags in [vec![], vec!["--all"]] {
            std::fs::write(own.join("case.sq"), &text).unwrap();
            let mut args = vec!["fix"];
            args.extend(flags.iter());
            args.push("case.sq");
            let mut last = text.clone();
            let mut settled = false;
            for round in 1..=3 {
                siq(&own, &args);
                let now = std::fs::read_to_string(own.join("case.sq")).unwrap();
                let after = error_codes(&siq(&own, &["check", "case.sq"]));
                // (a guess, which `--all` adds, is a likely patch and may uncover other errors: only its convergence is held to the law)
                let safe = flags.is_empty();
                if let Some(new) = after.iter().find(|c| safe && !before.contains(c)) {
                    bad.push(format!("{} {}: round {round} makes a program with a new error {new}", rel(f), args.join(" ")));
                }
                if safe && after.len() > before.len() {
                    bad.push(format!("{} {}: round {round} leaves {} errors, there were {}", rel(f), args.join(" "), after.len(), before.len()));
                }
                if now == last {
                    settled = true;
                    break;
                }
                last = now;
            }
            if !settled {
                bad.push(format!("{} {}: still changing after three rounds", rel(f), args.join(" ")));
            }
        }
        let _ = std::fs::remove_dir_all(&own);
        bad
    });
    let bad: Vec<String> = problems.into_iter().flatten().collect();
    assert!(bad.is_empty(), "{}", bad.join("
"));
}

/// The first-contact bugs of 7.33, one program each: a name `_1` is snake_case, a function type may take a function type, and a
/// function that returns a closure is not charged for what the closure performs (its type says it).
#[test]
fn first_contact_programs_of_7_33() {
    let dir = scratch("first33");
    let check = |name: &str, src: &str| {
        std::fs::write(dir.join(name), src).unwrap();
        siq(&dir, &["check", name])
    };
    // `_1` and `_2x` are names for values left unused: no warning, no patch.
    let o = check("a.sq", "fn main() {
    let _1 = 5
    let _2x = 6
}
");
    let camel = check("camel.sq", "fn main() {
    let _otherValue = 7
}
");
    assert!(camel.stderr.contains("`_otherValue` should be snake_case: `_other_value`"), "{}", camel.stderr);
    assert!(!o.stderr.contains("W0009"), "a name that starts with an underscore and a digit is snake_case, and one with an underscore keeps it: {}", o.stderr);
    // A function type as a parameter of a function type, as a parameter and as a result.
    let nested = "fn wrap(mw: |Int, |Int| -> Int| -> Int, next: |Int| -> Int) -> Int {
    mw(1, next)
}

fn make() -> |Int, |Int| -> Int| -> Int {
    |a, n| n(a)
}

fn twice(f: |Int| -> |Int| -> Int) -> Int {
    f(1)(2)
}

fn main() {
    print(\"{wrap(|a, n| n(a), |x| x + 1)} {make()(1, |x| x)}\")
    print(\"{twice(|a| |b| a + b)}\")
}
";
    let o = check("nested.sq", nested);
    assert!(o.status == 0, "{}", o.stderr);
    let formatted = siq(&dir, &["fmt", "nested.sq"]);
    assert!(formatted.status == 0, "{}", formatted.stderr);
    let once = std::fs::read_to_string(dir.join("nested.sq")).unwrap();
    assert!(once.contains("mw:|Int,|Int|->Int|->Int"), "{once}");
    siq(&dir, &["fmt", "nested.sq"]);
    assert_eq!(std::fs::read_to_string(dir.join("nested.sq")).unwrap(), once, "fmt is not idempotent");
    let o = siq(&dir, &["run", "nested.sq"]);
    assert!(o.status == 0 && o.stdout.contains("2 1") && o.stdout.contains("3"), "{}{}", o.stdout, o.stderr);
    // A function that makes a closure does not perform what the closure performs; the closure's type carries it.
    let maker = "pub fn mk(h: |Int| -> Int !io) -> (|Int| -> Int !io) {
    |c| h(c)
}

pub fn mk2(h: |Int| -> Int !io !async) -> (|Int| -> Int !io !async) {
    if true {
        |c| h(c)
    } else {
        return |c| h(c) + 1
    }
}

fn main() !io !async {
    let f = mk(|x| x)
    print(\"{f(1)}\")
    let g = mk2(|x| x)
    print(\"{g(1)}\")
}
";
    let o = check("maker.sq", maker);
    assert!(o.status == 0, "{}", o.stderr);
    // `siq fix` takes a needless effect list off such a function and `check` stays quiet: no round trip.
    let listed = maker.replace("(|Int| -> Int !io) {", "(|Int| -> Int !io) !io !async {");
    std::fs::write(dir.join("listed.sq"), &listed).unwrap();
    let before = siq(&dir, &["check", "listed.sq"]);
    assert!(before.stderr.contains("W0006"), "{}", before.stderr);
    siq(&dir, &["fix", "listed.sq"]);
    let after = siq(&dir, &["check", "listed.sq"]);
    assert!(after.status == 0 && !after.stderr.contains("E0440"), "{}", after.stderr);
    // The closure is held to the list of its type.
    let bad = "pub fn bad(h: |Int| -> Int !io) -> (|Int| -> Int !fs) {
    |c| h(c)
}

fn main() {
}
";
    let o = check("bad.sq", bad);
    assert!(o.status != 0 && o.stderr.contains("E0488"), "{}", o.stderr);
    let _ = std::fs::remove_dir_all(&dir);
}

/// The packages of 7.33: a module that declares its own `use std.rand` sees it in code, `test`, `fuzz` and `with` (the imports of one
/// file are not those of `lib.sq`); a package module may have the name of a library module (the two are told apart by `pkg.` and
/// `std.`, and one file that imports both is told how to name them); the patch and the notes of the first-contact errors.
#[test]
fn first_contact_packages_of_7_33() {
    let dir = scratch("first33pkg");
    let write = |name: &str, text: &str| {
        let path = dir.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    };
    write("siq.toml", "[package]
name = \"demo\"
version = \"0.1.0\"
edition = \"2027\"
");
    write("src/lib.sq", "use pkg.limits
use pkg.compress

pub fn run() -> Int {
    limits.f() + compress.pack(1)
}

test \"run\" {
    assert run() > 0
}
");
    write(
        "src/limits.sq",
        "use std.rand
use std.time

pub fn f() -> Int {
    1
}

test \"seeded\" {
    with rand = rand.seeded(5) {
        let a = rand.int(0, 10)
        assert a >= 0
    }
}

test \"clock\" {
    with time = time.fixed(100) {
        assert 1 == 1
    }
}

fuzz \"never_fails\" (n: Int) {
    with rand = rand.seeded(n) {
        assert rand.int(0, 10) >= 0
    }
}
",
    );
    write("src/compress.sq", "use std.compress

pub fn pack(n: Int) -> Int {
    n + compress.gzip(Bytes.of([1, 2])).len()
}
");
    let o = siq(&dir, &["check"]);
    assert!(o.status == 0, "{}", o.stderr);
    let o = siq(&dir, &["test"]);
    assert!(o.status == 0 && o.stdout.contains("0 failed"), "{}{}", o.stdout, o.stderr);
    // One file that imports both modules of one name: the error says how to name them.
    write("src/lib.sq", "use pkg.compress
use std.compress

pub fn run() -> Int {
    compress.pack(1)
}
");
    let o = siq(&dir, &["check"]);
    assert!(o.status != 0 && o.stderr.contains("E0201") && o.stderr.contains("use std.compress as std_compress"), "{}", o.stderr);
    // A field read as an argument of a call that changes its owner: the note has the exact patch.
    write("e.sq", "struct Cpu {
    pc: Int
}

impl Cpu {
    fn fetch(mut self, at: Int) -> Int {
        self.pc += 1
        at
    }

    fn step(mut self) -> Int {
        self.fetch(self.pc)
    }
}

fn main() {
}
");
    let o = siq(&dir, &["check", "e.sq"]);
    assert!(o.stderr.contains("E0452") && o.stderr.contains("`let pc = self.pc`"), "{}", o.stderr);
    // `siq api` writes the header of a trait impl of the library as a reader would.
    let o = siq(&dir, &["api", "std.rational"]);
    assert!(o.stdout.contains("impl From[Int] for rational.Rat"), "{}", o.stdout);
    let _ = std::fs::remove_dir_all(&dir);
}

/// `std.template`: a run of `[` ends in the tag, so an array range or a nested list can come right before one.
#[test]
fn template_tag_opens_at_the_last_two_brackets() {
    let dir = scratch("template33");
    std::fs::write(dir.join("t.sq"), "use std.template

@derive(Json)
struct D {
    msb: Int
    name: Str
}

fn main() !io {
    let d = D { msb: 7, name: \"a\" }
    for t in [\"logic [[[msb]]:0] x;\", \"[[[[msb]]]]\", \"[[name]][[[msb]]]\", \"[['[[']][[name]]\", \"[x [[name]] y]\"] {
        match template.render(t, d) {
            ok(s) => print(s)
            err(e) => print(\"error {e}\")
        }
    }
}
").unwrap();
    let o = siq(&dir, &["run", "t.sq"]);
    assert_eq!(o.stdout, "logic [7:0] x;
[[7]]
a[7]
[[a
[x a y]
", "{}{}", o.stdout, o.stderr);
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
fn api_ctx_and_query_answer_what_was_recorded() {
    let mut rec = Recording::open("cli/queries");
    let dir = scratch("queries");
    let mut rng = 0x2545F4914F6CDD1Du64;
    let mut next = |n: usize| {
        rng ^= rng << 13;
        rng ^= rng >> 7;
        rng ^= rng << 17;
        (rng % n.max(1) as u64) as usize
    };
    let mut files = programs_in(&["tests/cli/tools", "../examples", "tests/lib", "tests/heap"]);
    // Only the first 51 files are asked about, and one generator draws the questions: the packages that `examples.rs` covers stay out,
    // so that adding them did not push recorded programs out of the window.
    let apart = ["chat", "forge", "ledger", "log_stats", "shop", "sprig", "static_site"].map(|p| manifest().join("../examples").join(p));
    files.retain(|f| !apart.iter().any(|d| f.starts_with(d)));
    let mut asked = 0;
    let ask = |rec: &mut Recording, args: &[&str]| {
        let o = siq(&dir, args);
        rec.check(&args.join(" "), &shown_in(&o, &dir));
        o
    };
    // The 51 files are independent: `api` of each (in a directory of its own) in parallel, then the questions drawn from the one
    // generator in the order of the files (as when they were asked one by one, so the recording is the same), asked in parallel, and
    // the answers compared in that order.
    let files: Vec<&PathBuf> = files.iter().take(51).collect();
    let prepared = common::parallel(&files, |f| {
        let name = name_of(f);
        let text = std::fs::read_to_string(f).unwrap().replace("\r\n", "\n");
        let own = scratch("queries");
        std::fs::write(own.join(&name), &text).unwrap();
        let api = siq(&own, &["api", &name]);
        (name, text, own, api)
    });
    let mut plans: Vec<Vec<Vec<String>>> = vec![];
    for (name, text, _, api) in &prepared {
        let names = api_names(&api.stdout);
        let mut qs: Vec<Vec<String>> = vec![];
        for _ in 0..5.min(names.len()) {
            let n = names[next(names.len())].clone();
            qs.push(vec!["ctx".into(), name.clone(), n.clone()]);
            qs.push(vec!["query".into(), "callers".into(), name.clone(), n]);
            asked += 2;
        }
        qs.push(vec!["ctx".into(), name.clone(), "nothing_like_this".into()]);
        let lines: Vec<&str> = text.lines().collect();
        for _ in 0..12 {
            let l = next(lines.len().max(1));
            let c = 1 + next(lines.get(l).map_or(1, |s| s.chars().count().max(1)));
            qs.push(vec!["query".into(), "type".into(), format!("{name}:{}:{c}", l + 1)]);
            asked += 1;
        }
        plans.push(qs);
    }
    let jobs: Vec<_> = plans.iter().zip(&prepared).collect();
    let answers = common::parallel(&jobs, |(qs, (_, _, own, _))| {
        qs.iter()
            .map(|q| {
                let args: Vec<&str> = q.iter().map(String::as_str).collect();
                (args.join(" "), shown_in(&siq(own, &args), own))
            })
            .collect::<Vec<_>>()
    });
    for ((name, _, own, api), answered) in prepared.iter().zip(answers) {
        rec.check(&format!("api {name}"), &shown_in(api, own));
        for (label, shown) in answered {
            rec.check(&label, &shown);
        }
        let _ = std::fs::remove_dir_all(own);
    }
    // Library modules.
    for m in ["core", "io", "math", "fs", "env", "time", "json", "task", "prelude", "nothing"] {
        ask(&mut rec, &["api", &format!("std.{m}")]);
    }
    for args in [vec!["ctx"], vec!["api"], vec!["query"], vec!["query", "type", "x"], vec!["query", "type", "x.sq:a:b"]] {
        ask(&mut rec, &args);
    }
    assert!(asked >= 300, "{asked} questions");
    rec.finish();
    let _ = std::fs::remove_dir_all(&dir);
}

/// `siq api std.MODULE` prints the methods of the public types of the module (its `impl` blocks) as it prints its functions, and
/// those a module adds to a type of the language.
#[test]
fn api_of_a_library_module_prints_the_methods_of_its_types() {
    let dir = scratch("api_methods");
    for (module, wanted) in [
        ("regex", vec!["impl regex.Regex {", "pub fn find(self,text:Str)->Opt[regex.Match]", "pub fn find_all(self,text:Str)->List[regex.Match]", "pub fn replace(self,text:Str,with_text:Str)->Str"]),
        ("net", vec!["impl net.Conn {", "pub fn read_line(", "impl net.Listener {", "pub fn accept(", "pub fn port("]),
        ("http", vec!["impl http.Server {", "pub fn next[e](", "pub fn serve[e](", "impl http.Response {", "pub fn text("]),
        ("task", vec!["impl task.Scope {", "pub fn spawn[T:Send,e](", "impl[T]task.Channel[T] {", "pub fn send(", "impl[T:Send]List[T] {"]),
        ("deque", vec!["impl[T]deque.Deque[T] {", "pub fn push_back("]),
    ] {
        let o = siq(&dir, &["api", &format!("std.{module}")]);
        assert_eq!(o.status, 0, "{module}: {}", o.stderr);
        for w in wanted {
            assert!(o.stdout.contains(w), "`siq api std.{module}` lacks `{w}`:
{}", o.stdout);
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// The public API of a large module is read by a model that pays for each word: every declaration stays, the documentation is left out,
/// and the last line says how to get it: one item by name, or `--full` for all of it. A short module is printed whole.
#[test]
fn api_of_a_large_module_is_short_and_full_on_request() {
    let dir = scratch("api_short");
    let short = siq(&dir, &["api", "std.fs"]);
    let full = siq(&dir, &["api", "std.fs", "--full"]);
    assert!(short.status == 0 && full.status == 0, "{}{}", short.stderr, full.stderr);
    assert!(short.stdout.len() * 10 < full.stdout.len() * 6, "{} of {} bytes", short.stdout.len(), full.stdout.len());
    let decls = |t: &str| t.lines().map(|l| l.trim().to_string()).filter(|l| !l.is_empty() && !l.starts_with("//")).collect::<Vec<_>>();
    assert_eq!(decls(&short.stdout), decls(&full.stdout), "a declaration went missing");
    let last = short.stdout.trim_end().lines().last().unwrap();
    assert!(last.contains("--full") && last.contains("std.fs.NAME"), "{}", short.stdout);
    assert!(short.stdout.len() < 6_000 && !short.stdout.contains("///"), "{} bytes", short.stdout.len());
    let one = siq(&dir, &["api", "std.fs.read_text"]);
    assert!(one.stdout.contains("///") && one.stdout.contains("NotUtf8"), "{}{}", one.stdout, one.stderr);
    let json = siq(&dir, &["api", "std.json"]);
    assert_eq!(json.stdout, siq(&dir, &["api", "std.json", "--full"]).stdout);
    let _ = std::fs::remove_dir_all(&dir);
}

/// `siq api std.Char` (and `std.Int`, `std.Str`, the other types of the language) prints the methods of the type, `std.Str.find` one of them; an
/// unknown name still lists the modules, an unknown item says where to look.
#[test]
fn api_of_a_type_name_prints_its_methods() {
    let dir = scratch("api_type_names");
    for ty in ["Char", "Int", "Str", "Float", "List", "Map", "Set", "Opt", "Res", "Bool"] {
        let o = siq(&dir, &["api", &format!("std.{ty}")]);
        assert_eq!(o.status, 0, "{ty}: {}", o.stderr);
        assert!(o.stdout.contains("impl") && o.stdout.contains(ty), "{ty}: {}", o.stdout);
    }
    let one = siq(&dir, &["api", "std.Str.find"]);
    assert!(one.status == 0 && one.stdout.contains("pub fn find(self,part:Str)->Opt[Int]") && !one.stdout.contains("fn trim"), "{}{}", one.stdout, one.stderr);
    let copy = siq(&dir, &["api", "std.fs.copy"]);
    assert!(copy.status == 0 && copy.stdout.contains("pub fn copy(") && !copy.stdout.contains("fn rename"), "{}{}", copy.stdout, copy.stderr);
    let method = siq(&dir, &["api", "std.fs.File.close"]);
    assert!(method.status == 0 && method.stdout.contains("fn close(") && !method.stdout.contains("fn read"), "{}{}", method.stdout, method.stderr);
    for (name, said) in [("std.Str.nope", "`siq api std.Str` lists what it has"), ("std.fs.nope", "`std.fs` has no public `nope`")] {
        let o = siq(&dir, &["api", name]);
        assert!(o.status == 1 && o.stderr.contains(said), "{name}: {}{}", o.stdout, o.stderr);
    }
    let o = siq(&dir, &["api", "std.nosuch"]);
    assert_eq!(o.status, 1);
    assert!(o.stderr.contains("no module `std.nosuch`; modules: core"), "{}", o.stderr);
    let o = siq(&dir, &["api", "std.core"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    assert!(o.stdout.contains("pub fn div_euclid(self,d:Int)->Int") && o.stdout.contains("pub fn rem_euclid(self,d:Int)->Int"), "{}", o.stdout);
    let _ = std::fs::remove_dir_all(&dir);
}

/// `siq api` of the one-file program `text`.
fn api_of_text(name: &str, text: &str) -> String {
    let dir = scratch(name);
    std::fs::write(dir.join("m.sq"), text).unwrap();
    let o = siq(&dir, &["api", "m.sq"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    let _ = std::fs::remove_dir_all(&dir);
    o.stdout
}

/// `pub(pkg)` is private to the package: it is no part of the public API, of a file or of a library module.
#[test]
fn api_leaves_out_what_is_private_to_the_package() {
    let out = api_of_text("api_pkg", "pub(pkg) fn inside() -> Int { 1 }
pub(pkg) struct Hidden {
    pub x: Int
}
impl Hidden {
    pub fn get(self) -> Int { self.x }
}
pub struct S {
    pub x: Int
}
impl S {
    pub(pkg) fn inner(self) -> Int { 1 }
    pub fn get(self) -> Int { self.x }
}
pub fn outside() -> Int { 2 }
");
    assert!(out.contains("pub fn outside") && out.contains("pub fn get"), "{out}");
    assert!(!out.contains("pub(pkg)") && !out.contains("inside") && !out.contains("Hidden"), "{out}");
    let dir = scratch("api_pkg_std");
    let io = siq(&dir, &["api", "std.io", "--full"]);
    assert!(io.status == 0 && !io.stdout.contains("pub(pkg)"), "{}{}", io.stdout, io.stderr);
    assert_eq!(siq(&dir, &["api", "std.io.is_fake"]).status, 1);
    let _ = std::fs::remove_dir_all(&dir);
}

/// The prelude is listed whole, not only what the program that asks happens to call.
#[test]
fn api_of_the_prelude_lists_its_functions() {
    let dir = scratch("api_prelude");
    let o = siq(&dir, &["api", "std.prelude"]);
    assert!(o.status == 0 && o.stdout.contains("pub fn print") && o.stdout.contains("pub fn gcd("), "{}{}", o.stdout, o.stderr);
    let one = siq(&dir, &["api", "std.prelude.print"]);
    assert!(one.status == 0 && one.stdout.contains("pub fn print") && !one.stdout.contains("fn gcd"), "{}{}", one.stdout, one.stderr);
    let _ = std::fs::remove_dir_all(&dir);
}

/// A `priv` field of the program's own struct is no part of its public API.
#[test]
fn api_of_a_file_leaves_out_private_fields() {
    let out = api_of_text("api_priv", "pub struct A {
    pub id: Int
    /// Do not tell.
    priv token: Str
}
pub struct B { pub id: Int, priv key: Str }
pub struct C {
    priv all: Int
}
");
    assert!(!out.contains("priv") && !out.contains("token") && !out.contains("key") && !out.contains("tell"), "{out}");
    assert!(out.matches("pub id: Int").count() == 2 && out.contains("pub struct C\n"), "{out}");
}

/// A type of the program named like one of an imported module does not take that module's methods.
#[test]
fn api_of_a_file_takes_no_impl_of_an_imported_type() {
    let out = api_of_text("api_collision", "use std.fs

pub struct File {
    pub id: Int
}
impl File {
    pub fn my_id(self) -> Int { self.id }
}
pub trait Tag {}
impl Tag for fs.File {}
");
    assert!(out.contains("fn my_id") && out.contains("impl Tag for fs.File { ... }"), "{out}");
    assert!(!out.contains("impl fs.File") && !out.contains("is_open"), "{out}");
}

/// A public trait implemented for a type the file or module does not declare is listed; one for a private type is not.
#[test]
fn api_lists_the_impls_of_a_trait_for_other_types() {
    let out = api_of_text("api_foreign_impl", "pub trait Tag {}
struct Own {
    x: Int
}
impl Tag for Int {}
impl Tag for Own {}
");
    assert!(out.contains("impl Tag for Int { ... }") && !out.contains("Own"), "{out}");
    let dir = scratch("api_foreign_std");
    let o = siq(&dir, &["api", "std.tensor", "--full"]);
    assert!(o.status == 0 && o.stdout.contains("impl Scalar for Float { ... }"), "{}{}", o.stdout, o.stderr);
    let _ = std::fs::remove_dir_all(&dir);
}

/// The `pub` functions of an `extern` block are part of the public API.
#[test]
fn api_lists_the_public_functions_of_an_extern_block() {
    let out = api_of_text("api_extern", "extern \"c\" {
    pub fn c_add(a: Int, b: Int) -> Int
    fn c_hidden(a: Int) -> Int
}
");
    assert!(out.contains("extern \"c\" {\n    pub fn c_add(a: Int, b: Int) -> Int\n}") && !out.contains("c_hidden"), "{out}");
}

/// A default method of a public trait shows its signature, not its body.
#[test]
fn api_leaves_out_the_default_bodies_of_a_trait() {
    let out = api_of_text("api_default_body", "pub trait Greeter {
    fn name(self) -> Str
    fn greet(self) -> Str {
        let n = self.name()
        \"hello \" + n
    }
}
");
    assert!(out.contains("fn name(self) -> Str\n") && out.contains("fn greet(self) -> Str { ... }"), "{out}");
    assert!(!out.contains("hello"), "{out}");
}

/// The head of an `impl` ends with its type, and the `impl` of a private trait is private.
#[test]
fn api_writes_the_head_of_an_impl_and_leaves_out_private_traits() {
    let out = api_of_text("api_impl_head", "pub struct Boxed {
    pub val: Int
}
trait Quiet {
    fn secret(self) -> Int
}
pub trait Marker {}
impl Boxed {
    // internal note
    pub fn get(self) -> Int { self.val }
}
impl Quiet for Boxed {
    fn secret(self) -> Int { self.val }
}
impl Marker for Boxed {}
");
    assert!(out.contains("impl Boxed {\n    pub fn get") && out.contains("impl Marker for Boxed { ... }"), "{out}");
    assert!(!out.contains("Quiet") && !out.contains("internal note") && !out.contains("Boxed {}"), "{out}");
}

/// A library that cannot be read is an error of `siq api`, with its exit status.
#[test]
fn api_of_an_unreadable_library_fails() {
    let dir = scratch("api_no_std");
    let o = siq(&dir, &["api", "std.fs", "--std", "no_such_dir"]);
    assert!(o.status == 1 && o.stderr.contains("cannot read the library module"), "{} {}{}", o.status, o.stdout, o.stderr);
    let _ = std::fs::remove_dir_all(&dir);
}

/// A name with a segment too many is no item.
#[test]
fn api_refuses_a_segment_after_the_method() {
    let dir = scratch("api_segments");
    for name in ["std.fs.File.close.extra", "std.Str.find.extra"] {
        let o = siq(&dir, &["api", name]);
        assert!(o.status == 1 && o.stdout.is_empty(), "{name}: {} {}{}", o.status, o.stdout, o.stderr);
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// 9.449: the E0405 fix (`mut ` at the call) still applies and the program runs; its record says what the fix lets the function do. 9.448: a
/// `}` lost in an unindented block gets no patch, not even from `fix --all` (the places that parse again change the program), and the
/// diagnostic is one record that counts the braces; a surplus `}` is still deleted.
#[test]
fn the_mut_fix_applies_and_a_lost_brace_gets_no_patch() {
    let dir = scratch("mut_and_brace_fix");
    let bump = "fn bump(mut p:Int)->Int{\np+=1\np\n}\nfn main(){\nvar x=1\nprint(bump(x))\nprint(x)\n}\n";
    std::fs::write(dir.join("bump.sq"), bump).unwrap();
    let o = siq(&dir, &["check", "bump.sq"]);
    assert!(o.stderr.contains("E0405") && o.stderr.contains("applying the fix lets the function change the caller's variable"), "{}", o.stderr);
    let o = siq(&dir, &["fix", "bump.sq"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    assert!(std::fs::read_to_string(dir.join("bump.sq")).unwrap().contains("bump(mut x)"));
    let o = siq(&dir, &["run", "bump.sq"]);
    assert_eq!((o.status, o.stdout.replace("\r\n", "\n")), (0, "2\n2\n".to_string()), "{}", o.stderr);
    // a chain of `else{ if ... }` blocks, nine deep, one `}` short
    let mut lines: Vec<String> = vec!["fn f(n:Int)->Int{".into(), "if n<0{".into(), "0".into()];
    for i in 1..=9 {
        lines.push("}else{".into());
        if i < 9 {
            lines.push(format!("if n<{}{{", i * 5));
            lines.push(i.to_string());
        } else {
            lines.push("99".into());
        }
    }
    for _ in 0..9 {
        lines.push("}".into());
    }
    lines.extend(["fn g()->Int{", "2", "}", "fn main(){", "print(f(3)+g())", "}"].map(String::from));
    let short = lines.join("\n") + "\n";
    std::fs::write(dir.join("short.sq"), &short).unwrap();
    let o = siq(&dir, &["check", "--json", "short.sq"]);
    assert_eq!(o.stdout.matches("\"code\":").count(), 1, "one record: {}", o.stdout);
    assert!(o.stdout.contains("\"code\":\"E0005\"") && o.stdout.contains("\"fix\":[]"), "{}", o.stdout);
    let o = siq(&dir, &["fix", "--all", "short.sq"]);
    assert_eq!(std::fs::read_to_string(dir.join("short.sq")).unwrap(), short, "fix --all changed a file whose lost brace has no place: {}{}", o.stdout, o.stderr);
    let _ = std::fs::remove_dir_all(&dir);
}

/// 9.512: a `;` before another statement on the line is a line break (one pass of `siq fix` gives a program that checks and means the
/// same, with no E0102 left), at the end of a line it goes; `&&` and `||` written without spaces get the spaces the words need.
#[test]
fn semicolons_and_tight_operators_are_repaired_in_one_pass() {
    let dir = scratch("semicolon_tight_fix");
    let src = "fn main(){\nvar a=0\nvar b=0\nlet x=1\nif x==1{a=x; b=2}\nlet c=3; let d=4\nlet e=5;\nlet s=\"x\"\nlet t=s==\"x\"||s==\"y\"\nlet u=s==\"x\"&&s==\"y\"\nif (t)||(u){\nprint(\"{a} {b} {c} {d} {e} {t} {u}\")\n}\n}\n";
    std::fs::write(dir.join("p.sq"), src).unwrap();
    let o = siq(&dir, &["check", "--json", "p.sq"]);
    assert!(!o.stdout.contains("E0102"), "one record per semicolon, no E0102: {}", o.stdout);
    let o = siq(&dir, &["fix", "p.sq"]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    assert!(o.stdout.contains("0 errors left") || o.stderr.contains("0 errors left"), "{}{}", o.stdout, o.stderr);
    let o = siq(&dir, &["run", "p.sq"]);
    assert_eq!((o.status, o.stdout.replace("\r\n", "\n")), (0, "1 2 3 4 5 true false\n".to_string()), "{}", o.stderr);
    let _ = std::fs::remove_dir_all(&dir);
}

/// 9.530 and 9.531: `for` walks a `Set` and a `Map` in key order (the interpreter and a native build agree), and a `main` that returns an `Int`
/// ends the program with that status (modulo 256) on both; `abs` of a `Float` is repaired to `x.abs()`.
#[test]
fn for_walks_sets_and_maps_and_main_returns_a_status() {
    let dir = scratch("for_set_map_status");
    let src = "fn main()->Int{\nvar st:Set[Int]=Set.new()\nst.insert(3)\nst.insert(1)\nfor x in st{\nprint(\"{x}\")\n}\nvar mm:Map[Str,Int]=Map.new()\nmm[\"b\"]=2\nmm[\"a\"]=1\nfor (k,v) in mm{\nprint(\"{k}={v}\")\n}\n300\n}\n";
    std::fs::write(dir.join("w.sq"), src).unwrap();
    let want = "1\n3\na=1\nb=2\n";
    let o = siq(&dir, &["run", "w.sq"]);
    assert_eq!((o.status, o.stdout.replace("\r\n", "\n")), (44, want.to_string()), "{}", o.stderr);
    let o = siq(&dir, &["build", "w.sq", "-o", "w.exe"]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    let r = common::run_exe(&dir.join("w.exe"), &[]);
    assert_eq!((r.status.code(), String::from_utf8_lossy(&r.stdout).replace("\r\n", "\n")), (Some(44), want.to_string()));
    // the same status on wasm, where there is a host to run it
    if Command::new("node").arg("--version").output().is_ok_and(|o| o.status.success()) {
        let o = siq(&dir, &["build", "w.sq", "--target", "wasm", "-o", "w.wasm"]);
        assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
        let host = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/wasm_node.mjs");
        let r = Command::new("node").arg("--no-warnings").arg(host).arg(dir.join("w.wasm")).output().unwrap();
        assert_eq!((r.status.code(), String::from_utf8_lossy(&r.stdout).replace("\r\n", "\n")), (Some(44), want.to_string()));
    }
    let abs = "fn main(){\nlet x=-2.5\nprint(abs(x))\nprint(abs(1.5-x))\n}\n";
    std::fs::write(dir.join("a.sq"), abs).unwrap();
    let o = siq(&dir, &["fix", "a.sq"]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    let fixed = std::fs::read_to_string(dir.join("a.sq")).unwrap();
    assert!(fixed.contains("x.abs()") && fixed.contains("(1.5-x).abs()"), "{fixed}");
    let o = siq(&dir, &["run", "a.sq"]);
    assert_eq!((o.status, o.stdout.replace("\r\n", "\n")), (0, "2.5\n4.0\n".to_string()), "{}", o.stderr);
    let _ = std::fs::remove_dir_all(&dir);
}

/// `siq fix` applies the patches of E0110 (angle brackets, also nested, and in a declaration), E0202 (`impl[T]`), E0428 (`@derive`
/// above a type inside a `Res`) and the interpolation of W0001, and the file checks afterwards.
#[test]
fn fix_applies_the_first_contact_patches() {
    let dir = scratch("first_contact_fix");
    let cases: [(&str, &str); 4] = [
        ("angle.sq", "fn parse(t: Str) -> Res<Int, Str> {
    ok(1)
}
fn pick(x: Opt<List<Int>>) -> Int {
    1
}
fn show<T>(x: T) -> Str {
    \"x\"
}
fn main() {
    print(\"{parse(\"a\").unwrap()} {pick(none)} {show(1)}\")
}
"),
        ("generic_impl.sq", "struct Pair[K, V] {
    k: K
    v: V
}
impl Pair[K, V] {
    fn key(self) -> K {
        self.k
    }
}
fn main() {
    print(\"{Pair { k: 1, v: 2 }.key()}\")
}
"),
        ("derive.sq", "enum Color {
    Red
    Green
}
fn main() {
    let r: Res[Color, Str] = ok(Color.Red)
    print(\"{r == ok(Color.Green)}\")
}
"),
        ("interp.sq", "enum Shape {
    Num(Int)
    Nothing
}
fn describe(s: Shape) -> Str {
    match s {
        Num(k) => \"k\"
        Nothing => \"none\"
    }
}
fn main() {
    print(describe(Num(2)))
}
"),
    ];
    for (name, body) in cases {
        std::fs::write(dir.join(name), body).unwrap();
        let o = siq(&dir, &["fix", "--all", name]);
        assert_eq!(o.status, 0, "{name}: {}{}", o.stdout, o.stderr);
        let c = siq(&dir, &["check", name]);
        assert_eq!(c.status, 0, "{name} after fix: {}{}", c.stdout, c.stderr);
        assert!(!c.stderr.contains("warning") && !c.stdout.contains("warning"), "{name} after fix: {}{}", c.stdout, c.stderr);
    }
    let angle = std::fs::read_to_string(dir.join("angle.sq")).unwrap();
    assert!(angle.contains("Res[Int,Str]") && angle.contains("Opt[List[Int]]") && angle.contains("show[T]"), "{angle}");
    let generic = std::fs::read_to_string(dir.join("generic_impl.sq")).unwrap();
    assert!(generic.contains("impl[K,V]"), "{generic}");
    let derive = std::fs::read_to_string(dir.join("derive.sq")).unwrap();
    assert!(derive.contains("@derive(Eq)"), "{derive}");
    let interp = std::fs::read_to_string(dir.join("interp.sq")).unwrap();
    assert!(interp.contains("\"{k}\""), "{interp}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A file with only warnings (`check` says ok) is formatted by `fmt`, and the warning text stays as it is written.
#[test]
fn fmt_formats_a_file_that_check_accepts_with_warnings() {
    let dir = scratch("fmt_warnings");
    let body = "fn  main( ){
print(\"{\"+\"x\")
print(\"a\\d\")
print(\"{}\")
}
";
    std::fs::write(dir.join("w.sq"), body).unwrap();
    let c = siq(&dir, &["check", "w.sq"]);
    assert_eq!(c.status, 0, "{}{}", c.stdout, c.stderr);
    assert!(c.stderr.contains("W0012") && c.stderr.contains("W0010") && c.stderr.contains("W0013"), "{}{}", c.stdout, c.stderr);
    let f = siq(&dir, &["fmt", "w.sq"]);
    assert_eq!(f.status, 0, "{}{}", f.stdout, f.stderr);
    let after = std::fs::read_to_string(dir.join("w.sq")).unwrap();
    assert_eq!(after, "fn main(){
print(\"{\"+\"x\")
print(\"a\\d\")
print(\"{}\")
}
");
    let again = siq(&dir, &["fmt", "--check", "w.sq"]);
    assert_eq!(again.status, 0, "{}{}", again.stdout, again.stderr);
    // A file with an error is still refused.
    std::fs::write(dir.join("e.sq"), "fn main( {
").unwrap();
    let e = siq(&dir, &["fmt", "e.sq"]);
    assert_eq!(e.status, 1, "{}{}", e.stdout, e.stderr);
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

/// The locks of both packages, as they are after a command.
fn locks(root: &Path) -> String {
    let mut s = String::new();
    for f in ["app/siq.lock", "greet/siq.lock"] {
        if let Ok(t) = std::fs::read_to_string(root.join(f)) {
            s.push_str(&format!("-- {f}\n{}", t.replace("\r\n", "\n")));
        }
    }
    s
}

/// The commands of a package, in `app`: outputs, statuses and the locks.
fn in_packages(rec: &mut Recording, label: &str, commands: &[&[&str]], setup: impl Fn(&Path)) {
    let root = two_packages(label);
    setup(&root);
    for cmd in commands {
        let o = siq(&root.join("app"), cmd);
        rec.check(&format!("{label}: {}", cmd.join(" ")), &format!("{}{}", without_dirs(&shown(&o), &[(&root, "$DIR")]), locks(&root)));
    }
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn locks_and_versions_work_as_recorded() {
    let mut rec = Recording::open("cli/locks");
    in_packages(&mut rec, "base", &[&["run"], &["lock"], &["lock", "--release"], &["semver"], &["check"]], |_| {});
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
        let root = two_packages(label);
        let app = root.join("app");
        // The release is made, then the package changes and is asked.
        assert_eq!(siq(&app, &["lock", "--release"]).status, 0);
        write(&root, "app/src/util.sq", &util);
        write(&root, "app/siq.toml", &APP_TOML.replace("0.3.0", version));
        for cmd in [&["semver"][..], &["lock", "--release"]] {
            let o = siq(&app, cmd);
            rec.check(&format!("{label}: {}", cmd.join(" ")), &format!("{}{}", without_dirs(&shown(&o), &[(&root, "$DIR")]), locks(&root)));
        }
        let _ = std::fs::remove_dir_all(&root);
    }
    rec.finish();
}

/// `siq test` in a package runs the tests of that package only; `--deps` (or `--all`) adds those of its dependencies, and `--list` follows the
/// same rule. A dependency edited, formatted or added needs no `siq lock`: the line in `siq.lock` is rewritten without a word.
#[test]
fn tests_are_the_packages_own_and_a_path_dependency_needs_no_lock_refresh() {
    let root = two_packages("test-deps");
    write(&root, "greet/src/lib.sq", &format!("{GREET_LIB}test \"greet says hello\" {{\n    assert hello(\"x\") == \"hello, x\"\n}}\n"));
    write(&root, "app/src/util.sq", &format!("{APP_UTIL}test \"twice\" {{\n    assert twice(2) == 4\n}}\n"));
    let app = root.join("app");
    let count = |args: &[&str]| {
        let o = siq(&app, args);
        assert_eq!(o.status, 0, "{args:?}: {}{}", o.stdout, o.stderr);
        o.stdout.replace("\r\n", "\n")
    };
    let own = count(&["test"]);
    assert!(own.contains("\"twice\"") && !own.contains("greet says hello") && own.contains("1 passed, 0 failed"), "{own}");
    for flag in ["--deps", "--all"] {
        let all = count(&["test", flag]);
        assert!(all.contains("\"twice\"") && all.contains("greet says hello") && all.contains("2 passed, 0 failed"), "{flag}: {all}");
    }
    let listed = count(&["test", "--list"]);
    assert!(listed.contains("\"twice\"") && !listed.contains("greet says hello"), "{listed}");
    assert!(count(&["test", "--list", "--deps"]).contains("greet says hello"));
    // The lock follows the dependency without a message.
    let before = std::fs::read_to_string(app.join("siq.lock")).unwrap();
    write(&root, "greet/src/lib.sq", &format!("{GREET_LIB}pub fn extra() -> Int {{
    1
}}
"));
    let o = siq(&app, &["check"]);
    assert_eq!((o.status, o.stderr.contains("siq.lock")), (0, false), "{}", o.stderr);
    assert_ne!(std::fs::read_to_string(app.join("siq.lock")).unwrap(), before);
    let o = siq(&root.join("greet"), &["fmt"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    let o = siq(&app, &["run"]);
    assert_eq!((o.status, o.stderr.contains("siq.lock")), (0, false), "{}", o.stderr);
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn package_problems_are_reported_as_recorded() {
    let mut owned = Recording::open("cli/package_problems");
    let rec = &mut owned;
    let cmds: &[&[&str]] = &[&["check"], &["run"]];
    // The lock catches a dependency that changed.
    in_packages(rec, "lock-then-run", &[&["run"], &["run"], &["lock"], &["run"]], |_| {});
    in_packages(rec, "tampered-dep", &[&["lock"], &["run"]], |root| write(root, "greet/src/lib.sq", &format!("{GREET_LIB}pub fn extra() -> Int {{\n    1\n}}\n")));
    in_packages(rec, "lock-with-wrong-hash", cmds, |root| write(root, "app/siq.lock", "dep greet 1.4.2 0000000000000000000000000000000000000000000000000000000000000000\n"));
    in_packages(rec, "lock-missing-dep", cmds, |root| write(root, "app/siq.lock", "# empty\n"));
    in_packages(rec, "lock-garbage", cmds, |root| write(root, "app/siq.lock", "nonsense\n"));
    in_packages(rec, "lock-bad-dep", cmds, |root| write(root, "app/siq.lock", "dep greet 1.4.2\n"));
    // Capabilities.
    in_packages(rec, "not-granted", cmds, |root| write(root, "app/siq.toml", &APP_TOML.replace(", caps = [\"io\"]", "")));
    in_packages(rec, "granted-too-much", cmds, |root| write(root, "app/siq.toml", &APP_TOML.replace("[\"io\"] }", "[\"io\", \"fs\"] }")));
    in_packages(rec, "grant-beyond-own", cmds, |root| write(root, "app/siq.toml", &APP_TOML.replace("allow = [\"io\"]", "allow = []")));
    in_packages(rec, "extern-in-dep", cmds, |root| write(root, "greet/src/lib.sq", &format!("{GREET_LIB}extern \"c\" {{\n    fn abs(n: I32) -> I32\n}}\n")));
    // Versions.
    in_packages(rec, "version-ok", cmds, |root| write(root, "app/siq.toml", &APP_TOML.replace("path = \"../greet\"", "path = \"../greet\", version = \"1.4\"")));
    in_packages(rec, "version-mismatch", cmds, |root| write(root, "app/siq.toml", &APP_TOML.replace("path = \"../greet\"", "path = \"../greet\", version = \"2\"")));
    in_packages(rec, "version-only", cmds, |root| write(root, "app/siq.toml", &APP_TOML.replace("{ path = \"../greet\", caps = [\"io\"] }", "\"1.4\"")));
    in_packages(rec, "version-bad", cmds, |root| write(root, "app/siq.toml", &APP_TOML.replace("path = \"../greet\"", "path = \"../greet\", version = \"1.x\"")));
    // Import cycles and missing modules.
    in_packages(rec, "cycle", cmds, |root| {
        write(root, "app/src/util.sq", "use pkg.other\npub fn twice(n: Int) -> Int {\n    other.back(n)\n}\n");
        write(root, "app/src/other.sq", "use pkg.util\npub fn back(n: Int) -> Int {\n    util.twice(n)\n}\n");
    });
    in_packages(rec, "long-cycle", cmds, |root| {
        write(root, "app/src/util.sq", "use pkg.a\npub fn twice(n: Int) -> Int {\n    a.f(n)\n}\n");
        write(root, "app/src/a.sq", "use pkg.b\npub fn f(n: Int) -> Int {\n    b.g(n)\n}\n");
        write(root, "app/src/b.sq", "use pkg.util\npub fn g(n: Int) -> Int {\n    util.twice(n)\n}\n");
    });
    in_packages(rec, "self-import", cmds, |root| write(root, "app/src/util.sq", "use pkg.util\npub fn twice(n: Int) -> Int {\n    n * 2\n}\n"));
    in_packages(rec, "missing-module", cmds, |root| write(root, "app/src/main.sq", &format!("use pkg.nothing\n{APP_MAIN}")));
    // Modules with errors: each is reported with its file.
    in_packages(rec, "module-syntax", cmds, |root| {
        write(root, "app/src/util.sq", "pub fn twice( {\n}\n");
        write(root, "app/src/other.sq", "fn x() {\n");
    });
    in_packages(rec, "module-semantic", cmds, |root| {
        write(root, "app/src/main.sq", &format!("use pkg.net.http\nuse pkg.missing.module\n{APP_MAIN}let unused = 1\nprint(http.get(\"a\"))\n"));
        write(root, "app/src/net/http.sq", "pub fn some() -> Int {\n    1\n}\npub fn get(s: Str) -> Str {\n    let get = 5\n    s\n}\n");
    });
    in_packages(rec, "module-types", cmds, |root| write(root, "app/src/util.sq", "pub fn twice(n: Int) -> Str {\n    n * 2\n}\nfn dead(a: Int) -> Int {\n    a + \"x\"\n}\n"));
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
        in_packages(rec, label, cmds, |root| write(root, "app/siq.toml", &toml));
    }
    in_packages(rec, "dependency-cycle", cmds, |root| write(root, "greet/siq.toml", &format!("{GREET_TOML}\n[deps]\napp = {{ path = \"../app\" }}\n")));
    in_packages(rec, "two-roots", cmds, |root| {
        write(root, "other/greet/siq.toml", GREET_TOML);
        write(root, "other/greet/src/lib.sq", GREET_LIB);
        write(root, "mid/siq.toml", "[package]\nname = \"mid\"\nversion = \"0.1.0\"\nedition = \"2027\"\n[caps]\nallow = [\"io\"]\n[deps]\ngreet = { path = \"../other/greet\", caps = [\"io\"] }\n");
        write(root, "mid/src/lib.sq", "pub fn m() -> Int {\n    1\n}\n");
        write(root, "app/siq.toml", &APP_TOML.replace("[deps]\n", "[deps]\nmid = { path = \"../mid\" }\n"));
    });
    owned.finish();
}

// ---------------------------------------------------------------- the language server

use std::io::{BufRead, BufReader, Read, Write};
use std::process::{Child, ChildStdin, ChildStdout, Stdio};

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

/// A language server process, driven over standard input and output; every reply is compared with the
/// recording.
struct Server {
    child: Child,
    stdin: ChildStdin,
    out: BufReader<ChildStdout>,
    rec: Recording,
    next_id: i64,
}

impl Server {
    fn start(recording: &str) -> Server {
        let mut child = Command::new(common::siq()).arg("lsp").stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
        let stdin = child.stdin.take().unwrap();
        let out = BufReader::new(child.stdout.take().unwrap());
        Server { child, stdin, out, rec: Recording::open(recording), next_id: 1 }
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

    /// Read one message and compare it.
    fn reply(&mut self, what: &str) -> String {
        let r = self.read();
        let n = self.rec.len() + 1;
        self.rec.check(&format!("{n:03} {what}"), &r);
        r
    }

    fn request(&mut self, method: &str, params: &str) -> String {
        let id = self.next_id;
        self.next_id += 1;
        self.send(&format!("{{\"jsonrpc\":\"2.0\",\"id\":{id},\"method\":\"{method}\",\"params\":{params}}}"));
        self.reply(&format!("{method} {params}"))
    }

    /// A notification after which the server publishes one message.
    fn notify_reply(&mut self, method: &str, params: &str) -> String {
        self.notify(method, params);
        self.reply(method)
    }

    fn notify(&mut self, method: &str, params: &str) {
        self.send(&format!("{{\"jsonrpc\":\"2.0\",\"method\":\"{method}\",\"params\":{params}}}"));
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

    fn finish(mut self, shutdown: bool) -> usize {
        if shutdown {
            self.request("shutdown", "null");
        }
        self.notify("exit", "null");
        let status = self.child.wait().unwrap();
        assert_eq!(status.success(), shutdown);
        let n = self.rec.len();
        self.rec.finish();
        n
    }
}

const LSP_PROJECT: &str = "use std.fs\nuse std.math\n\n/// A point.\nstruct Point {\n    x: Int\n    y: Int\n}\n\nenum Shape {\n    Dot\n    Circle(Float)\n}\n\nimpl Point {\n    fn norm(self) -> Int {\n        self.x + self.y\n    }\n}\n\nfn total(xs: List[Int]) -> Int {\n    xs.sum()\n}\n\npub fn main() !fs {\n    let p = Point { x: 1, y: 2 }\n    let n = p.norm()\n    let ys = [n, 3]\n    let _t = total(ys)\n    let _s = Shape.Dot\n    let _e = fs.exists(\"x\")\n    let _m = math.max(1, 2)\n}\n";

#[test]
fn the_language_server_answers_what_was_recorded() {
    let mut c = Server::start("cli/lsp");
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
    let replies = c.finish(true);
    assert!(replies > 60, "{replies} replies compared");
}

#[test]
fn the_language_server_exits_with_an_error_without_shutdown() {
    let mut c = Server::start("cli/lsp_no_shutdown");
    c.request("initialize", "{}");
    c.open("file:///u.sq", "pub fn main() {\n    let _s = 1 +\n}\n");
    c.finish(false);
}

#[test]
fn errors_in_a_library_module_are_reported() {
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
    // checks run over the library too).
    let exclusive = format!("{csv}fn shared(mut a:Str,b:Str){{\n}}\nfn both(){{\nvar s=\"a\"\ncsv.shared(mut s,s)\n}}\n");
    let line = csv.lines().count() + 5;
    for (broken, what) in [(csv.replacen("pub fn ", "pub fn (", 1), "csv.sq:4:".to_string()), (csv.replacen("Res[List[List[Str]],Str]", "Res[List[List[Nope]],Str]", 1), "csv.sq:4:".to_string()), (exclusive, format!("csv.sq:{line}:"))] {
        std::fs::write(lib.join("csv.sq"), broken).unwrap();
        let o = Command::new(common::siq()).current_dir(&dir).args(["check", "p.sq", "--std"]).arg(&lib).output().unwrap();
        let out = text(&o.stdout) + &text(&o.stderr);
        assert_ne!(o.status.code(), Some(0), "{out}");
        assert!(out.contains("error[E0217]: the standard library does not compile: ") && out.contains(&what), "{out}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// `fmt` in place and with `--check`, on formatted, unformatted and broken files: what it prints, its status and
/// the file it leaves.
#[test]
fn fmt_formats_as_recorded() {
    let mut rec = Recording::open("cli/fmt");
    let dir = scratch("fmt");
    let files = programs_in(&["../examples", "tests/diag", "tests/cli/tools", "tests/heap"]);
    let mut changed = 0;
    for f in &files {
        let text = std::fs::read_to_string(f).unwrap().replace("\r\n", "\n");
        // The same text with its layout spoiled: indentation and the blanks after commas gone.
        let spoiled = text.lines().map(|l| l.trim_start().replace(", ", ",")).collect::<Vec<_>>().join("\n") + "\n";
        for (variant, body) in [("as is", &text), ("spoiled", &spoiled)] {
            for flags in [vec!["--check"], vec![]] {
                std::fs::write(dir.join("case.sq"), body).unwrap();
                let mut args = vec!["fmt"];
                args.extend(flags.iter());
                args.push("case.sq");
                let o = siq(&dir, &args);
                let after = std::fs::read_to_string(dir.join("case.sq")).unwrap();
                let file = if after == *body {
                    "-- the file is unchanged\n".to_string()
                } else {
                    changed += 1;
                    format!("-- the file\n{after}")
                };
                rec.check(&format!("{} ({variant}) {}", rel(f), args.join(" ")), &format!("{}{file}", shown_in(&o, &dir)));
            }
        }
    }
    assert!(changed >= 20, "{changed} files formatted");
    // Several files, and one that does not exist.
    for args in [vec!["fmt", "x.sq", "y.sq"], vec!["fmt", "--check", "x.sq", "y.sq"], vec!["fmt", "x.sq", "missing.sq"]] {
        std::fs::write(dir.join("x.sq"), "fn main(){\nprint(1)\n}\n").unwrap();
        std::fs::write(dir.join("y.sq"), "fn main() {\n    print(2)\n}\n").unwrap();
        let o = siq(&dir, &args);
        let files: String = ["x.sq", "y.sq"].iter().map(|f| format!("-- {f}\n{}", std::fs::read_to_string(dir.join(f)).unwrap())).collect();
        rec.check(&args.join(" "), &format!("{}{files}", shown_in(&o, &dir)));
    }
    rec.finish();
    let _ = std::fs::remove_dir_all(&dir);
}

/// `version`, `help`, no command at all, a command that does not exist, and missing or wrong arguments.
#[test]
fn the_command_line_answers_as_recorded() {
    let mut rec = Recording::open("cli/usage");
    let dir = scratch("usage");
    std::fs::write(dir.join("x.sq"), "print(1)\n").unwrap();
    for args in [vec![], vec!["version"], vec!["--version"], vec!["-V"], vec!["help"], vec!["--help"], vec!["-h"], vec!["bogus"], vec!["sir"], vec!["lex"], vec!["run", "--opt=nonsense", "x.sq"], vec!["run", "--help"], vec!["new", "-h"], vec!["check", "--help"]] {
        rec.check(&format!("{args:?}"), &shown_in(&siq(&dir, &args), &dir));
    }
    rec.finish();
    let _ = std::fs::remove_dir_all(&dir);
}

/// `siq COMMAND --help` and `-h` print the usage of that command and end with status 0 (9.657: a model asks the command it is about to use;
/// `run --help` was read as a file, `new --help` was an unknown option).
#[test]
fn a_command_answers_help_with_its_own_usage() {
    let dir = scratch("command_help");
    for (command, line) in [("run", "siq run [file.sq]"), ("new", "siq new [--edition"), ("check", "siq check [--json"), ("test", "siq test [--json"), ("build", "siq build [file.sq]"), ("fmt", "siq fmt"), ("fix", "siq fix")] {
        for flag in ["--help", "-h"] {
            let o = siq(&dir, &[command, flag]);
            assert_eq!(o.status, 0, "{command} {flag}: {}{}", o.stdout, o.stderr);
            assert!(o.stdout.contains(line), "{command} {flag} does not show `{line}`:\n{}", o.stdout);
            assert!(!o.stdout.contains("siq lock"), "{command} {flag} shows the usage of other commands");
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// The developer dumps (`siq sir FILE --lowered`, `siq code`, `siq lex`, ...) work on the programs of the
/// repository: each ends with status 0 and prints something. (Their text is the compiler's internals; while the
/// Rust compiler was there, it was compared with its dumps.)
#[test]
fn the_dumps_work() {
    let mut files = programs_in(&["../examples", "tests/heap"]);
    files.extend(programs_in(&["tests/lib"]).into_iter().filter(|f| f.file_name().unwrap().to_string_lossy().starts_with("task")).take(4));
    let commands: &[&[&str]] = &[&["sir"], &["sir", "--lowered"], &["sir", "--lowered", "--rc"], &["sir", "--async"], &["sir", "--no-opt"], &["code"], &["code", "--rt"], &["lex"], &["parse"], &["resolve"], &["types"], &["typeck"], &["effects"], &["ownership"]];
    // One program per task (the files are independent): hundreds of compiler runs, eight programs at a time.
    let ran: usize = common::parallel(&files, |f| {
        let mut ran = 0;
        let path = f.to_string_lossy().replace('\\', "/");
        // The programs with errors have none of the later dumps.
        let checks = siq(&manifest(), &["check", &path]).status == 0;
        // `sir --async` does not know the types a package module gives another (`E0409`, `E0480` on `game.Phase`, `g.bricks.len()` in
        // `examples/breakout`; `build` and `check` do): a gap of the dump (G1).
        let in_package = std::fs::read_dir(f.parent().unwrap()).unwrap().flatten().any(|e| std::fs::read_to_string(e.path()).is_ok_and(|t| t.contains("use pkg.")));
        for c in commands {
            if in_package && c.contains(&"--async") {
                continue;
            }
            let mut args = vec![c[0], path.as_str()];
            args.extend_from_slice(&c[1..]);
            let o = siq(&manifest(), &args);
            let label = args.join(" ");
            if checks || ["lex", "parse"].contains(&c[0]) {
                // The findings of `effects` and `ownership` may be none, and so may the functions that wait.
                let may_be_empty = ["effects", "ownership"].contains(&c[0]) || c.contains(&"--async");
                assert!(o.status == 0 && (!o.stdout.trim().is_empty() || may_be_empty),"{label}: status {}\n{}{}", o.status, o.stdout, o.stderr);
            } else {
                assert!(o.status <= 2, "{label}: status {}\n{}", o.status, o.stderr);
            }
            ran += 1;
        }
        ran
    })
    .into_iter()
    .sum();
    assert!(ran >= 300, "{ran} dumps");
}

/// The library inside the compiler (`selfhost/src/stdsrc.sq`) is `compiler/std` as it is now: run
/// `siq stdsrc compiler/std selfhost/src/stdsrc.sq` after changing the library. Without `--std` the compiler uses
/// it, with `--std` the directory, and both give the same answers.
#[test]
fn the_library_inside_the_compiler_is_current() {
    let dir = scratch("stdsrc");
    let out = dir.join("stdsrc.sq");
    let o = Command::new(common::siq()).arg("stdsrc").arg(std_dir()).arg(&out).output().unwrap();
    assert!(o.status.success(), "{}", text(&o.stderr));
    let want = std::fs::read_to_string(&out).unwrap();
    let have = std::fs::read_to_string(manifest().join("../selfhost/src/stdsrc.sq")).unwrap().replace("\r\n", "\n");
    assert!(want == have, "selfhost/src/stdsrc.sq is not the library in compiler/std; run `siq stdsrc compiler/std selfhost/src/stdsrc.sq`");
    std::fs::write(dir.join("m.sq"), "use std.math\nuse std.json\nprint(math.sqrt(16.0))\nprint(json.parse(\"[1, 2]\").is_ok())\ntest \"t\" {\n    assert math.sqrt(4.0) == 2.0\n}\n").unwrap();
    let std_s = std_dir().to_string_lossy().to_string();
    for args in [&["run", "m.sq"][..], &["check", "m.sq"], &["test", "m.sq"], &["api", "std.csv"]] {
        let inside = siq(&dir, args);
        let mut with = args.to_vec();
        with.extend(["--std", std_s.as_str()]);
        let given = siq(&dir, &with);
        assert_eq!(without_times(&inside.stdout), without_times(&given.stdout), "{args:?} (standard output)");
        assert_eq!(inside.stderr, given.stderr, "{args:?} (standard error)");
        assert_eq!((inside.status, given.status), (0, 0), "{args:?}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// On Linux and macOS, `build` writes executables that can be run (SH.9d).
#[cfg(unix)]
#[test]
fn executables_built_can_be_run() {
    use std::os::unix::fs::PermissionsExt;
    let dir = scratch("exec-bit");
    std::fs::write(dir.join("hi.sq"), "print(\"hi\")\n").unwrap();
    let o = Command::new(common::siq()).current_dir(&dir).args(["build", "hi.sq", "-o", "it's here"]).output().unwrap();
    assert!(o.status.success(), "{}", text(&o.stderr));
    let file = dir.join("it's here");
    assert_eq!(std::fs::metadata(&file).unwrap().permissions().mode() & 0o777, 0o755);
    let run = Command::new(&file).output().unwrap();
    assert_eq!(text(&run.stdout), "hi\n");
    let _ = std::fs::remove_dir_all(&dir);
}

/// `build` on the broken programs of `tests/diag`: a program `check` rejects is refused with the diagnostics
/// `check` prints (status 1, nothing written); a program with warnings only is built after printing them.
#[test]
fn build_refuses_programs_with_errors_and_prints_warnings() {
    let dir = scratch("refuse");
    let mut refused = 0;
    for f in programs_in(&["tests/diag"]) {
        std::fs::copy(&f, dir.join("case.sq")).unwrap();
        let checked = siq(&dir, &["check", "case.sq"]);
        if checked.status != 1 {
            continue;
        }
        let out = dir.join("case.bin");
        let _ = std::fs::remove_file(&out);
        let built = siq(&dir, &["build", "case.sq", "-o", "case.bin"]);
        let label = rel(&f);
        assert_eq!(built.status, 1, "{label}: the build did not fail\n{}", built.stderr);
        assert!(!out.exists(), "{label}: an executable was written");
        assert!(built.stderr.trim_end() == checked.stderr.trim_end(), "{label}: the diagnostics differ from `check`'s: {}", common::record::first_difference(&checked.stderr, &built.stderr));
        refused += 1;
    }
    assert!(refused >= 60, "{refused} programs refused");
    // Warnings are printed and the program is built.
    std::fs::write(dir.join("warn.sq"), "fn main() {\n    let unused = 1\n    print(\"hi\")\n}\n").unwrap();
    let checked = siq(&dir, &["check", "warn.sq"]);
    let built = siq(&dir, &["build", "warn.sq", "-o", "warn.bin"]);
    assert!(built.status == 0 && dir.join("warn.bin").exists(), "{}", built.stderr);
    let warnings = checked.stderr.trim_end().strip_suffix("ok").unwrap_or(&checked.stderr).trim_end();
    assert!(warnings.contains("warning[W0001]") && built.stderr.starts_with(warnings), "{}\n{}", checked.stderr, built.stderr);
    assert!(built.stderr.lines().last().unwrap().starts_with("wrote "), "{}", built.stderr);
    let _ = std::fs::remove_dir_all(&dir);
}

/// `-o` names a path whose directories need not exist (as `go build` and `cargo` do): a missing parent is made, only
/// the ones the path names; a parent that is a file is refused naming it; a directory that is there is used as before.
#[test]
fn build_makes_the_missing_directories_of_the_output() {
    let dir = scratch("out-dirs");
    write(&dir, "main.sq", "fn main() {\n    print(\"hi\")\n}\n");
    // Missing directory, nested directories, a directory that exists.
    for out in ["target/p.bin", "out/sub/deeper/p.bin"] {
        let o = siq(&dir, &["build", "main.sq", "-o", out]);
        assert!(o.status == 0 && dir.join(out).is_file(), "{out}: {}", o.stderr);
    }
    assert!(dir.join("out/sub").is_dir() && !dir.join("out/sub/deeper/p.bin/x").exists());
    let o = siq(&dir, &["build", "main.sq", "-o", "target/q.bin"]);
    assert!(o.status == 0 && dir.join("target/q.bin").is_file(), "{}", o.stderr);
    // Nothing is made beside the path: an error leaves no stray directory.
    // A parent that is a file is named.
    std::fs::write(dir.join("blocker"), "x").unwrap();
    let o = siq(&dir, &["build", "main.sq", "-o", "blocker/sub/p.bin"]);
    assert_eq!(o.status, 1, "{}", o.stderr);
    assert!(o.stderr.contains("`blocker` is a file, not a directory"), "{}", o.stderr);
    assert!(dir.join("blocker").is_file());
    // The output itself is a directory with something in it.
    std::fs::create_dir_all(dir.join("adir")).unwrap();
    std::fs::write(dir.join("adir/keep"), "x").unwrap();
    let o = siq(&dir, &["build", "main.sq", "-o", "adir"]);
    assert_eq!(o.status, 1, "{}", o.stderr);
    assert!(o.stderr.contains("`adir`: it is a directory"), "{}", o.stderr);
    // A cross build too.
    let o = siq(&dir, &["build", "main.sq", "--target", "linux", "-o", "cross/p.elf"]);
    assert!(o.status == 0 && dir.join("cross/p.elf").is_file(), "{}", o.stderr);
    let _ = std::fs::remove_dir_all(&dir);
}

/// The output is written beside the old file and renamed over it: a directory there (empty too) is kept and named, the old file is replaced whole, and no temporary file stays.
#[test]
fn build_keeps_a_directory_and_replaces_a_file_whole() {
    let dir = scratch("out-kinds");
    write(&dir, "main.sq", "fn main() {\n    print(\"hi\")\n}\n");
    let names = |d: &Path| {
        let mut v: Vec<String> = std::fs::read_dir(d).unwrap().map(|e| name_of(&e.unwrap().path())).collect();
        v.sort();
        v
    };
    std::fs::create_dir_all(dir.join("emptyd")).unwrap();
    let o = siq(&dir, &["build", "main.sq", "-o", "emptyd"]);
    assert_eq!(o.status, 1, "{}", o.stderr);
    assert!(o.stderr.contains("`emptyd`: it is a directory") && !o.stderr.contains("wrote"), "{}", o.stderr);
    assert!(dir.join("emptyd").is_dir());
    // An old file is replaced by the new bytes, and nothing else is left in the directory.
    std::fs::write(dir.join("old.bin"), "OLD").unwrap();
    let o = siq(&dir, &["build", "main.sq", "-o", "old.bin"]);
    assert!(o.status == 0 && std::fs::metadata(dir.join("old.bin")).unwrap().len() > 1000, "{}", o.stderr);
    assert_eq!(names(&dir), ["emptyd", "main.sq", "old.bin"]);
    let _ = std::fs::remove_dir_all(&dir);
}

/// `-o ""` is no file name: it is refused at once with its own message (it used to mean "the default name"), and nothing is written.
#[test]
fn build_refuses_an_empty_output_name() {
    let dir = scratch("out-empty");
    write(&dir, "main.sq", "fn main() {\n    print(\"hi\")\n}\n");
    let o = siq(&dir, &["build", "main.sq", "-o", ""]);
    assert_eq!(o.status, 1, "{}", o.stderr);
    assert!(o.stderr.contains("`-o` takes the file to write, not an empty text") && !o.stderr.contains("wrote"), "{}", o.stderr);
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1, "something was written");
    let _ = std::fs::remove_dir_all(&dir);
}

/// Lengths are counted in UTF-8 bytes on every system: a name of 130 two-byte letters (130 UTF-16 units, 260 bytes) is refused on Windows, Linux and macOS alike, one of 50 is written,
/// and nothing is made for the refused one.
#[test]
fn build_counts_the_length_of_a_name_in_utf8_bytes_everywhere() {
    let dir = scratch("out-utf8");
    write(&dir, "main.sq", "fn main() {\n    print(\"hi\")\n}\n");
    let o = siq(&dir, &["build", "main.sq", "-o", &"\u{e9}".repeat(130)]);
    assert_eq!(o.status, 1, "{}", o.stderr);
    assert!(o.stderr.contains("too long") && !o.stderr.contains("wrote"), "{}", o.stderr);
    let o = siq(&dir, &["build", "main.sq", "-o", &format!("d/{}", "\u{e9}".repeat(130))]);
    assert_eq!(o.status, 1, "{}", o.stderr);
    assert!(o.stderr.contains("too long") && !dir.join("d").exists(), "{}", o.stderr);
    let name = "\u{e9}".repeat(50);
    let o = siq(&dir, &["build", "main.sq", "-o", &name]);
    assert!(o.status == 0 && dir.join(&name).is_file(), "{}", o.stderr);
    let _ = std::fs::remove_dir_all(&dir);
}

/// Builds that write one output at the same time each rename their own file over it: every one of them succeeds, what stays is one whole executable (it runs), and no temporary file is left.
#[test]
fn builds_of_one_output_at_once_leave_one_whole_file_and_no_temporary() {
    let dir = scratch("out-race");
    write(&dir, "main.sq", "fn main() {\n    print(\"hi\")\n}\n");
    for round in 0..2 {
        let outs: Vec<Out> = std::thread::scope(|sc| {
            let hs: Vec<_> = (0..6).map(|_| sc.spawn(|| siq(&dir, &["build", "main.sq", "-o", "race.bin"]))).collect();
            hs.into_iter().map(|h| h.join().unwrap()).collect()
        });
        for o in &outs {
            assert!(o.status == 0, "round {round}: {}", o.stderr);
        }
        let mut names: Vec<String> = std::fs::read_dir(&dir).unwrap().map(|e| name_of(&e.unwrap().path())).collect();
        names.sort();
        assert_eq!(names, ["main.sq", "race.bin"], "round {round}");
        let r = Command::new(dir.join("race.bin")).output().unwrap();
        assert!(r.status.success() && String::from_utf8_lossy(&r.stdout).trim() == "hi", "round {round}: the output does not run");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// On Windows a relative `-o` is counted from the current directory (the system adds it before it counts, and `MAX_PATH` is 260): from a deep directory a short name is written, one that
/// takes the whole path past the limit is refused before anything is made, with the length of the current directory named.
#[cfg(windows)]
#[test]
fn build_counts_the_current_directory_of_a_relative_output_on_windows() {
    let base = scratch("out-cwd");
    let mut deep = base.clone();
    let mut k = 0;
    while deep.to_string_lossy().len() < 215 {
        k += 1;
        deep = deep.join("d".repeat(20 + (k % 3)));
    }
    std::fs::create_dir_all(&deep).unwrap();
    let here = deep.to_string_lossy().len();
    write(&deep, "main.sq", "fn main() {\n    print(\"hi\")\n}\n");
    let o = siq(&deep, &["build", "main.sq", "-o", "p.exe"]);
    assert!(o.status == 0 && deep.join("p.exe").is_file(), "{}", o.stderr);
    // The name that takes the whole path (with the file made beside it) past 259.
    let fit = 249 - here - 1;
    let ok = format!("{}.exe", "n".repeat(fit - 4));
    let o = siq(&deep, &["build", "main.sq", "-o", &ok]);
    assert!(o.status == 0 && deep.join(&ok).is_file(), "{}", o.stderr);
    let before = std::fs::read_dir(&deep).unwrap().count();
    for out in [format!("{}.exe", "n".repeat(fit - 3)), format!("sub\\{}", "m".repeat(fit))] {
        let o = siq(&deep, &["build", "main.sq", "-o", &out]);
        assert_eq!(o.status, 1, "{out}: {}", o.stderr);
        assert!(o.stderr.contains(&format!("from the current directory ({here} bytes of UTF-8)")) && !o.stderr.contains("wrote"), "{out}: {}", o.stderr);
        assert_eq!(std::fs::read_dir(&deep).unwrap().count(), before, "{out} made something");
    }
    let _ = std::fs::remove_dir_all(&base);
}

/// On Windows a name that ends in a dot or a space is another file (`victim.exe.` is `victim.exe`), a device name is no file, and `C:x` is the current directory of the drive C: each is refused before anything is
/// made, written or removed (the old files and their directories are as they were); a path past the limit is refused before a directory is made. The paths are all in the scratch directory.
#[cfg(windows)]
#[test]
fn build_refuses_windows_names_that_name_another_file_and_touches_nothing() {
    let dir = scratch("out-names");
    write(&dir, "main.sq", "fn main() {\n    print(\"hi\")\n}\n");
    std::fs::write(dir.join("victim.exe"), "SENTINEL").unwrap();
    std::fs::write(dir.join("victim2.exe"), "SENTINEL").unwrap();
    std::fs::create_dir_all(dir.join("dir1")).unwrap();
    std::fs::write(dir.join("dir1/in.exe"), "SENTINEL").unwrap();
    let snapshot = |d: &Path| {
        let mut v: Vec<String> = vec![];
        fn walk(d: &Path, v: &mut Vec<String>) {
            for e in std::fs::read_dir(d).unwrap() {
                let p = e.unwrap().path();
                v.push(format!("{} {}", p.display(), std::fs::metadata(&p).map(|m| if m.is_dir() { 0 } else { m.len() }).unwrap_or(0)));
                if p.is_dir() {
                    walk(&p, v);
                }
            }
        }
        walk(d, &mut v);
        v.sort();
        v
    };
    let before = snapshot(&dir);
    let drive = dir.to_string_lossy().chars().next().unwrap();
    let long = format!("{}\\p.exe", "a".repeat(30) + &("\\".to_string() + &"b".repeat(30)).repeat(9));
    let cases: Vec<(String, &str)> = vec![
        ("victim.exe.".into(), "ends in a dot or a space"),
        ("victim2.exe ".into(), "ends in a dot or a space"),
        ("dir1.\\in.exe".into(), "ends in a dot or a space"),
        ("new\\deep.\\p.exe".into(), "ends in a dot or a space"),
        ("NUL".into(), "name of a Windows device"),
        ("sub\\con.exe".into(), "name of a Windows device"),
        ("made\\COM1".into(), "name of a Windows device"),
        (format!("{drive}:x.exe"), "relative to the current directory of the drive"),
        (format!("{drive}:"), "relative to the current directory of the drive"),
        ("a<b.exe".into(), "character that Windows does not allow"),
        (long, "too long"),
    ];
    for (out, why) in &cases {
        let o = siq(&dir, &["build", "main.sq", "-o", out]);
        assert_eq!(o.status, 1, "{out}: {}", o.stderr);
        assert!(o.stderr.contains(why) && !o.stderr.contains("wrote"), "{out}: {}", o.stderr);
        assert_eq!(snapshot(&dir), before, "{out} changed the scratch directory");
    }
    assert_eq!(std::fs::read_to_string(dir.join("victim.exe")).unwrap(), "SENTINEL");
    // The names that are fine still work: `..`, `.`, a rooted path on this drive (no `x:`), the verbatim form.
    std::fs::create_dir_all(dir.join("sub")).unwrap();
    let rooted = format!("\\{}", dir.to_string_lossy()[3..].replace('/', "\\"));
    for out in ["sub\\..\\p1.exe", ".\\sub\\.\\p2.exe", &format!("{rooted}\\p3.exe")] {
        let o = siq(&dir, &["build", "main.sq", "-o", out]);
        assert!(o.status == 0, "{out}: {}", o.stderr);
    }
    assert!(dir.join("p1.exe").is_file() && dir.join("sub/p2.exe").is_file() && dir.join("p3.exe").is_file());
    let _ = std::fs::remove_dir_all(&dir);
}

/// T10-15: `-o` names the file the executable is written to, by a rename over it. The input file, and any `.sq` file, `siq.toml` or `siq.lock` of the package, is never that file, however the path is spelled (`..`, a
/// link, a hard link, another case on Windows): the build is refused before it compiles and the file is as it was.
#[test]
fn build_refuses_an_output_that_is_a_source_file() {
    let dir = scratch("out-source");
    let src = "fn main() {\n    print(\"hi\")\n}\n";
    write(&dir, "main.sq", src);
    std::fs::create_dir_all(dir.join("sub")).unwrap();
    std::fs::hard_link(dir.join("main.sq"), dir.join("hard.sq")).unwrap();
    let mut spellings: Vec<String> = vec!["main.sq".into(), "./main.sq".into(), "sub/../main.sq".into(), "hard.sq".into()];
    if cfg!(windows) {
        spellings.push("MAIN.SQ".into());
        spellings.push("Main.Sq".into());
    }
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink("main.sq", dir.join("link.sq")).unwrap();
        spellings.push("link.sq".into());
    }
    for out in &spellings {
        let o = siq(&dir, &["build", "main.sq", "-o", out]);
        assert_eq!(o.status, 1, "{out}: {}", o.stderr);
        assert!(o.stderr.contains("it is the source file") && !o.stderr.contains("wrote"), "{out}: {}", o.stderr);
        assert_eq!(std::fs::read_to_string(dir.join("main.sq")).unwrap(), src, "{out} changed the source");
    }
    // a package: any source of it, found by its content on the disk
    let pkg = scratch("out-source-pkg");
    write(&pkg, "siq.toml", "[package]\nname = \"p\"\nversion = \"0.1.0\"\nedition = \"2027\"\n");
    std::fs::create_dir_all(pkg.join("src")).unwrap();
    write(&pkg, "src/main.sq", "use pkg.util\nfn main() {\n    print(\"{util.n()}\")\n}\n");
    write(&pkg, "src/util.sq", "pub fn n() -> Int {\n    4\n}\n");
    let util = std::fs::read_to_string(pkg.join("src/util.sq")).unwrap();
    for out in ["src/util.sq", "src/main.sq", "siq.toml", "src/../src/util.sq"] {
        let o = siq(&pkg, &["build", "-o", out]);
        assert_eq!(o.status, 1, "{out}: {}", o.stderr);
        assert!(o.stderr.contains("it is the source file"), "{out}: {}", o.stderr);
    }
    assert_eq!(std::fs::read_to_string(pkg.join("src/util.sq")).unwrap(), util);
    assert!(std::fs::read_to_string(pkg.join("siq.toml")).unwrap().starts_with("[package]"));
    // other outputs, an existing executable included, are written as before
    let o = siq(&pkg, &["build", "-o", "out.bin"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    let o = siq(&pkg, &["build", "-o", "out.bin"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    let o = siq(&dir, &["build", "main.sq", "-o", "main.bin"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(&pkg);
}

/// Elsewhere a trailing dot is a name like any other, and a path past the limit of the system is refused before a directory is made.
#[cfg(unix)]
#[test]
fn build_takes_a_trailing_dot_and_refuses_a_path_past_the_limit_on_unix() {
    let dir = scratch("out-unix");
    write(&dir, "main.sq", "fn main() {\n    print(\"hi\")\n}\n");
    let o = siq(&dir, &["build", "main.sq", "-o", "p.exe."]);
    assert!(o.status == 0 && dir.join("p.exe.").is_file(), "{}", o.stderr);
    let long = format!("{}/p", vec!["d".repeat(200); 21].join("/"));
    let o = siq(&dir, &["build", "main.sq", "-o", &long]);
    assert_eq!(o.status, 1, "{}", o.stderr);
    assert!(o.stderr.contains("too long") && !dir.join("d".repeat(200)).exists(), "{}", o.stderr);
    let o = siq(&dir, &["build", "main.sq", "-o", &format!("x/{}", "n".repeat(250))]);
    assert_eq!(o.status, 1, "{}", o.stderr);
    assert!(o.stderr.contains("needs 10 of them") && !dir.join("x").exists(), "{}", o.stderr);
    let _ = std::fs::remove_dir_all(&dir);
}

/// A verbatim path (`\\?\C:\...`) to an existing directory is accepted as it is: its root is not made nor taken for a file
/// (the harnesses of the OS give the compiler for Windows a UNC path of a WSL directory, whose root is `\\server\share`).
#[cfg(windows)]
#[test]
fn build_accepts_output_paths_with_a_windows_root() {
    let dir = scratch("out-verbatim");
    write(&dir, "main.sq", "fn main() {\n    print(\"hi\")\n}\n");
    std::fs::create_dir_all(dir.join("there/deep")).unwrap();
    let abs = std::fs::canonicalize(&dir).unwrap();
    let verbatim = abs.to_string_lossy().to_string();
    assert!(verbatim.starts_with("\\\\?\\"), "{verbatim}");
    for rel in ["there\\p.exe", "there\\deep\\p.exe", "there\\new\\p.exe"] {
        let out = format!("{verbatim}\\{rel}");
        let o = siq(&dir, &["build", "main.sq", "-o", &out]);
        assert!(o.status == 0 && abs.join(rel).is_file(), "{out}: {}", o.stderr);
    }
    // The same through the `\\localhost\C$` share of the machine: a UNC root.
    let drive = &verbatim["\\\\?\\".len()..];
    let (letter, tail) = (&drive[..1], &drive[2..]);
    let unc = format!("\\\\localhost\\{letter}$\\{}", tail.trim_start_matches('\\'));
    if Path::new(&unc).is_dir() {
        let out = format!("{unc}\\there\\u.exe");
        let o = siq(&dir, &["build", "main.sq", "-o", &out]);
        assert!(o.status == 0 && abs.join("there/u.exe").is_file(), "{out}: {}", o.stderr);
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// A package with modules in directories, a dependency by path with a module of its own, an import alias and
/// qualified names builds into an executable named after it, which runs.
#[test]
fn a_package_with_a_dependency_builds_and_runs() {
    let dir = scratch("pkg-build");
    let (app, lib) = (dir.join("app"), dir.join("libs/greet"));
    write(&app, "siq.toml", "[package]\nname = \"demo\"\nversion = \"0.1.0\"\nedition = \"2027\"\n\n[caps]\nallow = [\"io\"]\n\n[deps]\ngreet = { path = \"../libs/greet\", caps = [\"io\"] }\n");
    write(&app, "src/main.sq", "use pkg.geo\nuse pkg.util.text as t\nuse greet\nuse greet.extra\nfn main() {\n    let p = geo.Point { x: 3, y: 4 }\n    print(t.show_point(p))\n    print(geo.norm2(p))\n    print(greet.hello(\"ada\"))\n    print(extra.shout(\"hey\"))\n    match geo.quadrant(p) {\n        geo.Quadrant.First => print(\"first\")\n        _ => print(\"other\")\n    }\n}\n");
    write(&app, "src/geo.sq", "pub struct Point {\n    pub x: Int\n    pub y: Int\n}\npub enum Quadrant {\n    First\n    Second\n}\npub fn norm2(p: Point) -> Int {\n    p.x * p.x + p.y * p.y\n}\npub fn quadrant(p: Point) -> Quadrant {\n    if p.x > 0 and p.y > 0 { Quadrant.First } else { Quadrant.Second }\n}\n");
    write(&app, "src/util/text.sq", "use pkg.geo\npub fn show_point(p: geo.Point) -> Str {\n    \"({p.x}, {p.y})\"\n}\n");
    write(&lib, "siq.toml", "[package]\nname = \"greet\"\nversion = \"1.4.2\"\nedition = \"2027\"\n");
    write(&lib, "src/lib.sq", "pub fn hello(name: Str) -> Str {\n    \"hello, {name}\"\n}\n");
    write(&lib, "src/extra.sq", "pub fn shout(s: Str) -> Str {\n    \"{s}!\"\n}\n");
    let want = "(3, 4)\n25\nhello, ada\nhey!\nfirst\n";
    let ran = siq(&app, &["run"]);
    assert_eq!(ran.stdout, want, "{}", ran.stderr);
    let o = siq(&app, &["build"]);
    assert!(o.status == 0 && o.stderr.lines().any(|l| l.starts_with("wrote ")), "{}", o.stderr);
    let exe = app.join("target").join(if cfg!(windows) { "demo.exe" } else { "demo" });
    assert_eq!(text(&common::run_exe(&exe, &[]).stdout), want);
    let _ = std::fs::remove_dir_all(&dir);
}

/// A runaway recursion on the interpreter prints a short trace (the first and the last ten frames and one line for the rest, with the
/// frames that repeat in it), not one line for each of the thousands of frames; `SIQ_TRACE_FULL=1` prints them all.
#[test]
fn a_runaway_recursion_prints_a_short_trace() {
    let dir = scratch("trace-short");
    std::fs::write(dir.join("r.sq"), "fn down(n: Int) -> Int {\n    down(n + 1) + 1\n}\nfn main() {\n    print(down(0))\n}\n").unwrap();
    let o = siq(&dir, &["run", "r.sq"]);
    assert_eq!(o.status, 101, "{}", o.stderr);
    let lines: Vec<&str> = o.stderr.lines().collect();
    assert!(lines.len() <= 40, "{} lines of trace:\n{}", lines.len(), o.stderr);
    assert!(lines[0].starts_with("error: stack overflow"), "{}", o.stderr);
    assert!(lines.iter().any(|l| l.starts_with("  in ... ") && l.contains("more frames, the same 1 repeating (down at r.sq:2)")), "{}", o.stderr);
    assert_eq!(*lines.last().unwrap(), "  in main at r.sq:5", "{}", o.stderr);
    let full = common::siq_in_env(&dir, &["run", "r.sq"], "SIQ_TRACE_FULL", std::ffi::OsStr::new("1"));
    assert!(full.stderr.lines().count() > 1000, "{} lines", full.stderr.lines().count());
    let _ = std::fs::remove_dir_all(&dir);
}

/// A trap under `siq run` writes the lines a native program writes: a position on every frame that has one, the frame that trapped
/// included, whatever trapped (an operator, an index, a `panic`).
#[test]
fn a_trap_has_the_same_trace_under_run_and_native() {
    let dir = scratch("trace-same");
    let cases = [
        ("div", "fn d(a: Int, b: Int) -> Int {\n    a / b\n}\nfn main() {\n    print(d(1, 0))\n}\n"),
        ("rem", "fn d(a: Int, b: Int) -> Int {\n    a % b\n}\nfn main() {\n    print(d(1, 0))\n}\n"),
        ("add", "fn d(a: Int) -> Int {\n    a + 1\n}\nfn main() {\n    print(d(Int.max_value()))\n}\n"),
        ("idx", "fn d(a: List[Int], i: Int) -> Int {\n    a[i]\n}\nfn main() {\n    print(d([1, 2], 5))\n}\n"),
        ("pan", "fn d(a: Int) -> Int {\n    if a > 0 {\n        panic(\"boom\")\n    }\n    a\n}\nfn main() {\n    print(d(1))\n}\n"),
    ];
    for (name, src) in cases {
        let file = format!("{name}.sq");
        std::fs::write(dir.join(&file), src).unwrap();
        let ran = siq(&dir, &["run", &file]);
        let built = siq(&dir, &["build", &file, "-o", &format!("{name}.exe")]);
        assert_eq!(built.status, 0, "{}", built.stderr);
        let native = common::out_of(common::run_exe(&dir.join(format!("{name}.exe")), &[]));
        assert_eq!((ran.status, native.status), (101, 101), "{name}: {}{}", ran.stderr, native.stderr);
        assert_eq!(ran.stderr, native.stderr, "{name}");
        assert!(ran.stderr.contains(&format!("  in d at {name}.sq:")), "{name}: {}", ran.stderr);
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// A `print` or `io.write` that standard output does not take is a trap (here a handle open for reading only), and one into a pipe that
/// nobody reads ends the program with status 141 and no message: under `siq run` as in a native program.
#[test]
fn a_failed_print_is_noticed_under_run_and_native() {
    use std::process::{Command, Stdio};
    let dir = scratch("print-fails");
    for (name, call) in [("p", "print(\"line {i}\")"), ("w", "io.write(\"line {i}\\n\")")] {
        let file = format!("{name}.sq");
        std::fs::write(dir.join(&file), format!("fn main() {{\n    for i in 0..200000 {{\n        {call}\n    }}\n    io.eprint(\"done\")\n}}\n")).unwrap();
        let exe = dir.join(format!("{name}.exe"));
        let built = siq(&dir, &["build", &file, "-o", &format!("{name}.exe")]);
        assert_eq!(built.status, 0, "{}", built.stderr);
        let commands = || {
            let mut interpreted = Command::new(common::siq());
            interpreted.args(["run", &file]);
            [("native", Command::new(&exe)), ("run", interpreted)]
        };
        for (how, mut cmd) in commands() {
            let read_only = std::fs::File::open(dir.join(&file)).unwrap();
            let o = common::out_of(cmd.current_dir(&dir).stdin(Stdio::null()).stdout(read_only).stderr(Stdio::piped()).output().unwrap());
            assert_eq!(o.status, 101, "{name} {how}: {}", o.stderr);
            assert!(o.stderr.starts_with("error: cannot write to standard output\n"), "{name} {how}: {}", o.stderr);
            assert!(o.stderr.contains(&format!("in main at {file}:3")), "{name} {how}: {}", o.stderr);
        }
        for (how, mut cmd) in commands() {
            let mut child = cmd.current_dir(&dir).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
            drop(child.stdout.take());
            let o = child.wait_with_output().unwrap();
            // on Linux and macOS the signal itself ends the program, which a shell reports as 141
            #[cfg(unix)]
            let ended = std::os::unix::process::ExitStatusExt::signal(&o.status) == Some(13) || o.status.code() == Some(141);
            #[cfg(not(unix))]
            let ended = o.status.code() == Some(141);
            assert!(ended, "{name} {how}: {:?}", o.status);
            assert_eq!(common::text(&o.stderr), "", "{name} {how}");
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// T10-14: a test runs in a working directory of its own (an empty scratch directory, taken away after it), on the interpreter and with `--native`: the files it makes with a relative name are not in the package, two
/// runs at once do not meet, and the package is `env.get("SIQ_PACKAGE_DIR")`.
#[test]
fn a_test_runs_in_a_working_directory_of_its_own() {
    let dir = scratch("test-cwd");
    write(&dir, "siq.toml", "[package]\nname = \"cwd\"\nversion = \"0.1.0\"\nedition = \"2027\"\n\n[caps]\nallow = [\"io\"]\n");
    write(&dir, "fixture.txt", "from the package");
    write(
        &dir,
        "src/main.sq",
        "use std.fs\nuse std.env\nfn main() {\n    print(\"main\")\n}\n\
         test \"writes a relative file and reads it back\" {\n    var k = 0\n    while k < 40 {\n        let token = \"{k}-{env.get(\"SIQ_PACKAGE_DIR\").unwrap_or(\"?\").len()}\"\n        fs.write_text(\"probe_rel.txt\", token).unwrap()\n        var s = 0\n        while s < 20000 {\n            s += 1\n        }\n        assert fs.read_text(\"probe_rel.txt\").unwrap() == token\n        k += 1\n    }\n    fs.create_dir(\"sub\").unwrap()\n    fs.write_text(\"sub/a.txt\", \"x\").unwrap()\n}\n\
         test \"the package is where SIQ_PACKAGE_DIR says\" {\n    let root = env.get(\"SIQ_PACKAGE_DIR\").unwrap()\n    assert fs.read_text(\"{root}/fixture.txt\").unwrap() == \"from the package\"\n    assert not fs.exists(\"fixture.txt\")\n    assert not fs.exists(\"probe_rel.txt\")\n}\n",
    );
    for flags in [vec!["test"], vec!["test", "--native"]] {
        // two runs at the same time, in the same package
        let handles: Vec<_> = (0..2)
            .map(|_| {
                let d = dir.clone();
                let f: Vec<String> = flags.iter().map(|s| s.to_string()).collect();
                std::thread::spawn(move || {
                    let args: Vec<&str> = f.iter().map(|s| s.as_str()).collect();
                    siq(&d, &args)
                })
            })
            .collect();
        for h in handles {
            let o = h.join().unwrap();
            assert_eq!(o.status, 0, "{flags:?}: {}\n{}", o.stdout, o.stderr);
            assert!(o.stdout.contains("2 passed, 0 failed"), "{flags:?}: {}", o.stdout);
        }
        assert!(!dir.join("probe_rel.txt").exists() && !dir.join("sub").exists(), "{flags:?}: a test left its files in the package");
    }
    // nothing of the runs is left in the temporary directory or beside the program
    assert!(!dir.join("target/native-test").exists() && !dir.join("target/siq-exe").exists(), "a run left files in the package");
    let _ = std::fs::remove_dir_all(&dir);
}
