//! `std.math`, `std.vec` and `std.noise` (5.11a, 5.11b), the deterministic numbers of code-made art: the same bits on the
//! interpreter, native code on this host, `wasm` (where a WASI runtime is installed) and AArch64 Linux (under qemu, on a
//! Linux host). The package `tests/art` prints one line for each function of `std.math` (the hash of its results over
//! edge cases and generated inputs, bit for bit), one for each noise function and stream and a "world fingerprint" of
//! generated terrain and rock. `expected_math.txt`, `expected_noise.txt` and `expected_noise_small.txt` are computed by
//! the Python mirrors in `tests/art/tools` (`golden.py`, `golden_noise.py`), not by the library: two implementations of
//! the same algorithms agree to the bit. The check against correctly rounded values (`ref/math.bin`, from mpmath) is
//! in the program too (`NAME ref COUNT MAXULP`). The properties (`src/props.sq`) run on the interpreter.

mod common;

use std::path::{Path, PathBuf};
use std::process::Command;

/// A copy of the package in a new directory (the build leaves nothing in the repository).
fn package(tag: &str) -> PathBuf {
    let dir = common::scratch(tag);
    let from = common::root().join("compiler/tests/art");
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

fn lines_of(name: &str) -> Vec<String> {
    let text = std::fs::read_to_string(common::root().join("compiler/tests/art").join(name)).unwrap().replace("\r\n", "\n");
    text.lines().map(String::from).collect()
}

/// The program's output against the expected lines: 10,000 inputs per function everywhere; `full` is the run of native code
/// and `wasm` (the full noise), else the interpreter's smaller noise run. The references line of each function must say that
/// no result is more than 2 units of the last place from the correctly rounded one.
fn assert_lines(out: &str, full: bool, what: &str) {
    let mut want: Vec<String> = lines_of("expected_math.txt");
    want.extend(lines_of(if full { "expected_noise.txt" } else { "expected_noise_small.txt" }));
    let (refs, lines): (Vec<&str>, Vec<&str>) = out.lines().partition(|l| l.contains(" ref "));
    assert_eq!(lines, want.iter().map(String::as_str).collect::<Vec<_>>(), "{what}: the numbers differ from the reference");
    assert_eq!(refs.len(), 11, "{what}: {refs:?}");
    for r in refs {
        let f: Vec<&str> = r.split(' ').collect();
        let (count, worst): (usize, usize) = (f[2].parse().unwrap(), f[3].parse().unwrap());
        assert!(count >= 150, "{what}: {r}");
        assert!(worst <= 2, "{what}: {r} is more than 2 ulp from the correctly rounded result");
    }
}

#[test]
fn the_numbers_are_the_same_on_the_interpreter() {
    let dir = package("art-interp");
    let o = common::siq_in(&dir, &["run", "src/main.sq"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""));
    assert_lines(&o.stdout, false, "interpreter");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_properties_hold() {
    let dir = package("art-props");
    let o = common::siq_in(&dir, &["test", "src/props.sq"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""), "{}", o.stdout);
    assert!(o.stdout.contains(" passed, 0 failed"), "{}", o.stdout);
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", target_os = "macos")))]
#[test]
fn the_numbers_are_the_same_natively() {
    let dir = package("art-native");
    let exe = dir.join(if cfg!(windows) { "art.exe" } else { "art" });
    let o = common::siq_in(&dir, &["build", "src/main.sq", "-o", &exe.to_string_lossy(), "--check-leaks"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    let ran = common::run_exe(&exe, &["full"]);
    assert_eq!((ran.status.code(), String::from_utf8_lossy(&ran.stderr).into_owned()), (Some(0), String::new()));
    assert_lines(&common::text(&ran.stdout), true, "native");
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
fn the_numbers_are_the_same_on_wasm() {
    let dir = package("art-wasm");
    let module = dir.join("art.wasm");
    let o = common::siq_in(&dir, &["build", "src/main.sq", "--target", "wasm", "-o", &module.to_string_lossy(), "--check-leaks"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    match runtime() {
        None => eprintln!("skipped: no WASI runtime (wasmtime or node)"),
        Some(cmd) => {
            let ran = Command::new(&cmd[0]).args(&cmd[1..]).arg(&module).arg("full").output().unwrap();
            assert_eq!((ran.status.code(), common::text(&ran.stderr)), (Some(0), String::new()));
            assert_lines(&common::text(&ran.stdout), true, "wasm");
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// The AArch64 Linux image, run directly on an AArch64 Linux host or through qemu on a Linux host.
#[test]
fn the_numbers_are_the_same_on_linux_arm64() {
    let dir = package("art-arm64");
    let exe = dir.join("art-arm64");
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
            let ran = c.arg("full").output().unwrap();
            assert_eq!((ran.status.code(), common::text(&ran.stderr)), (Some(0), String::new()));
            assert_lines(&common::text(&ran.stdout), true, "linux-arm64");
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// The Python mirrors are the specification the goldens come from: where Python and mpmath are installed, the
/// goldens must be what they write now (so nobody edits an expected line by hand; `expected_noise.txt`, the full run, takes
/// a quarter of a minute in Python and is checked by every native run instead).
#[test]
fn the_goldens_are_what_the_python_mirrors_write() {
    let tools = common::root().join("compiler/tests/art/tools");
    let python = ["python", "python3"].iter().find(|p| Command::new(p).arg("-c").arg("import mpmath").output().is_ok_and(|o| o.status.success()));
    let Some(python) = python else {
        eprintln!("skipped: no Python with mpmath");
        return;
    };
    let run = |script: &str, arg: Option<&str>| {
        let mut c = Command::new(python);
        c.arg("-I").arg(tools.join(script));
        if let Some(a) = arg {
            c.arg(a);
        }
        let o = c.output().unwrap();
        assert!(o.status.success(), "{script}: {}", String::from_utf8_lossy(&o.stderr));
        common::text(&o.stdout)
    };
    assert_eq!(run("golden.py", Some("lines")).lines().map(String::from).collect::<Vec<_>>(), lines_of("expected_math.txt"));
    assert_eq!(run("golden_noise.py", Some("small")).lines().map(String::from).collect::<Vec<_>>(), lines_of("expected_noise_small.txt"));
}
