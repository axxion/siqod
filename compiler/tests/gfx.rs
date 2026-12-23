//! `std.gfx` (5.6d), the CPU reference renderer: its pictures must be the same bytes everywhere, drawn whole, in bands
//! or from the damage of a change. The package
//! `tests/gfx` draws the golden scenes (`src/scenes.sq`) and prints `name WIDTHxHEIGHT CRC32` for each; with `check`
//! it also decodes the golden PNG of each scene (embedded in the program, so `wasm` can do it too) and compares
//! every pixel. `expected.txt` holds the lines the reference gives, so the interpreter, native code on this host,
//! `wasm` (where a WASI runtime is installed) and AArch64 Linux (under qemu, on a Linux host) are each held to
//! the same bytes without a comparison between them. The properties (`src/props.sq`) run on the interpreter.
//! `siq run src/update.sq` in the package rewrites the goldens: an update is a decision to be reviewed as images.

mod common;

use std::path::{Path, PathBuf};
use std::process::Command;

/// A copy of the package in a new directory (the build leaves nothing in the repository).
fn package(tag: &str) -> PathBuf {
    let dir = common::scratch(tag);
    let from = common::root().join("compiler/tests/gfx");
    copy(&from, &dir);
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
    let text = std::fs::read_to_string(common::root().join("compiler/tests/gfx/expected.txt")).unwrap().replace("\r\n", "\n");
    text.lines().map(String::from).collect()
}

/// The program's output must be the lines of `expected.txt` (those of `only`, when given) and, with `check`, a
/// line `NAME golden ok` for each of them.
fn assert_scenes(out: &str, only: &[&str], check: bool, what: &str) {
    let want: Vec<String> = expected().into_iter().filter(|l| only.is_empty() || only.iter().any(|n| l.starts_with(&format!("{n} ")))).collect();
    assert!(!want.is_empty(), "{what}: no scenes");
    let (golden, scenes): (Vec<&str>, Vec<&str>) = out.lines().partition(|l| l.contains(" golden "));
    assert_eq!(scenes, want.iter().map(String::as_str).collect::<Vec<_>>(), "{what}: the pictures differ from the reference");
    // Every other way of drawing a scene (`NAME/bands`, `NAME/damage`) is the picture of the scene itself.
    for line in &scenes {
        let name = line.split(' ').next().unwrap();
        if let Some((scene, _how)) = name.split_once('/') {
            let whole = scenes.iter().find(|l| l.split(' ').next() == Some(scene)).unwrap_or_else(|| panic!("{what}: no line of {scene}"));
            assert_eq!(line.split(' ').nth(2), whole.split(' ').nth(2), "{what}: {name} is not the picture of {scene}");
        }
    }
    if check {
        let names: Vec<String> = want.iter().filter(|l| !l.split(' ').next().unwrap().contains('/')).map(|l| format!("{} golden ok", l.split(' ').next().unwrap())).collect();
        assert_eq!(golden, names.iter().map(String::as_str).collect::<Vec<_>>(), "{what}: a golden differs");
    } else {
        assert!(golden.is_empty(), "{what}");
    }
}

