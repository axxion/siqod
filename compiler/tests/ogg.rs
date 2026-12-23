//! `std.ogg` (5.12g): the package `tests/ogg` decodes Ogg Vorbis fixtures (libvorbis and ffmpeg's native encoder; mono, stereo, six
//! channels, 11 to 48 kHz) and prints, for each, the frames, the CRC-32 of the 16-bit samples and the comparison with the samples
//! libvorbis gives (at most 1 apart: it computes in single precision, `std.ogg` in double); then blocks of any size give the same samples,
//! loops, rewind, a stream on a mixer is the same mix as the whole sound, and damaged files are errors and never traps. `expected.txt`
//! holds the lines: the same on the interpreter, natively (1, 2 and 8 threads) and on wasm. `tests/ogg/tools/check_ogg.py` compares the
//! samples with libvorbis and with ffmpeg's own decoder; `make_fixtures.py` made the files in `data/`.

mod common;

use std::path::{Path, PathBuf};
use std::process::Command;

fn package(tag: &str) -> PathBuf {
    let dir = common::scratch(tag);
    copy(&common::root().join("compiler/tests/ogg"), &dir);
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
    let want = std::fs::read_to_string(common::root().join("compiler/tests/ogg/expected.txt")).unwrap().replace("\r\n", "\n");
    assert_eq!(out.replace("\r\n", "\n"), want, "{what}: the lines differ from tests/ogg/expected.txt");
}

#[test]
fn the_samples_are_the_same_on_the_interpreter() {
    let dir = package("ogg-interp");
    let o = common::siq_in(&dir, &["run", "src/main.sq"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""));
    assert_lines(&o.stdout, "interpreter");
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn the_samples_are_the_same_natively_for_every_number_of_threads() {
    let dir = package("ogg-native");
    let exe = dir.join(if cfg!(windows) { "ogg_check.exe" } else { "ogg_check" });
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
fn the_samples_are_the_same_on_wasm() {
    let dir = package("ogg-wasm");
    let module = dir.join("ogg_check.wasm");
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
