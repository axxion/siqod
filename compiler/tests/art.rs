//! `std.math`, `std.vec`, `std.noise`, `std.sdf`, `std.surf` and `std.art` (5.11a to 5.11e), the deterministic numbers of code-made art: the same bits on the
//! interpreter, native code on this host, `wasm` (where a WASI runtime is installed) and AArch64 Linux (under qemu, on a
//! Linux host). The package `tests/art` prints one line for each function of `std.math` (the hash of its results over
//! edge cases and generated inputs, bit for bit), one for each noise function and stream and a "world fingerprint" of
//! generated terrain and rock, and for `std.sdf` the distances of every primitive and operation and four objects of its own (a
//! yurt, an anvil, a bellows, a head) with their grids and silhouettes. `expected_math.txt`, `expected_noise.txt` and `expected_noise_small.txt` are computed by
//! the Python mirrors in `tests/art/tools` (`golden.py`, `golden_noise.py`, `golden_sdf.py`), not by the library: two implementations of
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
    want.extend(lines_of(if full { "expected_sdf.txt" } else { "expected_sdf_small.txt" }));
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
    let o = common::siq_in(&dir, &["test", "src/props.sq", "--jobs", "4"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""), "{}", o.stdout);
    assert!(o.stdout.contains(" passed, 0 failed"), "{}", o.stdout);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_sdf_properties_hold() {
    let dir = package("art-sdf-props");
    let o = common::siq_in(&dir, &["test", "src/sdf_props.sq", "--jobs", "4"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""), "{}", o.stdout);
    assert!(o.stdout.contains(" passed, 0 failed"), "{}", o.stdout);
    let _ = std::fs::remove_dir_all(&dir);
}

/// `asset_fs.Cache.fetch` with `sprite.pack` and `sprite.unpack` (5.12x): baked sprites kept by the digest of what made them, read back bit for bit and faster than the bake.
#[test]
fn the_baked_sprite_cache_holds() {
    let dir = package("art-cache-props");
    let o = common::siq_in(&dir, &["test", "src/cache_props.sq", "--jobs", "4"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""), "{}", o.stdout);
    assert!(o.stdout.contains(" passed, 0 failed"), "{}", o.stdout);
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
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
    assert_eq!(run("golden_sdf.py", Some("small")).lines().map(String::from).collect::<Vec<_>>(), lines_of("expected_sdf_small.txt"));
    assert_eq!(run("golden_sdf.py", None).lines().map(String::from).collect::<Vec<_>>(), lines_of("expected_sdf.txt"));
    assert_eq!(run("golden_surf.py", None).lines().map(String::from).collect::<Vec<_>>(), lines_of("expected_surf.txt"));
    assert_eq!(run("golden_art.py", None).lines().map(String::from).collect::<Vec<_>>(), lines_of("expected_art.txt"));
}

/// The object tasks of the first-try measurement of `std.sdf` (`bench/art/sdf_tasks`): `tasks.json` is what `make_tasks.py`
/// writes from the Python mirror (so nobody edits a probe by hand), and the answer key of two tasks passes the checker
/// built around this compiler while a wrong answer fails it (the self-test of all twelve takes half a minute: run
/// `python bench/art/sdf_tasks/check.py --self-test`).
#[test]
fn the_sdf_object_tasks_are_current_and_gradable() {
    let python = ["python", "python3"].iter().find(|p| Command::new(p).arg("-c").arg("pass").output().is_ok_and(|o| o.status.success()));
    let Some(python) = python else {
        eprintln!("skipped: no Python");
        return;
    };
    let dir = common::root().join("bench/art/sdf_tasks");
    let make = Command::new(python).arg("-I").arg(dir.join("make_tasks.py")).arg("--print").output().unwrap();
    assert!(make.status.success(), "{}", String::from_utf8_lossy(&make.stderr));
    let want = std::fs::read_to_string(dir.join("tasks.json")).unwrap().replace("\r\n", "\n");
    assert_eq!(common::text(&make.stdout), want, "bench/art/sdf_tasks/tasks.json is not what make_tasks.py writes: run it");
    let o = Command::new(python)
        .arg("-I")
        .arg(dir.join("check.py"))
        .args(["--self-test", "--only", "02,09", "--siq"])
        .arg(common::siq())
        .output()
        .unwrap();
    let out = common::text(&o.stdout);
    assert!(o.status.success() && out.contains("self-test: ok"), "{out}\n{}", String::from_utf8_lossy(&o.stderr));
}

// ---- `std.surf` (5.11d): surfels, meshes and the light bake. `src/surf_main.sq` prints the lines of `src/surf_lines.sq`:
// the first twelve are what the Python mirror computes (`expected_surf.txt`, checked above against `golden_surf.py`), the
// rest, with `full`, a finer forge scene (`expected_surf_full.txt`, recorded from the native run and equal on `wasm` and for
// every number of threads).

fn assert_surf(out: &str, full: bool, what: &str) {
    let mut want = lines_of("expected_surf.txt");
    if full {
        want.extend(lines_of("expected_surf_full.txt"));
    }
    assert_eq!(out.lines().collect::<Vec<_>>(), want.iter().map(String::as_str).collect::<Vec<_>>(), "{what}: the surfaces differ from the reference");
}

