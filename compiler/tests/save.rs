//! `std.save` (5.12g): the package `tests/save` prints the bytes of saves in every format (length and CRC-32 of each file, with its hex,
//! which `tests/save/tools/golden_save.py` checks against Python's hashlib, hmac, zlib and cryptography), the refusal of every damaged
//! copy of a file, and the life of a store in a file system in memory (backups, damage, migrations, keys, JSON). `expected.txt` holds
//! the lines: the same on the interpreter, natively (1, 2 and 8 threads) and on wasm. The properties (`src/props.sq`) run on the
//! interpreter; `src/store.sq` runs the life of a store in memory and in a directory of the disk, on the interpreter and natively (wasm has no files).

mod common;

use std::path::{Path, PathBuf};
use std::process::Command;

fn package(tag: &str) -> PathBuf {
    let dir = common::scratch(tag);
    copy(&common::root().join("compiler/tests/save"), &dir);
    dir
}

/// The temporary directory the `disk` run of `src/store.sq` is given (it makes `siq-save-store-<crc of the directory>` in it, a name
/// that is the same for every caller with the same temporary directory): one of the test's own, so that the interpreter's run and the
/// native one, at the same time, do not remove each other's files.
fn own_tmp(dir: &Path) -> PathBuf {
    let t = dir.join("tmp");
    std::fs::create_dir_all(&t).unwrap();
    t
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

fn assert_lines(out: &str, file: &str, what: &str) {
    let want = std::fs::read_to_string(common::root().join("compiler/tests/save").join(file)).unwrap().replace("\r\n", "\n");
    assert_eq!(out.replace("\r\n", "\n"), want, "{what}: the lines differ from tests/save/{file}");
}

#[test]
fn the_saves_are_the_same_on_the_interpreter() {
    let dir = package("save-interp");
    let o = common::siq_in(&dir, &["run", "src/main.sq"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""));
    assert_lines(&o.stdout, "expected.txt", "interpreter");
    for args in [&["run", "src/store.sq"][..], &["run", "src/store.sq", "--", "disk"][..]] {
        let o = common::siq_in_env(&dir, args, "TMPDIR", own_tmp(&dir).as_os_str());
        assert_eq!((o.status, o.stderr.as_str()), (0, ""), "{args:?}");
        assert_lines(&o.stdout, "expected_store.txt", &format!("interpreter {args:?}"));
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_properties_hold() {
    let dir = package("save-props");
    let o = common::siq_in(&dir, &["test", "src/props.sq", "--jobs", "4"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""), "{}", o.stdout);
    assert!(o.stdout.contains(" passed, 0 failed"), "{}", o.stdout);
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn the_saves_are_the_same_natively_for_every_number_of_threads() {
    let dir = package("save-native");
    let exe = dir.join(if cfg!(windows) { "saves.exe" } else { "saves" });
    let o = common::siq_in(&dir, &["build", "src/main.sq", "-o", &exe.to_string_lossy(), "--check-leaks"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    for threads in ["1", "2", "8"] {
        let ran = common::output_within(Command::new(&exe).env("SIQ_THREADS", threads)).unwrap();
        assert_eq!((ran.status.code(), String::from_utf8_lossy(&ran.stderr).into_owned()), (Some(0), String::new()), "{threads} threads");
        assert_lines(&common::text(&ran.stdout), "expected.txt", &format!("native, {threads} threads"));
    }
    let store = dir.join(if cfg!(windows) { "store.exe" } else { "store" });
    let o = common::siq_in(&dir, &["build", "src/store.sq", "-o", &store.to_string_lossy(), "--check-leaks"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    for args in [&[][..], &["disk"][..]] {
        let ran = common::run_exe_env(&store, args, &[("TMPDIR", own_tmp(&dir).as_os_str())]);
        assert_eq!((ran.status.code(), String::from_utf8_lossy(&ran.stderr).into_owned()), (Some(0), String::new()), "{args:?}");
        assert_lines(&common::text(&ran.stdout), "expected_store.txt", &format!("native store {args:?}"));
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
fn the_saves_are_the_same_on_wasm() {
    let dir = package("save-wasm");
    let module = dir.join("saves.wasm");
    let o = common::siq_in(&dir, &["build", "src/main.sq", "--target", "wasm", "-o", &module.to_string_lossy(), "--check-leaks"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    match runtime() {
        None => eprintln!("skipped: no WASI runtime (wasmtime or node)"),
        Some(cmd) => {
            let ran = Command::new(&cmd[0]).args(&cmd[1..]).arg(&module).output().unwrap();
            assert_eq!((ran.status.code(), common::text(&ran.stderr)), (Some(0), String::new()));
            assert_lines(&common::text(&ran.stdout), "expected.txt", "wasm");
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// JSON has no infinity and no NaN: `save_json` of a value that holds one is `Bad(path: why)` and writes no file, and a
/// JSON migration that returns one is refused, instead of keeping a `null` where the number was.
#[test]
fn save_json_refuses_a_non_finite_number() {
    let dir = common::scratch("save-nonfinite");
    let src = r#"use std.io
use std.save

@derive(Eq, Show, Json)
struct H {
    hp: Float
    tags: List[Float]
}

pub fn main() !io !fs {
    let s = save.Store.at("saves", 2).with_json_migration(1, |v: json.Value| ok(json.Value.Fields([("hp", json.Value.Number(math.inf())), ("tags", json.Value.Items([]))])))
    io.print(s.save_json("a", H { hp: 1.5, tags: [math.nan()] }).show())
    io.print("{fs.exists("saves/a.sav")}")
    io.print(s.save_json("a", H { hp: 1.5, tags: [0.5] }).show())
    io.print(s.load_json[H]("a").show())
    save.Store.at("saves", 1).save("b", "\{\}".to_bytes()).unwrap()
    io.print(s.load_json[H]("b").show())
}
"#;
    std::fs::write(dir.join("main.sq"), src).unwrap();
    let o = common::siq_in(&dir, &["run", "main.sq"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    let lines: Vec<&str> = o.stdout.lines().collect();
    assert_eq!(lines[0], "err(Bad(\"$.tags[0]: a finite number (JSON has no infinity and no NaN)\"))");
    assert_eq!(lines[1], "false");
    assert_eq!(lines[2], "ok(())");
    assert_eq!(lines[3], "ok(H { hp: 1.5, tags: [0.5] })");
    assert!(lines[4].starts_with("err(Migration(1, ") && lines[4].contains("a finite number"), "{}", lines[4]);
}
