//! `std.tz` (6.6b): the package `tests/tz` prints, for every zone of the table, the instants its clocks change (from the year the table
//! claims to match the IANA database up to 2037), the offset and abbreviation at pseudo-random instants, what wall-clock readings around
//! eight of the changes are (once, twice or never), RFC 3339 text written and read, and the old names. `tools/golden_tz.py` writes the same
//! lines with Python's `zoneinfo` and `datetime` (the independent check, which this test runs when Python and a time zone database are
//! there; the table was measured with database 2026f, and with an older one the script says so and the test is skipped). `expected.txt` holds the lines: the
//! same on the interpreter, natively (1, 2 and 8 threads) and on wasm. The laws and the hand-written cases (`src/props.sq`) run on the
//! interpreter.

mod common;

use std::path::{Path, PathBuf};
use std::process::Command;

fn package(tag: &str) -> PathBuf {
    let dir = common::scratch(tag);
    copy(&common::root().join("compiler/tests/tz"), &dir);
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
    std::fs::read_to_string(common::root().join("compiler/tests/tz/expected.txt")).unwrap().replace("\r\n", "\n")
}

fn assert_lines(out: &str, what: &str) {
    let got = out.replace("\r\n", "\n");
    let want = expected();
    if got != want {
        let first = got.lines().zip(want.lines()).position(|(a, b)| a != b).unwrap_or(got.lines().count().min(want.lines().count()));
        panic!(
            "{what}: the lines differ from tests/tz/expected.txt, first at line {}:\n got: {}\nwant: {}",
            first + 1,
            got.lines().nth(first).unwrap_or("(none)"),
            want.lines().nth(first).unwrap_or("(none)")
        );
    }
}

#[test]
fn the_zones_are_the_same_on_the_interpreter() {
    let dir = package("tz-interp");
    let o = common::siq_in(&dir, &["run", "src/main.sq"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""));
    assert_lines(&o.stdout, "interpreter");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The lines are what Python's own `zoneinfo` gives (skipped without Python 3.11, or with a time zone database older than 2026f or without some zone).
#[test]
fn python_agrees_with_the_expected_lines() {
    let script = common::root().join("compiler/tests/tz/tools/golden_tz.py");
    for cmd in ["python3", "python"] {
        let Ok(o) = Command::new(cmd).args(["-c", "import zoneinfo"]).output() else { continue };
        if !o.status.success() {
            continue;
        }
        let ran = Command::new(cmd).arg(&script).output().unwrap();
        // 77: the script says why it cannot check on this machine (the database is older than 2026f, Python is before 3.11, a zone is missing).
        if ran.status.code() == Some(77) {
            eprintln!("{}", String::from_utf8_lossy(&ran.stderr).trim());
            return;
        }
        assert!(ran.status.success(), "{}", String::from_utf8_lossy(&ran.stderr));
        assert_lines(&common::text(&ran.stdout), &format!("{cmd} (tools/golden_tz.py)"));
        return;
    }
    eprintln!("skipped: no Python with a time zone database");
}

#[test]
fn the_laws_and_the_known_cases_hold() {
    let dir = package("tz-props");
    let o = common::siq_in(&dir, &["test", "src/props.sq", "--jobs", "4"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""), "{}", o.stdout);
    assert!(o.stdout.contains(" passed, 0 failed"), "{}", o.stdout);
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", target_os = "macos")))]
#[test]
fn the_zones_are_the_same_natively_for_every_number_of_threads() {
    let dir = package("tz-native");
    let exe = dir.join(if cfg!(windows) { "zones.exe" } else { "zones" });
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
    let dir = package("tz-wasm");
    let module = dir.join("zones.wasm");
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