#[test]
fn the_scenes_are_the_same_on_the_interpreter() {
    let dir = package("gfx-interp");
    // Every scene by its checksum, and two of them (the interpreter is slow at decoding) against their PNGs.
    let o = common::siq_in(&dir, &["run", "src/main.sq"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""));
    assert_scenes(&o.stdout, &[], false, "interpreter");
    let o = common::siq_in(&dir, &["run", "src/main.sq", "--", "check", "rect_fractional", "overlap_alpha", "transparent"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""));
    assert_scenes(&o.stdout, &["rect_fractional", "overlap_alpha", "transparent"], true, "interpreter, goldens");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_properties_hold() {
    let dir = package("gfx-props");
    let o = common::siq_in(&dir, &["test", "src/props.sq", "--jobs", "4"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""), "{}", o.stdout);
    assert!(o.stdout.contains(" passed, 0 failed"), "{}", o.stdout);
    let _ = std::fs::remove_dir_all(&dir);
}

/// Text (5.6e1): every character's advance and every kerning pair of the bundled font equal the tables as fontTools reads them,
/// measuring and carets agree, wrapped lines fit, and damaged fonts are errors or draw without a trap.
#[test]
fn the_text_tests_hold() {
    // The test embeds the font file from `../../../fonts`: the same places in the copy.
    let base = common::scratch("gfx-text");
    let dir = base.join("compiler/tests/gfx");
    copy(&common::root().join("compiler/tests/gfx"), &dir);
    copy(&common::root().join("compiler/fonts"), &base.join("compiler/fonts"));
    let o = common::siq_in(&dir, &["test", "src/props_text.sq", "--jobs", "4"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""), "{}", o.stdout);
    assert!(o.stdout.contains(" passed, 0 failed"), "{}", o.stdout);
    let _ = std::fs::remove_dir_all(&base);
}

/// The font inside the library (`gfx_font.sq`, Base64) is the font file next to its license (`compiler/fonts`).
#[test]
fn the_bundled_font_is_the_font_file() {
    let ttf = std::fs::read(common::root().join("compiler/fonts/NotoSans-Regular-subset.ttf")).unwrap();
    // The package of the text tests embeds its own copy (`comptime embed` reads inside its package, 7.3).
    let copy = std::fs::read(common::root().join("compiler/tests/gfx/assets/NotoSans-Regular-subset.ttf")).unwrap();
    assert!(copy == ttf, "compiler/tests/gfx/assets/NotoSans-Regular-subset.ttf is not compiler/fonts/NotoSans-Regular-subset.ttf");
    let text = std::fs::read_to_string(common::root().join("compiler/std/gfx_font.sq")).unwrap();
    let quoted = text.split('"').nth(1).unwrap();
    let alphabet = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut want = String::new();
    for chunk in ttf.chunks(3) {
        let n = chunk.iter().enumerate().fold(0u32, |a, (i, b)| a | (*b as u32) << (16 - 8 * i));
        for i in 0..4 {
            want.push(if i <= chunk.len() { alphabet[(n >> (18 - 6 * i) & 63) as usize] as char } else { '=' });
        }
    }
    assert!(quoted == want, "compiler/std/gfx_font.sq is not compiler/fonts/NotoSans-Regular-subset.ttf; run `python -I compiler/fonts/subset.py FONT.ttf`");
    assert!(std::fs::read_to_string(common::root().join("compiler/fonts/OFL.txt")).unwrap().contains("SIL OPEN FONT LICENSE Version 1.1"));
    assert!(ttf.len() < 60_000, "{}", ttf.len());
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn the_scenes_are_the_same_natively() {
    let dir = package("gfx-native");
    let exe = dir.join(if cfg!(windows) { "scenes.exe" } else { "scenes" });
    let o = common::siq_in(&dir, &["build", "src/main.sq", "-o", &exe.to_string_lossy(), "--check-leaks"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    let ran = common::run_exe(&exe, &["check"]);
    assert_eq!((ran.status.code(), String::from_utf8_lossy(&ran.stderr).into_owned()), (Some(0), String::new()));
    assert_scenes(&common::text(&ran.stdout), &[], true, "native");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The command that runs a `wasm` module (the module's path follows it), if there is one: `SIQOD_WASMTIME`,
/// `wasmtime`, or node's `wasi`.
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
fn the_scenes_are_the_same_on_wasm() {
    let dir = package("gfx-wasm");
    let module = dir.join("scenes.wasm");
    let o = common::siq_in(&dir, &["build", "src/main.sq", "--target", "wasm", "-o", &module.to_string_lossy(), "--check-leaks"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    match runtime() {
        None => eprintln!("skipped: no WASI runtime (wasmtime or node)"),
        Some(cmd) => {
            let ran = Command::new(&cmd[0]).args(&cmd[1..]).arg(&module).arg("check").output().unwrap();
            assert_eq!((ran.status.code(), common::text(&ran.stderr)), (Some(0), String::new()));
            assert_scenes(&common::text(&ran.stdout), &[], true, "wasm");
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// The AArch64 Linux image, run directly on an AArch64 Linux host or through qemu on a Linux host.
#[test]
fn the_scenes_are_the_same_on_linux_arm64() {
    let dir = package("gfx-arm64");
    let exe = dir.join("scenes-arm64");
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
            assert_scenes(&common::text(&ran.stdout), &[], true, "linux-arm64");
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// `siq ui bench` builds a program natively and runs it: the report of `bench/ui/gfx_scenes.sq` (on a small surface) is
/// its output, one line for each scene with its strips and compositing times.
#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn ui_bench_builds_a_program_and_runs_it() {
    let dir = common::scratch("gfx-bench");
    std::fs::create_dir_all(dir.join("bench/ui")).unwrap();
    std::fs::copy(common::root().join("bench/ui/gfx_scenes.sq"), dir.join("bench/ui/gfx_scenes.sq")).unwrap();
    let o = common::siq_in(&dir, &["ui", "bench", "bench/ui/gfx_scenes.sq", "--", "small"]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    let lines: Vec<&str> = o.stdout.lines().collect();
    assert_eq!(lines.len(), 3, "{lines:?}");
    for (line, name) in lines.iter().zip(["list", "dashboard", "confetti"]) {
        assert!(line.starts_with(&format!("{name} 192x108: ")) && line.contains(" commands, ") && line.contains("; strips ") && line.contains(" composite ") && line.contains(" us; 10% damage "), "{line}");
    }
    assert!(!dir.join("bench/ui/gfx_scenes.bench").exists() && !dir.join("bench/ui/gfx_scenes.bench.exe").exists(), "the executable is left behind");
    let bad = common::siq_in(&dir, &["ui", "dump"]);
    assert_eq!(bad.status, 2);
    assert!(bad.stderr.contains("`siq ui` has the commands `bench`") && bad.stderr.contains("`check`"), "{}", bad.stderr);
    let _ = std::fs::remove_dir_all(&dir);
}
