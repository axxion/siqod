//! `std.i18n` (5.12g): the package `tests/i18n` prints, with `icu`, the plural and ordinal categories, number formats and case mappings of a grid
//! of languages and values (`expected_icu.txt`, made by Node's ICU, CLDR data, by `tools/golden_i18n.js`: independent of the library), and
//! without an argument the checks of the message syntax, catalogs, fallback and negotiation (`expected.txt`, read by hand). The lines are the
//! same on the interpreter, natively (1, 2 and 8 threads) and on wasm.

mod common;

use std::path::{Path, PathBuf};
use std::process::Command;

fn package(tag: &str) -> PathBuf {
    let dir = common::scratch(tag);
    copy(&common::root().join("compiler/tests/i18n"), &dir);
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

/// The two runs of the program: its arguments and the file of lines it must print.
const RUNS: [(&[&str], &str); 2] = [(&[], "expected.txt"), (&["icu"], "expected_icu.txt")];

fn assert_lines(out: &str, file: &str, what: &str) {
    let want = std::fs::read_to_string(common::root().join("compiler/tests/i18n").join(file)).unwrap().replace("\r\n", "\n");
    assert_eq!(out.replace("\r\n", "\n"), want, "{what}: the lines differ from tests/i18n/{file}");
}

#[test]
fn the_lines_are_the_same_on_the_interpreter() {
    let dir = package("i18n-interp");
    for (args, file) in RUNS {
        let mut a = vec!["run", "src/main.sq"];
        if !args.is_empty() {
            a.push("--");
            a.extend_from_slice(args);
        }
        let o = common::siq_in(&dir, &a);
        assert_eq!((o.status, o.stderr.as_str()), (0, ""), "{args:?}");
        assert_lines(&o.stdout, file, &format!("interpreter {args:?}"));
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn the_lines_are_the_same_natively_for_every_number_of_threads() {
    let dir = package("i18n-native");
    let exe = dir.join(if cfg!(windows) { "i18n_check.exe" } else { "i18n_check" });
    let o = common::siq_in(&dir, &["build", "src/main.sq", "-o", &exe.to_string_lossy(), "--check-leaks"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    for threads in ["1", "2", "8"] {
        for (args, file) in RUNS {
            let ran = common::output_within(Command::new(&exe).args(args).env("SIQ_THREADS", threads)).unwrap();
            assert_eq!((ran.status.code(), String::from_utf8_lossy(&ran.stderr).into_owned()), (Some(0), String::new()), "{threads} threads {args:?}");
            assert_lines(&common::text(&ran.stdout), file, &format!("native, {threads} threads {args:?}"));
        }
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
fn the_lines_are_the_same_on_wasm() {
    let dir = package("i18n-wasm");
    let module = dir.join("i18n_check.wasm");
    let o = common::siq_in(&dir, &["build", "src/main.sq", "--target", "wasm", "-o", &module.to_string_lossy(), "--check-leaks"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    match runtime() {
        None => eprintln!("skipped: no WASI runtime (wasmtime or node)"),
        Some(cmd) => {
            for (args, file) in RUNS {
                let ran = Command::new(&cmd[0]).args(&cmd[1..]).arg(&module).args(args).output().unwrap();
                assert_eq!((ran.status.code(), common::text(&ran.stderr)), (Some(0), String::new()), "{args:?}");
                assert_lines(&common::text(&ran.stdout), file, &format!("wasm {args:?}"));
            }
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}