#[test]
fn the_surf_properties_hold() {
    let dir = package("art-surf-props");
    let o = common::siq_in(&dir, &["test", "src/surf_props.sq", "--jobs", "4"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""), "{}", o.stdout);
    assert!(o.stdout.contains(" passed, 0 failed"), "{}", o.stdout);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_surf_numbers_are_the_python_mirrors_in_the_interpreter() {
    let dir = package("art-surf-interp");
    let o = common::siq_in(&dir, &["run", "src/surf_main.sq"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""));
    assert_surf(&o.stdout, false, "interpreter");
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn the_surf_numbers_are_the_same_natively_for_every_number_of_threads() {
    let dir = package("art-surf-native");
    let exe = dir.join(if cfg!(windows) { "surf.exe" } else { "surf" });
    let o = common::siq_in(&dir, &["build", "src/surf_main.sq", "-o", &exe.to_string_lossy(), "--check-leaks"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    for threads in ["1", "2", "8"] {
        let ran = common::output_within(Command::new(&exe).arg("full").env("SIQ_THREADS", threads)).unwrap();
        assert_eq!((ran.status.code(), String::from_utf8_lossy(&ran.stderr).into_owned()), (Some(0), String::new()), "{threads} threads");
        assert_surf(&common::text(&ran.stdout), true, &format!("native, {threads} threads"));
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_surf_numbers_are_the_same_on_wasm() {
    let dir = package("art-surf-wasm");
    let module = dir.join("surf.wasm");
    let o = common::siq_in(&dir, &["build", "src/surf_main.sq", "--target", "wasm", "-o", &module.to_string_lossy(), "--check-leaks"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    match runtime() {
        None => eprintln!("skipped: no WASI runtime (wasmtime or node)"),
        Some(cmd) => {
            let ran = Command::new(&cmd[0]).args(&cmd[1..]).arg(&module).arg("full").output().unwrap();
            assert_eq!((ran.status.code(), common::text(&ran.stderr)), (Some(0), String::new()));
            assert_surf(&common::text(&ran.stdout), true, "wasm");
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// The forge-like scene of the demo `examples/art/forge_surfels` is the one of the tests, file for file.
#[test]
fn the_forge_demo_has_the_scene_of_the_tests() {
    let root = common::root();
    let a = std::fs::read(root.join("compiler/tests/art/src/forge.sq")).unwrap();
    let b = std::fs::read(root.join("examples/art/forge_surfels/src/forge.sq")).unwrap();
    assert!(a == b, "examples/art/forge_surfels/src/forge.sq is not compiler/tests/art/src/forge.sq: copy it");
}

/// The demo `examples/art/forge_surfels` draws the baked forge scene (surfels, orthographic splat into a `gfx.Canvas`, a PNG by
/// `std.png`): its small picture is the golden `tests/art/golden/forge_surfels_small.png`, byte for byte, whatever the number
/// of threads. `siq run src/forge_surfels.sq small ../../../compiler/tests/art/golden/forge_surfels_small.png` in the demo's directory
/// rewrites the golden: an update is a decision, reviewed as an image.
#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn the_forge_picture_is_the_golden_png() {
    let dir = common::scratch("art-forge-demo");
    copy(&common::root().join("examples/art/forge_surfels"), &dir);
    let exe = dir.join(if cfg!(windows) { "forge.exe" } else { "forge" });
    let o = common::siq_in(&dir, &["build", "src/forge_surfels.sq", "-o", &exe.to_string_lossy(), "--check-leaks"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    let want = std::fs::read(common::root().join("compiler/tests/art/golden/forge_surfels_small.png")).unwrap();
    for threads in ["1", "8"] {
        let png = dir.join(format!("small-{threads}.png"));
        let ran = common::output_within(Command::new(&exe).args(["small", &png.to_string_lossy()]).env("SIQ_THREADS", threads)).unwrap();
        assert_eq!((ran.status.code(), String::from_utf8_lossy(&ran.stderr).into_owned()), (Some(0), String::new()), "{threads} threads");
        assert!(std::fs::read(&png).unwrap() == want, "the picture of {threads} threads is not the golden PNG");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// The demo `examples/art/bake_cache` run twice (native, in a directory of its own): the first run bakes its three props and writes their containers, the
/// second reads them all, with the same planes, and a file cut short is baked again.
#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn the_bake_cache_demo_bakes_once_and_reads_after() {
    let dir = common::scratch("art-bake-cache-demo");
    copy(&common::root().join("examples/art/bake_cache"), &dir);
    let exe = dir.join(if cfg!(windows) { "bake_cache.exe" } else { "bake_cache" });
    let o = common::siq_in(&dir, &["build", ".", "-o", &exe.to_string_lossy(), "--check-leaks"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    let run = |what: &str| {
        let ran = common::output_within(Command::new(&exe).arg("0").current_dir(&dir)).unwrap();
        assert_eq!((ran.status.code(), String::from_utf8_lossy(&ran.stderr).into_owned()), (Some(0), String::new()), "{what}");
        let text = common::text(&ran.stdout);
        (text.contains(" 0 of 3 props"), text.contains(" 3 of 3 props"), text.rsplit("planes ").next().unwrap().trim().to_string())
    };
    let first = run("first");
    assert!(first.0 && !first.2.is_empty(), "the first run bakes");
    let second = run("second");
    assert!(second.1 && second.2 == first.2, "the second run reads the files and the planes are the same");
    let cache = dir.join("target/bake-cache");
    let mut names: Vec<_> = std::fs::read_dir(&cache).unwrap().map(|e| e.unwrap().path()).collect();
    assert_eq!(names.len(), 3);
    names.sort();
    let bytes = std::fs::read(&names[0]).unwrap();
    std::fs::write(&names[0], &bytes[..bytes.len() / 2]).unwrap();
    let third = run("third");
    assert!(!third.0 && !third.1 && third.2 == first.2, "one file cut short is baked again, the other two are read, the planes are the same");
    assert_eq!(std::fs::read(&names[0]).unwrap(), bytes, "the file is written again, whole");
    let _ = std::fs::remove_dir_all(&dir);
}

// ---- `std.art` (5.11e): the baker. `src/art_main.sq` prints the lines of `src/art_lines.sq`: the colour arithmetic (OKLab, its round
// trip, the palette vote, the octahedral normal), which the Python mirror `tools/golden_art.py` computes independently
// (`expected_art.txt`), the hashes of the planes of small pictures (`expected_art_frames.txt`), and with `full` those of the forge
// scene and the reference character in both looks (`expected_art_full.txt`); the last two are recorded from the native run and
// held equal on the interpreter (the small ones), on `wasm` and for every number of threads.

fn assert_art(out: &str, full: bool, what: &str) {
    let mut want = lines_of("expected_art.txt");
    want.extend(lines_of("expected_art_frames.txt"));
    if full {
        want.extend(lines_of("expected_art_full.txt"));
    }
    assert_eq!(out.lines().collect::<Vec<_>>(), want.iter().map(String::as_str).collect::<Vec<_>>(), "{what}: the pictures differ from the reference");
}

#[test]
fn the_art_properties_hold() {
    let dir = package("art-props2");
    let o = common::siq_in(&dir, &["test", "src/art_props.sq", "--jobs", "4"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""), "{}", o.stdout);
    assert!(o.stdout.contains(" passed, 0 failed"), "{}", o.stdout);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_art_numbers_are_the_python_mirrors_in_the_interpreter() {
    let dir = package("art-interp");
    let o = common::siq_in(&dir, &["run", "src/art_main.sq"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""));
    assert_art(&o.stdout, false, "interpreter");
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn the_art_pictures_are_the_same_natively_for_every_number_of_threads() {
    let dir = package("art-native");
    let exe = dir.join(if cfg!(windows) { "artm.exe" } else { "artm" });
    let o = common::siq_in(&dir, &["build", "src/art_main.sq", "-o", &exe.to_string_lossy(), "--check-leaks"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    for threads in ["1", "2", "8"] {
        let ran = common::output_within(Command::new(&exe).arg("full").env("SIQ_THREADS", threads)).unwrap();
        assert_eq!((ran.status.code(), String::from_utf8_lossy(&ran.stderr).into_owned()), (Some(0), String::new()), "{threads} threads");
        assert_art(&common::text(&ran.stdout), true, &format!("native, {threads} threads"));
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_art_pictures_are_the_same_on_wasm() {
    let dir = package("art-wasm2");
    let module = dir.join("artm.wasm");
    let o = common::siq_in(&dir, &["build", "src/art_main.sq", "--target", "wasm", "-o", &module.to_string_lossy(), "--check-leaks"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    match runtime() {
        None => eprintln!("skipped: no WASI runtime (wasmtime or node)"),
        Some(cmd) => {
            let ran = Command::new(&cmd[0]).args(&cmd[1..]).arg(&module).arg("full").output().unwrap();
            assert_eq!((ran.status.code(), common::text(&ran.stderr)), (Some(0), String::new()));
            assert_art(&common::text(&ran.stdout), true, "wasm");
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// The scenes of the demo `examples/art/bake_sheet` are the ones of the tests, file for file.
#[test]
fn the_bake_sheet_demo_has_the_scenes_of_the_tests() {
    let root = common::root();
    for f in ["forge.sq", "figure.sq", "sheets.sq"] {
        let a = std::fs::read(root.join("compiler/tests/art/src").join(f)).unwrap();
        let b = std::fs::read(root.join("examples/art/bake_sheet/src").join(f)).unwrap();
        assert!(a == b, "examples/art/bake_sheet/src/{f} is not compiler/tests/art/src/{f}: copy it");
    }
}

/// The demo `examples/art/bake_sheet` bakes the forge scene (8 directions) and the reference character (2 poses, 8 directions) and
/// writes the contact sheets in both looks: with `small DIR` they are the golden PNGs `tests/art/golden/bake_*.png`, byte for byte,
/// whatever the number of threads. `siq run src/bake_sheet.sq small DIR` in the demo's directory writes `forge_pixel.png` and the
/// other three: rename them `bake_NAME.png` in the golden directory; an update is a decision, reviewed as an image.
#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn the_contact_sheets_are_the_golden_pngs() {
    let dir = common::scratch("art-sheets");
    copy(&common::root().join("examples/art/bake_sheet"), &dir);
    let exe = dir.join(if cfg!(windows) { "bake.exe" } else { "bake" });
    let o = common::siq_in(&dir, &["build", "src/bake_sheet.sq", "-o", &exe.to_string_lossy(), "--check-leaks"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    for threads in ["1", "8"] {
        let out = dir.join(format!("out-{threads}"));
        std::fs::create_dir_all(&out).unwrap();
        let ran = common::output_within(Command::new(&exe).args(["small", &out.to_string_lossy()]).env("SIQ_THREADS", threads)).unwrap();
        assert_eq!((ran.status.code(), String::from_utf8_lossy(&ran.stderr).into_owned()), (Some(0), String::new()), "{threads} threads");
        for name in ["forge_pixel", "forge_gouache", "figure_pixel", "figure_gouache"] {
            let want = std::fs::read(common::root().join(format!("compiler/tests/art/golden/bake_{name}.png"))).unwrap();
            assert!(std::fs::read(out.join(format!("{name}.png"))).unwrap() == want, "{name}.png of {threads} threads is not the golden PNG");
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// 5.11e: the checker looped without end on a closure that captures a recursive enum of many variants and is given to the free
/// function `task.par_map` (the `Send` check walked the type in every order down to a depth limit). It must check and run.
#[test]
fn a_closure_capturing_a_recursive_enum_checks_in_task_par_map() {
    let src = "use std.task
enum T { A(T, T), B(T, T), C(T, T), D(T, T), E(T, T), F(T, T), G(T, T), H(T, T), Leaf(Int) }
fn eval(t: T, i: Int) -> Int {
    match t {
        A(a, b) => eval(a, i) + eval(b, i)
        B(a, b) => eval(a, i) - eval(b, i)
        C(a, _b) => eval(a, i)
        D(_a, b) => eval(b, i)
        E(a, _b) => eval(a, i)
        F(_a, b) => eval(b, i)
        G(a, _b) => eval(a, i)
        H(_a, b) => eval(b, i)
        Leaf(n) => n + i
    }
}
pub fn main() !io !async {
    let t = T.A(T.Leaf(1), T.Leaf(2))
    let r = task.par_map([1, 2, 3], |i| eval(t, i))
    print(\"{r}\")
}
";
    let dir = common::program("par_enum.sq", src);
    let mut cmd = Command::new(common::siq());
    cmd.current_dir(&dir).args(["run", "par_enum.sq"]);
    let o = common::run_limited(cmd, 120);
    assert_ne!(o.status, common::TIMED_OUT, "the checker does not end");
    assert_eq!((o.status, o.stdout.trim(), o.stderr.as_str()), (0, "[5, 7, 9]", ""));
    let _ = std::fs::remove_dir_all(&dir);
}

// ---- `std.plane`, `std.atlas` and `std.asset` (5.11f): typed planes, the rectangle packer and the `.sqa` container. `src/asset_main.sq` prints
// the lines of `src/asset_lines.sq`: a small container written without compression, whose bytes the Python writer
// `tools/golden_asset.py` makes independently from the byte layout (`expected_asset.txt`), the zlib bytes, the packer's layout, the
// plane operations and the round trips (`expected_asset_frames.txt`), and with `full` the container of the forge scene and the
// reference character in both looks and a large damaged-input fuzz (`expected_asset_full.txt`); the last two are recorded from the
// native run and held equal on the interpreter (the small ones), on `wasm` and for every number of threads.

fn assert_asset(out: &str, full: bool, what: &str) {
    let mut want = lines_of("expected_asset.txt");
    want.extend(lines_of("expected_asset_frames.txt"));
    if full {
        want.extend(lines_of("expected_asset_full.txt"));
    }
    assert_eq!(out.lines().collect::<Vec<_>>(), want.iter().map(String::as_str).collect::<Vec<_>>(), "{what}: the containers differ from the reference");
}

#[test]
fn the_plane_atlas_and_asset_properties_hold() {
    let dir = package("art-asset-props");
    let o = common::siq_in(&dir, &["test", "src/asset_props.sq", "--jobs", "4"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""), "{}", o.stdout);
    assert!(o.stdout.contains(" passed, 0 failed"), "{}", o.stdout);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_asset_bytes_are_the_python_writers_in_the_interpreter() {
    let dir = package("art-asset-interp");
    let o = common::siq_in(&dir, &["run", "src/asset_main.sq"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""));
    assert_asset(&o.stdout, false, "interpreter");
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn the_asset_bytes_are_the_same_natively_for_every_number_of_threads() {
    let dir = package("art-asset-native");
    let exe = dir.join(if cfg!(windows) { "asm.exe" } else { "asm" });
    let o = common::siq_in(&dir, &["build", "src/asset_main.sq", "-o", &exe.to_string_lossy(), "--check-leaks"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    for threads in ["1", "2", "8"] {
        let ran = common::output_within(Command::new(&exe).arg("full").env("SIQ_THREADS", threads)).unwrap();
        assert_eq!((ran.status.code(), String::from_utf8_lossy(&ran.stderr).into_owned()), (Some(0), String::new()), "{threads} threads");
        assert_asset(&common::text(&ran.stdout), true, &format!("native, {threads} threads"));
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_asset_bytes_are_the_same_on_wasm() {
    let dir = package("art-asset-wasm");
    let module = dir.join("asm.wasm");
    let o = common::siq_in(&dir, &["build", "src/asset_main.sq", "--target", "wasm", "-o", &module.to_string_lossy(), "--check-leaks"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    match runtime() {
        None => eprintln!("skipped: no WASI runtime (wasmtime or node)"),
        Some(cmd) => {
            let ran = Command::new(&cmd[0]).args(&cmd[1..]).arg(&module).arg("full").output().unwrap();
            assert_eq!((ran.status.code(), common::text(&ran.stderr)), (Some(0), String::new()));
            assert_asset(&common::text(&ran.stdout), true, "wasm");
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// The Python writer makes the container's bytes again (the six uncompressed forms of `expected_asset.txt`), and Python's own zlib,
/// SHA-256 and CRC-32 read a container the library wrote with compression, every filter decoded again in Python.
#[test]
fn the_container_is_written_and_read_by_the_python_mirror() {
    let python = ["python", "python3"].iter().find(|p| Command::new(p).arg("-c").arg("import zlib, hashlib").output().is_ok_and(|o| o.status.success()));
    let Some(python) = python else {
        eprintln!("skipped: no Python");
        return;
    };
    let tools = common::root().join("compiler/tests/art/tools");
    let o = Command::new(python).arg("-I").arg(tools.join("golden_asset.py")).output().unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    assert_eq!(common::text(&o.stdout).lines().map(String::from).collect::<Vec<_>>(), lines_of("expected_asset.txt"));
    let dir = package("art-asset-python");
    let file = dir.join("small.sqa");
    let w = common::siq_in(&dir, &["run", "src/asset_write.sq", "--", &file.to_string_lossy()]);
    assert_eq!((w.status, w.stderr.as_str()), (0, ""), "{}", w.stdout);
    let c = Command::new(python).arg("-I").arg(tools.join("golden_asset.py")).arg("check").arg(&file).output().unwrap();
    assert!(c.status.success(), "{}{}", String::from_utf8_lossy(&c.stdout), String::from_utf8_lossy(&c.stderr));
    assert!(common::text(&c.stdout).contains("check ok: 4 planes, 3 zlib"), "{}", common::text(&c.stdout));
    let _ = std::fs::remove_dir_all(&dir);
}

/// The demo `examples/art/bake_sheet` writes the planes and the frame table of the forge scene and the reference character, both looks,
/// into one container (`asset-small FILE`): its length and SHA-256 are the "asset sheets" line of `expected_asset_full.txt`, whatever the
/// number of threads; `unpack FILE DIR` reads it back and writes the four contact sheets from its planes, which are the golden PNGs
/// of the baker, byte for byte (so every plane came back as it went in).
#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn the_container_of_the_sheets_is_golden_and_reads_back_as_the_golden_pngs() {
    let dir = common::scratch("art-asset-sheets");
    copy(&common::root().join("examples/art/bake_sheet"), &dir);
    let exe = dir.join(if cfg!(windows) { "bake.exe" } else { "bake" });
    let o = common::siq_in(&dir, &["build", "src/bake_sheet.sq", "-o", &exe.to_string_lossy(), "--check-leaks"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    let line = lines_of("expected_asset_full.txt").into_iter().find(|l| l.starts_with("asset sheets ") && l.split(' ').count() == 4).unwrap();
    let f: Vec<&str> = line.split(' ').collect();
    for threads in ["1", "8"] {
        let file = dir.join(format!("sheets-{threads}.sqa"));
        let ran = common::output_within(Command::new(&exe).args(["asset-small", &file.to_string_lossy()]).env("SIQ_THREADS", threads)).unwrap();
        assert_eq!((ran.status.code(), String::from_utf8_lossy(&ran.stderr).into_owned()), (Some(0), String::new()), "{threads} threads");
        let bytes = std::fs::read(&file).unwrap();
        assert_eq!((bytes.len().to_string(), common::sha256::hex(&common::sha256::sha256(&bytes))), (f[2].to_string(), f[3].to_string()), "the container of {threads} threads");
        let out = dir.join(format!("out-{threads}"));
        std::fs::create_dir_all(&out).unwrap();
        let un = common::output_within(Command::new(&exe).args(["unpack", &file.to_string_lossy(), &out.to_string_lossy()]).env("SIQ_THREADS", threads)).unwrap();
        assert_eq!((un.status.code(), String::from_utf8_lossy(&un.stderr).into_owned()), (Some(0), String::new()), "{threads} threads");
        for name in ["forge_pixel", "forge_gouache", "figure_pixel", "figure_gouache"] {
            let want = std::fs::read(common::root().join(format!("compiler/tests/art/golden/bake_{name}.png"))).unwrap();
            assert!(std::fs::read(out.join(format!("{name}.png"))).unwrap() == want, "{name}.png from the container of {threads} threads is not the golden PNG");
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

// ---- `std.sprite` (5.11g): the runtime compositor. `src/sprite_main.sq` prints the lines of `src/sprite_lines.sq`: frames composed from hand-made
// cels through every way of drawing (`expected_sprite.txt`), the coarse village (`tiny`: `expected_sprite_tiny.txt`) and with `full` the village at
// 320 by 180 (`expected_sprite_full.txt`); recorded from the native run and held equal on the interpreter (the hand-made cels and the coarse village),
// on `wasm` and for every number of threads. The compositor is checked against a per-pixel reference in `src/sprite_props.sq`.

fn assert_sprite(out: &str, level: u8, what: &str) {
    let mut want = lines_of("expected_sprite.txt");
    if level >= 1 {
        want.extend(lines_of("expected_sprite_tiny.txt"));
    }
    if level >= 2 {
        want.extend(lines_of("expected_sprite_full.txt"));
    }
    assert_eq!(out.lines().collect::<Vec<_>>(), want.iter().map(String::as_str).collect::<Vec<_>>(), "{what}: the frames differ from the reference");
}

#[test]
fn the_sprite_properties_hold() {
    let dir = package("art-sprite-props");
    let o = common::siq_in(&dir, &["test", "src/sprite_props.sq", "--jobs", "4"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""), "{}", o.stdout);
    assert!(o.stdout.contains(" passed, 0 failed"), "{}", o.stdout);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_sprite_frames_are_the_same_on_the_interpreter() {
    let dir = package("art-sprite-interp");
    let o = common::siq_in(&dir, &["run", "src/sprite_main.sq", "--", "tiny"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""));
    assert_sprite(&o.stdout, 1, "interpreter");
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn the_sprite_frames_are_the_same_natively_for_every_number_of_threads() {
    let dir = package("art-sprite-native");
    let exe = dir.join(if cfg!(windows) { "sprm.exe" } else { "sprm" });
    let o = common::siq_in(&dir, &["build", "src/sprite_main.sq", "-o", &exe.to_string_lossy(), "--check-leaks"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    for threads in ["1", "2", "8"] {
        let ran = common::output_within(Command::new(&exe).arg("full").env("SIQ_THREADS", threads)).unwrap();
        assert_eq!((ran.status.code(), String::from_utf8_lossy(&ran.stderr).into_owned()), (Some(0), String::new()), "{threads} threads");
        assert_sprite(&common::text(&ran.stdout), 2, &format!("native, {threads} threads"));
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_sprite_frames_are_the_same_on_wasm() {
    let dir = package("art-sprite-wasm");
    let module = dir.join("sprm.wasm");
    let o = common::siq_in(&dir, &["build", "src/sprite_main.sq", "--target", "wasm", "-o", &module.to_string_lossy(), "--check-leaks"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    match runtime() {
        None => eprintln!("skipped: no WASI runtime (wasmtime or node)"),
        Some(cmd) => {
            let ran = Command::new(&cmd[0]).args(&cmd[1..]).arg(&module).arg("full").output().unwrap();
            assert_eq!((ran.status.code(), common::text(&ran.stderr)), (Some(0), String::new()));
            assert_sprite(&common::text(&ran.stdout), 2, "wasm");
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// The scenes of the demos `examples/art/village_frame` and `examples/art/village_win` are the ones of the tests, file for file.
#[test]
fn the_village_demos_have_the_scenes_of_the_tests() {
    let root = common::root();
    for demo in ["village_frame", "village_win"] {
        for f in ["village.sq", "walker.sq"] {
            let a = std::fs::read(root.join("compiler/tests/art/src").join(f)).unwrap();
            let b = std::fs::read(root.join("examples/art").join(demo).join("src").join(f)).unwrap();
            assert!(a == b, "examples/art/{demo}/src/{f} is not compiler/tests/art/src/{f}: copy it");
        }
    }
}

/// The demo `examples/art/village_frame` composes the village (baked yurt, anvil and hearth, a walker of two layers behind and in front of them) and
/// writes its frames as contact sheets: the pixel look at 320 by 180 and the gouache look at 640 by 360 are the golden PNGs
/// `tests/art/golden/village_*.png`, byte for byte, whatever the number of threads. `siq run src/village_frame.sq DIR` in the demo's directory
/// writes `village_pixel.png` and `village_gouache.png`; an update is a decision, reviewed as an image. The `asset FILE` command bakes the walker,
/// writes it to a container, reads the sets back lazily and composes the same frame from them: it must say so.
#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn the_village_frames_are_the_golden_pngs() {
    let dir = common::scratch("art-village");
    copy(&common::root().join("examples/art/village_frame"), &dir);
    let exe = dir.join(if cfg!(windows) { "village.exe" } else { "village" });
    let o = common::siq_in(&dir, &["build", "src/village_frame.sq", "-o", &exe.to_string_lossy(), "--check-leaks"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    for threads in ["1", "8"] {
        let out = dir.join(format!("out-{threads}"));
        std::fs::create_dir_all(&out).unwrap();
        let ran = common::output_within(Command::new(&exe).arg(format!("{}/", out.to_string_lossy())).env("SIQ_THREADS", threads)).unwrap();
        assert_eq!((ran.status.code(), String::from_utf8_lossy(&ran.stderr).into_owned()), (Some(0), String::new()), "{threads} threads");
        for name in ["pixel", "gouache"] {
            let want = std::fs::read(common::root().join(format!("compiler/tests/art/golden/village_{name}.png"))).unwrap();
            assert!(std::fs::read(out.join(format!("village_{name}.png"))).unwrap() == want, "village_{name}.png of {threads} threads is not the golden PNG");
        }
    }
    let file = dir.join("village.sqa");
    let ran = common::output_within(Command::new(&exe).args(["asset", &file.to_string_lossy()]).env("SIQ_THREADS", "8")).unwrap();
    assert_eq!((ran.status.code(), String::from_utf8_lossy(&ran.stderr).into_owned()), (Some(0), String::new()));
    let text = common::text(&ran.stdout);
    assert!(text.contains("the frame from the container is the same as the frame from the bake"), "{text}");
    let _ = std::fs::remove_dir_all(&dir);
}

// ---- `std.light` (5.11h): deferred lighting and the look pass. `src/light_main.sq` prints the lines of `src/light_lines.sq`: hashes of the pixels lit
// from hand-made frames (`expected_light.txt`), from the coarse flat village in six variants and both looks (`tiny`: `expected_light_tiny.txt`) and with
// `full` from the flat village of 320 by 180 (`expected_light_full.txt`); recorded from the native run and held equal on the interpreter (the hand-made
// frames and the coarse village), on `wasm` and for every number of threads (the lighting is cut in bands on all cores). The properties are in
// `src/light_props.sq`.

fn assert_light(out: &str, level: u8, what: &str) {
    let mut want = lines_of("expected_light.txt");
    if level >= 1 {
        want.extend(lines_of("expected_light_tiny.txt"));
    }
    if level >= 2 {
        want.extend(lines_of("expected_light_full.txt"));
    }
    assert_eq!(out.lines().collect::<Vec<_>>(), want.iter().map(String::as_str).collect::<Vec<_>>(), "{what}: the lit frames differ from the reference");
}

#[test]
fn the_light_properties_hold() {
    let dir = package("art-light-props");
    let o = common::siq_in(&dir, &["test", "src/light_props.sq", "--jobs", "4"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""), "{}", o.stdout);
    assert!(o.stdout.contains(" passed, 0 failed"), "{}", o.stdout);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_lit_frames_are_the_same_on_the_interpreter() {
    let dir = package("art-light-interp");
    let o = common::siq_in(&dir, &["run", "src/light_main.sq", "--", "tiny"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""));
    assert_light(&o.stdout, 1, "interpreter");
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn the_lit_frames_are_the_same_natively_for_every_number_of_threads() {
    let dir = package("art-light-native");
    let exe = dir.join(if cfg!(windows) { "lightm.exe" } else { "lightm" });
    let o = common::siq_in(&dir, &["build", "src/light_main.sq", "-o", &exe.to_string_lossy(), "--check-leaks"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    for threads in ["1", "2", "8"] {
        let ran = common::output_within(Command::new(&exe).arg("full").env("SIQ_THREADS", threads)).unwrap();
        assert_eq!((ran.status.code(), String::from_utf8_lossy(&ran.stderr).into_owned()), (Some(0), String::new()), "{threads} threads");
        assert_light(&common::text(&ran.stdout), 2, &format!("native, {threads} threads"));
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_lit_frames_are_the_same_on_wasm() {
    let dir = package("art-light-wasm");
    let module = dir.join("lightm.wasm");
    let o = common::siq_in(&dir, &["build", "src/light_main.sq", "--target", "wasm", "-o", &module.to_string_lossy(), "--check-leaks"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    match runtime() {
        None => eprintln!("skipped: no WASI runtime (wasmtime or node)"),
        Some(cmd) => {
            let ran = Command::new(&cmd[0]).args(&cmd[1..]).arg(&module).arg("full").output().unwrap();
            assert_eq!((ran.status.code(), common::text(&ran.stderr)), (Some(0), String::new()));
            assert_light(&common::text(&ran.stdout), 2, "wasm");
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// The demo `examples/art/village_frame` lights the flat village (`light`): the six variants, noon, dusk and night with the forge, rain, snow and a snowy
/// night, as contact sheets in the pixel look and in gouache, which are the golden PNGs `tests/art/golden/light_*.png`, byte for byte, whatever the number
/// of threads. `siq run src/village_frame.sq light DIR` in the demo's directory writes `village_light_pixel.png` and `village_light_gouache.png`; an
/// update is a decision, reviewed as an image.
#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn the_lit_village_sheets_are_the_golden_pngs() {
    let dir = common::scratch("art-village-light");
    copy(&common::root().join("examples/art/village_frame"), &dir);
    let exe = dir.join(if cfg!(windows) { "villagel.exe" } else { "villagel" });
    let o = common::siq_in(&dir, &["build", "src/village_frame.sq", "-o", &exe.to_string_lossy(), "--check-leaks"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    for threads in ["1", "8"] {
        let out = dir.join(format!("out-{threads}"));
        std::fs::create_dir_all(&out).unwrap();
        let ran = common::output_within(Command::new(&exe).arg("light").arg(format!("{}/", out.to_string_lossy())).env("SIQ_THREADS", threads)).unwrap();
        assert_eq!((ran.status.code(), String::from_utf8_lossy(&ran.stderr).into_owned()), (Some(0), String::new()), "{threads} threads");
        for name in ["pixel", "gouache"] {
            let want = std::fs::read(common::root().join(format!("compiler/tests/art/golden/light_{name}.png"))).unwrap();
            assert!(std::fs::read(out.join(format!("village_light_{name}.png"))).unwrap() == want, "village_light_{name}.png of {threads} threads is not the golden PNG");
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// `light.render_cached` (the state kept between frames, 5.11h) lights the village in seven set-ups, still and with the villager walking and the time going
/// on, from one cache each, and every frame is the pixels of `light.render`: `village_frame cachecheck` prints `0 pixels differ` for all 14 cells, on one
/// thread and on eight, and the build leaks nothing. (The properties of `src/light_props.sq` run random edits on the interpreter.)
#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn the_cached_light_is_the_light_of_render() {
    let dir = common::scratch("art-village-cache");
    copy(&common::root().join("examples/art/village_frame"), &dir);
    let exe = dir.join(if cfg!(windows) { "villagec.exe" } else { "villagec" });
    let o = common::siq_in(&dir, &["build", "src/village_frame.sq", "-o", &exe.to_string_lossy(), "--check-leaks"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    for threads in ["1", "8"] {
        let ran = common::output_within(Command::new(&exe).arg("cachecheck").arg("0").env("SIQ_THREADS", threads)).unwrap();
        assert_eq!((ran.status.code(), String::from_utf8_lossy(&ran.stderr).into_owned()), (Some(0), String::new()), "{threads} threads");
        let text = common::text(&ran.stdout);
        assert_eq!(text.lines().count(), 14, "{threads} threads: {text}");
        for line in text.lines() {
            assert!(line.contains(": 0 pixels differ"), "{threads} threads: {line}");
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// The window demo `examples/art/village_win` checks everywhere and, on Windows, builds and runs in a hidden window for 40 frames on a scripted walk:
/// it prints the frame times, or says that no desktop is there.
#[test]
fn the_village_window_demo_checks_and_runs_hidden() {
    let dir = common::scratch("art-village-win");
    copy(&common::root().join("examples/art/village_win"), &dir);
    for file in ["src/village.sq", "src/win_app.sq", "src/win_main.sq"] {
        let o = common::siq_in(&dir, &["check", file]);
        assert_eq!(o.status, 0, "{file}: {}{}", o.stdout, o.stderr);
    }
    if cfg!(windows) {
        let exe = dir.join("village.exe");
        let o = common::siq_in(&dir, &["build", "src/win_main.sq", "-o", &exe.to_string_lossy()]);
        assert_eq!(o.status, 0, "{}", o.stderr);
        let run = |extra: &[&str]| {
            let ran = common::output_within(Command::new(&exe).args(["--hidden", "--auto", "--frames", "40", "--palette", "none"]).args(extra)).unwrap();
            let text = common::text(&ran.stdout);
            assert_eq!(ran.status.code(), Some(0), "{text}{}", String::from_utf8_lossy(&ran.stderr));
            text
        };
        let text = run(&[]);
        assert!(text.starts_with("40 frames, ") || text.starts_with("no window"), "{text}");
        if text.starts_with("40 frames, ") {
            // 5.11i: the frame time the window measured is read by the program, and a script (steps of 1/60 s) ends in the same state every time
            let state = |t: &str| t.lines().find(|l| l.starts_with("state: ")).unwrap_or("").to_string();
            let times = text.lines().find(|l| l.starts_with("frame time (")).unwrap_or("");
            assert!(state(&text).starts_with("state: 40 frames, 960 x 540, villager ") && state(&text).contains(", crc "), "{text}");
            assert!(times.starts_with("frame time (39 frames): cpu ") && times.contains(" ms (p95 ") && times.contains(" fps"), "{text}");
            let again = run(&["--hud", "--zoom", "2"]);
            assert!(state(&again).starts_with("state: 40 frames, 640 x 360, "), "{again}");
            // the same script at the same size (with the readout on, which is drawn after the CRC is taken) ends in the same state
            let third = run(&["--hud"]);
            assert_eq!(state(&text), state(&third), "{text}\n{third}");
        }
    }
    // On Linux the window is on a private X server, shown (the server holds a window's picture only while it is mapped), and the picture the
    // server keeps is read back and compared with the one put on it.
    if cfg!(target_os = "linux") {
        if let Some(server) = common::x_server() {
            let exe = dir.join("village");
            let o = common::siq_in(&dir, &["build", "src/win_main.sq", "-o", &exe.to_string_lossy()]);
            assert_eq!(o.status, 0, "{}", o.stderr);
            let mut cmd = Command::new(&exe);
            cmd.args(["--auto", "--frames", "40", "--verify"]).env("DISPLAY", &server.display);
            if server.child.is_some() {
                cmd.env_remove("XAUTHORITY");
            }
            let ran = common::output_within(&mut cmd).unwrap();
            let text = common::text(&ran.stdout);
            assert_eq!(ran.status.code(), Some(0), "{text}{}", String::from_utf8_lossy(&ran.stderr));
            assert!(text.starts_with("40 frames, ") && text.contains("; the system's picture matches the surface"), "{text}");
        } else {
            eprintln!("skipped: no X server here (install Xvfb, or name a display in SIQ_WINDOW_DISPLAY)");
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

// ---- `std.anim` (5.11j): the animation runtime. `src/anim_main.sq` prints the lines of `src/anim_lines.sq`: the arithmetic of skeletons, clips, blends,
// root motion, the two solvers, the search and the state machine (`expected_anim.txt`, computed by the Python transcription `tools/golden_anim.py`, not by
// the library), with `tiny` the coarse skinned character baked into planes (`expected_anim_tiny.txt`) and with `full` the sheet of the golden PNGs
// (`expected_anim_full.txt`); the baked lines are recorded from the native run and held equal on the interpreter (`tiny`), on `wasm` and for every number
// of threads. The properties are in `src/anim_props.sq`.

fn assert_anim(out: &str, level: u8, what: &str) {
    let mut want = lines_of("expected_anim.txt");
    if level >= 1 {
        want.extend(lines_of("expected_anim_tiny.txt"));
    }
    if level >= 2 {
        want.extend(lines_of("expected_anim_full.txt"));
    }
    assert_eq!(out.lines().collect::<Vec<_>>(), want.iter().map(String::as_str).collect::<Vec<_>>(), "{what}: the animation lines differ from the reference");
}

#[test]
fn the_anim_properties_hold() {
    let dir = package("art-anim-props");
    let o = common::siq_in(&dir, &["test", "src/anim_props.sq", "--jobs", "4"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""), "{}", o.stdout);
    assert!(o.stdout.contains(" passed, 0 failed"), "{}", o.stdout);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_anim_lines_are_the_same_on_the_interpreter() {
    let dir = package("art-anim-interp");
    let o = common::siq_in(&dir, &["run", "src/anim_main.sq", "--", "tiny"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""));
    assert_anim(&o.stdout, 1, "interpreter");
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn the_anim_lines_are_the_same_natively_for_every_number_of_threads() {
    let dir = package("art-anim-native");
    let exe = dir.join(if cfg!(windows) { "animm.exe" } else { "animm" });
    let o = common::siq_in(&dir, &["build", "src/anim_main.sq", "-o", &exe.to_string_lossy(), "--check-leaks"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    for threads in ["1", "2", "8"] {
        let ran = common::output_within(Command::new(&exe).arg("full").env("SIQ_THREADS", threads)).unwrap();
        assert_eq!((ran.status.code(), String::from_utf8_lossy(&ran.stderr).into_owned()), (Some(0), String::new()), "{threads} threads");
        assert_anim(&common::text(&ran.stdout), 2, &format!("native, {threads} threads"));
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_anim_lines_are_the_same_on_wasm() {
    let dir = package("art-anim-wasm");
    let module = dir.join("animm.wasm");
    let o = common::siq_in(&dir, &["build", "src/anim_main.sq", "--target", "wasm", "-o", &module.to_string_lossy(), "--check-leaks"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    match runtime() {
        None => eprintln!("skipped: no WASI runtime (wasmtime or node)"),
        Some(cmd) => {
            let ran = Command::new(&cmd[0]).args(&cmd[1..]).arg(&module).arg("tiny").output().unwrap();
            assert_eq!((ran.status.code(), common::text(&ran.stderr)), (Some(0), String::new()));
            assert_anim(&common::text(&ran.stdout), 1, "wasm");
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// The rigged character of the demo `examples/art/walk_sheet` is the one of the tests, file for file.
#[test]
fn the_walk_demo_has_the_rig_of_the_tests() {
    let root = common::root();
    let a = std::fs::read(root.join("compiler/tests/art/src/rig.sq")).unwrap();
    let b = std::fs::read(root.join("examples/art/walk_sheet/src/rig.sq")).unwrap();
    assert!(a == b, "examples/art/walk_sheet/src/rig.sq is not compiler/tests/art/src/rig.sq: copy it");
}

/// The demo `examples/art/walk_sheet` bakes the skinned walk of the rigged character (8 poses by 8 directions) and writes it as contact sheets: the pixel
/// look and the gouache look are the golden PNGs `tests/art/golden/walk_*.png`, byte for byte, whatever the number of threads. An update is a decision,
/// reviewed as an image (`siq run src/walk_sheet.sq DIR` in the demo's directory writes `walk_pixel.png` and `walk_gouache.png`).
#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn the_walk_sheets_are_the_golden_pngs() {
    let dir = common::scratch("art-walk");
    copy(&common::root().join("examples/art/walk_sheet"), &dir);
    let exe = dir.join(if cfg!(windows) { "walk.exe" } else { "walk" });
    let o = common::siq_in(&dir, &["build", "src/walk_sheet.sq", "-o", &exe.to_string_lossy(), "--check-leaks"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    for threads in ["1", "8"] {
        let out = dir.join(format!("out-{threads}"));
        std::fs::create_dir_all(&out).unwrap();
        let ran = common::output_within(Command::new(&exe).arg(format!("{}/", out.to_string_lossy())).env("SIQ_THREADS", threads)).unwrap();
        assert_eq!((ran.status.code(), String::from_utf8_lossy(&ran.stderr).into_owned()), (Some(0), String::new()), "{threads} threads");
        for name in ["pixel", "gouache"] {
            let want = std::fs::read(common::root().join(format!("compiler/tests/art/golden/walk_{name}.png"))).unwrap();
            assert!(std::fs::read(out.join(format!("walk_{name}.png"))).unwrap() == want, "walk_{name}.png of {threads} threads is not the golden PNG");
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}
// ---- `std.glyph` (5.6e2): the text atlas. `src/glyph_main.sq` prints the lines of `src/glyph_lines.sq`: fingerprints of the atlas the rasterizer made (the first
// two lines, `expected_glyph_atlas.txt`, recorded from the native run) and the layout, wrapping, measures, quads and two pictures (`expected_glyph.txt`, which the Python
// mirror `tools/golden_glyph.py` writes from the atlas's planes); the same on the interpreter, natively for every number of threads and on `wasm`. The properties are in
// `src/glyph_props.sq`; `src/glyph_png.sq` writes the pictures (`golden/glyph_*`).

fn assert_glyph(out: &str, what: &str) {
    let mut want = lines_of("expected_glyph_atlas.txt");
    want.extend(lines_of("expected_glyph.txt"));
    assert_eq!(out.lines().collect::<Vec<_>>(), want.iter().map(String::as_str).collect::<Vec<_>>(), "{what}: the text differs from the reference");
}

#[test]
fn the_glyph_properties_hold() {
    let dir = package("art-glyph-props");
    let o = common::siq_in(&dir, &["test", "src/glyph_props.sq"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""), "{}", o.stdout);
    assert!(o.stdout.contains(" passed, 0 failed"), "{}", o.stdout);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_glyph_text_is_the_same_on_the_interpreter() {
    let dir = package("art-glyph-interp");
    let o = common::siq_in(&dir, &["run", "src/glyph_main.sq"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""));
    assert_glyph(&o.stdout, "interpreter");
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn the_glyph_text_is_the_same_natively_for_every_number_of_threads() {
    let dir = package("art-glyph-native");
    let exe = dir.join(if cfg!(windows) { "glyphm.exe" } else { "glyphm" });
    let o = common::siq_in(&dir, &["build", "src/glyph_main.sq", "-o", &exe.to_string_lossy(), "--check-leaks"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    for threads in ["1", "2", "8"] {
        let ran = common::output_within(Command::new(&exe).env("SIQ_THREADS", threads)).unwrap();
        assert_eq!((ran.status.code(), String::from_utf8_lossy(&ran.stderr).into_owned()), (Some(0), String::new()), "{threads} threads");
        assert_glyph(&common::text(&ran.stdout), &format!("native, {threads} threads"));
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_glyph_text_is_the_same_on_wasm() {
    let dir = package("art-glyph-wasm");
    let module = dir.join("glyphm.wasm");
    let o = common::siq_in(&dir, &["build", "src/glyph_main.sq", "--target", "wasm", "-o", &module.to_string_lossy(), "--check-leaks"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    match runtime() {
        None => eprintln!("skipped: no WASI runtime (wasmtime or node)"),
        Some(cmd) => {
            let ran = Command::new(&cmd[0]).args(&cmd[1..]).arg(&module).output().unwrap();
            assert_eq!((ran.status.code(), common::text(&ran.stderr)), (Some(0), String::new()));
            assert_glyph(&common::text(&ran.stdout), "wasm");
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// The atlas planes and table and the two scenes are the golden files `tests/art/golden/glyph_*` byte for byte, whatever the number of threads. `siq run
/// src/glyph_png.sq -- DIR/` in `tests/art` writes them; an update is a decision, reviewed as an image.
#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn the_glyph_pictures_are_the_golden_files() {
    let dir = package("art-glyph-png");
    let exe = dir.join(if cfg!(windows) { "glyphp.exe" } else { "glyphp" });
    let o = common::siq_in(&dir, &["build", "src/glyph_png.sq", "-o", &exe.to_string_lossy(), "--check-leaks"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    for threads in ["1", "8"] {
        let out = dir.join(format!("out-{threads}"));
        std::fs::create_dir_all(&out).unwrap();
        let ran = common::output_within(Command::new(&exe).arg(format!("{}/", out.to_string_lossy())).env("SIQ_THREADS", threads)).unwrap();
        assert_eq!((ran.status.code(), String::from_utf8_lossy(&ran.stderr).into_owned()), (Some(0), String::new()), "{threads} threads");
        for name in [
            "glyph_atlas.png",
            "glyph_edge.png",
            "glyph_canvas.png",
            "glyph_plane.png",
            "glyph_atlas.txt",
            "glyph_runs_canvas.png",
            "glyph_runs_plane.png",
            "glyph_kern_canvas.png",
            "glyph_dyn_atlas.png",
        ] {
            let want = std::fs::read(common::root().join("compiler/tests/art/golden").join(name)).unwrap();
            assert!(std::fs::read(out.join(name)).unwrap() == want, "{name} of {threads} threads is not the golden file");
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// The Python mirror of `std.glyph` writes `expected_glyph.txt` again from the atlas files, draws the two scenes and finds them equal to the golden PNGs, and (with
/// fontTools) finds the atlas equal to the font's tables: the advances, the vertical metrics, the ink of every glyph inside its outline's box, the packing and the outline.
#[test]
fn the_glyph_goldens_are_what_the_python_mirror_writes() {
    let tools = common::root().join("compiler/tests/art/tools");
    let python = ["python", "python3"].iter().find(|p| Command::new(p).arg("-c").arg("pass").output().is_ok_and(|o| o.status.success()));
    let Some(python) = python else {
        eprintln!("skipped: no Python");
        return;
    };
    let o = Command::new(python).arg("-I").arg(tools.join("golden_glyph.py")).output().unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    assert_eq!(common::text(&o.stdout).lines().map(String::from).collect::<Vec<_>>(), lines_of("expected_glyph.txt"));
    let o = Command::new(python).arg("-I").arg(tools.join("golden_glyph.py")).arg("check").output().unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    // the second half (styles, runs, kerning, the dynamic atlas) needs fontTools for the kerning
    if !Command::new(python).arg("-I").arg("-c").arg("import fontTools").output().is_ok_and(|o| o.status.success()) {
        eprintln!("skipped: fontTools is not installed (the second half of the mirror)");
        return;
    }
    let o = Command::new(python).arg("-I").arg(tools.join("golden_glyph.py")).arg("more").output().unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    assert_eq!(common::text(&o.stdout).lines().map(String::from).collect::<Vec<_>>(), lines_of("expected_glyph2.txt"));
}

// ---- `std.glyph`, second half (5.6e2): the dynamic atlas, bold and italic, runs, kerning, baked atlases. `src/glyph2_main.sq` prints the lines of `src/glyph2_lines.sq`: what
// only the library can say (the baked bytes: `expected_glyph2_atlas.txt`, recorded from the native run) and what the mirror writes (`expected_glyph2.txt`); the properties are in
// `src/glyph2_props.sq`.

fn assert_glyph2(out: &str, what: &str) {
    let mut want = lines_of("expected_glyph2_atlas.txt");
    want.extend(lines_of("expected_glyph2.txt"));
    assert_eq!(out.lines().collect::<Vec<_>>(), want.iter().map(String::as_str).collect::<Vec<_>>(), "{what}: the text differs from the reference");
}

#[test]
fn the_glyph_cache_style_kerning_and_bake_properties_hold() {
    let dir = package("art-glyph2-props");
    let o = common::siq_in(&dir, &["test", "src/glyph2_props.sq"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""), "{}", o.stdout);
    assert!(o.stdout.contains(" passed, 0 failed"), "{}", o.stdout);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_glyph_second_half_is_the_same_on_the_interpreter() {
    let dir = package("art-glyph2-interp");
    let o = common::siq_in(&dir, &["run", "src/glyph2_main.sq"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""));
    assert_glyph2(&o.stdout, "interpreter");
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn the_glyph_second_half_is_the_same_natively_for_every_number_of_threads() {
    let dir = package("art-glyph2-native");
    let exe = dir.join(if cfg!(windows) { "glyph2m.exe" } else { "glyph2m" });
    let o = common::siq_in(&dir, &["build", "src/glyph2_main.sq", "-o", &exe.to_string_lossy(), "--check-leaks"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    for threads in ["1", "2", "8"] {
        let ran = common::output_within(Command::new(&exe).env("SIQ_THREADS", threads)).unwrap();
        assert_eq!((ran.status.code(), String::from_utf8_lossy(&ran.stderr).into_owned()), (Some(0), String::new()), "{threads} threads");
        assert_glyph2(&common::text(&ran.stdout), &format!("native, {threads} threads"));
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_glyph_second_half_is_the_same_on_wasm() {
    let dir = package("art-glyph2-wasm");
    let module = dir.join("glyph2m.wasm");
    let o = common::siq_in(&dir, &["build", "src/glyph2_main.sq", "--target", "wasm", "-o", &module.to_string_lossy(), "--check-leaks"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    match runtime() {
        None => eprintln!("skipped: no WASI runtime (wasmtime or node)"),
        Some(cmd) => {
            let ran = Command::new(&cmd[0]).args(&cmd[1..]).arg(&module).output().unwrap();
            assert_eq!((ran.status.code(), common::text(&ran.stderr)), (Some(0), String::new()));
            assert_glyph2(&common::text(&ran.stdout), "wasm");
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// `siq font bake` writes a baked atlas that a program reads back (from a file, or embedded with `comptime embed`) equal to the atlas built from the same font, size,
/// characters and style; a bad command line is status 2 with a message.
#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn siq_font_bake_writes_the_atlas_a_program_loads() {
    let dir = common::scratch("art-glyph-bake-cli");
    std::fs::create_dir_all(dir.join("src")).unwrap();
    let o = common::siq_in(&dir, &["font", "bake", "default", "-o", "src/baked.sqa", "--size", "12", "--outline", "1", "--chars", "Hello AVATAR Güç", "--bold", "--kerning"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""), "{}", o.stdout);
    assert!(o.stdout.starts_with("baked 12 glyphs at 12 pixels") && o.stdout.contains("into src/baked.sqa"), "{}", o.stdout);
    let program = r#"use std.io
use std.env
use std.fs
use std.gfx
use std.glyph
use std.glyph_bake
use std.glyph_fs

pub fn main() !io !env !fs {
    let args = env.args()
    let a = if args.len() > 0 { glyph_fs.read(args[0]).unwrap() } else { glyph_bake.load(comptime embed("baked.sqa")).unwrap() }
    let o = glyph.Opts.new(12).with_outline(1).with_chars(glyph.chars_of("Hello AVATAR Güç")).with_style(true, false).with_kerning(true)
    let b = glyph.Atlas.build(gfx.Font.default(), o).unwrap()
    io.print("{a.to_text() == b.to_text()} {a.kern_text() == b.kern_text()} {a.fill.crc() == b.fill.crc()} {a.edge.crc() == b.edge.crc()} {a.len()} {a.kerned} {a.bold} {a.width("AVATAR") == b.width("AVATAR")}")
}
"#;
    std::fs::write(dir.join("src/bake_check.sq"), program).unwrap();
    let want = "true true true true 12 true true true
";
    let from_file = common::siq_in(&dir, &["run", "src/bake_check.sq", "--", "src/baked.sqa"]);
    assert_eq!((from_file.status, from_file.stderr.as_str(), from_file.stdout.as_str()), (0, "", want));
    let embedded = common::siq_in(&dir, &["run", "src/bake_check.sq"]);
    assert_eq!((embedded.status, embedded.stderr.as_str(), embedded.stdout.as_str()), (0, "", want));
    // the same command twice is the same file
    let first = std::fs::read(dir.join("src/baked.sqa")).unwrap();
    let again = common::siq_in(&dir, &["font", "bake", "default", "-o", "src/baked.sqa", "--size", "12", "--outline", "1", "--chars", "Hello AVATAR Güç", "--bold", "--kerning"]);
    assert_eq!(again.status, 0);
    assert!(std::fs::read(dir.join("src/baked.sqa")).unwrap() == first, "baking twice gave different bytes");
    // a font file, a range, a bad size and a missing font
    let font = common::root().join("compiler/fonts/NotoSans-Regular-subset.ttf");
    let b = common::siq_in(&dir, &["font", "bake", &font.to_string_lossy(), "-o", "src/other.sqa", "--size", "10", "--range", "0x41-0x5a"]);
    assert_eq!((b.status, b.stderr.as_str()), (0, ""), "{}", b.stdout);
    assert!(b.stdout.starts_with("baked 27 glyphs at 10 pixels"), "{}", b.stdout);
    let bad = common::siq_in(&dir, &["font", "bake", "default", "-o", "src/x.sqa", "--size", "0"]);
    assert_eq!(bad.status, 2, "{}{}", bad.stdout, bad.stderr);
    assert!(bad.stderr.contains("usage: siq font bake"), "{}", bad.stderr);
    let missing = common::siq_in(&dir, &["font", "bake", "no_such.ttf", "-o", "src/x.sqa", "--size", "12"]);
    assert_eq!(missing.status, 2, "{}{}", missing.stdout, missing.stderr);
    assert!(missing.stderr.contains("cannot read `no_such.ttf`"), "{}", missing.stderr);
    let _ = std::fs::remove_dir_all(&dir);
}

// ---- `glyph.Text` and the Turkish text (5.12v, game id C12). `src/text_main.sq` prints the lines of `src/text_lines.sq` (the Turkish letters in the atlas, the case rules of
// `std.i18n`, `glyph.compose`, a `glyph.Text` of runs in three boxes: sizes, lines, carets, selections, hit tests, and the fingerprints of two scenes), recorded from the native
// run in `expected_text.txt`; the same on the interpreter, natively for every number of threads and on `wasm`. The properties are in `src/text_props.sq`, the pictures
// (`src/text_png.sq`) are `golden/text_*`.

fn assert_text(out: &str, what: &str) {
    assert_eq!(out.lines().collect::<Vec<_>>(), lines_of("expected_text.txt").iter().map(String::as_str).collect::<Vec<_>>(), "{what}: the text differs from the reference");
}

#[test]
fn the_text_properties_hold() {
    let dir = package("art-text-props");
    let o = common::siq_in(&dir, &["test", "src/text_props.sq"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""), "{}", o.stdout);
    assert!(o.stdout.contains(" passed, 0 failed"), "{}", o.stdout);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_text_value_is_the_same_on_the_interpreter() {
    let dir = package("art-text-interp");
    let o = common::siq_in(&dir, &["run", "src/text_main.sq"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""));
    assert_text(&o.stdout, "interpreter");
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn the_text_value_is_the_same_natively_for_every_number_of_threads() {
    let dir = package("art-text-native");
    let exe = dir.join(if cfg!(windows) { "textm.exe" } else { "textm" });
    let o = common::siq_in(&dir, &["build", "src/text_main.sq", "-o", &exe.to_string_lossy(), "--check-leaks"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    for threads in ["1", "2", "8"] {
        let ran = common::output_within(Command::new(&exe).env("SIQ_THREADS", threads)).unwrap();
        assert_eq!((ran.status.code(), String::from_utf8_lossy(&ran.stderr).into_owned()), (Some(0), String::new()), "{threads} threads");
        assert_text(&common::text(&ran.stdout), &format!("native, {threads} threads"));
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_text_value_is_the_same_on_wasm() {
    let dir = package("art-text-wasm");
    let module = dir.join("textm.wasm");
    let o = common::siq_in(&dir, &["build", "src/text_main.sq", "--target", "wasm", "-o", &module.to_string_lossy(), "--check-leaks"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    match runtime() {
        None => eprintln!("skipped: no WASI runtime (wasmtime or node)"),
        Some(cmd) => {
            let ran = Command::new(&cmd[0]).args(&cmd[1..]).arg(&module).output().unwrap();
            assert_eq!((ran.status.code(), common::text(&ran.stderr)), (Some(0), String::new()));
            assert_text(&common::text(&ran.stdout), "wasm");
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// The two scenes (a Turkish menu on a canvas and a centred text on a plane) are the golden PNGs `tests/art/golden/text_*` byte for byte, whatever the number of threads.
/// `siq run src/text_png.sq -- DIR/` in `tests/art` writes them; an update is a decision, reviewed as an image.
#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn the_text_pictures_are_the_golden_files() {
    let dir = package("art-text-png");
    let exe = dir.join(if cfg!(windows) { "textp.exe" } else { "textp" });
    let o = common::siq_in(&dir, &["build", "src/text_png.sq", "-o", &exe.to_string_lossy(), "--check-leaks"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    for threads in ["1", "8"] {
        let out = dir.join(format!("out-{threads}"));
        std::fs::create_dir_all(&out).unwrap();
        let ran = common::output_within(Command::new(&exe).arg(format!("{}/", out.to_string_lossy())).env("SIQ_THREADS", threads)).unwrap();
        assert_eq!((ran.status.code(), String::from_utf8_lossy(&ran.stderr).into_owned()), (Some(0), String::new()), "{threads} threads");
        for name in ["text_canvas.png", "text_plane.png"] {
            let want = std::fs::read(common::root().join("compiler/tests/art/golden").join(name)).unwrap();
            assert!(std::fs::read(out.join(name)).unwrap() == want, "{name} of {threads} threads is not the golden file");
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

// ---- the art needs C30 to C33 (5.12o to 5.12r): free yaw, places between pixels, batches and the options of the gouache brush. `src/free_main.sq` prints the
// lines of `src/free_lines.sq` (`expected_free.txt`, recorded from the native run and held equal on the interpreter, on `wasm` and for every number of threads);
// `src/free_png.sq` writes the pictures `golden/free_*.png`; the properties are `src/free_props.sq` (and the brush options in the cache's random walk of
// `src/light_props.sq`).

fn assert_free(out: &str, what: &str) {
    let want = lines_of("expected_free.txt");
    assert_eq!(out.lines().collect::<Vec<_>>(), want.iter().map(String::as_str).collect::<Vec<_>>(), "{what}: the free-yaw, sub-pixel, batch and brush lines differ from the reference");
}

#[test]
fn the_free_properties_hold() {
    let dir = package("art-free-props");
    let o = common::siq_in(&dir, &["test", "src/free_props.sq", "--jobs", "4"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""), "{}", o.stdout);
    assert!(o.stdout.contains(" passed, 0 failed"), "{}", o.stdout);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_free_lines_are_the_same_on_the_interpreter() {
    let dir = package("art-free-interp");
    let o = common::siq_in(&dir, &["run", "src/free_main.sq"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""));
    assert_free(&o.stdout, "interpreter");
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn the_free_lines_are_the_same_natively_for_every_number_of_threads() {
    let dir = package("art-free-native");
    let exe = dir.join(if cfg!(windows) { "freem.exe" } else { "freem" });
    let o = common::siq_in(&dir, &["build", "src/free_main.sq", "-o", &exe.to_string_lossy(), "--check-leaks"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    for threads in ["1", "2", "8"] {
        let ran = common::output_within(Command::new(&exe).env("SIQ_THREADS", threads)).unwrap();
        assert_eq!((ran.status.code(), String::from_utf8_lossy(&ran.stderr).into_owned()), (Some(0), String::new()), "{threads} threads");
        assert_free(&common::text(&ran.stdout), &format!("native, {threads} threads"));
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_free_lines_are_the_same_on_wasm() {
    let dir = package("art-free-wasm");
    let module = dir.join("freem.wasm");
    let o = common::siq_in(&dir, &["build", "src/free_main.sq", "--target", "wasm", "-o", &module.to_string_lossy(), "--check-leaks"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    match runtime() {
        None => eprintln!("skipped: no WASI runtime (wasmtime or node)"),
        Some(cmd) => {
            let ran = Command::new(&cmd[0]).args(&cmd[1..]).arg(&module).output().unwrap();
            assert_eq!((ran.status.code(), common::text(&ran.stderr)), (Some(0), String::new()));
            assert_free(&common::text(&ran.stdout), "wasm");
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// The figure at twelve yaws in both looks, in gouache with ten brushes, and a cel drawn between pixels are the golden PNGs `tests/art/golden/free_*.png` byte for byte,
/// whatever the number of threads. `siq run src/free_png.sq -- DIR/` in `tests/art` writes them; an update is a decision, reviewed as an image.
#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn the_free_pictures_are_the_golden_files() {
    let dir = package("art-free-png");
    let exe = dir.join(if cfg!(windows) { "freep.exe" } else { "freep" });
    let o = common::siq_in(&dir, &["build", "src/free_png.sq", "-o", &exe.to_string_lossy(), "--check-leaks"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    for threads in ["1", "2", "8"] {
        let out = dir.join(format!("out-{threads}"));
        std::fs::create_dir_all(&out).unwrap();
        let ran = common::output_within(Command::new(&exe).arg(format!("{}/", out.to_string_lossy())).env("SIQ_THREADS", threads)).unwrap();
        assert_eq!((ran.status.code(), String::from_utf8_lossy(&ran.stderr).into_owned()), (Some(0), String::new()), "{threads} threads");
        for name in ["free_yaw_pixel.png", "free_yaw_gouache.png", "free_brush.png", "free_sub.png"] {
            let want = std::fs::read(common::root().join("compiler/tests/art/golden").join(name)).unwrap();
            assert!(std::fs::read(out.join(name)).unwrap() == want, "{name} of {threads} threads is not the golden file");
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}
