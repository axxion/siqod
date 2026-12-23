//! `std.vec32` (5.11a1): the `F32` forms of `std.vec` (`Vec2 Vec3 Vec4 Quat Mat3 Mat4` and the scalar functions), bit-exact on
//! every target. The package `tests/vec32` prints one line per operation (153 of them) with the hash of its results over 300 and
//! 1000 generated inputs, bit for bit; `expected_vec32.txt` is computed by the Python mirror `tools/golden_vec32.py`
//! (`tools/mirror32.py`: the same rules written again over numpy's real `float32`), not by the compiler. The lines are the same
//! on the interpreter, native code on this host (1, 2 and 8 threads), `wasm` (where a WASI runtime is installed) and AArch64
//! Linux (under qemu, on a Linux host). `src/par_main.sq` runs chains of `Mat4` products on `par_map`; `src/props.sq` holds the
//! properties (the interpreter).

mod common;

use std::path::{Path, PathBuf};
use std::process::Command;

/// A copy of the package in a new directory (the build leaves nothing in the repository).
fn package(tag: &str) -> PathBuf {
    let dir = common::scratch(tag);
    copy(&common::root().join("compiler/tests/vec32"), &dir);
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

fn lines_of(name: &str) -> Vec<String> {
    let text = std::fs::read_to_string(common::root().join("compiler/tests/vec32").join(name)).unwrap().replace("\r\n", "\n");
    text.lines().map(String::from).collect()
}

fn assert_lines(out: &str, expected: &str, what: &str) {
    assert_eq!(out.lines().collect::<Vec<_>>(), lines_of(expected).iter().map(String::as_str).collect::<Vec<_>>(), "{what}: the lines differ from {expected}");
}

#[test]
fn the_bits_are_the_same_on_the_interpreter() {
    let dir = package("vec32-interp");
    let o = common::siq_in(&dir, &["run", "src/main.sq"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""));
    assert_lines(&o.stdout, "expected_vec32.txt", "interpreter");
    let o = common::siq_in(&dir, &["run", "src/main.sq", "--no-opt"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""));
    assert_lines(&o.stdout, "expected_vec32.txt", "interpreter --no-opt");
    let o = common::siq_in(&dir, &["run", "src/par_main.sq"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""));
    assert_lines(&o.stdout, "expected_vec32_par.txt", "interpreter (par_map)");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_properties_hold() {
    let dir = package("vec32-props");
    let o = common::siq_in(&dir, &["test", "src/props.sq", "--jobs", "4"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""), "{}", o.stdout);
    assert!(o.stdout.contains(" passed, 0 failed"), "{}", o.stdout);
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn the_bits_are_the_same_natively_whatever_the_threads() {
    let dir = package("vec32-native");
    for (src, expected) in [("src/main.sq", "expected_vec32.txt"), ("src/par_main.sq", "expected_vec32_par.txt")] {
        let exe = dir.join(if cfg!(windows) { "vec32.exe" } else { "vec32" });
        let o = common::siq_in(&dir, &["build", src, "-o", &exe.to_string_lossy(), "--check-leaks"]);
        assert_eq!(o.status, 0, "{}", o.stderr);
        for threads in ["1", "2", "8"] {
            let ran = common::output_within(Command::new(&exe).env("SIQ_THREADS", threads)).unwrap();
            assert_eq!((ran.status.code(), String::from_utf8_lossy(&ran.stderr).into_owned()), (Some(0), String::new()), "{src} on {threads} threads");
            assert_lines(&common::text(&ran.stdout), expected, &format!("native, {src}, {threads} threads"));
        }
    }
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
fn the_bits_are_the_same_on_wasm() {
    let dir = package("vec32-wasm");
    let module = dir.join("vec32.wasm");
    let o = common::siq_in(&dir, &["build", "src/main.sq", "--target", "wasm", "-o", &module.to_string_lossy(), "--check-leaks"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    match runtime() {
        None => eprintln!("skipped: no WASI runtime (wasmtime or node)"),
        Some(cmd) => {
            let ran = Command::new(&cmd[0]).args(&cmd[1..]).arg(&module).output().unwrap();
            assert_eq!((ran.status.code(), common::text(&ran.stderr)), (Some(0), String::new()));
            assert_lines(&common::text(&ran.stdout), "expected_vec32.txt", "wasm");
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// The AArch64 Linux image, run directly on an AArch64 Linux host or through qemu on a Linux host.
#[test]
fn the_bits_are_the_same_on_linux_arm64() {
    let dir = package("vec32-arm64");
    let exe = dir.join("vec32-arm64");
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
            let ran = c.output().unwrap();
            assert_eq!((ran.status.code(), common::text(&ran.stderr)), (Some(0), String::new()));
            assert_lines(&common::text(&ran.stdout), "expected_vec32.txt", "linux-arm64");
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// Where numpy is installed, the goldens must be what the Python mirror writes now (so nobody edits an expected line by hand),
/// `src/ops.sq` what `tools/ops.py` writes, and `compiler/std/vec32.sq` what `tests/art/tools/gen_vec.py --f32` writes (laid out by
/// `siq fmt`).
#[test]
fn the_goldens_and_the_generated_files_are_what_the_generators_write() {
    let tools = common::root().join("compiler/tests/vec32/tools");
    let python = |script: &Path, args: &[&str]| -> Option<String> {
        for py in ["python3", "python"] {
            if let Some(o) = Command::new(py).arg("-I").arg(script).args(args).output().ok().filter(|o| o.status.success()) {
                return Some(common::text(&o.stdout));
            }
        }
        None
    };
    let Some(text) = python(&tools.join("golden_vec32.py"), &[]) else {
        eprintln!("skipped: no python with numpy");
        return;
    };
    assert_eq!(text.lines().map(String::from).collect::<Vec<_>>(), lines_of("expected_vec32.txt"));
    assert_eq!(python(&tools.join("golden_vec32.py"), &["par"]).unwrap().lines().map(String::from).collect::<Vec<_>>(), lines_of("expected_vec32_par.txt"));
    let ops = python(&tools.join("ops.py"), &[]).unwrap();
    let have = std::fs::read_to_string(common::root().join("compiler/tests/vec32/src/ops.sq")).unwrap().replace("\r\n", "\n");
    assert_eq!(ops, have, "src/ops.sq is not what tools/ops.py writes");
    // The library: the generator's text, laid out by `siq fmt`, is the file.
    let made = python(&common::root().join("compiler/tests/art/tools/gen_vec.py"), &["--f32"]).unwrap();
    let dir = common::scratch("vec32-gen");
    std::fs::write(dir.join("vec32.sq"), made).unwrap();
    let o = common::siq_in(&dir, &["fmt", "vec32.sq"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    let made = std::fs::read_to_string(dir.join("vec32.sq")).unwrap().replace("\r\n", "\n");
    let have = std::fs::read_to_string(common::root().join("compiler/std/vec32.sq")).unwrap().replace("\r\n", "\n");
    assert_eq!(made, have, "compiler/std/vec32.sq is not what gen_vec.py --f32 writes");
    let _ = std::fs::remove_dir_all(&dir);
}
