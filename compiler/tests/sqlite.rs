//! `std.sqlite` (6.6f): the package `tests/sqlite` reads the databases in `dbs/` (made by `tools/golden_sqlite.py` with Python's `sqlite3`: page sizes 512 to 4096,
//! deep trees, overflow pages, 1-byte and 9-byte varints, UTF-16, WITHOUT ROWID, deleted rows and free pages, auto-vacuum, STRICT, generated columns, a WAL-mode
//! file) and prints what `std.sqlite` reads (header, schema, every row, rowid and key lookups, every index entry, range probes); `expected.txt` holds Python's own
//! reading of the same files, the same on the interpreter, natively (1, 2 and 8 threads) and on wasm. The big databases (every page size to 65536, a 9000-row table
//! with long keys, long overflow chains, auto-vacuum, a WAL file that is not empty) are made at test time and compared with Python's reading, on the interpreter and
//! natively. The laws and the hand-made damaged files (`src/props.sq`) run on the interpreter.
//!
//! The SQL engine (`sqlite.sql`, 6.6f1): `tests/sqlite/sql` holds three databases, the statements of `queries.txt` and what Python's `sqlite3` answers
//! (`expected.txt`, made by `tools/golden_sql.py`); the answers of `sqlite.sql` are the same on the interpreter, natively and on wasm, new random statements
//! (databases and statements made by Python at test time) are answered as Python answers them, and `src/sqlprops.sq` holds the laws (an index search finds what a
//! scan finds, text that is not SQL is an Err, no cut or changed statement and no damaged file traps).

mod common;

use std::path::{Path, PathBuf};
use std::process::Command;

fn package(tag: &str) -> PathBuf {
    let dir = common::scratch(tag);
    copy(&common::root().join("compiler/tests/sqlite"), &dir);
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
    std::fs::read_to_string(common::root().join("compiler/tests/sqlite/expected.txt")).unwrap().replace("\r\n", "\n")
}

fn assert_same(got: &str, want: &str, what: &str) {
    let got = got.replace("\r\n", "\n");
    if got != want {
        let first = got.lines().zip(want.lines()).position(|(a, b)| a != b).unwrap_or(got.lines().count().min(want.lines().count()));
        panic!(
            "{what}: the lines differ, first at line {}:\n got: {}\nwant: {}",
            first + 1,
            got.lines().nth(first).unwrap_or("(none)"),
            want.lines().nth(first).unwrap_or("(none)")
        );
    }
}

/// A Python 3 with `sqlite3`, if there is one.
fn python() -> Option<String> {
    for cmd in ["python3", "python"] {
        if let Ok(o) = Command::new(cmd).args(["-I", "-c", "import sqlite3"]).output() {
            if o.status.success() {
                return Some(cmd.to_string());
            }
        }
    }
    None
}

fn golden() -> PathBuf {
    common::root().join("compiler/tests/sqlite/tools/golden_sqlite.py")
}

#[test]
fn the_answers_are_the_same_on_the_interpreter() {
    let dir = package("sqlite-interp");
    let o = common::siq_in(&dir, &["run", "src/main.sq"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""));
    assert_same(&o.stdout, &expected(), "interpreter");
    let _ = std::fs::remove_dir_all(&dir);
}

/// Python reads the committed databases and says what `expected.txt` says.
#[test]
fn python_agrees_with_the_expected_lines() {
    let Some(py) = python() else {
        eprintln!("skipped: no Python 3 with sqlite3");
        return;
    };
    let ran = Command::new(&py).arg("-I").arg(golden()).arg("check").output().unwrap();
    assert!(ran.status.success(), "{}{}", String::from_utf8_lossy(&ran.stdout), String::from_utf8_lossy(&ran.stderr));
}

/// The big databases, made now by Python, and Python's dump of them.
fn big_databases() -> Option<(PathBuf, String)> {
    let py = python()?;
    let dir = common::scratch("sqlite-big");
    let ran = Command::new(&py).arg("-I").arg(golden()).arg("big").arg(&dir).output().unwrap();
    assert!(ran.status.success(), "{}", String::from_utf8_lossy(&ran.stderr));
    let dump = Command::new(&py).arg("-I").arg(golden()).arg("dump").arg(&dir).output().unwrap();
    assert!(dump.status.success(), "{}", String::from_utf8_lossy(&dump.stderr));
    Some((dir, String::from_utf8(dump.stdout).unwrap().replace("\r\n", "\n")))
}

/// The big databases are read through `sqlite.open` and compared with Python's dump of them.
#[test]
fn the_big_databases_are_read_as_python_reads_them_on_the_interpreter() {
    let Some((big, want)) = big_databases() else {
        eprintln!("skipped: no Python 3 with sqlite3");
        return;
    };
    let dir = package("sqlite-big-interp");
    let o = common::siq_in(&dir, &["run", "src/dirmain.sq", "--", &big.to_string_lossy()]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""));
    assert_same(&o.stdout, &want, "interpreter, big databases");
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(&big);
}

