//! The packages under `os/libs` are pure libraries (the kernel and the user programs are built from them), and nothing else in the
//! suite runs their `test` blocks. This test finds every `os/libs/*/siq.toml` and runs `siq test` for it on the host, in a copy of
//! `os/libs` in a scratch directory (a run writes `target/` next to the package, and the tree stays clean). A package that fails is named
//! in the message with the last lines of its output. The packages the host cannot test are listed in `NOT_ON_HOST` and the ones that only native code can test in `NATIVE_ONLY`, each with its reason:
//! the first list is checked both ways, so a package that no longer needs its entry (it is green) or whose entry has no package fails too, and
//! nothing is left out silently. The four newest libraries (`dxil`, `venus`, `d3d_model`, `svm_model`) also run natively (`siq test --native`).

mod common;

use std::path::{Path, PathBuf};

/// Packages that are red on the host, with the reason. An entry needs a reason that is a sentence. Nothing is red today.
const NOT_ON_HOST: &[(&str, &str)] = &[];

/// Packages tested natively only, with the reason: their tests are sized for native code and take far longer than the limit of a test on
/// the interpreter (the interpreter was stopped after 10 minutes on `fs`, native code passes its 81 tests in about 25 seconds).
const NATIVE_ONLY: &[(&str, &str)] = &[("fs", "the crash-injection tests of the persistent store run millions of simulated block operations")];

/// Packages whose tests also run as native code.
const ALSO_NATIVE: &[&str] = &["dxil", "venus", "d3d_model", "svm_model", "gpu_caps"];

fn packages() -> Vec<(String, PathBuf)> {
    let dir = common::root().join("os/libs");
    let mut out = Vec::new();
    for e in std::fs::read_dir(&dir).unwrap() {
        let p = e.unwrap().path();
        if p.join("siq.toml").is_file() {
            out.push((p.file_name().unwrap().to_string_lossy().to_string(), p));
        }
    }
    out.sort();
    out
}

fn copy(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap() {
        let p = e.unwrap().path();
        let name = p.file_name().unwrap().to_string_lossy().to_string();
        if name == "target" || name == ".work" {
            continue;
        }
        if p.is_dir() {
            copy(&p, &to.join(&name));
        } else {
            std::fs::copy(&p, to.join(&name)).unwrap();
        }
    }
}

fn tail(o: &common::Out) -> String {
    let all = format!("{}{}", o.stdout, o.stderr);
    let lines: Vec<&str> = all.lines().collect();
    lines[lines.len().saturating_sub(12)..].join("\n")
}

/// `None` when the package passes, else why not.
fn run(name: &str, dir: &Path) -> Option<String> {
    let mut modes: Vec<&[&str]> = Vec::new();
    if !NATIVE_ONLY.iter().any(|(n, _)| *n == name) {
        modes.push(&["test"]);
    }
    if ALSO_NATIVE.contains(&name) || NATIVE_ONLY.iter().any(|(n, _)| *n == name) {
        modes.push(&["test", "--native"]);
    }
    for args in modes {
        let o = common::siq_in(dir, args);
        if o.status != 0 {
            return Some(format!("`siq {}` exited {}:\n{}", args.join(" "), o.status, tail(&o)));
        }
    }
    None
}

#[test]
fn every_os_lib_package_passes_its_tests_on_the_host() {
    let pkgs = packages();
    assert!(pkgs.len() >= 27, "only {} packages found under os/libs", pkgs.len());
    for (name, reason) in NOT_ON_HOST {
        assert!(reason.len() > 20, "{name}: the allowlist needs a reason");
        assert!(pkgs.iter().any(|(n, _)| n == name), "{name} is in NOT_ON_HOST but is not a package under os/libs");
    }
    for (name, reason) in NATIVE_ONLY {
        assert!(reason.len() > 20, "{name}: NATIVE_ONLY needs a reason");
        assert!(pkgs.iter().any(|(n, _)| n == name), "{name} is in NATIVE_ONLY but is not a package under os/libs");
    }
    for n in ALSO_NATIVE {
        assert!(pkgs.iter().any(|(p, _)| p == n), "{n} is in ALSO_NATIVE but is not a package under os/libs");
    }
    // the packages name each other by relative path (`../hw_model`), so the whole of `os/libs` is copied once and each package runs in its place
    let libs = common::scratch("oslibs");
    copy(&common::root().join("os/libs"), &libs);
    let work = std::sync::Mutex::new(pkgs.iter());
    let done = std::sync::Mutex::new(Vec::new());
    std::thread::scope(|s| {
        let workers: Vec<_> = (0..4)
            .map(|_| {
                s.spawn(|| loop {
                    let next = work.lock().unwrap().next();
                    let Some((name, _)) = next else { break };
                    let r = run(name, &libs.join(name));
                    done.lock().unwrap().push((name.clone(), r));
                })
            })
            .collect();
        for w in workers {
            w.join().unwrap();
        }
    });
    let mut results: Vec<(String, Option<String>)> = done.into_inner().unwrap();
    results.sort();
    let mut problems = Vec::new();
    for (name, res) in &results {
        let listed = NOT_ON_HOST.iter().find(|(n, _)| n == name);
        match (res, listed) {
            (Some(why), None) => problems.push(format!("os/libs/{name} fails its tests: {why}")),
            (None, Some(_)) => problems.push(format!("os/libs/{name} passes: remove it from NOT_ON_HOST")),
            _ => {}
        }
    }
    assert!(problems.is_empty(), "\n{}", problems.join("\n\n"));
}
