//! The TZif reader of `std.tz` (6.6b1): the package `tests/tzif` reads the zone files in `zones/` (slim and fat files of the 2026f database, a version 1 file and
//! one with no footer; data, committed) and prints the offset, abbreviation and daylight saving flag at pseudo-random instants and every change from 1900 to 2040;
//! `expected.txt` holds the lines, the same on the interpreter, natively (1, 2 and 8 threads) and on wasm. `tools/golden_tzif.py` checks them against Python's
//! `zoneinfo` reading the same files. `src/props.sq` compares the files with the built-in table and damages them. 6.6b4: `src/leap.sq` reads the "right" files (leap seconds)
//! of one `zic` run beside its "plain" files, and lists the zones and the version of a database.

mod common;

use std::path::{Path, PathBuf};
use std::process::Command;

fn package(tag: &str) -> PathBuf {
    let dir = common::scratch(tag);
    copy(&common::root().join("compiler/tests/tzif"), &dir);
    dir
}

fn copy(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap() {
        let p = e.unwrap().path();
        let target = to.join(p.file_name().unwrap());
        if p.is_dir() {
            copy(&p, &target);
        } else {
            std::fs::copy(&p, &target).unwrap();
        }
    }
}

fn expected() -> String {
    std::fs::read_to_string(common::root().join("compiler/tests/tzif/expected.txt")).unwrap().replace("\r\n", "\n")
}

fn assert_lines(out: &str, what: &str) {
    let got = out.replace("\r\n", "\n");
    let want = expected();
    if got != want {
        let first = got.lines().zip(want.lines()).position(|(a, b)| a != b).unwrap_or(got.lines().count().min(want.lines().count()));
        panic!(
            "{what}: the lines differ from tests/tzif/expected.txt, first at line {}:\n got: {}\nwant: {}",
            first + 1,
            got.lines().nth(first).unwrap_or("(none)"),
            want.lines().nth(first).unwrap_or("(none)")
        );
    }
}

