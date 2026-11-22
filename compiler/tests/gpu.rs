//! `std.gpu` (5.9g1, G1 of `docs/gpu-design.md`): the API with its validation on `gpu.null`, and the software device `gpu.soft`. The package
//! `tests/gpu` holds the programs: `src/validate.sq` (error codes), and later the rasteriser's properties and golden scenes. The goldens are
//! checked against the Python mirror of the rasteriser (`tests/gpu/tools`), not against the library: two implementations of the same rules agree to the bit.

mod common;

use std::path::{Path, PathBuf};
use std::process::Command;

/// A copy of the package in a new directory (the build leaves nothing in the repository).
fn package(tag: &str) -> PathBuf {
    let dir = common::scratch(tag);
    copy(&common::root().join("compiler/tests/gpu"), &dir);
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

/// The tests of a file of the package on the interpreter: all pass.
fn run_tests(file: &str, tag: &str) {
    let dir = package(tag);
    let o = common::siq_in(&dir, &["test", file, "--jobs", "4"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""), "{}", o.stdout);
    assert!(o.stdout.contains(" passed, 0 failed"), "{}", o.stdout);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_api_validates_on_a_null_device() {
    run_tests("src/validate.sq", "gpu-validate");
}

#[test]
fn the_soft_device_obeys_its_rules() {
    run_tests("src/soft_tests.sq", "gpu-soft");
}

#[test]
fn blending_sampling_formats_and_targets_obey_their_rules() {
    run_tests("src/soft3_tests.sq", "gpu-soft3");
}

#[test]
fn mip_levels_derivatives_stencil_depth_bias_lines_and_points_obey_their_rules() {
    run_tests("src/soft4_tests.sq", "gpu-soft4");
}

/// `queue.submit` says `!gpu` and nothing else: the wait for the bands of a pass (`!async`) is absorbed into `!gpu` in the library module `gpu` as `!ui` absorbs
/// the foreign calls of `window` (`effects.ui_owned`). A caller that declares only `!io` still cannot submit.
#[test]
fn submitting_needs_the_gpu_effect_and_no_other() {
    let dir = package("gpu-effect");
    let ok = "pub fn go(q: gpu.Queue, cbs: List[gpu.CommandBuffer]) -> Res[Unit, gpu.Err] !gpu {
    q.submit(cbs)
}
";
    std::fs::write(dir.join("src/ok_effect.sq"), ok).unwrap();
    let o = common::siq_in(&dir, &["check", "src/ok_effect.sq"]);
    assert_eq!((o.status, o.stderr.trim()), (0, "ok"), "{}", o.stdout);
    let bad = "pub fn go(q: gpu.Queue, cbs: List[gpu.CommandBuffer]) -> Res[Unit, gpu.Err] !io {
    q.submit(cbs)
}
";
    std::fs::write(dir.join("src/bad_effect.sq"), bad).unwrap();
    let o = common::siq_in(&dir, &["check", "src/bad_effect.sq"]);
    let text = format!("{}{}", o.stdout, o.stderr);
    assert!(o.status != 0 && text.contains("E0440") && text.contains("!gpu") && !text.contains("async"), "{text}");
    let _ = std::fs::remove_dir_all(&dir);
}

fn lines_of(name: &str) -> Vec<String> {
    let text = std::fs::read_to_string(common::root().join("compiler/tests/gpu").join(name)).unwrap().replace("\r\n", "\n");
    text.lines().map(String::from).collect()
}

fn assert_lines(out: &str, what: &str) {
    let got: Vec<&str> = out.lines().collect();
    let want = lines_of("expected_gpu.txt");
    assert_eq!(got, want.iter().map(String::as_str).collect::<Vec<_>>(), "{what}: the scenes differ from the mirror's");
}

