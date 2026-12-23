//! `std.audio` (5.9a), the mixer and the synthesizer in Siqod: the same samples on every target. The package `tests/audio` renders
//! scripted mixes (`src/scenes.sq`: square, sine, triangle, saw and noise voices with envelopes and slides, a WAV decoded from 24-bit
//! stereo at half the mixer's rate, volume, pan, loops, stops) and prints `name frames CRC32` of the 16-bit samples; with `check` it
//! also compares each mix, as a WAV file, byte for byte with the golden in `golden/` (embedded in the program, so `wasm` can do
//! it). `expected.txt` holds the lines the reference gives, and a mix cut into other block sizes (`name/b333`) is the same bytes.
//! `siq run src/update.sq` in the package rewrites the goldens: an update is a decision, reviewed by listening. The properties
//! (`src/props.sq`: WAV decoding of every format, errors instead of traps, voices, the synthesizer) run on the interpreter.
//! The program built for `wasm` has no import of the page: the browser's backend (`std.audio_web`) is another module, tested
//! in `web.rs`.

mod common;

use std::path::{Path, PathBuf};
use std::process::Command;

fn package(tag: &str) -> PathBuf {
    let dir = common::scratch(tag);
    copy(&common::root().join("compiler/tests/audio"), &dir);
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

fn expected() -> Vec<String> {
    let text = std::fs::read_to_string(common::root().join("compiler/tests/audio/expected.txt")).unwrap().replace("\r\n", "\n");
    text.lines().map(String::from).collect()
}

/// The program's output is the lines of `expected.txt` and, with `check`, a line `NAME golden ok` for each mix.
fn assert_mixes(out: &str, check: bool, what: &str) {
    let want = expected();
    let (golden, mixes): (Vec<&str>, Vec<&str>) = out.lines().partition(|l| l.contains(" golden "));
    assert_eq!(mixes, want.iter().map(String::as_str).collect::<Vec<_>>(), "{what}: the samples differ from the reference");
    if check {
        let names: Vec<String> = want.iter().filter(|l| !l.split(' ').next().unwrap().contains('/')).map(|l| format!("{} golden ok", l.split(' ').next().unwrap())).collect();
        assert_eq!(golden, names.iter().map(String::as_str).collect::<Vec<_>>(), "{what}: a golden differs");
    } else {
        assert!(golden.is_empty(), "{what}");
    }
}

#[test]
fn the_mixes_are_the_same_on_the_interpreter() {
    let dir = package("audio-interp");
    let o = common::siq_in(&dir, &["run", "src/main.sq", "--", "check"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""));
    assert_mixes(&o.stdout, true, "interpreter");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_properties_hold() {
    let dir = package("audio-props");
    let o = common::siq_in(&dir, &["test", "src/props.sq", "--jobs", "4"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""), "{}", o.stdout);
    assert!(o.stdout.contains(" passed, 0 failed"), "{}", o.stdout);
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn the_mixes_are_the_same_natively() {
    let dir = package("audio-native");
    let exe = dir.join(if cfg!(windows) { "mixes.exe" } else { "mixes" });
    let o = common::siq_in(&dir, &["build", "src/main.sq", "-o", &exe.to_string_lossy(), "--check-leaks"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    let ran = common::run_exe(&exe, &["check"]);
    assert_eq!((ran.status.code(), String::from_utf8_lossy(&ran.stderr).into_owned()), (Some(0), String::new()));
    assert_mixes(&common::text(&ran.stdout), true, "native");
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
fn the_mixes_are_the_same_on_wasm() {
    let dir = package("audio-wasm");
    let module = dir.join("mixes.wasm");
    let o = common::siq_in(&dir, &["build", "src/main.sq", "--target", "wasm", "-o", &module.to_string_lossy(), "--check-leaks"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    match runtime() {
        None => eprintln!("skipped: no WASI runtime (wasmtime or node)"),
        Some(cmd) => {
            let ran = Command::new(&cmd[0]).args(&cmd[1..]).arg(&module).arg("check").output().unwrap();
            assert_eq!((ran.status.code(), common::text(&ran.stderr)), (Some(0), String::new()));
            assert_mixes(&common::text(&ran.stdout), true, "wasm");
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// The AArch64 Linux image, run directly on an AArch64 Linux host or through qemu on a Linux host.
#[test]
fn the_mixes_are_the_same_on_linux_arm64() {
    let dir = package("audio-arm64");
    let exe = dir.join("mixes-arm64");
    let o = common::siq_in(&dir, &["build", "src/main.sq", "--target", "linux-arm64", "-o", &exe.to_string_lossy(), "--check-leaks"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    let runner: Option<Vec<String>> = if cfg!(all(target_os = "linux", target_arch = "aarch64")) {
        Some(vec![])
    } else if cfg!(target_os = "linux") {
        ["qemu-aarch64-static", "qemu-aarch64"].iter().find(|q| Command::new(q).arg("--version").output().is_ok_and(|o| o.status.success())).map(|q| vec![q.to_string()])
    } else {
        None
    };
    match runner {
        None => eprintln!("skipped: no AArch64 Linux host and no qemu-aarch64"),
        Some(r) => {
            let mut c = match r.split_first() {
                Some((q, rest)) => {
                    let mut c = Command::new(q);
                    c.args(rest).arg(&exe);
                    c
                }
                None => Command::new(&exe),
            };
            let ran = c.arg("check").output().unwrap();
            assert_eq!((ran.status.code(), common::text(&ran.stderr)), (Some(0), String::new()));
            assert_mixes(&common::text(&ran.stdout), true, "linux-arm64");
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// The library module for the browser is not part of a headless build: a program that uses `std.audio` alone has no import of the page.
#[test]
fn the_headless_module_needs_nothing_of_the_page() {
    let dir = package("audio-imports");
    let module = dir.join("mixes.wasm");
    let o = common::siq_in(&dir, &["build", "src/main.sq", "--target", "wasm", "-o", &module.to_string_lossy()]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    let bytes = std::fs::read(&module).unwrap();
    assert!(!bytes.windows(10).any(|w| w == b"audio_push") && !bytes.windows(12).any(|w| w == b"audio_attach"), "an import of the page in a headless program");
    let _ = std::fs::remove_dir_all(&dir);
}

/// `std.audio_web` runs in a browser only: on the interpreter the call of the page is refused with its name (`!audio` is its effect).
#[test]
fn the_page_functions_are_for_wasm_only() {
    let dir = common::program(
        "page_sound.sq",
        "use std.audio_web\n\nfn main() !audio {\n    let _a = audio_web.start()\n}\n",
    );
    let o = common::siq_in(&dir, &["run", "page_sound.sq"]);
    assert_ne!(o.status, 0);
    assert!(o.stderr.contains("audio_attach"), "{}", o.stderr);
    let _ = std::fs::remove_dir_all(&dir);
}