#[test]
fn the_zones_are_the_same_on_the_interpreter() {
    let dir = package("tzif-interp");
    let o = common::siq_in(&dir, &["run", "src/main.sq"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""));
    assert_lines(&o.stdout, "interpreter");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The lines are what Python's `zoneinfo` says about the same files (skipped without `zoneinfo`).
#[test]
fn python_agrees_with_the_expected_lines() {
    let script = common::root().join("compiler/tests/tzif/tools/golden_tzif.py");
    for cmd in ["python3", "python"] {
        let Ok(o) = Command::new(cmd).args(["-c", "import zoneinfo"]).output() else { continue };
        if !o.status.success() {
            continue;
        }
        let ran = Command::new(cmd).arg(&script).output().unwrap();
        if ran.status.code() == Some(77) {
            return;
        }
        assert!(ran.status.success(), "{}", String::from_utf8_lossy(&ran.stderr));
        return;
    }
    eprintln!("skipped: no Python with zoneinfo");
}

fn assert_leap_lines(out: &str, what: &str) {
    let want = std::fs::read_to_string(common::root().join("compiler/tests/tzif/expected_leap.txt")).unwrap().replace("
", "
");
    let got = out.replace("
", "
");
    if got != want {
        let first = got.lines().zip(want.lines()).position(|(a, b)| a != b).unwrap_or(got.lines().count().min(want.lines().count()));
        panic!(
            "{what}: the lines differ from tests/tzif/expected_leap.txt, first at line {}:
 got: {}
want: {}",
            first + 1,
            got.lines().nth(first).unwrap_or("(none)"),
            want.lines().nth(first).unwrap_or("(none)")
        );
    }
}

/// 6.6b4: the leap seconds of a "right" file (`src/leap.sq`): the zone answers as the "plain" file of the same `zic` run, the table is listed, a damaged table is an error.
#[test]
fn leap_seconds_and_zone_lists_hold() {
    let dir = package("tzif-leap");
    let o = common::siq_in(&dir, &["test", "src/leap.sq", "--jobs", "4"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""), "{}", o.stdout);
    assert!(o.stdout.contains(" passed, 0 failed"), "{}", o.stdout);
    let o = common::siq_in(&dir, &["run", "src/leap.sq"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""));
    assert_leap_lines(&o.stdout, "interpreter");
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn leap_seconds_are_the_same_natively() {
    let dir = package("tzif-leap-native");
    let exe = dir.join(if cfg!(windows) { "leapcheck.exe" } else { "leapcheck" });
    let o = common::siq_in(&dir, &["build", "src/leap.sq", "-o", &exe.to_string_lossy(), "--check-leaks"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    for threads in ["1", "8"] {
        let ran = common::output_within(Command::new(&exe).env("SIQ_THREADS", threads)).unwrap();
        assert_eq!((ran.status.code(), String::from_utf8_lossy(&ran.stderr).into_owned()), (Some(0), String::new()), "{threads} threads");
        assert_leap_lines(&common::text(&ran.stdout), &format!("native, {threads} threads"));
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_laws_and_the_known_cases_hold() {
    let dir = package("tzif-props");
    let o = common::siq_in(&dir, &["test", "src/props.sq", "--jobs", "4"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""), "{}", o.stdout);
    assert!(o.stdout.contains(" passed, 0 failed"), "{}", o.stdout);
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn the_zones_are_the_same_natively_for_every_number_of_threads() {
    let dir = package("tzif-native");
    let exe = dir.join(if cfg!(windows) { "tzifcheck.exe" } else { "tzifcheck" });
    let o = common::siq_in(&dir, &["build", "src/main.sq", "-o", &exe.to_string_lossy(), "--check-leaks"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    for threads in ["1", "2", "8"] {
        let ran = common::output_within(Command::new(&exe).env("SIQ_THREADS", threads)).unwrap();
        assert_eq!((ran.status.code(), String::from_utf8_lossy(&ran.stderr).into_owned()), (Some(0), String::new()), "{threads} threads");
        assert_lines(&common::text(&ran.stdout), &format!("native, {threads} threads"));
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// The command that runs a `wasm` module (the module's path follows it), if there is one: `SIQOD_WASMTIME`, `wasmtime`, or node's `wasi`.
fn runtime() -> Option<Vec<String>> {
    if let Ok(cmd) = std::env::var("SIQOD_WASMTIME") {
        return Some(cmd.split_whitespace().map(String::from).collect());
    }
    let works = |cmd: &str| Command::new(cmd).arg("--version").output().is_ok_and(|o| o.status.success());
    if works("wasmtime") {
        return Some(["wasmtime", "-W", "max-wasm-stack=67108864", "--env", "PATH"].map(String::from).to_vec());
    }
    if works("node") {
        let script = common::root().join("compiler/tests/wasm_node.mjs");
        return Some(vec!["node".into(), "--no-warnings".into(), script.to_string_lossy().into_owned()]);
    }
    None
}

#[test]
fn the_zones_are_the_same_on_wasm() {
    let dir = package("tzif-wasm");
    let module = dir.join("tzifcheck.wasm");
    let o = common::siq_in(&dir, &["build", "src/main.sq", "--target", "wasm", "-o", &module.to_string_lossy(), "--check-leaks"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    match runtime() {
        None => eprintln!("skipped: no WASI runtime (wasmtime or node)"),
        Some(cmd) => {
            let ran = Command::new(&cmd[0]).args(&cmd[1..]).arg(&module).output().unwrap();
            assert_eq!((ran.status.code(), common::text(&ran.stderr)), (Some(0), String::new()));
            assert_lines(&common::text(&ran.stdout), "wasm");
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

fn host_zones(dir: &Path, prefix: &str, depth: usize, out: &mut Vec<String>) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let n = e.file_name().to_string_lossy().into_owned();
        if n.contains('.') || n.starts_with('+') || (depth == 0 && ["posix", "right", "localtime", "posixrules"].contains(&n.as_str())) {
            continue;
        }
        let rel = if prefix.is_empty() { n.clone() } else { format!("{prefix}/{n}") };
        let p = e.path();
        if p.is_dir() {
            host_zones(&p, &rel, depth + 1, out);
        } else if std::fs::read(&p).is_ok_and(|b| b.len() >= 44 && &b[..4] == b"TZif") {
            out.push(rel);
        }
    }
}

/// 6.6b4: `tz.zones_in` and `tz.db_version` on the machine's own database (the directories of `tz.system_dirs()`), against a walk of the same directories here.
#[test]
fn the_zones_of_the_machines_database_are_listed() {
    let dir = package("tzif-system");
    let o = common::siq_in(&dir, &["run", "src/system.sq"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""));
    let mut want: Vec<String> = Vec::new();
    for d in ["/usr/share/zoneinfo", "/usr/lib/zoneinfo", "/usr/share/lib/zoneinfo", "/etc/zoneinfo"] {
        let mut found = Vec::new();
        host_zones(Path::new(d), "", 0, &mut found);
        for n in found {
            if !want.contains(&n) {
                want.push(n);
            }
        }
    }
    want.sort();
    let got: Vec<String> = o.stdout.lines().filter_map(|l| l.strip_prefix("zone ").map(String::from)).collect();
    assert_eq!(got, want);
    let version = o.stdout.lines().find_map(|l| l.strip_prefix("version ")).unwrap().to_string();
    if !want.is_empty() {
        assert!(want.iter().any(|n| n == "UTC" || n == "Etc/UTC"), "no UTC among {} zones", want.len());
    }
    if version != "none" {
        assert!(version.len() >= 5 && version.as_bytes()[..4].iter().all(u8::is_ascii_digit), "{version}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}