#[test]
fn the_laws_and_the_damaged_files_hold() {
    let dir = package("sqlite-props");
    let o = common::siq_in(&dir, &["test", "src/props.sq", "--jobs", "4"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""), "{}", o.stdout);
    assert!(o.stdout.contains(" passed, 0 failed"), "{}", o.stdout);
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn the_answers_are_the_same_natively_for_every_number_of_threads() {
    let dir = package("sqlite-native");
    let exe = dir.join(if cfg!(windows) { "answers.exe" } else { "answers" });
    let o = common::siq_in(&dir, &["build", "src/main.sq", "-o", &exe.to_string_lossy(), "--check-leaks"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    let dir_exe = dir.join(if cfg!(windows) { "dirdump.exe" } else { "dirdump" });
    let o = common::siq_in(&dir, &["build", "src/dirmain.sq", "-o", &dir_exe.to_string_lossy(), "--check-leaks"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    let big = big_databases();
    for threads in ["1", "2", "8"] {
        let ran = common::output_within(Command::new(&exe).env("SIQ_THREADS", threads)).unwrap();
        assert_eq!((ran.status.code(), String::from_utf8_lossy(&ran.stderr).into_owned()), (Some(0), String::new()), "{threads} threads");
        assert_same(&common::text(&ran.stdout), &expected(), &format!("native, {threads} threads"));
        if let Some((bigdir, want)) = &big {
            let ran = common::output_within(Command::new(&dir_exe).env("SIQ_THREADS", threads).arg(bigdir)).unwrap();
            assert_eq!((ran.status.code(), String::from_utf8_lossy(&ran.stderr).into_owned()), (Some(0), String::new()), "{threads} threads, big");
            assert_same(&common::text(&ran.stdout), want, &format!("native, {threads} threads, big databases"));
        }
    }
    if let Some((bigdir, _)) = big {
        let _ = std::fs::remove_dir_all(&bigdir);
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
fn the_answers_are_the_same_on_wasm() {
    let dir = package("sqlite-wasm");
    let module = dir.join("answers.wasm");
    let o = common::siq_in(&dir, &["build", "src/main.sq", "--target", "wasm", "-o", &module.to_string_lossy(), "--check-leaks"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    match runtime() {
        None => eprintln!("skipped: no WASI runtime (wasmtime or node)"),
        Some(cmd) => {
            let ran = Command::new(&cmd[0]).args(&cmd[1..]).arg(&module).output().unwrap();
            assert_eq!((ran.status.code(), common::text(&ran.stderr)), (Some(0), String::new()));
            assert_same(&common::text(&ran.stdout), &expected(), "wasm");
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

fn sql_golden() -> PathBuf {
    common::root().join("compiler/tests/sqlite/tools/golden_sql.py")
}

/// A Python 3 whose SQLite is one of the versions the committed answers were made with (3.45 to 3.49).
fn sql_python() -> Option<String> {
    let py = python()?;
    let ok = Command::new(&py).arg("-I").arg(sql_golden()).arg("supported").output().is_ok_and(|o| o.status.success());
    if !ok {
        eprintln!("skipped: Python's SQLite is not 3.45 to 3.49");
        return None;
    }
    Some(py)
}

fn sql_expected() -> String {
    std::fs::read_to_string(common::root().join("compiler/tests/sqlite/sql/expected.txt")).unwrap().replace("\r\n", "\n")
}

#[test]
fn the_sql_answers_are_pythons_on_the_interpreter() {
    let dir = package("sqlite-sql-interp");
    let o = common::siq_in(&dir, &["run", "src/sqlmain.sq"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""));
    assert_same(&o.stdout, &sql_expected(), "sql, interpreter");
    let _ = std::fs::remove_dir_all(&dir);
}

/// Python runs the committed statements on the committed databases and says what `expected.txt` says.
#[test]
fn python_agrees_with_the_expected_sql_answers() {
    let Some(py) = sql_python() else {
        return;
    };
    let ran = Command::new(&py).arg("-I").arg(sql_golden()).arg("check").output().unwrap();
    assert!(ran.status.success(), "{}{}", String::from_utf8_lossy(&ran.stdout), String::from_utf8_lossy(&ran.stderr));
}

/// New databases and random statements, made now by Python (two fixed seeds), answered by Python and by `sqlite.sql`.
#[test]
fn random_statements_are_answered_as_python_answers_them() {
    let Some(py) = sql_python() else {
        return;
    };
    let data = common::scratch("sqlite-sql-random");
    for (seed, n) in [("20261207", "400"), ("77", "250")] {
        let made = Command::new(&py).arg("-I").arg(sql_golden()).arg("write").arg(&data).arg(seed).arg(n).output().unwrap();
        assert!(made.status.success(), "{}", String::from_utf8_lossy(&made.stderr));
        let want = std::fs::read_to_string(data.join("expected.txt")).unwrap().replace("\r\n", "\n");
        let dir = package("sqlite-sql-random-run");
        let o = common::siq_in(&dir, &["run", "src/dirsql.sq", "--", &data.to_string_lossy()]);
        assert_eq!((o.status, o.stderr.as_str()), (0, ""), "seed {seed}");
        assert_same(&o.stdout, &want, &format!("sql, random statements of seed {seed}"));
        let _ = std::fs::remove_dir_all(&dir);
    }
    let _ = std::fs::remove_dir_all(&data);
}

#[test]
fn the_sql_laws_and_the_refused_statements_hold() {
    let dir = package("sqlite-sql-props");
    let o = common::siq_in(&dir, &["test", "src/sqlprops.sq", "--jobs", "4"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""), "{}", o.stdout);
    assert!(o.stdout.contains(" passed, 0 failed"), "{}", o.stdout);
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn the_sql_answers_are_the_same_natively_for_every_number_of_threads() {
    let dir = package("sqlite-sql-native");
    let exe = dir.join(if cfg!(windows) { "sqlanswers.exe" } else { "sqlanswers" });
    let o = common::siq_in(&dir, &["build", "src/sqlmain.sq", "-o", &exe.to_string_lossy(), "--check-leaks"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    for threads in ["1", "8"] {
        let ran = common::output_within(Command::new(&exe).env("SIQ_THREADS", threads)).unwrap();
        assert_eq!((ran.status.code(), String::from_utf8_lossy(&ran.stderr).into_owned()), (Some(0), String::new()), "{threads} threads");
        assert_same(&common::text(&ran.stdout), &sql_expected(), &format!("sql, native, {threads} threads"));
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_sql_answers_are_the_same_on_wasm() {
    let dir = package("sqlite-sql-wasm");
    let module = dir.join("sqlanswers.wasm");
    let o = common::siq_in(&dir, &["build", "src/sqlmain.sq", "--target", "wasm", "-o", &module.to_string_lossy(), "--check-leaks"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    match runtime() {
        None => eprintln!("skipped: no WASI runtime (wasmtime or node)"),
        Some(cmd) => {
            let ran = Command::new(&cmd[0]).args(&cmd[1..]).arg(&module).output().unwrap();
            assert_eq!((ran.status.code(), common::text(&ran.stderr)), (Some(0), String::new()));
            assert_same(&common::text(&ran.stdout), &sql_expected(), "sql, wasm");
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

// ---------------------------------------------------------------------------------------------------------------------------------------------
// The oracle for writes (9.229): `golden_sqlite.py check DIR`, `mutate`, `fixtures`, `rollback`, `replay`. No Siqod code runs here.
// ---------------------------------------------------------------------------------------------------------------------------------------------

fn golden_run(py: &str, args: &[&std::ffi::OsStr]) -> std::process::Output {
    Command::new(py).arg("-I").arg(golden()).args(args).env("SIQOD_TEST_TMP", common::tmp_base()).output().unwrap()
}

fn os(s: &str) -> &std::ffi::OsStr {
    std::ffi::OsStr::new(s)
}

/// Python's integrity_check and quick_check pass on every committed database and on every big one.
#[test]
fn the_checker_passes_on_every_database_of_dbs_and_of_big() {
    let Some(py) = python() else {
        eprintln!("skipped: no Python 3 with sqlite3");
        return;
    };
    let small = common::root().join("compiler/tests/sqlite/dbs");
    let o = golden_run(&py, &[os("check"), small.as_os_str()]);
    let text = String::from_utf8_lossy(&o.stdout).replace("\r\n", "\n");
    assert!(o.status.success(), "{text}{}", String::from_utf8_lossy(&o.stderr));
    assert_eq!(text.lines().filter(|l| l.starts_with("# ")).count(), 14, "{text}");
    assert!(text.lines().filter(|l| l.starts_with("# ") && !l.contains("empty file")).all(|l| l.contains("integrity_check=ok quick_check=ok")), "{text}");
    // the dump after the notes is the dump of `dump DIR`, so a file written by Siqod can be compared with its own dump line by line
    let plain = golden_run(&py, &[os("dump"), small.as_os_str()]);
    let without_notes: String = text.lines().filter(|l| !l.starts_with("# ")).map(|l| format!("{l}\n")).collect();
    assert_same(&without_notes, &String::from_utf8_lossy(&plain.stdout).replace("\r\n", "\n"), "check against dump");
    let Some((big, _)) = big_databases() else { return };
    let o = golden_run(&py, &[os("check"), big.as_os_str()]);
    let text = String::from_utf8_lossy(&o.stdout).to_string();
    assert!(o.status.success(), "{}{}", text.lines().filter(|l| l.starts_with("# ")).collect::<Vec<_>>().join("\n"), String::from_utf8_lossy(&o.stderr));
    let _ = std::fs::remove_dir_all(&big);
}

/// 20 structural faults: the ones `integrity_check` reports and the ones it does not are recorded in `mutants.expected`. A later item may call a
/// fault 'caught by integrity_check' only if it is `reported` there; the flipped bit in a value is not (no checksum in the main file).
#[test]
fn the_mutants_are_reported_as_recorded() {
    let Some(py) = python() else {
        eprintln!("skipped: no Python 3 with sqlite3");
        return;
    };
    let o = golden_run(&py, &[os("mutate")]);
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let want = std::fs::read_to_string(common::root().join("compiler/tests/sqlite/mutants.expected")).unwrap().replace("\r\n", "\n");
    assert_same(&String::from_utf8_lossy(&o.stdout).replace("\r\n", "\n"), &want, "mutants");
}

/// The fixtures (hot journal, PERSIST leftover, torn logs, freelist-heavy, fragmented) are made, Python opens each, rolls the hot journal back to the
/// bytes of before the transaction, and the log files are the ones the names say.
#[test]
fn the_fixtures_are_made_and_python_recovers_them() {
    let Some(py) = python() else {
        eprintln!("skipped: no Python 3 with sqlite3");
        return;
    };
    let dir = common::scratch("sqlite-fixtures");
    let o = golden_run(&py, &[os("fixtures"), dir.as_os_str()]);
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let o = golden_run(&py, &[os("check"), dir.as_os_str()]);
    let text = String::from_utf8_lossy(&o.stdout).to_string();
    assert!(o.status.success(), "{text}{}", String::from_utf8_lossy(&o.stderr));
    for (name, note) in [("hot_journal.db", "journal=journal"), ("persist_leftover.db", "journal=leftover"), ("wal_header_only.db", "wal=32")] {
        assert!(text.lines().any(|l| l.starts_with(&format!("# {name}:")) && l.contains(note)), "{name} {note}\n{text}");
    }
    let rolled = common::scratch("sqlite-fixtures-rolled");
    let o = golden_run(&py, &[os("rollback"), dir.as_os_str(), rolled.as_os_str()]);
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    assert_eq!(std::fs::read(rolled.join("hot_journal.db")).unwrap(), std::fs::read(dir.join("hot_journal_pre.db")).unwrap(), "rollback");
    let dump = golden_run(&py, &[os("dump"), dir.as_os_str()]);
    let dump = String::from_utf8_lossy(&dump.stdout).replace("\r\n", "\n");
    let section = |name: &str| dump.split("== ").find(|s| s.starts_with(&format!("{name}\n"))).unwrap_or_default().to_string();
    assert!(section("hot_journal.db").contains("ERR HotJournal"));
    // a committed log is merged (Python's reading of it, above, is SQLite's own recovery and checkpoint of a copy)
    for name in ["wal_full.db", "wal_last_frame_cut.db", "wal_stale_salts.db"] {
        assert!(!section(name).contains("ERR ") && section(name).contains("\nR "), "{name}\n{}", section(name));
    }
    // a header only, one frame without a commit, and a flipped byte in frame 2 (frame 1 is no commit) are no transaction; a PERSIST leftover is not hot
    for name in ["wal_header_only.db", "wal_one_frame.db", "wal_flipped_frame2.db", "persist_leftover.db"] {
        assert!(!section(name).contains("ERR "), "{name}");
    }
    // the reader says the same for every file (9.230): hot journal, committed log, torn logs, the leftover
    let pkg = package("sqlite-fixtures-siq");
    let o = common::siq_in(&pkg, &["run", "src/dirmain.sq", "--", &dir.to_string_lossy()]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""));
    assert_same(&o.stdout, &dump, "the reader on the fixtures");
    let _ = std::fs::remove_dir_all(&pkg);
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(&rolled);
}

/// `replay PLAN DB` prints the dump after every commit.
#[test]
fn replay_dumps_after_every_commit() {
    let Some(py) = python() else {
        eprintln!("skipped: no Python 3 with sqlite3");
        return;
    };
    let dir = common::scratch("sqlite-replay");
    let plan = dir.join("plan.txt");
    std::fs::write(
        &plan,
        "-- a plan\nCREATE TABLE t(a INTEGER PRIMARY KEY, b)\nBEGIN\nINSERT INTO t VALUES(1,'x')\nINSERT INTO t VALUES(2,'y')\nCOMMIT\nBEGIN\nINSERT INTO t VALUES(3,'z')\nROLLBACK\nINSERT INTO t VALUES(4,'w')\n",
    )
    .unwrap();
    let db = dir.join("r.db");
    let o = golden_run(&py, &[os("replay"), plan.as_os_str(), db.as_os_str()]);
    let text = String::from_utf8_lossy(&o.stdout).replace("\r\n", "\n");
    assert!(o.status.success(), "{text}{}", String::from_utf8_lossy(&o.stderr));
    assert_eq!(text.lines().filter(|l| l.starts_with("== commit ")).count(), 3, "{text}");
    let sections: Vec<&str> = text.split("== commit ").skip(1).collect();
    assert!(sections[1].contains("R T\"t\"|1|") && sections[1].contains("R T\"t\"|2|") && !sections[1].contains("R T\"t\"|3|"), "{text}");
    assert!(sections[2].contains("R T\"t\"|4|") && !sections[2].contains("R T\"t\"|3|"), "{text}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// 9.233: what the memory file system holds after `fs.power_cut()` is written to real files by `Memory.export` and the oracle opens it: the clean disk
/// passes `check` and Python's dump of it is the reader's; the eight outcomes of the cut in the middle of an unsynced page overwrite are all opened by
/// Python, and some of them differ from the clean disk.
#[test]
fn the_oracle_sees_the_disk_the_simulator_made() {
    let Some(py) = python() else {
        eprintln!("skipped: no Python 3 with sqlite3");
        return;
    };
    let pkg = package("sqlite-export");
    let out = common::scratch("sqlite-export-out");
    let o = common::siq_in(&pkg, &["run", "src/export.sq", "--", &out.to_string_lossy()]);
    assert_eq!((o.status, o.stderr.as_str(), o.stdout.trim()), (0, "", "exported"));
    let clean = out.join("clean/dir");
    let o = golden_run(&py, &[os("check"), clean.as_os_str()]);
    let text = String::from_utf8_lossy(&o.stdout).replace("\r\n", "\n");
    assert!(o.status.success() && text.contains("integrity_check=ok quick_check=ok"), "{text}");
    let reader = common::siq_in(&pkg, &["run", "src/dirmain.sq", "--", &clean.to_string_lossy()]);
    let without_notes: String = text.lines().filter(|l| !l.starts_with("# ")).map(|l| format!("{l}\n")).collect();
    assert_same(&reader.stdout, &without_notes, "the reader on the exported disk");
    let mut differing = 0;
    for v in 0..8 {
        let d = out.join(format!("cut{v}/dir"));
        let o = golden_run(&py, &[os("check"), d.as_os_str()]);
        assert!(String::from_utf8_lossy(&o.stdout).contains("# t.db:"), "cut{v}: {}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr));
        if std::fs::read(d.join("t.db")).unwrap() != std::fs::read(clean.join("t.db")).unwrap() {
            differing += 1;
        }
    }
    assert!(differing > 0 && differing < 8, "{differing} of 8 cuts differ from the clean disk");
    let _ = std::fs::remove_dir_all(&pkg);
    let _ = std::fs::remove_dir_all(&out);
}

/// 9.233: a sim test that writes a database page by page, cut by `fs.power_cut()`, leaves `DIR/seed-7/` with `siq test --sim --seed 7 --keep-fs DIR --keep-all`,
/// and the oracle opens the files of the disk after the cut and prints its integrity result.
#[test]
fn the_files_of_a_seed_kept_by_the_runner_are_opened_by_the_oracle() {
    let Some(py) = python() else {
        eprintln!("skipped: no Python 3 with sqlite3");
        return;
    };
    let pkg = package("sqlite-keep");
    let out = common::scratch("sqlite-keep-out");
    let o = common::siq_in(&pkg, &["test", "src/keepdb.sq", "--sim", "--seed", "7", "--keep-fs", &out.to_string_lossy(), "--keep-all"]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    let d = out.join("seed-7/dir");
    assert!(d.join("t.db").exists(), "{}{}", o.stdout, o.stderr);
    let o = golden_run(&py, &[os("check"), d.as_os_str()]);
    let text = String::from_utf8_lossy(&o.stdout).replace("\r\n", "\n");
    assert!(text.contains("# t.db:"), "{text}{}", String::from_utf8_lossy(&o.stderr));
    let _ = std::fs::remove_dir_all(&pkg);
}

// ---------------------------------------------------------------------------------------------------------------------------------------------
// The pager and the rollback journal (9.235)
// ---------------------------------------------------------------------------------------------------------------------------------------------

fn built(pkg: &Path, src: &str, name: &str) -> PathBuf {
    let exe = pkg.join(name);
    let o = common::siq_in(pkg, &["build", src, "-o", &exe.to_string_lossy()]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    exe
}

fn camp(exe: &Path, first: u32, count: u32, mutant: u32) -> String {
    let o = common::run_exe(exe, &[&first.to_string(), &count.to_string(), &mutant.to_string()]);
    assert!(o.status.success(), "{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr));
    String::from_utf8_lossy(&o.stdout).trim().to_string()
}

/// `src/pager.sq`: commit, rollback, the header numbers, a hot journal rolled back on open, a failed sync that kills the pager, calls after `close`, damaged journals (every byte of the
/// header and the first record changed, cut at every length, a count of -1) never a trap; the same under 8 seeds of `--sim`.
#[test]
fn the_pager_commits_rolls_back_and_recovers() {
    let pkg = package("sqlite-pager");
    let o = common::siq_in(&pkg, &["test", "src/pager.sq"]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    assert!(o.stdout.contains("7 passed, 0 failed"), "{}", o.stdout);
    #[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
    {
        let o = common::siq_in(&pkg, &["test", "src/pager.sq", "--native"]);
        assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
        assert!(o.stdout.contains("7 passed, 0 failed"), "{}", o.stdout);
    }
    let o = common::siq_in(&pkg, &["test", "src/pager.sq", "--sim", "--sim-runs", "8"]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    assert!(o.stdout.contains("7 passed, 0 failed"), "{}", o.stdout);
    let _ = std::fs::remove_dir_all(&pkg);
}

/// The crash campaign: 1,000 random plans (1 to 8 transactions of 1 to 30 page writes, page sizes 512 and 4096, growth and truncation, device sectors of 512 and 4096),
/// each cut at every sync boundary (three variants) and at 50 random places: after a restart the database is the state after the last finished transaction or after
/// the next one, byte for byte, in every one of about 117,000 cuts. Natively; 20 seeds of the interpreter run under `--sim` (each seed draws its own plan and its own
/// power failures).
#[test]
fn a_thousand_plans_cut_everywhere_leave_the_old_state_or_the_new_one() {
    let pkg = package("sqlite-campaign");
    let exe = built(&pkg, "src/pagercamp.sq", "camp.exe");
    let line = camp(&exe, 1, 1000, 0);
    assert!(line.starts_with("seeds 1000 cuts ") && line.contains("failing_seeds 0 failures 0"), "{line}");
    let cuts: u32 = line.split("cuts ").nth(1).unwrap().split(' ').next().unwrap().parse().unwrap();
    assert!(cuts > 100_000, "{line}");
    let o = common::siq_in(&pkg, &["test", "src/pagercamp.sq", "--sim", "--sim-runs", "20"]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    let _ = std::fs::remove_dir_all(&pkg);
}

/// The five mutants of the commit (no sync after the count, the count before the body is synced, no database sync before the journal goes, pages that share a sector
/// with a changed page not journaled, no `sync_dir` after the journal is synced) each make the campaign fail within 200 seeds.
#[test]
fn each_mutant_of_the_commit_is_caught_within_200_seeds() {
    let pkg = package("sqlite-mutants");
    let exe = built(&pkg, "src/pagercamp.sq", "camp.exe");
    for m in 1..=5 {
        let line = camp(&exe, 1, 200, m);
        assert!(!line.contains("failing_seeds 0 "), "mutant {m} was not caught: {line}");
    }
    let _ = std::fs::remove_dir_all(&pkg);
}

/// Interop: the transaction that turns tiny.db into autovac.db (and back, the file getting shorter) is cut at every sync boundary and in the middle of the changes of the
/// database; Python opens each cut (a hot journal rolled back by its own recovery), passes `integrity_check` and gives the file as it was before or as it is after, byte
/// for byte, and the pager's own recovery gives the same bytes. A hot journal made by Python (`make_hot_journal`: a journal of several headers) is rolled back by the
/// pager to the same bytes as by Python.
#[test]
fn python_opens_the_cuts_of_the_pager_and_the_pager_rolls_back_what_python_wrote() {
    let Some(py) = python() else {
        eprintln!("skipped: no Python 3 with sqlite3");
        return;
    };
    let pkg = package("sqlite-pagerio");
    let exe = built(&pkg, "src/pagerio.sq", "pio.exe");
    for mode in ["forward", "back"] {
        let out = common::scratch(&format!("sqlite-pagerio-{mode}"));
        let o = common::run_exe(&exe, &["cuts", &out.to_string_lossy(), mode]);
        assert!(o.status.success(), "{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr));
        let before = std::fs::read(out.join("a/t.db")).unwrap();
        let after = std::fs::read(out.join("final/t.db")).unwrap();
        assert_ne!(before, after);
        let (mut hot, mut was_before, mut was_after) = (0, 0, 0);
        for e in std::fs::read_dir(&out).unwrap() {
            let d = e.unwrap().path();
            if !d.file_name().unwrap().to_string_lossy().starts_with("cut") {
                continue;
            }
            let o = golden_run(&py, &[os("check"), d.as_os_str()]);
            let text = String::from_utf8_lossy(&o.stdout).replace("\r\n", "\n");
            assert!(text.contains("integrity_check=ok quick_check=ok"), "{mode} {}: {text}", d.display());
            if d.join("t.db-journal").exists() {
                hot += 1;
            }
            let rolled = common::scratch(&format!("sqlite-pagerio-rolled-{mode}"));
            let r = golden_run(&py, &[os("rollback"), d.as_os_str(), rolled.as_os_str()]);
            assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stderr));
            let got = std::fs::read(rolled.join("t.db")).unwrap();
            if got == before {
                was_before += 1;
            } else if got == after {
                was_after += 1;
            } else {
                panic!("{mode} {}: Python's recovery gives neither the file before nor the file after", d.display());
            }
            let mine = common::scratch(&format!("sqlite-pagerio-mine-{mode}"));
            let o = common::run_exe(&exe, &["recover", &d.to_string_lossy(), &mine.to_string_lossy()]);
            assert!(o.status.success(), "{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr));
            assert_eq!(std::fs::read(mine.join("t.db")).unwrap(), got, "{mode} {}: the pager's recovery and Python's differ", d.display());
            let _ = std::fs::remove_dir_all(&rolled);
            let _ = std::fs::remove_dir_all(&mine);
        }
        assert!(hot > 0 && was_before > 0 && was_after > 0, "{mode}: {hot} hot journals, {was_before} before, {was_after} after");
        let _ = std::fs::remove_dir_all(&out);
    }
    // a hot journal Python wrote (cache_size=5 spills pages: several journal headers), rolled back by the pager and by Python to the file before the transaction
    let fx = common::scratch("sqlite-pagerio-fixtures");
    let o = golden_run(&py, &[os("fixtures"), fx.as_os_str()]);
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let mine = common::scratch("sqlite-pagerio-fixtures-mine");
    let o = common::run_exe(&exe, &["recover", &fx.to_string_lossy(), &mine.to_string_lossy()]);
    assert!(o.status.success(), "{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr));
    let pre = std::fs::read(fx.join("hot_journal_pre.db")).unwrap();
    assert_eq!(std::fs::read(mine.join("hot_journal.db")).unwrap(), pre, "the pager's rollback of Python's hot journal");
    assert!(!mine.join("hot_journal.db-journal").exists());
    let rolled = common::scratch("sqlite-pagerio-fixtures-rolled");
    let r = golden_run(&py, &[os("rollback"), fx.as_os_str(), rolled.as_os_str()]);
    assert!(r.status.success());
    assert_eq!(std::fs::read(rolled.join("hot_journal.db")).unwrap(), pre, "Python's rollback of its own hot journal");
    let _ = std::fs::remove_dir_all(&pkg);
}

// ---------------------------------------------------------------------------------------------------------------------------------------------
// A database that stays in its file (9.234): `sqlite.open_file`
// ---------------------------------------------------------------------------------------------------------------------------------------------

fn filedb_lines(exe: &Path, dir: &Path) -> String {
    let o = common::run_exe(exe, &[&dir.to_string_lossy()]);
    assert!(o.status.success(), "{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr));
    let text = common::text(&o.stdout);
    assert!(!text.contains("DIFF"), "the file and the bytes differ:\n{text}");
    text
}

/// `src/filedb.sq` opens every database of a directory twice, from the bytes and from the file (the default cache, then 2 pages, which evicts on every step of a walk),
/// and asks both the same: the header and schema, every scan, a sample of rowid and key lookups, every index range, bounded ranges and `index_rows`. The committed
/// databases, the big ones (every page size, UTF-16, auto-vacuum, a WAL file) and the fixtures (a hot journal and a committed log are refused the same way).
#[test]
fn a_database_read_from_its_file_says_what_the_same_bytes_say() {
    let pkg = package("sqlite-filedb");
    let exe = built(&pkg, "src/filedb.sq", "filedb.exe");
    let text = filedb_lines(&exe, &pkg.join("dbs"));
    assert_eq!(text.lines().count(), 14, "{text}");
    assert!(text.lines().all(|l| l.contains(": same") && l.contains("| cache 2: same")), "{text}");
    if let Some(py) = python() {
        let big = common::scratch("sqlite-filedb-big");
        let o = golden_run(&py, &[os("big"), big.as_os_str()]);
        assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
        let text = filedb_lines(&exe, &big);
        assert!(text.lines().count() >= 12 && text.lines().all(|l| l.contains(": same") && l.contains("| cache 2: same")), "{text}");
        let fx = common::scratch("sqlite-filedb-fixtures");
        let o = golden_run(&py, &[os("fixtures"), fx.as_os_str()]);
        assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
        let text = filedb_lines(&exe, &fx);
        assert!(text.contains("hot_journal.db: same refusal HotJournal") && text.contains("wal_full.db: same:"), "{text}");
        assert!(text.contains("persist_leftover.db: same:") && text.contains("wal_header_only.db: same:"), "{text}");
        let _ = std::fs::remove_dir_all(&big);
        let _ = std::fs::remove_dir_all(&fx);
    }
    let _ = std::fs::remove_dir_all(&pkg);
}

/// A 24 MiB database (Python made it: about 120,000 rows and an index) is searched through the file: 2,000 lookups and a range of the index with the rows it names are
/// right (each row checked against the formula that made it), the cache never holds more than its 2,048 pages (the 2,000 lookups touch fewer), and the range reads a few hundred pages, not 6,000.
#[test]
fn a_database_larger_than_the_cache_is_searched_by_reading_the_pages_it_needs() {
    let Some(py) = python() else {
        eprintln!("skipped: no Python 3 with sqlite3");
        return;
    };
    let pkg = package("sqlite-hugeprobe");
    let exe = built(&pkg, "src/hugeprobe.sq", "hugeprobe.exe");
    let dir = common::scratch("sqlite-hugeprobe-db");
    let db = dir.join("huge.db");
    let o = golden_run(&py, &[os("huge"), db.as_os_str(), os("24")]);
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let rows: i64 = String::from_utf8_lossy(&o.stdout).trim().trim_start_matches("rows: ").parse().unwrap();
    let run = |mode: &str| {
        let o = common::run_exe(&exe, &[&db.to_string_lossy(), mode, &rows.to_string()]);
        assert!(o.status.success(), "{mode}: {}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr));
        common::text(&o.stdout)
    };
    // the number in front of `after` on the last line
    let number = |text: &str, after: &str| -> i64 {
        let last = text.lines().last().unwrap();
        last.split(after).next().unwrap().rsplit(' ').find(|w| !w.is_empty()).unwrap().trim_end_matches(',').parse().unwrap()
    };
    let text = run("file-lookup");
    assert!(text.contains("2000 lookups, 0 wrong"), "{text}");
    assert!(text.lines().next().unwrap().contains("1 page reads"), "the open reads page 1 and the schema is on it: {text}");
    let cached = number(&text, " pages cached");
    assert!(cached > 1000 && cached <= 2048, "the cache holds at most its 2048 pages: {text}");
    let text = run("file-range");
    assert!(text.contains(" 0 wrong,"), "{text}");
    let entries = number(&text, " entries");
    assert!(entries > 0, "{text}");
    let reads = number(&text, " page reads");
    assert!(reads < 600, "a range of {entries} entries read {reads} pages: {text}");
    let text = run("file-scan");
    assert!(text.contains(&format!("scan: {rows} rows, 0 wrong")), "{text}");
    // the same walk without the list of rows (`scan_each`): every row checked as it comes, the pages it keeps are the cache (9.237)
    let text = run("file-scan-each");
    assert!(text.contains(&format!("scan_each: {rows} rows, 0 wrong")), "{text}");
    let cached = number(&text, " pages cached");
    assert!(cached > 1000 && cached <= 2048, "the cache holds at most its 2048 pages: {text}");
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(&pkg);
}

// ---------------------------------------------------------------------------------------------------------------------------------------------
// The table b-tree writer, insert side (9.236)
// ---------------------------------------------------------------------------------------------------------------------------------------------

/// `src/writer.sq` on the interpreter: new databases of four page sizes take rows in and out of order (some in transactions, some rowids refused) and the reader finds exactly the
/// model's rows; every payload edge (X-1, X, X+1, M, the sizes where K changes, three and seventy pages); the rowid rules; a refused insert changes nothing; the lock-byte page
/// (moved to page 20) is never used; a free leaf is never read and the free list is used before the file grows; databases the writer does not write are refused; damaged copies (every
/// third byte of the first 200, every 23rd after, three values each, and a cut file) never trap the writer and the file reader says what the bytes reader says.
#[test]
fn the_writer_puts_rows_in_as_a_model_says_on_the_interpreter() {
    let pkg = package("sqlite-writer");
    let o = common::siq_in(&pkg, &["test", "src/writer.sq"]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    assert!(o.stdout.contains("9 passed, 0 failed"), "{}", o.stdout);
    let _ = std::fs::remove_dir_all(&pkg);
}

/// `writerio` makes four databases on the real disk (page sizes 512, 1024, 4096, 65536; random inserts at every payload edge, transactions of several rows, rowids in use refused).
/// Python's `integrity_check` and `quick_check` pass on each, the reader of std.sqlite prints what Python prints (`dirmain` against `dump`), and SQLite itself then inserts, deletes and
/// updates in the files (200 rows of several sizes, every third row gone, five rows of 9,000 bytes) and `integrity_check` still passes.
#[test]
fn python_checks_the_files_the_writer_made_and_writes_into_them() {
    let Some(py) = python() else {
        eprintln!("skipped: no Python 3 with sqlite3");
        return;
    };
    let pkg = package("sqlite-writerio");
    let exe = built(&pkg, "src/writerio.sq", "wio.exe");
    let out = common::scratch("sqlite-writerio-out");
    let o = common::run_exe(&exe, &[&out.to_string_lossy(), "3", "150"]);
    assert!(o.status.success(), "{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr));
    let lines = common::text(&o.stdout);
    assert_eq!(lines.lines().count(), 4, "{lines}");
    let o = golden_run(&py, &[os("check"), out.as_os_str()]);
    let text = String::from_utf8_lossy(&o.stdout).replace("\r\n", "\n");
    assert!(o.status.success(), "{text}{}", String::from_utf8_lossy(&o.stderr));
    assert_eq!(text.matches("integrity_check=ok quick_check=ok").count(), 4, "{text}");
    let reader = common::siq_in(&pkg, &["run", "src/dirmain.sq", "--", &out.to_string_lossy()]);
    assert_eq!((reader.status, reader.stderr.as_str()), (0, ""));
    let without_notes: String = text.lines().filter(|l| !l.starts_with("# ")).map(|l| format!("{l}\n")).collect();
    assert_same(&reader.stdout, &without_notes, "the reader on the files the writer made");
    let o = golden_run(&py, &[os("touch"), out.as_os_str()]);
    let text = String::from_utf8_lossy(&o.stdout).to_string();
    assert!(o.status.success(), "{text}{}", String::from_utf8_lossy(&o.stderr));
    assert_eq!(text.matches("integrity_check=ok").count(), 4, "{text}");
    let _ = std::fs::remove_dir_all(&pkg);
    let _ = std::fs::remove_dir_all(&out);
}

fn wcamp(exe: &Path, args: &[&str]) -> String {
    let o = common::run_exe(exe, args);
    assert!(o.status.success(), "{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr));
    String::from_utf8_lossy(&o.stdout).trim().to_string()
}

/// The model campaign, natively: 8 seeds (seeds 4 to 11: 4 page sizes twice, a free list on seeds 4, 7 and 10, the lock-byte page at page 20 on seed 10) of 1,200 inserts each on a memory disk in
/// transactions of 1 to 8: the rows of each commit are found by `lookup`, every 100th commit and the end are a full scan equal to the model, the free list is as long as the header says,
/// the lock page is empty. Every 60th commit of four seeds is written to the real disk: Python's `integrity_check` passes and its dump is the reader's.
#[test]
fn the_model_campaign_agrees_with_the_model_and_with_python() {
    let pkg = package("sqlite-wmodel");
    let exe = built(&pkg, "src/writercamp.sq", "wc.exe");
    let out = common::scratch("sqlite-wmodel-out");
    let line = wcamp(&exe, &["model", "4", "8", "1200", "0", "0", &out.to_string_lossy(), "60"]);
    assert!(line.starts_with("model seeds 8 ops 1200 commits ") && line.contains("failing_seeds 0 "), "{line}");
    let exported: u32 = line.split("exported ").nth(1).unwrap().split(' ').next().unwrap().parse().unwrap();
    assert!(exported >= 16, "{line}");
    if let Some(py) = python() {
        let o = golden_run(&py, &[os("check"), out.as_os_str()]);
        let text = String::from_utf8_lossy(&o.stdout).replace("\r\n", "\n");
        assert!(o.status.success(), "{}{}", &text[..text.len().min(2000)], String::from_utf8_lossy(&o.stderr));
        assert_eq!(text.matches("integrity_check=ok quick_check=ok").count() as u32, exported, "{}", &text[..text.len().min(2000)]);
        // (the reader natively: the files are up to 37 MB and the interpreter would take minutes)
        let dirdump = built(&pkg, "src/dirmain.sq", "dirdump.exe");
        let reader = common::run_exe(&dirdump, &[&out.to_string_lossy()]);
        assert!(reader.status.success(), "{}", String::from_utf8_lossy(&reader.stderr));
        let without_notes: String = text.lines().filter(|l| !l.starts_with("# ")).map(|l| format!("{l}\n")).collect();
        assert_same(&common::text(&reader.stdout), &without_notes, "the reader on the files of the model campaign");
    }
    let _ = std::fs::remove_dir_all(&pkg);
    let _ = std::fs::remove_dir_all(&out);
}

/// Five faults of the writer (a wrong key goes up at a split, an overflow chain is cut, a free leaf is not counted off, the lock-byte page is used, a new cell goes first) are each found by
/// the model campaign within 8 seeds.
#[test]
fn each_fault_of_the_writer_is_found_by_the_model_campaign() {
    let pkg = package("sqlite-wmutants");
    let exe = built(&pkg, "src/writercamp.sq", "wc.exe");
    for m in 1..=5 {
        let line = wcamp(&exe, &["model", "1", "8", "1500", &m.to_string()]);
        assert!(!line.contains("failing_seeds 0 "), "writer fault {m} was not found: {line}");
    }
    let _ = std::fs::remove_dir_all(&pkg);
}

/// The crash campaign over inserts: 1,000 plans of 1 to 5 transactions of 1 to 10 inserts (page sizes 512 and 4096, device sectors 512 and 4096, a free list on a third of them) on a
/// disk that loses power, cut at every sync boundary (three variants), before each sync (four) and at 50 random places: after a restart the file is, byte for byte, the file after the last
/// transaction that finished or the one after it, and each of those files holds the model's rows. Natively; the interpreter runs three seeds of the same plans under `--sim`.
/// The five faults of the pager's commit are each found again with inserts as the workload.
#[test]
fn a_thousand_insert_plans_cut_everywhere_leave_the_old_state_or_the_new_one() {
    let pkg = package("sqlite-wcrash");
    let exe = built(&pkg, "src/writercamp.sq", "wc.exe");
    let line = wcamp(&exe, &["crash", "1", "1000"]);
    assert!(line.starts_with("crash seeds 1000 cuts ") && line.contains("failing_seeds 0 failures 0"), "{line}");
    let cuts: u32 = line.split("cuts ").nth(1).unwrap().split(' ').next().unwrap().parse().unwrap();
    assert!(cuts > 100_000, "{line}");
    for m in 1..=5 {
        let line = wcamp(&exe, &["crash", "1", "200", "0", &m.to_string()]);
        assert!(!line.contains("failing_seeds 0 "), "pager fault {m} was not found with inserts: {line}");
    }
    let o = common::siq_in(&pkg, &["test", "src/writercamp.sq", "--sim", "--sim-runs", "3", "--filter", "after any cut"]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    assert!(o.stdout.contains("1 passed, 0 failed"), "{}", o.stdout);
    let _ = std::fs::remove_dir_all(&pkg);
}

/// Slow (about a minute and 1.1 GB of disk; `cargo test -- --ignored`): the writer makes a database of 65,536-byte pages that is longer than 1 GiB, so the page that holds the
/// lock byte of SQLite (byte 1,073,741,824, page 16385) must be skipped. Python reads every row, the page count and `integrity_check` are what the writer says.
#[test]
#[ignore]
fn a_database_longer_than_a_gibibyte_skips_the_lock_byte_page() {
    let Some(py) = python() else {
        eprintln!("skipped: no Python 3 with sqlite3");
        return;
    };
    let pkg = package("sqlite-bigfile");
    let exe = built(&pkg, "src/bigfile.sq", "bigfile.exe");
    let dir = common::scratch("sqlite-bigfile-out");
    let db = dir.join("huge.db");
    let line = wcamp(&exe, &[&db.to_string_lossy()]);
    let rows: i64 = line.split("rows ").nth(1).unwrap().split(' ').next().unwrap().parse().unwrap();
    let pages: i64 = line.split("pages ").nth(1).unwrap().trim().parse().unwrap();
    assert!(pages > 16385, "{line}");
    assert_eq!(std::fs::metadata(&db).unwrap().len() as i64, pages * 65536, "{line}");
    let script = "import sqlite3,sys\nc=sqlite3.connect(sys.argv[1])\nprint(c.execute('select count(*) from t').fetchone()[0])\nprint(c.execute('pragma page_count').fetchone()[0])\nprint(c.execute('pragma integrity_check').fetchall()[0][0])\n";
    let o = Command::new(&py).arg("-I").arg("-c").arg(script).arg(&db).output().unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let got = String::from_utf8_lossy(&o.stdout).replace("\r\n", "\n");
    assert_eq!(got, format!("{rows}\n{pages}\nok\n"), "{line}");
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(&pkg);
}

/// The lock-byte page moved to page 20 (the campaign does it on seed 3, a 65,536-byte-page database of 570 pages): the writer never uses page 20, Python reads the file and every row
/// (the model run checked them against its model), and the only thing `integrity_check` says is that page 20 is never used, which is true on purpose (SQLite's own lock-byte page is
/// at byte 1,073,741,824; the page of the test is not).
#[test]
fn python_reads_a_database_whose_lock_byte_page_was_moved_to_page_20() {
    let Some(py) = python() else {
        eprintln!("skipped: no Python 3 with sqlite3");
        return;
    };
    let pkg = package("sqlite-wlock");
    let exe = built(&pkg, "src/writercamp.sq", "wc.exe");
    let out = common::scratch("sqlite-wlock-out");
    let line = wcamp(&exe, &["model", "3", "1", "1500", "0", "0", &out.to_string_lossy(), "1000000"]);
    assert!(line.contains("failing_seeds 0 ") && line.contains("exported 1 "), "{line}");
    let db = out.join("s3-c0.db");
    let script = "import sqlite3,sys\nc=sqlite3.connect(sys.argv[1])\nprint(c.execute('select count(*) from t').fetchone()[0])\nprint(c.execute('select count(*) from t where a is not null').fetchone()[0])\nprint(c.execute('pragma integrity_check').fetchall()[0][0].replace(chr(10),' '))\n";
    let o = Command::new(&py).arg("-I").arg("-c").arg(script).arg(&db).output().unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let got = String::from_utf8_lossy(&o.stdout).replace("\r\n", "\n");
    let lines: Vec<&str> = got.lines().collect();
    assert!(lines[0].parse::<i64>().unwrap() > 1000 && lines[0] == lines[1], "{got}");
    assert_eq!(lines[2], "*** in database main *** Page 20: never used", "{got}");
    let bytes = std::fs::read(&db).unwrap();
    assert!(bytes[19 * 65536..20 * 65536].iter().all(|b| *b == 0), "page 20 was written");
    let _ = std::fs::remove_dir_all(&pkg);
    let _ = std::fs::remove_dir_all(&out);
}

// ---------------------------------------------------------------------------------------------------------------------------------------------
// The table b-tree writer, delete and update side (9.237)
// ---------------------------------------------------------------------------------------------------------------------------------------------

/// `src/writerdel.sq` on the interpreter: every row of a table goes out in a random order (in transactions and out of them) and every page but the three of the schema ends on the free list;
/// an overflow chain is given back by a delete and by an update and taken again; a rowid changes (one in use is refused and changes nothing, in a transaction too); a page that grows
/// is split; `delete_row` and `update_row`; a table that lost nine rows of ten gives back most of its pages (neighbouring leaves are merged); deletes and updates on damaged copies never trap.
/// The audit of `wlib.audit` (every page is in one place, leaves at one depth, rowids in order, the free list as long as the header says) runs after each.
#[test]
fn the_writer_deletes_and_updates_as_a_model_says_on_the_interpreter() {
    let pkg = package("sqlite-writerdel");
    let o = common::siq_in(&pkg, &["test", "src/writerdel.sq"]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    assert!(o.stdout.contains("8 passed, 0 failed"), "{}", o.stdout);
    let _ = std::fs::remove_dir_all(&pkg);
}

/// Range deletes: tables of 600 rows (page sizes 512 and 1024, three levels) lose all their rows in ascending order, in descending order, from the middle outwards and in blocks of 25; the
/// whole file is audited after every delete (`wlib.audit`, which also refuses an interior page below the root with one child) and the rows are the model's; 120 states (every 40th delete)
/// are written out and Python's `integrity_check` and `quick_check` pass on each and SQLite then writes into each file itself. Without the repair of thin interior pages (fault 11) SQLite
/// says "database disk image is malformed" on such a file and the audit finds it. A second run of 20,000 rows (four levels, shuffled inserts) reaches the repair that recurses and the one that
/// moves a cell over from a neighbour with no room (temporary faults put in those branches made it stop).
#[test]
fn range_deletes_leave_files_that_python_accepts_and_the_audit_refuses_a_page_with_one_child() {
    let pkg = package("sqlite-rangedel");
    let exe = built(&pkg, "src/rangedel.sq", "rd.exe");
    let out = common::scratch("sqlite-rangedel-out");
    let line = wcamp(&exe, &[&out.to_string_lossy(), "600", "40"]);
    assert_eq!(line, "rangedel: 120 files, 0 failures");
    if let Some(py) = python() {
        let o = golden_run(&py, &[os("check"), out.as_os_str()]);
        let text = String::from_utf8_lossy(&o.stdout).replace("\r\n", "\n");
        assert!(o.status.success(), "{}{}", &text[..text.len().min(2000)], String::from_utf8_lossy(&o.stderr));
        assert_eq!(text.matches("integrity_check=ok quick_check=ok").count(), 120, "{}", &text[..text.len().min(2000)]);
        let o = golden_run(&py, &[os("touch"), out.as_os_str()]);
        let text = String::from_utf8_lossy(&o.stdout).to_string();
        assert!(o.status.success(), "{}{}", &text[..text.len().min(2000)], String::from_utf8_lossy(&o.stderr));
        assert_eq!(text.matches("integrity_check=ok").count(), 120, "{}", &text[..text.len().min(2000)]);
    }
    // a deeper tree (20,000 rows of page size 512: four levels, rows inserted in a shuffled order, which leaves interior pages full): the repair of a thin interior page that recurses into a
    // non-root parent, joins two interior pages and moves a cell over from a neighbour that has no room, audited every 10th delete, 40 states to Python
    let deep = common::scratch("sqlite-rangedel-deep");
    let line = wcamp(&exe, &[&deep.to_string_lossy(), "20000", "2000", "0", "10", "512", "shuffled"]);
    assert_eq!(line, "rangedel: 40 files, 0 failures");
    if let Some(py) = python() {
        let o = golden_run(&py, &[os("check"), deep.as_os_str()]);
        let text = String::from_utf8_lossy(&o.stdout).replace("\r\n", "\n");
        assert!(o.status.success(), "{}{}", &text[..text.len().min(2000)], String::from_utf8_lossy(&o.stderr));
        assert_eq!(text.matches("integrity_check=ok quick_check=ok").count(), 40, "{}", &text[..text.len().min(2000)]);
    }
    let _ = std::fs::remove_dir_all(&deep);
    let broken = common::scratch("sqlite-rangedel-broken");
    let line = wcamp(&exe, &[&broken.to_string_lossy(), "600", "40", "11"]);
    assert!(line.contains("FAIL ") && line.contains("interior page with no cell below the root") && !line.ends_with(" 0 failures"), "{line}");
    let o = common::siq_in(&pkg, &["test", "src/rangedel.sq"]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    assert!(o.stdout.contains("1 passed, 0 failed"), "{}", o.stdout);
    let _ = std::fs::remove_dir_all(&pkg);
    let _ = std::fs::remove_dir_all(&out);
    let _ = std::fs::remove_dir_all(&broken);
}

/// The model campaign with deletes and updates (`MIX` 30: 30 percent deletes, 30 percent updates, some of them to another rowid, some to a rowid in use, the rest inserts), natively: 12
/// seeds of 1,500 operations in transactions of 1 to 8. After each commit the rows touched are found (or not found) by `lookup`; every 100th commit and the end are a full scan equal to
/// the model and the audit of the whole file; every 50th commit of four seeds is written out, Python's `integrity_check` passes on each, its dump is the reader's, and SQLite then writes
/// into each file itself (`touch`) with `integrity_check` still ok.
#[test]
fn the_model_campaign_with_deletes_and_updates_agrees_with_the_model_and_with_python() {
    let pkg = package("sqlite-wmix");
    let exe = built(&pkg, "src/writercamp.sq", "wc.exe");
    let out = common::scratch("sqlite-wmix-out");
    let line = wcamp(&exe, &["model", "4", "12", "1500", "0", "0", &out.to_string_lossy(), "50", "30"]);
    assert!(line.starts_with("model seeds 12 ops 1500 commits ") && line.contains("failing_seeds 0 ") && line.ends_with("mix 30"), "{line}");
    let exported: u32 = line.split("exported ").nth(1).unwrap().split(' ').next().unwrap().parse().unwrap();
    assert!(exported >= 12, "{line}");
    if let Some(py) = python() {
        let o = golden_run(&py, &[os("check"), out.as_os_str()]);
        let text = String::from_utf8_lossy(&o.stdout).replace("\r\n", "\n");
        assert!(o.status.success(), "{}{}", &text[..text.len().min(2000)], String::from_utf8_lossy(&o.stderr));
        assert_eq!(text.matches("integrity_check=ok quick_check=ok").count() as u32, exported, "{}", &text[..text.len().min(2000)]);
        let dirdump = built(&pkg, "src/dirmain.sq", "dirdump.exe");
        let reader = common::run_exe(&dirdump, &[&out.to_string_lossy()]);
        assert!(reader.status.success(), "{}", String::from_utf8_lossy(&reader.stderr));
        let without_notes: String = text.lines().filter(|l| !l.starts_with("# ")).map(|l| format!("{l}\n")).collect();
        assert_same(&common::text(&reader.stdout), &without_notes, "the reader on the files of the campaign with deletes and updates");
        let o = golden_run(&py, &[os("touch"), out.as_os_str()]);
        let text = String::from_utf8_lossy(&o.stdout).to_string();
        assert!(o.status.success(), "{}{}", &text[..text.len().min(2000)], String::from_utf8_lossy(&o.stderr));
        assert_eq!(text.matches("integrity_check=ok").count() as u32, exported, "{}", &text[..text.len().min(2000)]);
    }
    let _ = std::fs::remove_dir_all(&pkg);
    let _ = std::fs::remove_dir_all(&out);
}

/// The faults of the delete and update side (an overflow chain that is not given back, a taken free leaf that stays in its trunk, an emptied leaf that stays in its parent, a freed page
/// that the header does not count) are each found by the model campaign with deletes and updates within 12 seeds (the audit finds the leaks and the double use, the model finds the rows).
/// Fault 10 is not a fault but the first version of the writer, which never merges leaves: it passes.
#[test]
fn each_fault_of_the_delete_and_update_side_is_found_by_the_model_campaign() {
    let pkg = package("sqlite-wdmutants");
    let exe = built(&pkg, "src/writercamp.sq", "wc.exe");
    for m in 1..=9 {
        let line = wcamp(&exe, &["model", "1", "12", "1500", &m.to_string(), "0", "", "0", "30"]);
        assert!(!line.contains("failing_seeds 0 "), "writer fault {m} was not found with deletes and updates: {line}");
    }
    let line = wcamp(&exe, &["model", "1", "12", "1500", "10", "0", "", "0", "30"]);
    assert!(line.contains("failing_seeds 0 "), "{line}");
    let _ = std::fs::remove_dir_all(&pkg);
}

/// The crash campaign with deletes and updates: 400 plans of 1 to 5 transactions of 1 to 10 operations (30 percent deletes, 30 percent updates) on a table of 80 rows (made in the setup),
/// page sizes 512 and 4096, sectors 512 and 4096, a free list on a third, on a disk that loses power, cut at every sync boundary (3 variants), before each sync (4) and at 50 random
/// places: after a restart the file is, byte for byte, the file after the last transaction that finished or the one after it. The five faults of the pager's commit are found again.
#[test]
fn four_hundred_plans_with_deletes_and_updates_cut_everywhere_leave_the_old_state_or_the_new_one() {
    let pkg = package("sqlite-wdcrash");
    let exe = built(&pkg, "src/writercamp.sq", "wc.exe");
    let line = wcamp(&exe, &["crash", "1", "400", "0", "0", "30"]);
    assert!(line.starts_with("crash seeds 400 cuts ") && line.contains("failing_seeds 0 failures 0") && line.ends_with("mix 30"), "{line}");
    let cuts: u32 = line.split("cuts ").nth(1).unwrap().split(' ').next().unwrap().parse().unwrap();
    assert!(cuts > 50_000, "{line}");
    for m in 1..=5 {
        let line = wcamp(&exe, &["crash", "1", "200", "0", &m.to_string(), "30"]);
        assert!(!line.contains("failing_seeds 0 "), "pager fault {m} was not found with deletes and updates: {line}");
    }
    let o = common::siq_in(&pkg, &["test", "src/writercamp.sq", "--sim", "--sim-runs", "4", "--filter", "after any cut"]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    assert!(o.stdout.contains("1 passed, 0 failed"), "{}", o.stdout);
    let _ = std::fs::remove_dir_all(&pkg);
}

/// `writerio` with a mix of deletes and updates makes four databases on the real disk (the page sizes 512 to 65536); Python's `integrity_check` and `quick_check` pass on each, the
/// reader prints what Python prints, and SQLite then writes into the files itself with `integrity_check` still ok.
#[test]
fn python_checks_the_files_with_deletes_and_updates_and_writes_into_them() {
    let Some(py) = python() else {
        eprintln!("skipped: no Python 3 with sqlite3");
        return;
    };
    let pkg = package("sqlite-wdio");
    let exe = built(&pkg, "src/writerio.sq", "wio.exe");
    let out = common::scratch("sqlite-wdio-out");
    let o = common::run_exe(&exe, &[&out.to_string_lossy(), "5", "60", "30"]);
    assert!(o.status.success(), "{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr));
    let lines = common::text(&o.stdout);
    assert_eq!(lines.lines().count(), 4, "{lines}");
    assert!(lines.lines().all(|l| !l.contains(" 0 deletes and updates")), "{lines}");
    let o = golden_run(&py, &[os("check"), out.as_os_str()]);
    let text = String::from_utf8_lossy(&o.stdout).replace("\r\n", "\n");
    assert!(o.status.success(), "{text}{}", String::from_utf8_lossy(&o.stderr));
    assert_eq!(text.matches("integrity_check=ok quick_check=ok").count(), 4, "{text}");
    let reader = common::siq_in(&pkg, &["run", "src/dirmain.sq", "--", &out.to_string_lossy()]);
    assert_eq!((reader.status, reader.stderr.as_str()), (0, ""));
    let without_notes: String = text.lines().filter(|l| !l.starts_with("# ")).map(|l| format!("{l}\n")).collect();
    assert_same(&reader.stdout, &without_notes, "the reader on the files with deletes and updates");
    let o = golden_run(&py, &[os("touch"), out.as_os_str()]);
    let text = String::from_utf8_lossy(&o.stdout).to_string();
    assert!(o.status.success(), "{text}{}", String::from_utf8_lossy(&o.stderr));
    assert_eq!(text.matches("integrity_check=ok").count(), 4, "{text}");
    let _ = std::fs::remove_dir_all(&pkg);
    let _ = std::fs::remove_dir_all(&out);
}

/// The space left behind by deletes: a table of 100,000 rows (page size 4096) loses nine rows of ten, in the Siqod writer and in SQLite, by the same rule and in the same order. The pages in
/// use after it (the file keeps its size in both) are printed next to each other; the Siqod writer must not use more than three times what SQLite does (it merges neighbouring leaves; without
/// that it used eight times as much, 1,727 pages for 212), `integrity_check` passes and the rows are SQLite's.
#[test]
fn a_table_that_lost_nine_rows_of_ten_takes_about_the_pages_sqlite_takes() {
    let Some(py) = python() else {
        eprintln!("skipped: no Python 3 with sqlite3");
        return;
    };
    let pkg = package("sqlite-space");
    let exe = built(&pkg, "src/space.sq", "space.exe");
    let out = common::scratch("sqlite-space-out");
    let theirs = out.join("sqlite.db");
    let mine = out.join("siqod.db");
    let o = golden_run(&py, &[os("space"), theirs.as_os_str(), os("100000"), os("10")]);
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let sqlite_line = String::from_utf8_lossy(&o.stdout).trim().to_string();
    let o = common::run_exe(&exe, &[&mine.to_string_lossy(), "100000", "10"]);
    assert!(o.status.success(), "{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr));
    let my_line = common::text(&o.stdout).trim().to_string();
    eprintln!("SQLite: {sqlite_line}\nSiqod:  {my_line}");
    let field = |line: &str, name: &str| -> i64 { line.split(&format!("{name} ")).nth(1).unwrap().split(' ').next().unwrap().parse().unwrap() };
    assert!(!sqlite_line.contains("INTEGRITY_CHECK_FAILED"), "{sqlite_line}");
    assert_eq!(field(&my_line, "rows"), field(&sqlite_line, "rows"), "{my_line} / {sqlite_line}");
    assert_eq!(field(&my_line, "pages"), field(&my_line, "before_delete_pages"), "{my_line}");
    assert!(field(&my_line, "in_use") <= 3 * field(&sqlite_line, "in_use"), "{my_line} / {sqlite_line}");
    let script = "import sqlite3,sys\nc=sqlite3.connect(sys.argv[1])\nd=sqlite3.connect(sys.argv[2])\nq='select count(*),sum(b),sum(length(a)),min(id),max(id) from t'\nprint(c.execute(q).fetchone()==d.execute(q).fetchone())\nprint(c.execute('pragma integrity_check').fetchall()[0][0])\n";
    let o = Command::new(&py).arg("-I").arg("-c").arg(script).arg(&mine).arg(&theirs).output().unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    assert_eq!(String::from_utf8_lossy(&o.stdout).replace("\r\n", "\n"), "True\nok\n");
    let _ = std::fs::remove_dir_all(&pkg);
    let _ = std::fs::remove_dir_all(&out);
}

// ---------------------------------------------------------------------------------------------------------------------------------------------
// Index maintenance and constraints (9.238)
// ---------------------------------------------------------------------------------------------------------------------------------------------

/// The experiment of 9.238: a NOT NULL, a UNIQUE, a CHECK, a STRICT type, a foreign key and an affinity broken behind SQLite's back (the rule is written into `sqlite_schema` after the row
/// is in), and which of its checks report each. `integrity_check` sees all of them but the foreign key (`foreign_key_check` does) and `quick_check` misses a UNIQUE, so what the oracle
/// proves about the writer is NOT NULL, UNIQUE, affinity (and, as refusals, the CHECK, STRICT and foreign key that the writer does not run).
#[test]
fn the_oracle_says_which_broken_rules_sqlite_reports() {
    let Some(py) = python() else {
        eprintln!("skipped: no Python 3 with sqlite3");
        return;
    };
    let o = golden_run(&py, &[os("constraints")]);
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let want = "notnull: integrity_check reports, quick_check reports, foreign_key_check silent\n\
unique: integrity_check reports, quick_check silent, foreign_key_check silent\n\
check: integrity_check reports, quick_check reports, foreign_key_check silent\n\
strict: integrity_check reports, quick_check reports, foreign_key_check silent\n\
foreign key: integrity_check silent, quick_check silent, foreign_key_check reports\n\
affinity: integrity_check reports, quick_check reports, foreign_key_check silent\n";
    assert_same(&common::text(&o.stdout), want, "the constraints experiment");
}

/// `src/idx.sq` on the interpreter: NOT NULL, UNIQUE, a rowid in use and a NULL in a UNIQUE key; a refused row changes nothing (the file is compared outside `begin`, every page the pager sees
/// inside it); a transaction takes refusals as they come; the affinity of a column; the tables the writer refuses (25 kinds) are `Unsupported` before the file is touched; a file of
/// schema format 3 (no DESC, no serial types 8 and 9); a table WITHOUT ROWID by its key; keys that overflow.
#[test]
fn the_index_writer_enforces_its_constraints_and_refuses_the_tables_it_cannot_keep() {
    let pkg = package("sqlite-idx");
    let o = common::siq_in(&pkg, &["test", "src/idx.sq"]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    assert!(o.stdout.contains("7 passed, 0 failed"), "{}", o.stdout);
    let o = common::siq_in(&pkg, &["test", "src/idx2.sq"]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    assert!(o.stdout.contains("1 passed, 0 failed"), "{}", o.stdout);
    let _ = std::fs::remove_dir_all(&pkg);
}

/// The campaign of the index writer, natively: the 50 schemas of `idxcamp.sq` (one index, composite, UNIQUE, NOT NULL, DESC, NOCASE and RTRIM, an index on the rowid column, long keys that
/// overflow, WITHOUT ROWID with one and two key columns, secondary indexes and a UNIQUE column on them) take 600 operations each in transactions that commit or roll back (and a quarter of the
/// operations on their own). The model says for each operation whether it must succeed or be refused; a refused one leaves the file as it was; after every commit the table and every index equal
/// the model (entries in the model's own order) and the audit of the file holds. Every 30th commit is written out: SQLite's `integrity_check` and `quick_check` pass on each file, its dump
/// (indexes read with INDEXED BY, so in the order SQLite keeps them) is the dump of the reader of std.sqlite, SQLite then deletes, inserts and updates in every file (`idxtouch`) with
/// `integrity_check` still ok, and the writer takes those files back (`resume`: the model is what the reader says is in them) for 300 more operations each.
#[test]
fn the_index_campaign_agrees_with_the_model_and_with_python() {
    let pkg = package("sqlite-idxcamp");
    let exe = built(&pkg, "src/idxcamp.sq", "ic.exe");
    let out = common::scratch("sqlite-idxcamp-out");
    let line = wcamp(&exe, &["run", "0", "50", "600", &out.to_string_lossy(), "30"]);
    assert!(line.starts_with("idx schemas 50 ops 600 commits ") && line.contains(" failing 0 "), "{line}");
    let field = |name: &str| -> u32 { line.split(&format!(" {name} ")).nth(1).unwrap().split(' ').next().unwrap().parse().unwrap() };
    assert!(field("unique") > 500 && field("notnull") > 100 && field("rowid") > 50, "{line}");
    let exported = field("exported");
    assert!(exported >= 300, "{line}");
    if let Some(py) = python() {
        let o = golden_run(&py, &[os("check"), out.as_os_str()]);
        let text = String::from_utf8_lossy(&o.stdout).replace("\r\n", "\n");
        assert!(o.status.success(), "{}{}", &text[..text.len().min(2000)], String::from_utf8_lossy(&o.stderr));
        assert_eq!(text.matches("integrity_check=ok quick_check=ok").count() as u32, exported, "{}", &text[..text.len().min(2000)]);
        let dirdump = built(&pkg, "src/dirmain.sq", "dirdump.exe");
        let reader = common::run_exe(&dirdump, &[&out.to_string_lossy()]);
        assert!(reader.status.success(), "{}", String::from_utf8_lossy(&reader.stderr));
        let without_notes: String = text.lines().filter(|l| !l.starts_with("# ")).map(|l| format!("{l}\n")).collect();
        assert_same(&common::text(&reader.stdout), &without_notes, "the reader on the files of the index campaign");
        let o = golden_run(&py, &[os("idxtouch"), out.as_os_str()]);
        let text = String::from_utf8_lossy(&o.stdout).to_string();
        assert!(o.status.success(), "{}{}", &text[..text.len().min(2000)], String::from_utf8_lossy(&o.stderr));
        assert_eq!(text.matches("integrity_check=ok").count() as u32, exported, "{}", &text[..text.len().min(2000)]);
        let resumed = wcamp(&exe, &["resume", &out.to_string_lossy(), "300"]);
        assert!(resumed.starts_with(&format!("idx resumed {exported} files ops 300 commits ")) && resumed.ends_with(" failing 0"), "{resumed}");
    }
    let _ = std::fs::remove_dir_all(&pkg);
    let _ = std::fs::remove_dir_all(&out);
}

/// The faults of the index side (12 to 19 of `with_writer_mutant`: a non-unique index gets no entry, an interior delete leaves the entry that should move up in its leaf, the overflow pages of
/// a deleted key are not given back, a UNIQUE key is not looked for, a NULL key is looked for, an update leaves the old entries, an emptied page stays, a split keeps the entry that goes up in
/// the new page too) are each found by the campaign within 50 schemas of 600 operations.
#[test]
fn each_fault_of_the_index_side_is_found_by_the_campaign() {
    let pkg = package("sqlite-idxmutants");
    let exe = built(&pkg, "src/idxcamp.sq", "ic.exe");
    for m in 12..20 {
        let line = wcamp(&exe, &["run", "0", "50", "600", "", "0", &m.to_string()]);
        assert!(line.starts_with("idx schemas 50 ops 600 commits ") && !line.contains(" failing 0 ") && line.contains(&format!(" mut {m}")), "fault {m} was not found: {line}");
    }
    let _ = std::fs::remove_dir_all(&pkg);
}

/// Range deletes in index trees: tables of 600 rows (page sizes 512 and 1024, three levels, three indexes that fall in the same order, in a scattered one and in the opposite one) lose all
/// their rows in ascending order, in descending order, from the middle outwards and in blocks of 25; the whole file is audited after every delete (one entry per row in every tree, no
/// interior page without a cell below the root) and the entries are the model's; 120 states are written out and SQLite's `integrity_check` passes on each. The same with keys that overflow and
/// shuffled inserts, and a 20,000-row table (four levels at page size 512). With a fault of the index side the audit refuses the file.
#[test]
fn range_deletes_in_index_trees_leave_files_that_python_accepts() {
    let pkg = package("sqlite-idxrange");
    let exe = built(&pkg, "src/idxrange.sq", "ir.exe");
    let out = common::scratch("sqlite-idxrange-out");
    let line = wcamp(&exe, &[&out.to_string_lossy(), "600", "40"]);
    assert_eq!(line, "idxrange: 120 files, 0 failures");
    let long = common::scratch("sqlite-idxrange-long");
    let line = wcamp(&exe, &[&long.to_string_lossy(), "600", "40", "0", "1", "0", "shuffled", "long"]);
    assert_eq!(line, "idxrange: 120 files, 0 failures");
    let deep = common::scratch("sqlite-idxrange-deep");
    let line = wcamp(&exe, &[&deep.to_string_lossy(), "20000", "2000", "0", "2000", "512", "shuffled"]);
    assert_eq!(line, "idxrange: 40 files, 0 failures");
    if let Some(py) = python() {
        for (dir, n) in [(&out, 120), (&long, 120), (&deep, 40)] {
            let o = golden_run(&py, &[os("check"), dir.as_os_str()]);
            let text = String::from_utf8_lossy(&o.stdout).replace("\r\n", "\n");
            assert!(o.status.success(), "{}{}", &text[..text.len().min(2000)], String::from_utf8_lossy(&o.stderr));
            assert_eq!(text.matches("integrity_check=ok quick_check=ok").count(), n, "{}", &text[..text.len().min(2000)]);
        }
    }
    let broken = common::scratch("sqlite-idxrange-broken");
    for m in ["13", "18", "19"] {
        let line = wcamp(&exe, &[&broken.to_string_lossy(), "600", "100", m, "1", "512"]);
        assert!(line.contains("FAIL ") && !line.ends_with(" 0 failures"), "fault {m}: {line}");
    }
    let o = common::siq_in(&pkg, &["test", "src/idxrange.sq"]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    assert!(o.stdout.contains("1 passed, 0 failed"), "{}", o.stdout);
    let _ = std::fs::remove_dir_all(&pkg);
    let _ = std::fs::remove_dir_all(&out);
    let _ = std::fs::remove_dir_all(&long);
    let _ = std::fs::remove_dir_all(&deep);
    let _ = std::fs::remove_dir_all(&broken);
}

/// Damaged databases (bytes changed in a file with indexes, a table WITHOUT ROWID and a key that overflows) given to the row calls in a transaction: the writer answers Ok or an Err and never
/// traps, and a refused call leaves the transaction as it was.
#[test]
fn damaged_databases_never_trap_the_index_writer() {
    let pkg = package("sqlite-idxdamage");
    let o = common::siq_in(&pkg, &["test", "src/idxdamage.sq"]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    assert!(o.stdout.contains("1 passed, 0 failed"), "{}", o.stdout);
    let _ = std::fs::remove_dir_all(&pkg);
}

// ---------------------------------------------------------------------------------------------------------------------------------------------
// DDL of the writer (9.239)
// ---------------------------------------------------------------------------------------------------------------------------------------------

fn golden_ddl() -> PathBuf {
    common::root().join("compiler/tests/sqlite/tools/golden_ddl.py")
}

fn ddl_py(py: &str, args: &[&std::ffi::OsStr]) -> std::process::Output {
    Command::new(py).arg("-I").arg(golden_ddl()).args(args).env("SIQOD_TEST_TMP", common::tmp_base()).output().unwrap()
}

/// `src/ddl.sq` on the interpreter: the header of a new database, CREATE TABLE and CREATE INDEX (roots, automatic indexes, the text SQLite keeps, the cookie), what is refused and that a
/// refused statement changes not a byte (outside `begin` the file, inside it every page the pager sees), an index built over rows, DROP giving every page to the free list, DDL in a
/// transaction, databases the writer will not change, and damaged files never trapping the DDL calls.
#[test]
fn the_ddl_makes_and_drops_tables_and_indexes_and_refuses_the_rest() {
    let pkg = package("sqlite-ddl");
    let o = common::siq_in(&pkg, &["test", "src/ddl.sq"]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    assert!(o.stdout.contains("8 passed, 0 failed"), "{}", o.stdout);
    let _ = std::fs::remove_dir_all(&pkg);
}

/// The DDL campaign: scripts of random CREATE and DROP statements (odd and reserved names, every kind of column and constraint, WITHOUT ROWID, STRICT, generated columns, AUTOINCREMENT,
/// expression and partial indexes, statements damaged by one token), rows and transactions are given to the writer (`src/ddlcamp.sq`, natively, on a memory disk); SQLite replays what the
/// writer accepted (it must accept it too) and must refuse what the writer refused with an error (the writer says `Unsupported` for what it does not make); the file the writer made equals
/// the one SQLite makes (the schema text, the cookie, the free list while the schema table is one page, root pages, table_xinfo, index_list, index_xinfo, the foreign keys, the rows) and passes
/// `integrity_check`; then SQLite writes into it (rows, ALTER TABLE ADD COLUMN, VACUUM, a new table) and it still passes.
#[test]
fn the_ddl_campaign_agrees_with_sqlite() {
    let Some(py) = python() else { return };
    let pkg = package("sqlite-ddlcamp");
    let exe = built(&pkg, "src/ddlcamp.sq", "dc.exe");
    let out = common::scratch("sqlite-ddlcamp-out");
    let o = ddl_py(&py, &[os("gen"), out.as_os_str(), os("60"), os("1")]);
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let line = wcamp(&exe, &["run", &out.to_string_lossy()]);
    assert!(line.starts_with("ddl ran 60 scripts"), "{line}");
    let o = ddl_py(&py, &[os("check"), out.as_os_str(), os("touch")]);
    let text = String::from_utf8_lossy(&o.stdout).to_string();
    assert!(o.status.success(), "{}{}", &text[..text.len().min(3000)], String::from_utf8_lossy(&o.stderr));
    let last = text.lines().last().unwrap();
    assert!(last.starts_with("ddl scripts 60 accepted ") && last.ends_with(" failing 0"), "{last}");
    let field = |name: &str| -> u32 { last.split(&format!(" {name} ")).nth(1).unwrap().split(' ').next().unwrap().parse().unwrap() };
    assert!(field("accepted") > 600 && field("refused") > 1000 && field("drops") > 50 && field("rows") > 10, "{last}");
    let _ = std::fs::remove_dir_all(&pkg);
    let _ = std::fs::remove_dir_all(&out);
}

/// The faults of the DDL (20 to 25 of `with_writer_mutant`: the cookie is not changed, DROP TABLE leaves the index trees, CREATE TABLE writes no row for the automatic indexes, CREATE INDEX
/// over rows writes no entries, a UNIQUE index is built without the check, the schema keeps the text as given) are each found by the campaign against SQLite within 100 scripts.
#[test]
fn each_fault_of_the_ddl_is_found_by_the_campaign() {
    let Some(py) = python() else { return };
    let pkg = package("sqlite-ddlmutants");
    let exe = built(&pkg, "src/ddlcamp.sq", "dc.exe");
    let out = common::scratch("sqlite-ddlmut-out");
    let o = ddl_py(&py, &[os("gen"), out.as_os_str(), os("100"), os("2")]);
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    for m in 20..26 {
        let line = wcamp(&exe, &["run", &out.to_string_lossy(), &m.to_string()]);
        assert!(line.starts_with("ddl ran 100 scripts"), "{line}");
        let o = ddl_py(&py, &[os("check"), out.as_os_str()]);
        assert!(!o.status.success(), "fault {m} was not found:\n{}", String::from_utf8_lossy(&o.stdout));
    }
    let _ = std::fs::remove_dir_all(&pkg);
    let _ = std::fs::remove_dir_all(&out);
}

/// The CREATE texts of the committed corpus (`dbs/`) are given to the writer in order, each in a new file of the page size of its source: `table_xinfo`, `index_list`, `index_xinfo`, the
/// foreign keys and the text in `sqlite_schema` equal those of the source for every object made, and `integrity_check` passes. What the writer does not make (views and triggers) is `Unsupported`.
#[test]
fn the_create_texts_of_the_corpus_make_the_same_tables_and_indexes() {
    let Some(py) = python() else { return };
    let pkg = package("sqlite-ddlcorpus");
    let exe = built(&pkg, "src/ddlcamp.sq", "dc.exe");
    let out = common::scratch("sqlite-ddlcorpus-out");
    let dbs = common::root().join("compiler/tests/sqlite/dbs");
    let o = ddl_py(&py, &[os("corpus"), dbs.as_os_str(), out.as_os_str()]);
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let line = wcamp(&exe, &["run", &out.to_string_lossy()]);
    assert!(line.starts_with("ddl ran "), "{line}");
    let o = ddl_py(&py, &[os("corpuscheck"), dbs.as_os_str(), out.as_os_str()]);
    let text = String::from_utf8_lossy(&o.stdout).to_string();
    assert!(o.status.success(), "{text}");
    let refused: Vec<&str> = text.lines().filter(|l| l.starts_with("refused ")).collect();
    assert!(refused.iter().all(|l| l.contains("CREATE VIEW") || l.contains("CREATE TRIGGER")), "{text}");
    assert!(text.lines().last().unwrap().starts_with("corpus objects made "), "{text}");
    let _ = std::fs::remove_dir_all(&pkg);
    let _ = std::fs::remove_dir_all(&out);
}

// ---------------------------------------------------------------------------------------------------------------------------------------------
// The writer API (9.240): `open_rw`, the transaction scope, `Busy`, `Full`, `Kv`
// ---------------------------------------------------------------------------------------------------------------------------------------------

fn golden_rw() -> PathBuf {
    common::root().join("compiler/tests/sqlite/tools/golden_rw.py")
}

fn rw_py(py: &str, args: &[&std::ffi::OsStr]) -> std::process::Output {
    Command::new(py).arg("-I").arg(golden_rw()).args(args).env("SIQOD_TEST_TMP", common::tmp_base()).output().unwrap()
}

/// `src/rw.sq` on the interpreter: `open_rw` refuses what the writer cannot take and changes no byte, a `Tx` rolls back unless it was committed (a `?` that leaves it, DDL in it, an old scope
/// that ends while a newer transaction is open), a second handle that committed since the transaction began makes its commit `Busy` (and a journal makes `begin` and every call `Busy`), a commit
/// that is refused leaves no transaction behind, a database at its page limit is `Full` and a refused call changes nothing, `Kv` (order, replace, delete, ranges, empty and overflowing keys,
/// all-or-nothing `put_all`, a transaction's own pairs, a table of another shape refused), and damaged files never trap `open_rw` or `Kv`.
#[test]
fn the_writer_api_scopes_transactions_reports_busy_and_full_and_keeps_pairs_in_order() {
    let pkg = package("sqlite-rw");
    let o = common::siq_in(&pkg, &["test", "src/rw.sq"]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    assert!(o.stdout.contains("9 passed, 0 failed"), "{}", o.stdout);
    let _ = std::fs::remove_dir_all(&pkg);
}

/// The campaign of the writer API, natively, on a memory disk: 60 runs of 400 units (a call of its own, a `Tx` that commits, one left without commit, a commit made `Busy` by a second handle, the
/// file opened again) on `kv`, a table with an index and a table that comes and goes, against a model; reads inside a transaction see its writes; a refused call changes nothing; after every unit the
/// pairs, the rows, the index and the schema are the model's and the audit of the file holds. Every 25th commit is written out: Python's `integrity_check` and `quick_check` pass, its pairs (read with
/// ORDER BY k) and rows are the reader's, SQLite then deletes, replaces and adds pairs in each file (`touch`) with `integrity_check` still ok, and the writer takes those files back (`resume`) for
/// 300 more units each and the files it leaves pass again. Files that SQLite made (`make`: page sizes 512 to 65536, 500 pairs of every length) are taken the same way.
#[test]
fn the_writer_api_campaign_agrees_with_the_model_and_with_python() {
    let pkg = package("sqlite-rwcamp");
    let exe = built(&pkg, "src/rwcamp.sq", "rc.exe");
    let out = common::scratch("sqlite-rwcamp-out");
    let line = wcamp(&exe, &["run", "0", "60", "400", &out.to_string_lossy(), "25"]);
    assert!(line.starts_with("rw runs 60 ops 400 commits ") && line.contains(" failing 0 "), "{line}");
    let field = |name: &str| -> u32 { line.split(&format!(" {name} ")).nth(1).unwrap().split(' ').next().unwrap().parse().unwrap() };
    assert!(field("puts") > 5000 && field("deletes") > 1000 && field("ranges") > 800 && field("refused") > 100, "{line}");
    assert!(field("busy") > 500 && field("scopes") > 1000 && field("reopens") > 500, "{line}");
    assert!(field("exported") >= 200, "{line}");
    // (a file is written once for each commit count: units that commit nothing do not make another)
    let exported = std::fs::read_dir(&out).unwrap().count() as u32;
    assert!(exported >= 150, "{line}");
    if let Some(py) = python() {
        let o = rw_py(&py, &[os("check"), out.as_os_str()]);
        let text = String::from_utf8_lossy(&o.stdout).replace("\r\n", "\n");
        assert!(o.status.success(), "{}{}", &text[..text.len().min(2000)], String::from_utf8_lossy(&o.stderr));
        let reader = common::run_exe(&exe, &["dump", &out.to_string_lossy()]);
        assert!(reader.status.success(), "{}", String::from_utf8_lossy(&reader.stderr));
        let mine: String = common::text(&reader.stdout).lines().filter(|l| !l.is_empty()).map(|l| format!("{l}\n")).collect();
        assert_eq!(mine.lines().count() as u32, exported);
        assert_same(&mine, &text, "the reader on the files of the writer API campaign");
        let o = rw_py(&py, &[os("touch"), out.as_os_str()]);
        let text = String::from_utf8_lossy(&o.stdout).to_string();
        assert!(o.status.success(), "{}{}", &text[..text.len().min(2000)], String::from_utf8_lossy(&o.stderr));
        assert_eq!(text.matches("integrity_check=ok").count() as u32, exported, "{}", &text[..text.len().min(2000)]);
        let back = common::scratch("sqlite-rwcamp-back");
        let resumed = wcamp(&exe, &["resume", &out.to_string_lossy(), "300", &back.to_string_lossy()]);
        assert!(resumed.starts_with(&format!("rw resumed {exported} files ops 300 commits ")) && resumed.ends_with(" failing 0"), "{resumed}");
        let o = rw_py(&py, &[os("check"), back.as_os_str()]);
        assert!(o.status.success(), "{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr));
        // files SQLite made
        let made = common::scratch("sqlite-rwcamp-made");
        let o = rw_py(&py, &[os("make"), made.as_os_str()]);
        assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
        let back2 = common::scratch("sqlite-rwcamp-back2");
        let resumed = wcamp(&exe, &["resume", &made.to_string_lossy(), "300", &back2.to_string_lossy()]);
        assert!(resumed.starts_with("rw resumed 4 files ops 300 commits ") && resumed.ends_with(" failing 0"), "{resumed}");
        let o = rw_py(&py, &[os("check"), back2.as_os_str()]);
        assert!(o.status.success(), "{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr));
        for d in [&back, &made, &back2] {
            let _ = std::fs::remove_dir_all(d);
        }
    }
    let _ = std::fs::remove_dir_all(&pkg);
    let _ = std::fs::remove_dir_all(&out);
}

/// The faults of the writer API (26 to 29 of `with_writer_mutant`: `put` does not replace a key that is there, the end of a `Tx` scope does not roll back, a range includes its upper bound,
/// a read ignores the transaction's pages) are each found by the campaign within 30 runs.
#[test]
fn each_fault_of_the_writer_api_is_found_by_the_campaign() {
    let pkg = package("sqlite-rwmutants");
    let exe = built(&pkg, "src/rwcamp.sq", "rc.exe");
    for m in 26..30 {
        let line = wcamp(&exe, &["run", "0", "30", "400", "", "0", &m.to_string()]);
        assert!(line.starts_with("rw runs 30 ops 400 commits ") && !line.contains(" failing 0 ") && line.contains(&format!(" mut {m}")), "fault {m} was not found: {line}");
    }
    let _ = std::fs::remove_dir_all(&pkg);
}

/// The crash campaign through the handle: 300 random plans (a database made by `create_rw`, a `Kv`, 1 to 8 units: `put`, `delete`, `put_all`, a `Tx` that commits or is left; page sizes 512 and 4096,
/// sectors 512 and 4096), each cut at every sync boundary (three variants and the moment before each sync) and at 40 random places: what `open_rw` finds is the state after the last finished unit
/// or the one after it (or no database, or one with no table, before the first commits), a hot journal is gone, and the database takes a write and passes the audit. The five faults of the commit
/// (`with_mutant` 1 to 5) are each found through the handle. 20 seeds of the interpreter run under `--sim`, with one cut each and with a disk whose calls fail.
#[test]
fn plans_of_the_writer_api_cut_by_power_failures_leave_a_committed_state() {
    let pkg = package("sqlite-rwcrash");
    let exe = built(&pkg, "src/rwcrash.sq", "rk.exe");
    let line = wcamp(&exe, &["1", "300"]);
    assert!(line.starts_with("seeds 300 cuts ") && line.contains("failing_seeds 0 failures 0"), "{line}");
    let cuts: u32 = line.split("cuts ").nth(1).unwrap().split(' ').next().unwrap().parse().unwrap();
    assert!(cuts > 50_000, "{line}");
    for m in 1..=5 {
        let line = wcamp(&exe, &["1", "200", &m.to_string()]);
        assert!(!line.contains("failing_seeds 0 "), "mutant {m} was not caught: {line}");
    }
    let o = common::siq_in(&pkg, &["test", "src/rwcrash.sq", "--sim", "--sim-runs", "20"]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    assert!(o.stdout.contains("2 passed, 0 failed"), "{}", o.stdout);
    let _ = std::fs::remove_dir_all(&pkg);
}

/// `examples/store.sq`: the program writes 1,000 pairs in one transaction, leaves a transaction without commit, opens the file again and reads (its recorded output is in `tests/expect/cli/`), and its
/// test cuts the power at a random moment of a run (a different one for each of 1,000 seeds of `--sim`): the file a restart finds holds the pairs of a transaction that was committed, and takes a write.
#[test]
fn the_store_example_runs_and_its_files_survive_a_thousand_power_cuts() {
    let dir = common::scratch("sqlite-store");
    std::fs::copy(common::root().join("examples/store.sq"), dir.join("store.sq")).unwrap();
    let o = common::siq_in(&dir, &["run", "store.sq"]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    assert!(o.stdout.starts_with("wrote 1000 pairs\nafter a scope left without commit: 1000 pairs\nreopened: 1000 pairs\n"), "{}", o.stdout);
    assert!(o.stdout.ends_with("user:0500 is now changed, 999 pairs\n"), "{}", o.stdout);
    let o = common::siq_in(&dir, &["test", "store.sq", "--sim", "--sim-runs", "1000"]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    assert!(o.stdout.contains("1000 seeds") && o.stdout.contains("1 passed, 0 failed"), "{}", o.stdout);
    let _ = std::fs::remove_dir_all(&dir);
}

/// 9.610: `Rw.sql` and `Rw.snapshot` on a file the writer is still holding (a transaction open, rows updated and deleted) answer what Python's
/// `sqlite3` answers for the same file once the writer has committed it.
#[test]
fn rw_sql_agrees_with_python_on_the_file_it_leaves() {
    let Some(py) = python() else {
        eprintln!("skipped: no Python 3 with sqlite3");
        return;
    };
    let dir = common::scratch("sqlite-rwsql");
    let db = dir.join("t.db");
    let src = format!(
        "use std.sqlite\nfn show(r: sqlite.Rows) -> Str {{\n    r.rows.map(|x| x.map(|v| match v {{\n        Null => \"N\"\n        Int(n) => \"{{n}}\"\n        Real(f) => \"{{f}}\"\n        Text(s) => s\n        Blob(b) => \"x\"\n    }}).join(\",\")).join(\";\")\n}}\nfn main() {{\n    let db = sqlite.create_rw(\"{p}\", 4096).unwrap()\n    db.create_table(\"CREATE TABLE t(id INTEGER PRIMARY KEY, a TEXT, b INT)\").unwrap()\n    for i in 1..40 {{\n        db.insert(\"t\", [sqlite.Value.Null, sqlite.Value.Text(\"row{{i}}\"), sqlite.Value.Int(i * 7 % 10)]).unwrap()\n    }}\n    db.update_columns(\"t\", 3, [(\"a\", sqlite.Value.Text(\"changed\"))]).unwrap()\n    db.delete(\"t\", 5).unwrap()\n    let tx = db.begin().unwrap()\n    db.insert(\"t\", [sqlite.Value.Null, sqlite.Value.Text(\"in tx\"), sqlite.Value.Int(99)]).unwrap()\n    let q = \"SELECT id, a, b FROM t WHERE b>4 ORDER BY b, id\"\n    print(show(db.sql(q, []).unwrap()))\n    tx.commit().unwrap()\n    print(show(db.sql(q, []).unwrap()))\n}}\n",
        p = db.to_string_lossy().replace('\\', "/")
    );
    std::fs::write(dir.join("w.sq"), src).unwrap();
    let o = common::siq_in(&dir, &["run", "w.sq"]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    let lines: Vec<&str> = o.stdout.lines().collect();
    assert_eq!(lines.len(), 2, "{}", o.stdout);
    assert!(lines[0].ends_with(";40,in tx,99") && lines[1] == lines[0], "{}", o.stdout);
    let script = "import sqlite3,sys\nc=sqlite3.connect(sys.argv[1])\nprint(';'.join(','.join('N' if v is None else str(v) for v in r) for r in c.execute('SELECT id, a, b FROM t WHERE b>4 ORDER BY b, id')))\n";
    let ran = Command::new(&py).args(["-I", "-c", script]).arg(&db).output().unwrap();
    assert!(ran.status.success(), "{}", String::from_utf8_lossy(&ran.stderr));
    assert_eq!(String::from_utf8_lossy(&ran.stdout).trim(), lines[1]);
    let _ = std::fs::remove_dir_all(&dir);
}

// ---------------------------------------------------------------------------------------------------------------------------------------------
// 9.241: the whole-engine campaign (`src/plan.sq`): one generator of plans (insert with and without a rowid, update, delete, CREATE and DROP of a table and an index, payloads of up to
// 9,000 bytes, BEGIN with COMMIT or ROLLBACK, a reopen; page sizes 512 to 4096) that runs through `std.sqlite`, either to be compared with Python's SQLite or to be cut by a power failure.

/// What of a dump does not depend on how a writer lays pages out: the header line (page count, free pages) and the root page and rowid of the schema rows go.
fn plan_lines(text: &str) -> Vec<String> {
    text.replace("\r\n", "\n")
        .split('\n')
        .filter(|l| !l.starts_with("H "))
        .map(|l| {
            if let Some(rest) = l.strip_prefix("S ") {
                let f: Vec<&str> = rest.split('|').collect();
                let mut keep = vec![f[1], f[2], f[3]];
                keep.extend(&f[5..]);
                format!("S {}", keep.join("|"))
            } else {
                l.to_string()
            }
        })
        .collect()
}

fn integrity_ok(py: &str, db: &Path) -> bool {
    let script = "import sqlite3,sys\nc=sqlite3.connect(sys.argv[1])\nprint(c.execute('PRAGMA integrity_check').fetchall()==[('ok',)])\n";
    let o = Command::new(py).args(["-I", "-c", script]).arg(db).output().unwrap();
    String::from_utf8_lossy(&o.stdout).trim() == "True"
}

/// (a) No cut: the plans of seeds 1 to 12 are run in Python's SQLite (`golden_sqlite.py replay`, a dump after every commit) and through `std.sqlite`, and the dumps after every commit are the
/// same (rows, schema, index entries, probes; the page layout is each engine's own); Python's `integrity_check` passes on the file the writer leaves. Then each fault of the writer that this plan
/// language can show (`with_writer_mutant` 1 2 3 5 6 7 8 9 11 12 17 21 23) is run against the same Python answers and is found, by a different dump or by `integrity_check` (the others, 13 to 16, 18, 19,
/// 22, 24 and 25, need unique indexes, WITHOUT ROWID tables or big indexes: the campaigns of 9.238 and 9.239 find them).
#[test]
fn plans_replayed_in_pythons_sqlite_give_the_same_dump_after_every_commit_and_the_faults_are_found() {
    let Some(py) = python() else {
        eprintln!("skipped: no Python 3 with sqlite3");
        return;
    };
    let pkg = package("sqlite-plan");
    let exe = built(&pkg, "src/plan.sq", "plan.exe");
    let seeds: Vec<u32> = (1..=12).collect();
    // Python's answers (slow: run on four threads)
    let answers: Vec<(u32, Vec<String>)> = {
        let chunks: Vec<Vec<u32>> = (0..4).map(|i| seeds.iter().copied().filter(|s| s % 4 == i).collect()).collect();
        let handles: Vec<_> = chunks
            .into_iter()
            .map(|chunk| {
                let (py, exe, pkg) = (py.clone(), exe.clone(), pkg.clone());
                std::thread::spawn(move || {
                    let mut got = vec![];
                    for s in chunk {
                        let plan = common::run_exe(&exe, &["py", &s.to_string()]);
                        assert!(plan.status.success());
                        let pf = pkg.join(format!("p{s}.txt"));
                        std::fs::write(&pf, &plan.stdout).unwrap();
                        let o = golden_run(&py, &[os("replay"), pf.as_os_str(), pkg.join(format!("py{s}.db")).as_os_str()]);
                        assert!(o.status.success(), "seed {s}: {}", String::from_utf8_lossy(&o.stderr));
                        got.push((s, plan_lines(&String::from_utf8_lossy(&o.stdout))));
                    }
                    got
                })
            })
            .collect();
        handles.into_iter().flat_map(|h| h.join().unwrap()).collect()
    };
    let me = |s: u32, wmut: u32| -> (Vec<String>, bool) {
        let db = pkg.join(format!("me{s}-{wmut}.db"));
        let o = common::run_exe(&exe, &["run", &s.to_string(), &db.to_string_lossy(), &wmut.to_string()]);
        assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
        let ok = db.exists() && integrity_ok(&py, &db);
        (plan_lines(&String::from_utf8_lossy(&o.stdout)), ok)
    };
    let mut commits = 0;
    for (s, want) in &answers {
        let (got, ok) = me(*s, 0);
        assert!(ok, "seed {s}: the file the writer left fails integrity_check");
        assert_eq!(got.len(), want.len(), "seed {s}: dumps of different length");
        if let Some(i) = got.iter().zip(want).position(|(a, b)| a != b) {
            panic!("seed {s}: line {i} differs:\n  engine: {}\n  python: {}", got[i].chars().take(300).collect::<String>(), want[i].chars().take(300).collect::<String>());
        }
        commits += got.iter().filter(|l| l.starts_with("== commit ")).count();
    }
    assert!(commits > 200, "{commits} commits");
    for w in [1, 2, 3, 5, 6, 7, 8, 9, 11, 12, 17, 21, 23] {
        let caught = answers.iter().any(|(s, want)| {
            let (got, ok) = me(*s, w);
            !ok || &got != want
        });
        assert!(caught, "fault {w} of the writer was not found by 12 plans");
    }
    let _ = std::fs::remove_dir_all(&pkg);
}

/// (b) Cuts: 100 plans, each cut at every sync boundary (three variants and the moment before each sync) and at 20 other places; after a restart (`open_rw`, which rolls a hot journal back) the
/// dump is the state after the last commit that was done before the cut or the one after it, the journal is gone, and a database takes a write and passes the audit of the file. The raw images
/// (database and journal, before any recovery) of every 40th cut are written out and Python opens them (its own recovery on a copy) and passes `integrity_check`. The five faults of the commit
/// are each found within 40 plans (`with_mutant` 1 to 5, through the whole engine). 20 seeds of the interpreter under `--sim`.
#[test]
fn plans_cut_by_power_failures_leave_the_old_state_or_the_new_one_and_python_opens_the_images() {
    let pkg = package("sqlite-plancut");
    let exe = built(&pkg, "src/plan.sq", "plan.exe");
    let out = common::scratch("sqlite-plancut-out");
    let line = wcamp(&exe, &["cut", "1", "100"]);
    assert!(line.starts_with("plans 100 cuts ") && line.contains("failing_seeds 0 failures 0"), "{line}");
    let cuts: u32 = line.split("cuts ").nth(1).unwrap().split(' ').next().unwrap().parse().unwrap();
    assert!(cuts > 50_000, "{line}");
    let o = common::run_exe(&exe, &["cut", "1", "12", "0", "0", &out.to_string_lossy(), "40"]);
    let text = String::from_utf8_lossy(&o.stdout).to_string();
    assert!(o.status.success() && text.contains("failing_seeds 0 failures 0"), "{text}{}", String::from_utf8_lossy(&o.stderr));
    let exported = std::fs::read_dir(&out).unwrap().filter(|e| e.as_ref().unwrap().path().extension().map_or(false, |x| x == "db")).count();
    assert!(exported >= 20, "{exported} images");
    if let Some(py) = python() {
        let o = golden_run(&py, &[os("check"), out.as_os_str()]);
        assert!(o.status.success(), "{}{}", &String::from_utf8_lossy(&o.stdout)[..String::from_utf8_lossy(&o.stdout).len().min(2000)], String::from_utf8_lossy(&o.stderr));
    }
    for m in 1..=5 {
        let o = common::run_exe(&exe, &["cut", "1", "40", &m.to_string()]);
        let text = String::from_utf8_lossy(&o.stdout).to_string();
        assert!(o.status.success() && !text.contains("failing_seeds 0 "), "fault {m} of the commit was not found: {text}");
    }
    let o = common::siq_in(&pkg, &["test", "src/plan.sq", "--sim", "--sim-runs", "20"]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    assert!(o.stdout.contains("1 passed, 0 failed"), "{}", o.stdout);
    let _ = std::fs::remove_dir_all(&pkg);
    let _ = std::fs::remove_dir_all(&out);
}

/// 6.6f2: a committed `-wal` file is merged into what is read. Python writes databases in WAL mode (page sizes 512, 4096 and 65536, several commits, a VACUUM
/// that shrinks, a database that is all in the log, an uncommitted tail, a log that started again, big-endian checksums, an empty database file) and says what
/// SQLite's own recovery gives; `open`, `open_file` and `from_bytes_with_wal` say the same. A log cut at every byte, or damaged in a frame, is the log up to
/// the commit before; a hostile one is `Corrupt`; a log or database that moves under a `FileDb` is `Busy`.
#[test]
fn a_write_ahead_log_is_read_as_sqlite_recovers_it() {
    let Some(py) = python() else {
        eprintln!("skipped: no Python 3 with sqlite3");
        return;
    };
    let dir = common::scratch("sqlite-wal");
    let o = golden_run(&py, &[os("walcases"), dir.as_os_str()]);
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let pkg = package("sqlite-wal-siq");
    for d in [dir.clone(), dir.join("cuts")] {
        let want = golden_run(&py, &[os("dump"), d.as_os_str()]);
        assert!(want.status.success(), "{}", String::from_utf8_lossy(&want.stderr));
        let got = common::siq_in(&pkg, &["run", "src/dirmain.sq", "--", &d.to_string_lossy()]);
        assert_eq!((got.status, got.stderr.as_str()), (0, ""));
        assert_same(&got.stdout, &String::from_utf8_lossy(&want.stdout).replace("\r\n", "\n"), "the merged reading");
    }
    let o = common::siq_in(&pkg, &["run", "src/filedb.sq", "--", &dir.to_string_lossy()]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""));
    assert!(o.stdout.lines().count() == 9 && o.stdout.lines().all(|l| l.matches(": same:").count() == 2), "{}", o.stdout);
    let o = common::siq_in(&pkg, &["run", "src/dirmain.sq", "--", &dir.join("bad").to_string_lossy()]);
    assert_eq!((o.status, o.stdout.replace("\r\n", "\n").as_str()), (0, "== huge.db\nERR Corrupt\n== pagesize.db\nERR Corrupt\n== short.db\nERR Corrupt\n"));
    let work = common::scratch("sqlite-wal-moved");
    let o = common::siq_in(&pkg, &["run", "src/walcuts.sq", "--", &dir.join("cuts").to_string_lossy(), &work.to_string_lossy()]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""));
    let want = "cuts: 4 commits, 5393 cuts, 0 wrong, damaged 0 wrong\nlog, change 1: ok Busy\nlog, change 2: ok Busy\nlog, change 3: ok Busy\n\
                log, change 4: ok Busy\nno log, a log appears: ok Busy\nno log, the file changes: ok Busy\nthe log is a directory: open Io, open_file Io\n";
    assert_same(&o.stdout, want, "cuts and changes");
    let _ = std::fs::remove_dir_all(&pkg);
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(&work);
}

/// A closed `FileDb` answers no read, from its cache or from the file, through any copy; a second `close` does nothing.
#[test]
fn a_closed_file_db_answers_nothing() {
    let dir = common::scratch("sqlite-closed");
    std::fs::write(
        dir.join("c.sq"),
        r#"use std.sqlite

fn said[T](r: Res[T, sqlite.Err]) -> Str {
    match r {
        ok(_) => "answered"
        err(e) => "{e}"
    }
}

fn run() -> Res[(), sqlite.Err]!fs!stdio {
    let db = sqlite.create_rw("t.db", 512)?
    db.create_table("CREATE TABLE t(id INTEGER PRIMARY KEY, v TEXT)")?
    db.create_index("CREATE INDEX tv ON t(v)")?
    db.insert("t", [sqlite.Value.Int(1), sqlite.Value.Text("a")])?
    db.close()?

    var f = sqlite.open_file("t.db")?
    var copy = f
    let key = [sqlite.Value.Text("a")]
    let _ = f.lookup("t", 1)?
    let _ = f.index_range("tv", key, key)?
    f.close()?
    print(said(f.lookup("t", 1)))
    print(said(copy.lookup("t", 1)))
    print(said(f.lookup_key("t", key)))
    print(said(f.scan("t")))
    print(said(f.scan_with_rowid("t")))
    print(said(f.scan_each("t", |_row| true)))
    print(said(f.index_range("tv", key, key)))
    print(said(f.index_rows("tv", key, key)))
    print(said(copy.close()))
    ok(())
}

fn main() {
    with fs = fs.memory() {
        run().unwrap()
    }
}
"#,
    )
    .unwrap();
    let o = common::siq_in(&dir, &["run", "c.sq"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""), "{}", o.stdout);
    let lines: Vec<&str> = o.stdout.lines().collect();
    assert_eq!(lines.len(), 9, "{}", o.stdout);
    assert!(lines[..8].iter().all(|l| l.contains("the database is closed")), "{}", o.stdout);
    assert_eq!(lines[8], "answered");
    let _ = std::fs::remove_dir_all(&dir);
}
