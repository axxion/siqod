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

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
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

/// `tz.local()` (6.6b3): `src/local.sq` prints the zone of the machine and what `tz.local_with` makes of a made-up machine (a database with London and Tokyo,
/// a `localtime` file that is New York's, a `timezone` file that says London), so the lines do not depend on the zone of this machine; `TZ` is set to each value.
fn local_root(dir: &Path) -> PathBuf {
    let root = dir.join("root");
    let zones = common::root().join("compiler/tests/tzif/zones/slim");
    for z in ["Europe/London", "Asia/Tokyo"] {
        let to = root.join("zoneinfo").join(z);
        std::fs::create_dir_all(to.parent().unwrap()).unwrap();
        std::fs::copy(zones.join(z), &to).unwrap();
    }
    std::fs::copy(zones.join("America/New_York"), root.join("localtime")).unwrap();
    std::fs::write(root.join("timezone"), "Europe/London\n").unwrap();
    root
}

const LOCAL_WITH: &str = "TZ name: Europe/London +00:00 GMT +01:00 BST
TZ colon: Asia/Tokyo +09:00 JST +09:00 JST
TZ empty: UTC +00:00 UTC +00:00 UTC
TZ posix: EST5EDT,M3.2.0,M11.1.0 -05:00 EST -04:00 EDT
TZ offset name: <+0530>-5:30 +05:30 +0530 +05:30 +0530
TZ table: Europe/Istanbul +03:00 +03 +03:00 +03
TZ unknown: ERR TZ=`Nowhere/Land` is not a zone
localtime file: Europe/London -05:00 EST -04:00 EDT
no localtime, timezone name: Europe/London +00:00 GMT +01:00 BST
nothing: UTC +00:00 UTC +00:00 UTC
damaged localtime: ERR not a TZif file: it ends inside the header
";

/// The output of `command` with `ROOT` and `TZ` (none: unset), as the first line (`local: ...`) and the rest.
fn local_lines(mut command: Command, root: &Path, tz: Option<&str>) -> (String, String) {
    command.env("ROOT", root);
    match tz {
        Some(v) => command.env("TZ", v),
        None => command.env_remove("TZ"),
    };
    let o = common::output_within(&mut command).unwrap();
    assert_eq!((o.status.code(), common::text(&o.stderr)), (Some(0), String::new()), "TZ={tz:?}");
    let out = common::text(&o.stdout);
    let (first, rest) = out.split_once('\n').unwrap();
    (first.to_string(), rest.to_string())
}

fn interpreter(dir: &Path) -> Command {
    let mut c = Command::new(common::siq());
    c.current_dir(dir).args(["run", "src/local.sq"]);
    c
}

#[test]
fn the_local_zone_follows_tz_and_the_files_of_the_machine() {
    let dir = package("tz-local");
    let root = local_root(&dir);
    let (first, rest) = local_lines(interpreter(&dir), &root, Some("America/New_York"));
    assert_eq!(first, "local: America/New_York -05:00 EST -04:00 EDT");
    assert_eq!(rest, LOCAL_WITH);
    for (tz, want) in [
        (":Asia/Tokyo", "local: Asia/Tokyo +09:00 JST +09:00 JST"),
        ("Europe/Istanbul", "local: Europe/Istanbul +03:00 +03 +03:00 +03"),
        ("EST5EDT,M3.2.0,M11.1.0", "local: EST5EDT,M3.2.0,M11.1.0 -05:00 EST -04:00 EDT"),
        ("<+0530>-5:30", "local: <+0530>-5:30 +05:30 +0530 +05:30 +0530"),
        ("UTC", "local: UTC +00:00 UTC +00:00 UTC"),
    ] {
        let (first, rest) = local_lines(interpreter(&dir), &root, Some(tz));
        assert_eq!(first, want, "TZ={tz}");
        assert_eq!(rest, LOCAL_WITH, "TZ={tz}");
    }
    // An empty `TZ` (UTC), an unknown name (an `Err`) and a path to a TZif file are the Unix way; Windows ignores a `TZ` that names no zone.
    if cfg!(unix) {
        let (first, _) = local_lines(interpreter(&dir), &root, Some(""));
        assert_eq!(first, "local: UTC +00:00 UTC +00:00 UTC");
        let (first, _) = local_lines(interpreter(&dir), &root, Some("Nowhere/Land"));
        assert_eq!(first, "local: ERR TZ=`Nowhere/Land` is not a zone");
        let file = root.join("localtime");
        let (first, _) = local_lines(interpreter(&dir), &root, Some(file.to_str().unwrap()));
        assert_eq!(first, format!("local: {} -05:00 EST -04:00 EDT", file.display()));
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// A native program asks the system: with `TZ` it is the same as the interpreter, without it there is a zone (Windows: the registry's, mapped to an IANA name;
/// Linux and macOS: `/etc/localtime`; whichever it is, it is not an `Err`).
#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn a_native_program_finds_the_local_zone() {
    let dir = package("tz-local-native");
    let root = local_root(&dir);
    let exe = dir.join(if cfg!(windows) { "local.exe" } else { "local" });
    let o = common::siq_in(&dir, &["build", "src/local.sq", "-o", &exe.to_string_lossy()]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    let (first, rest) = local_lines(Command::new(&exe), &root, Some("Asia/Tokyo"));
    assert_eq!(first, "local: Asia/Tokyo +09:00 JST +09:00 JST");
    assert_eq!(rest, LOCAL_WITH);
    let (first, rest) = local_lines(Command::new(&exe), &root, None);
    assert!(first.starts_with("local: ") && !first.starts_with("local: ERR"), "{first}");
    assert_eq!(rest, LOCAL_WITH);
    let _ = std::fs::remove_dir_all(&dir);
}
