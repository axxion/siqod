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

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", target_os = "macos")))]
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

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", target_os = "macos")))]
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
    for name in ["wal_full.db", "wal_last_frame_cut.db", "wal_stale_salts.db"] {
        assert!(section(name).contains("ERR Wal"), "{name}");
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
