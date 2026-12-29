//! The guard of the library tree shaking (9.805, `selfhost/src/stdlink.sq`): a name the compiler calls that no string of the front end spells
//! (`stdroots.sq`) would leave a function out that the program needs, and only some program would show it. So the programs of the repository are
//! built twice, with the library the compiler carries (shaken) and with the whole of `compiler/std` (`--std`, which keeps every function), for the
//! host, and the executables must be the same bytes: what the shaking leaves out is what no call reaches, and the linker keeps only what is reached.
//! A sample of the programs also runs on the interpreter both ways, and the output and status must agree.
//!
//! A representative subset runs by default (the packages and files of `examples/`, `bench/ai-written` and `bench/perf`); `SIQ_SHAKE_ALL=1` adds
//! `corpus/`, `bench/versus` and the tests of `compiler/tests/lib`; `SIQ_SHAKE_ONLY=text` keeps the programs whose path has `text`.

mod common;

use std::path::{Path, PathBuf};
use std::process::Command;

fn files_in(dir: &Path, deep: bool, out: &mut Vec<PathBuf>) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    let mut es: Vec<_> = rd.filter_map(|e| e.ok()).map(|e| e.path()).collect();
    es.sort();
    for p in es {
        if p.is_dir() {
            if deep && p.file_name().map(|n| n != "target" && n != ".siq").unwrap_or(false) {
                files_in(&p, deep, out);
            }
        } else if p.extension().and_then(|x| x.to_str()) == Some("sq") {
            out.push(p);
        }
    }
}

/// A program: a file, or a package directory (with `siq.toml`).
fn programs() -> Vec<PathBuf> {
    let root = common::root();
    let all = std::env::var_os("SIQ_SHAKE_ALL").is_some();
    let mut v = vec![];
    files_in(&root.join("examples"), false, &mut v);
    if let Ok(rd) = std::fs::read_dir(root.join("examples")) {
        let mut ds: Vec<_> = rd.filter_map(|e| e.ok()).map(|e| e.path()).filter(|p| p.join("siq.toml").exists()).collect();
        ds.sort();
        v.extend(ds);
    }
    files_in(&root.join("bench/ai-written"), false, &mut v);
    files_in(&root.join("bench/perf"), false, &mut v);
    if all {
        files_in(&root.join("corpus"), true, &mut v);
        files_in(&root.join("bench/versus"), true, &mut v);
        files_in(&root.join("compiler/tests/lib"), false, &mut v);
    }
    if let Ok(only) = std::env::var("SIQ_SHAKE_ONLY") {
        v.retain(|p| p.to_string_lossy().replace('\\', "/").contains(&only));
    }
    v
}

fn build(p: &Path, out_dir: &Path, whole: bool) -> (bool, Vec<u8>, String) {
    let std_dir = common::root().join("compiler/std");
    let mut c = Command::new(common::siq());
    c.arg("build");
    if p.is_dir() {
        c.current_dir(p);
    } else {
        c.current_dir(out_dir).arg(p);
    }
    c.arg("-o").arg(out_dir.join("out.exe"));
    if whole {
        c.arg("--std").arg(&std_dir);
    }
    let o = common::output_within(&mut c).unwrap();
    let bytes = std::fs::read(out_dir.join("out.exe")).unwrap_or_default();
    (o.status.success(), bytes, common::text(&o.stdout) + &common::text(&o.stderr))
}

#[test]
fn the_shaken_library_builds_the_same_executables_as_the_whole_one() {
    let progs = programs();
    assert!(!progs.is_empty());
    let mut same = 0;
    let mut both_refused = 0;
    let mut bad: Vec<String> = vec![];
    for p in &progs {
        let a = common::scratch("shake-a");
        let b = common::scratch("shake-b");
        let x = build(p, &a, false);
        let y = build(p, &b, true);
        let name = p.strip_prefix(common::root()).unwrap_or(p).display().to_string();
        if x.0 != y.0 {
            bad.push(format!("{name}: builds {} shaken and {} whole\n{}\n{}", x.0, y.0, x.2, y.2));
        } else if !x.0 {
            // Both refuse (a program for another host, a library test with no `main`): the messages must be the same, and are told by the whole library.
            if x.2 != y.2 {
                bad.push(format!("{name}: the messages differ:\n{}\n--\n{}", x.2, y.2));
            } else {
                both_refused += 1;
            }
        } else if x.1 != y.1 {
            bad.push(format!("{name}: the executables differ ({} and {} bytes)", x.1.len(), y.1.len()));
        } else {
            same += 1;
        }
    }
    eprintln!("shake_diff: {n} programs, {same} identical executables, {both_refused} refused alike", n = progs.len());
    assert!(bad.is_empty(), "{}", bad.join("\n"));
    assert!(same >= 30.min(progs.len() / 2), "only {same} of {} programs built", progs.len());
}