/// The Python mirror is the specification the goldens come from (numpy `float32` and integers, nothing of the Siqod code): where Python with numpy is
/// installed, the expected lines must be what it writes now, so nobody edits one by hand.
#[test]
fn the_goldens_are_what_the_python_mirror_writes() {
    let tools = common::root().join("compiler/tests/gpu/tools");
    let python = ["python", "python3"].iter().find(|p| Command::new(p).arg("-c").arg("import numpy").output().is_ok_and(|o| o.status.success()));
    let Some(python) = python else {
        eprintln!("skipped: no Python with numpy");
        return;
    };
    let o = Command::new(python).arg("-I").arg(tools.join("golden_gpu.py")).output().unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    assert_lines(&common::text(&o.stdout), "the Python mirror");
}

#[test]
fn the_scenes_are_the_mirrors_on_the_interpreter() {
    let dir = package("gpu-interp");
    let o = common::siq_in(&dir, &["run", "src/main.sq"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""));
    assert_lines(&o.stdout, "interpreter");
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", target_os = "macos")))]
#[test]
fn the_scenes_are_the_same_natively_for_every_number_of_threads() {
    let dir = package("gpu-native");
    let exe = dir.join(if cfg!(windows) { "gpu.exe" } else { "gpu" });
    let o = common::siq_in(&dir, &["build", "src/main.sq", "-o", &exe.to_string_lossy(), "--check-leaks"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    let png_exe = dir.join(if cfg!(windows) { "gpu_png.exe" } else { "gpu_png" });
    let o = common::siq_in(&dir, &["build", "src/png_main.sq", "-o", &png_exe.to_string_lossy(), "--check-leaks"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    for threads in ["1", "2", "8"] {
        let ran = common::output_within(Command::new(&exe).env("SIQ_THREADS", threads)).unwrap();
        assert_eq!((ran.status.code(), String::from_utf8_lossy(&ran.stderr).into_owned()), (Some(0), String::new()), "{threads} threads");
        assert_lines(&common::text(&ran.stdout), &format!("native, {threads} threads"));
        // The pictures are the golden PNG files, byte for byte, whatever the number of threads.
        let out = dir.join(format!("png{threads}"));
        std::fs::create_dir_all(&out).unwrap();
        let ran = common::output_within(Command::new(&png_exe).arg(&out).env("SIQ_THREADS", threads)).unwrap();
        assert_eq!((ran.status.code(), String::from_utf8_lossy(&ran.stderr).into_owned()), (Some(0), String::new()), "{threads} threads");
        for name in ["cube.png", "crowd.png", "forge.png"] {
            let want = std::fs::read(common::root().join("compiler/tests/gpu/golden").join(name)).unwrap();
            assert!(std::fs::read(out.join(name)).unwrap() == want, "{name} of {threads} threads is not the golden PNG (an update is a decision, reviewed as an image)");
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// The program that times the forge-like scene (`docs/performance.md`) builds and runs (the milliseconds are not checked: a budget in a test would fail under load).
#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", target_os = "macos")))]
#[test]
fn the_forge_timing_program_runs() {
    let dir = package("gpu-time");
    let exe = dir.join(if cfg!(windows) { "forge_time.exe" } else { "forge_time" });
    let o = common::siq_in(&dir, &["build", "src/time_main.sq", "-o", &exe.to_string_lossy()]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    let ran = common::output_within(Command::new(&exe).arg("1").env("SIQ_THREADS", "8")).unwrap();
    let out = common::text(&ran.stdout);
    assert!(out.contains("surfels 5992") && out.contains("median:"), "{out}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The golden PNG files are what the Python mirror draws, pixel for pixel (the mirror decodes them itself).
#[test]
fn the_golden_pictures_are_the_mirrors() {
    let root = common::root().join("compiler/tests/gpu");
    let python = ["python", "python3"].iter().find(|p| Command::new(p).arg("-c").arg("import numpy").output().is_ok_and(|o| o.status.success()));
    let Some(python) = python else {
        eprintln!("skipped: no Python with numpy");
        return;
    };
    let o = Command::new(python).arg("-I").arg(root.join("tools/golden_gpu.py")).arg("verify").arg(root.join("golden")).output().unwrap();
    assert!(o.status.success(), "{}{}", common::text(&o.stdout), String::from_utf8_lossy(&o.stderr));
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
fn the_scenes_are_the_same_on_wasm() {
    let dir = package("gpu-wasm");
    let module = dir.join("gpu.wasm");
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
