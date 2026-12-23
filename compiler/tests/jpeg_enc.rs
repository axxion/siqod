//! `std.jpeg` with files made by a test-only encoder (6.6g1, the part of the check that needs no file from outside): the package
//! `tests/jpeg_enc` writes baseline and progressive files (spectral selection, successive approximation, restart intervals, 4:4:4 to 4:1:1,
//! gray) from known pixels, decodes them and compares with a float DCT and the JFIF formulas (at most 1 apart in a gray sample, 2 in a colour one),
//! checks that the baseline file and the progressive files of the same coefficients give the same bytes, reads the EXIF orientation
//! (`jpeg.orientation`), and feeds the decoder cuts at every byte, bad tables, sizes and marker orders, and a seeded fuzz loop (an `Err`,
//! never a trap). `expected.txt` holds the lines: the same on the interpreter, natively and on wasm. `siq run src/main.sq -- bench` times it.

mod common;

use std::path::{Path, PathBuf};
use std::process::Command;

fn package(tag: &str) -> PathBuf {
    let dir = common::scratch(tag);
    copy(&common::root().join("compiler/tests/jpeg_enc"), &dir);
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

fn assert_lines(out: &str, what: &str) {
    let want = std::fs::read_to_string(common::root().join("compiler/tests/jpeg_enc/expected.txt")).unwrap().replace("\r\n", "\n");
    assert_eq!(out.replace("\r\n", "\n"), want, "{what}: the lines differ from tests/jpeg_enc/expected.txt");
}

#[test]
fn the_lines_are_the_same_on_the_interpreter() {
    let dir = package("jpegenc-interp");
    let o = common::siq_in(&dir, &["run", "src/main.sq"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""));
    assert_lines(&o.stdout, "interpreter");
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn the_lines_are_the_same_natively() {
    let dir = package("jpegenc-native");
    let exe = dir.join(if cfg!(windows) { "jpeg_enc_check.exe" } else { "jpeg_enc_check" });
    let o = common::siq_in(&dir, &["build", "src/main.sq", "-o", &exe.to_string_lossy(), "--check-leaks"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    let ran = common::output_within(&mut Command::new(&exe)).unwrap();
    assert_eq!((ran.status.code(), String::from_utf8_lossy(&ran.stderr).into_owned()), (Some(0), String::new()));
    assert_lines(&common::text(&ran.stdout), "native");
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
    let dir = package("jpegenc-wasm");
    let module = dir.join("jpeg_enc_check.wasm");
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