/// Runs the program on the interpreter for at most `secs`; None when it took longer.
fn run(p: &Path, whole: bool, secs: u64) -> Option<(Option<i32>, Vec<u8>)> {
    let mut c = Command::new(common::siq());
    c.arg("run").arg(p);
    if whole {
        c.arg("--std").arg(common::root().join("compiler/std"));
    }
    c.current_dir(p.parent().unwrap()).stdin(std::process::Stdio::null()).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::null());
    let mut child = c.spawn().unwrap();
    let start = std::time::Instant::now();
    loop {
        if let Some(_st) = child.try_wait().unwrap() {
            let o = child.wait_with_output().unwrap();
            return Some((o.status.code(), o.stdout));
        }
        if start.elapsed().as_secs() > secs {
            let _ = child.kill();
            let _ = child.wait();
            return None;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

#[test]
fn the_shaken_library_runs_the_same_programs_on_the_interpreter() {
    // The programs that finish at once: the files of `examples/`, `bench/ai-written` and the library tests of `compiler/tests/lib` (the benchmarks of `bench/perf` take minutes on the interpreter).
    let mut files: Vec<PathBuf> = programs().into_iter().filter(|p| p.is_file() && !p.to_string_lossy().replace('\\', "/").contains("bench/perf")).collect();
    files_in(&common::root().join("compiler/tests/lib"), false, &mut files);
    // The programs that serve or wait for a peer are not for a run without one.
    files.retain(|p| {
        let n = p.file_name().unwrap().to_string_lossy().to_string();
        !["http_server.sq", "background_worker.sq", "netplay_echo.sq", "netplay_pong.sq"].contains(&n.as_str())
    });
    let step = (files.len() / 30).max(1);
    let sample: Vec<&PathBuf> = files.iter().step_by(step).take(30).collect();
    let (mut agreed, mut slow) = (0, 0);
    let mut bad = vec![];
    for p in sample {
        let (Some(x), Some(y)) = (run(p, false, 20), run(p, true, 20)) else {
            slow += 1;
            continue;
        };
        if x != y {
            bad.push(format!("{}: shaken status {:?}, whole status {:?}, output equal: {}", p.display(), x.0, y.0, x.1 == y.1));
        } else {
            agreed += 1;
        }
    }
    eprintln!("shake_diff run: {agreed} agree, {slow} too slow to compare");
    assert!(bad.is_empty(), "{}", bad.join("\n"));
    assert!(agreed >= 10, "only {agreed} programs ran both ways");
}

#[test]
fn a_program_without_errors_is_checked_once_and_says_the_same_as_with_the_whole_library() {
    // `siq check` links what the program names and what the checker asks for by a name of its own (`CHECK_ROOTS` in `stdlink.sq`). One that is missing there makes an error
    // of a right program, which the check against the whole library then takes back: the answer is right and the time is twice what it was. The library is linked once, then.
    let std_dir = common::root().join("compiler/std");
    let mut bad = vec![];
    let mut clean = 0;
    for p in &programs() {
        let check = |more: &[&str]| {
            let mut c = Command::new(common::siq());
            c.arg("check").arg(p).args(more).current_dir(common::root());
            common::output_within(&mut c).unwrap()
        };
        let a = check(&["--json"]);
        let b = check(&["--json", "--std", std_dir.to_str().unwrap()]);
        let name = p.strip_prefix(common::root()).unwrap_or(p).display().to_string();
        if (a.status.code(), &a.stdout) != (b.status.code(), &b.stdout) {
            bad.push(format!("{name}: the findings differ"));
        }
        if !a.status.success() {
            continue;
        }
        clean += 1;
        let s = check(&["--stats"]);
        let s = common::text(&s.stdout) + &common::text(&s.stderr);
        let line = s.lines().find(|l| l.trim().starts_with("link library text")).unwrap_or_else(|| panic!("no row in\n{s}"));
        if !line.contains(" 1 marks") {
            bad.push(format!("{name}: {}", line.trim()));
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
    assert!(clean > 0);
}
