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

/// 5.9g2d2: the typed shaders (`@location` structs, `gpu.Uniform[T]`, `gpu.Storage[T]`) draw on `gpu.soft` the pixels worked out by hand.
#[test]
fn the_typed_shader_interface_draws_what_the_buffers_say_on_the_soft_device() {
    run_tests("src/typed_tests.sq", "gpu-typed");
}

/// 5.9g2d2: a typed compute stage that writes a storage block (`mut s: gpu.Storage[T]`) computes on `gpu.soft` the words worked out by hand.
#[test]
fn a_typed_compute_stage_writes_its_storage_block_on_the_soft_device() {
    run_tests("src/compute_tests.sq", "gpu-compute");
}

/// 5.9g2d2: `Bool`, arrays and nested structs in uniform and storage blocks, on `gpu.soft`, with the words of the output worked out by hand (`tests/gpu/src/blocks.sq`).
#[test]
fn blocks_hold_bools_arrays_and_nested_structs_on_the_soft_device() {
    run_tests("src/blocks_tests.sq", "gpu-blocks");
}

/// 5.9g2d2: workgroup memory and the barrier on `gpu.soft`: 16 workgroups of 64 invocations reduce 1000 integers to the sum the CPU gets, and cells of a struct are read after the barrier
/// (`tests/gpu/src/shared.sq`).
#[test]
fn workgroup_memory_and_the_barrier_run_in_lockstep_on_the_soft_device() {
    run_tests("src/shared_tests.sq", "gpu-shared");
}

/// 9.440: a typed stage without workgroup memory writes the same words in a typed pipeline and in a workgroup pipeline (a workgroup of 4 by 2 by 2, a dispatch of 2 by 2), the ones worked out by hand
/// (`src/wg2d.sq`); `gpusort_tests.sq` has the radix sort's `scan_add` in a workgroup pipeline, where it sorted wrongly from two tiles on.
#[test]
fn a_stage_without_workgroup_memory_runs_in_a_workgroup_pipeline_too() {
    run_tests("src/wg2d_tests.sq", "gpu-wg2d");
}

/// 9.441 (C47): `dispatch_indirect` on `gpu.soft`: the workgroup counts are the words of a buffer read when the dispatch runs (after the dispatch before it in the pass wrote them), clamped to the caps, and the
/// refusals (`src/dind.sq`; `tests/vulkan/src/dind.sq` runs the same on a card).
#[test]
fn an_indirect_dispatch_reads_its_counts_when_it_runs_and_clamps_them_on_the_soft_device() {
    run_tests("src/dind_tests.sq", "gpu-dind");
}

/// 9.442 (C49): anisotropic filtering on `gpu.soft` (`create_sampler_aniso`): the specification's rule worked out from `sample_level` lookups (the number of lookups, the level of detail, the positions, both axes), the
/// sampler's cap, round footprints and given levels unchanged, the refusals (`src/aniso_tests.sq`).
#[test]
fn an_anisotropic_sampler_averages_the_lookups_along_the_long_axis_on_the_soft_device() {
    run_tests("src/aniso_tests.sq", "gpu-aniso");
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

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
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

/// 5.9g2c: every golden scene drawn by the plain rasteriser (`gpu.soft_reference()`, the one `gpu.soft()` had before it was made fast) and by `gpu.soft()`: the
/// same bytes in every array the scenes read back, with one, two and eight threads.
#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn the_plain_rasteriser_and_the_fast_one_draw_the_same_bytes() {
    let dir = package("gpu-plain");
    let exe = dir.join(if cfg!(windows) { "plain.exe" } else { "plain" });
    let o = common::siq_in(&dir, &["build", "src/plain_main.sq", "-o", &exe.to_string_lossy(), "--check-leaks"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    let arrays = lines_of("expected_gpu.txt").len();
    for threads in ["1", "2", "8"] {
        let ran = common::output_within(Command::new(&exe).env("SIQ_THREADS", threads)).unwrap();
        assert_eq!((ran.status.code(), String::from_utf8_lossy(&ran.stderr).into_owned()), (Some(0), String::new()), "{threads} threads");
        let out = common::text(&ran.stdout);
        assert_eq!(out.trim_end(), format!("plain: {arrays} byte arrays of 39 scenes, 0 differ"), "{threads} threads");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// The program that times the forge-like scene (`docs/performance.md`) builds and runs (the milliseconds are not checked: a budget in a test would fail under load).
#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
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

// ---- the shader compiler (5.9g2b): SPIR-V 1.3 written by `siq shader` ----

fn words_of(b: &[u8]) -> Vec<u32> {
    b.chunks(4).map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect()
}

fn bytes_of(w: &[u32]) -> Vec<u8> {
    w.iter().flat_map(|x| x.to_le_bytes()).collect()
}

/// The start of every instruction of a module: (word index, opcode, word count).
fn instructions(w: &[u32]) -> Vec<(usize, u32, usize)> {
    let mut out = vec![];
    let mut at = 5;
    while at < w.len() {
        let n = (w[at] >> 16) as usize;
        out.push((at, w[at] & 0xffff, n));
        at += n.max(1);
    }
    out
}

/// `siq shader --validate` on a module: its status and its findings.
fn validate(dir: &Path, name: &str, bytes: &[u8]) -> (i32, String) {
    let file = dir.join(name);
    std::fs::write(&file, bytes).unwrap();
    let o = common::siq_in(dir, &["shader", "--validate", name]);
    (o.status, format!("{}{}", o.stdout, o.stderr))
}

/// Every `@shader(vertex)`, `@shader(fragment)` and `@shader(compute)` function of the corpus (all 39 golden scenes) is lowered to the shader IR and written
/// as a SPIR-V 1.3 module, byte for byte the golden under `tests/gpu/spirv` (`SIQ_BLESS=1` writes them); each is accepted by the structural validator of
/// `selfhost/src/spirvval.sq`, which stands for `spirv-val` where that is not installed (it was not on the development machines).
#[test]
fn the_corpus_shaders_are_spirv_modules_equal_to_their_goldens_and_valid() {
    let dir = package("gpu-spirv");
    let out = dir.join("spv");
    let o = common::siq_in(&dir, &["shader", "-o", out.to_str().unwrap()]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""), "{}", o.stdout);
    let gold = common::root().join("compiler/tests/gpu/spirv");
    let bless = std::env::var_os("SIQ_BLESS").is_some_and(|v| !v.is_empty());
    let mut made: Vec<String> = std::fs::read_dir(&out).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    made.sort();
    assert!(made.len() >= 33, "only {} shaders: {made:?}", made.len());
    // The lines the command prints name the same modules.
    assert_eq!(o.stdout.lines().count(), made.len(), "{}", o.stdout);
    if bless {
        let _ = std::fs::remove_dir_all(&gold);
        std::fs::create_dir_all(&gold).unwrap();
        for n in &made {
            std::fs::copy(out.join(n), gold.join(n)).unwrap();
        }
    }
    let mut have: Vec<String> = std::fs::read_dir(&gold).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    have.sort();
    assert_eq!(have, made, "the goldens of tests/gpu/spirv are not the corpus's shaders; run `SIQ_BLESS=1 cargo test --release --test gpu`");
    for n in &made {
        let got = std::fs::read(out.join(n)).unwrap();
        assert!(got == std::fs::read(gold.join(n)).unwrap(), "{n} is not its golden; run `SIQ_BLESS=1 cargo test --release --test gpu`");
        let w = words_of(&got);
        assert_eq!((w[0], w[1]), (0x0723_0203, 0x0001_0300), "{n}: magic and version 1.3");
        let (status, text) = validate(&dir, n, &got);
        assert_eq!(status, 0, "{n}: {text}");
    }
    common::spirv_val_dir(&out);
    let _ = std::fs::remove_dir_all(&dir);
}

/// The validator is no rubber stamp: damaged copies of valid modules are refused, each for its own reason.
#[test]
fn the_validator_refuses_damaged_modules() {
    let dir = common::scratch("gpu-spirv-mutants");
    std::fs::create_dir_all(&dir).unwrap();
    let gold = common::root().join("compiler/tests/gpu/spirv");
    let read = |n: &str| std::fs::read(gold.join(n)).unwrap();
    let frag = words_of(&read("gpu_tests.scenes3.samp_fs.spv"));
    let facing = words_of(&read("gpu_tests.scenes.facing_fs.spv"));
    let compute = words_of(&read("gpu_tests.scenes7.grid_cs.spv"));
    let (s, _) = validate(&dir, "ok.spv", &bytes_of(&frag));
    assert_eq!(s, 0);
    let refuse = |name: &str, w: &[u32], want: &str| {
        let (status, text) = validate(&dir, name, &bytes_of(w));
        assert!(status != 0 && text.contains(want), "{name}: expected `{want}`, got status {status}: {text}");
    };
    // The header.
    let mut m = frag.clone();
    m[0] = 0x0723_0204;
    refuse("magic.spv", &m, "magic number");
    let mut m = frag.clone();
    m[3] = 6;
    refuse("bound.spv", &m, "not below the bound");
    let mut m = frag.clone();
    m.truncate(m.len() - 3);
    refuse("cut.spv", &m, "cut");
    let (status, text) = validate(&dir, "odd.spv", &bytes_of(&frag)[..frag.len() * 4 - 1]);
    assert!(status != 0 && text.contains("multiple of 4"), "{text}");
    // Capabilities and entry points.
    let ins = instructions(&frag);
    let cap = ins.iter().find(|i| i.1 == 17).unwrap();
    let mut m = frag.clone();
    m.drain(cap.0..cap.0 + cap.2);
    refuse("nocap.spv", &m, "Shader capability");
    let ep = ins.iter().find(|i| i.1 == 15).unwrap();
    let mut m = frag.clone();
    m[ep.0 + 2] = 1;
    refuse("entry.spv", &m, "not a function");
    let em = ins.iter().find(|i| i.1 == 16).unwrap();
    let mut m = frag.clone();
    m.drain(em.0..em.0 + em.2);
    refuse("origin.spv", &m, "OriginUpperLeft");
    let cm = instructions(&compute);
    let em = cm.iter().find(|i| i.1 == 16).unwrap();
    let mut m = compute.clone();
    m.drain(em.0..em.0 + em.2);
    refuse("localsize.spv", &m, "LocalSize");
    // Decorations: an output that is neither at a location nor a built-in; a buffer with no binding.
    let dec = ins.iter().find(|i| i.1 == 71 && frag[i.0 + 2] == 30).unwrap();
    let mut m = frag.clone();
    m[dec.0 + 2] = 31;
    refuse("location.spv", &m, "neither Location nor BuiltIn");
    let dec = cm.iter().find(|i| i.1 == 71 && compute[i.0 + 2] == 33).unwrap();
    let mut m = compute.clone();
    m.drain(dec.0..dec.0 + dec.2);
    refuse("binding.spv", &m, "DescriptorSet or Binding");
    // The body: an id used before its definition (the first two instructions after the label swapped), a type that does not fit, a conditional branch
    // with no merge instruction, an unknown instruction.
    let f = instructions(&frag);
    let label = f.iter().position(|i| i.1 == 248).unwrap();
    let (a, b) = (f[label + 1], f[label + 2]);
    let mut m = frag[..a.0].to_vec();
    m.extend_from_slice(&frag[b.0..b.0 + b.2]);
    m.extend_from_slice(&frag[a.0..a.0 + a.2]);
    m.extend_from_slice(&frag[b.0 + b.2..]);
    refuse("order.spv", &m, "before it is defined");
    let fi = instructions(&facing);
    let mg = fi.iter().find(|i| i.1 == 247).unwrap();
    let mut m = facing.clone();
    m.drain(mg.0..mg.0 + mg.2);
    refuse("merge.spv", &m, "merge");
    let arith = words_of(&read("gpu_tests.scenes3.shadow_fs.spv"));
    let ai = instructions(&arith);
    let fmul = ai.iter().find(|i| i.1 == 133).unwrap();
    let mut m = arith.clone();
    m[fmul.0 + 1] = arith[ai.iter().find(|i| i.1 == 20).unwrap().0 + 1];
    refuse("type.spv", &m, "wrong kind");
    let mut m = frag.clone();
    let ret = ins.iter().find(|i| i.1 == 253).unwrap();
    m[ret.0] = (1 << 16) | 9999;
    refuse("unknown.spv", &m, "not one this validator knows");
    // 5.9g2d2, found by mutating the modules and asking `spirv-val` (it refuses all of these): literals that name something with a value the specification
    // does not give (widths, signedness, storage classes, decorations), a phi whose value is not of its type, a derivative of something that is not a float.
    let damage = |w: &[u32], op: u32, at: usize, to: u32| {
        let mut m = w.to_vec();
        let i = instructions(w).into_iter().find(|i| i.1 == op).unwrap();
        m[i.0 + at] = to;
        m
    };
    refuse("width.spv", &damage(&frag, 21, 2, 24), "invalid width");
    refuse("signed.spv", &damage(&frag, 21, 3, 2), "invalid signedness");
    refuse("fwidth.spv", &damage(&frag, 22, 2, 8), "invalid width");
    refuse("class.spv", &damage(&frag, 32, 2, 13), "not a storage class");
    let dec = ins.iter().find(|i| i.1 == 71 && frag[i.0 + 2] == 30).unwrap();
    let mut m = frag.clone();
    m[dec.0 + 2] = 12;
    refuse("decoration.spv", &m, "not a decoration");
    let mut m = frag.clone();
    m[dec.0 + 2] = 48;
    refuse("decoration2.spv", &m, "not a decoration");
    let forms = words_of(&read("gpu_tests.scenes8.forms_fs.spv"));
    let fi = instructions(&forms);
    let phi = fi.iter().find(|i| i.1 == 245).unwrap();
    let boolean = forms[fi.iter().find(|i| i.1 == 20).unwrap().0 + 1];
    let int = forms[fi.iter().find(|i| i.1 == 21).unwrap().0 + 1];
    let to = if forms[phi.0 + 1] == boolean { int } else { boolean };
    refuse("phi.spv", &damage(&forms, 245, 1, to), "not of the phi's result type");
    let deriv = words_of(&read("gpu_tests.scenes5.deriv_fs.spv"));
    let int = deriv[instructions(&deriv).iter().find(|i| i.1 == 21).unwrap().0 + 1];
    refuse("deriv.spv", &damage(&deriv, 207, 1, int), "is not on a float value");
    let _ = std::fs::remove_dir_all(&dir);
}

/// 5.9g2d2: what `gpu.soft` says of workgroup memory that is used wrongly: a barrier that only some invocations of a workgroup reach is `GPU100` (on a device it hangs or does what
/// the driver pleases: the soft device ends with the reason), and a read of a cell that nothing wrote is `GPU101` (device memory starts undefined). A stage that is right runs and ends with 0.
#[test]
fn a_barrier_that_not_every_invocation_reaches_and_a_read_of_unwritten_workgroup_memory_are_errors_on_the_soft_device() {
    let dir = package("gpu-barrier");
    let prog = r#"use std.io
struct CIn {
    @builtin(local_invocation_id) lid: (Int, Int, Int)
}
@shader(compute, 4, 1, 1)
fn uneven(i: CIn, @group(0) @binding(0) mut out: gpu.Storage[Int], @workgroup(4) t: gpu.Workgroup[Int]) !gpu {
    let l = i.lid.0
    t.set(l, l)
    if l < 2 {
        t.barrier()
    }
    out.items[l] = t.get(l)
}
@shader(compute, 4, 1, 1)
fn unwritten(i: CIn, @group(0) @binding(0) mut out: gpu.Storage[Int], @workgroup(4) t: gpu.Workgroup[Int]) !gpu {
    let l = i.lid.0
    if l != 3 {
        t.set(l, l)
    }
    t.barrier()
    out.items[l] = t.get((l + 1) % 4)
}
@shader(compute, 4, 1, 1)
fn fine(i: CIn, @group(0) @binding(0) mut out: gpu.Storage[Int], @workgroup(4) t: gpu.Workgroup[Int]) !gpu {
    let l = i.lid.0
    t.set(l, l * 10)
    t.barrier()
    out.items[l] = t.get((l + 1) % 4)
}
fn run(which: Str) -> Bytes !gpu {
    let dev = gpu.soft().unwrap()
    let q = dev.queue()
    let ob = dev.create_buffer_with(gpu.STORAGE | gpu.COPY_SRC | gpu.COPY_DST, gpu.u32s([7, 7, 7, 7]), "out").unwrap()
    let lay = [gpu.LayoutEntry { binding: 0, kind: gpu.BindKind.Storage }]
    let bg = dev.create_bind_group(lay, [gpu.BindEntry { binding: 0, res: gpu.Resource.Storage(ob) }]).unwrap()
    let stage = if which == "uneven" { uneven_soft } else if which == "unwritten" { unwritten_soft } else { fine_soft }
    let pl = dev.create_workgroup_compute_pipeline(gpu.WorkgroupComputeDesc { label: which, shader: stage, workgroup: (4, 1, 1), layouts: [lay] }).unwrap()
    var e = dev.encoder()
    var c = e.begin_compute_pass()
    c.set_pipeline(pl)
    c.set_bind_group(0, bg)
    c.dispatch(1, 1, 1)
    e.end_compute_pass(own c)
    q.submit([e.finish().unwrap()]).unwrap()
    q.read_buffer(ob, 0, 16).unwrap()
}
pub fn main() !io !gpu {
    let b = run(arg(0))
    io.print("{b.byte_at(0)} {b.byte_at(4)} {b.byte_at(8)} {b.byte_at(12)}")
}
"#;
    std::fs::write(dir.join("src/barrier_errors.sq"), prog).unwrap();
    let run = |which: &str| common::siq_in(&dir, &["run", "src/barrier_errors.sq", "--", which]);
    let o = run("fine");
    assert_eq!((o.status, o.stdout.trim()), (0, "10 20 30 0"), "{}{}", o.stdout, o.stderr);
    // The same program built natively (the tasks are state machines there): the same bytes, and the same two errors.
    let exe = dir.join(if cfg!(windows) { "be.exe" } else { "be" });
    let o = common::siq_in(&dir, &["build", "src/barrier_errors.sq", "-o", &exe.to_string_lossy()]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    let native = |which: &str| common::run_exe_env(&exe, &[which], &[]);
    let ran = native("fine");
    assert_eq!((ran.status.code(), common::text(&ran.stdout).trim()), (Some(0), "10 20 30 0"));
    let ran = native("uneven");
    assert!(ran.status.code() != Some(0) && String::from_utf8_lossy(&ran.stderr).contains("GPU100"), "{}", String::from_utf8_lossy(&ran.stderr));
    let ran = native("unwritten");
    assert!(ran.status.code() != Some(0) && String::from_utf8_lossy(&ran.stderr).contains("GPU101"), "{}", String::from_utf8_lossy(&ran.stderr));
    let o = run("uneven");
    let text = format!("{}{}", o.stdout, o.stderr);
    assert!(o.status != 0 && text.contains("GPU100") && text.contains("barrier"), "{text}");
    let o = run("unwritten");
    let text = format!("{}{}", o.stdout, o.stderr);
    assert!(o.status != 0 && text.contains("GPU101") && text.contains("before any invocation wrote it"), "{text}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// 5.9g2d2j: atomics on `gpu.soft`: 1000 invocations that add to the same words (bins, the least, the greatest, a sum, a compare-exchange count) and atomics on workgroup memory end with
/// the words the CPU computes (`tests/gpu/src/atomics.sq`).
#[test]
fn atomics_count_in_the_same_words_as_the_cpu_on_the_soft_device() {
    run_tests("src/atomics_tests.sq", "gpu-atomics");
}

/// 5.9g2d2j: the atomics of `gpu.Storage[Int]` and `gpu.Workgroup[Int]` are checked: an atomic on a buffer the stage does not declare `mut`, in a helper or a vertex stage, or on something that is not
/// a parameter named directly is `E0516`, and an element that is no `Int` has no atomic at all; a right stage checks.
#[test]
fn a_misused_atomic_is_refused_by_the_checker() {
    let dir = package("gpu-atomic-check");
    let head = "struct CIn {
    @builtin(global_invocation_id) gid: (Int, Int, Int)
}
";
    let check = |tag: &str, body: &str| -> (i32, String) {
        let file = format!("src/{tag}.sq");
        std::fs::write(dir.join(&file), format!("{head}{body}")).unwrap();
        let o = common::siq_in(&dir, &["check", &file]);
        (o.status, format!("{}{}", o.stdout, o.stderr))
    };
    let (s, t) = check(
        "at_ok",
        "@shader(compute, 8, 1, 1)
fn k(i: CIn, @group(0) @binding(0) mut c: gpu.Storage[Int], @workgroup(8) w: gpu.Workgroup[Int]) !gpu {
    let a = c.atomic_add(i.gid.0, 1) + c.atomic_min(0, 1) + c.atomic_max(0, 2) + c.atomic_exchange(1, 3) + c.atomic_cmpxchg(2, 0, 4)
    w.set(0, a)
    w.barrier()
    let b = w.atomic_add(0, 1) + w.atomic_min(0, 1) + w.atomic_max(0, 2) + w.atomic_exchange(0, 3) + w.atomic_cmpxchg(0, 0, 4)
    c.items[0] = b
}
",
    );
    assert_eq!((s, t.trim()), (0, "ok"), "{t}");
    for (tag, body, want) in [
        ("at_const", "@shader(compute, 8, 1, 1)\nfn k(i: CIn, @group(0) @binding(0) c: gpu.Storage[Int]) {\n    c.atomic_add(0, 1)\n}\n", "is not `mut`"),
        ("at_helper", "@shader\nfn h(c: gpu.Storage[Int]) -> Int {\n    c.atomic_add(0, 1)\n}\n", "only a compute stage writes"),
        ("at_copy", "@shader(compute, 8, 1, 1)\nfn k(i: CIn, @group(0) @binding(0) mut c: gpu.Storage[Int]) {\n    let d = c\n    d.atomic_add(0, 1)\n}\n", "named directly"),
        ("at_vertex", "@shader(vertex)\nfn k(v: gpu.VertexIn, @group(0) @binding(0) mut c: gpu.Storage[Int]) -> gpu.VertexOut {\n    c.atomic_add(0, 1)\n    gpu.VertexOut { pos: gpu.v4(0.0, 0.0, 0.0, 1.0), v: [] }\n}\n", "only a compute stage writes"),
    ] {
        let (s, t) = check(tag, body);
        assert!(s != 0 && t.contains("E0516") && t.contains(want), "{tag}: {t}");
    }
    // An element that is not an `Int` has no atomics: the checker says there is no such method.
    for (tag, body) in [
        ("at_float", "@shader(compute, 8, 1, 1)\nfn k(i: CIn, @group(0) @binding(0) mut c: gpu.Storage[F32]) {\n    c.atomic_add(0, 1)\n}\n"),
        ("at_wgfloat", "@shader(compute, 8, 1, 1)\nfn k(i: CIn, @group(0) @binding(0) mut c: gpu.Storage[Int], @workgroup(8) w: gpu.Workgroup[F32]) !gpu {\n    w.atomic_add(0, 1)\n}\n"),
    ] {
        let (s, t) = check(tag, body);
        assert!(s != 0 && t.contains("atomic_add"), "{tag}: {t}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// 5.9g2d2j: what `gpu.soft` says of an atomic on a word outside the buffer: `GPU102` (on a device the access is undefined); the same on the interpreter and in a native build. A stage that is right
/// runs and ends with 0, and the words it left are the atomics' (every invocation added 1 to its own word).
#[test]
fn an_atomic_outside_its_buffer_is_an_error_on_the_soft_device() {
    let dir = package("gpu-atomic-range");
    let prog = r#"use std.io
struct CIn {
    @builtin(global_invocation_id) gid: (Int, Int, Int)
}
@shader(compute, 4, 1, 1)
fn bump(i: CIn, @group(0) @binding(0) mut c: gpu.Storage[Int]) {
    c.atomic_add(i.gid.0, 1)
}
fn run(words: Int) -> Bytes !gpu {
    let dev = gpu.soft().unwrap()
    let q = dev.queue()
    var start: List[Int] = []
    for _ in 0..words {
        start.push(10)
    }
    let ob = dev.create_buffer_with(gpu.STORAGE | gpu.COPY_SRC | gpu.COPY_DST, gpu.u32s(start), "c").unwrap()
    let lay = [gpu.LayoutEntry { binding: 0, kind: gpu.BindKind.Storage }]
    let bg = dev.create_bind_group(lay, [gpu.BindEntry { binding: 0, res: gpu.Resource.Storage(ob) }]).unwrap()
    let pl = dev.create_typed_compute_pipeline(gpu.TypedComputeDesc { label: "bump", shader: bump_soft, workgroup: (4, 1, 1), layouts: [lay] }).unwrap()
    var e = dev.encoder()
    var c = e.begin_compute_pass()
    c.set_pipeline(pl)
    c.set_bind_group(0, bg)
    c.dispatch(1, 1, 1)
    e.end_compute_pass(own c)
    q.submit([e.finish().unwrap()]).unwrap()
    q.read_buffer(ob, 0, words * 4).unwrap()
}
pub fn main() !io !gpu {
    let words = arg(0).parse_int().unwrap()
    let b = run(words)
    io.print("{b.byte_at(0)} {b.byte_at(4)} {b.byte_at(8)} {b.byte_at(12)}")
}
"#;
    std::fs::write(dir.join("src/atomic_range.sq"), prog).unwrap();
    let run = |n: &str| common::siq_in(&dir, &["run", "src/atomic_range.sq", "--", n]);
    let o = run("4");
    assert_eq!((o.status, o.stdout.trim()), (0, "11 11 11 11"), "{}{}", o.stdout, o.stderr);
    let exe = dir.join(if cfg!(windows) { "ar.exe" } else { "ar" });
    let o = common::siq_in(&dir, &["build", "src/atomic_range.sq", "-o", &exe.to_string_lossy()]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    let ran = common::run_exe_env(&exe, &["4"], &[]);
    assert_eq!((ran.status.code(), common::text(&ran.stdout).trim()), (Some(0), "11 11 11 11"));
    let ran = common::run_exe_env(&exe, &["3"], &[]);
    assert!(ran.status.code() != Some(0) && String::from_utf8_lossy(&ran.stderr).contains("GPU102"), "{}", String::from_utf8_lossy(&ran.stderr));
    let o = run("3");
    let text = format!("{}{}", o.stdout, o.stderr);
    assert!(o.status != 0 && text.contains("GPU102") && text.contains("word 3"), "{text}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// 5.9g2d2j: the atomics of the modules `hist` (storage buffers: scope Device) and `wgat` (workgroup memory: scope Workgroup) are valid as written, and damaged copies are refused by the validator
/// and by Khronos' `spirv-val` where it is installed: a result that is no integer, a pointer that is not to the result's type or not in the Workgroup or StorageBuffer class, a scope or memory semantics that is no
/// constant, semantics with two ordering bits, an operand of another type than the result's, and an atomic on a block that is `NonWritable`.
#[test]
fn the_validator_knows_atomics() {
    let dir = common::scratch("gpu-spirv-atomics");
    std::fs::create_dir_all(&dir).unwrap();
    let gold = common::root().join("compiler/tests/gpu/spirv");
    let tool = std::env::var("SPIRV_VAL").unwrap_or_else(|_| "spirv-val".to_string());
    let have_tool = Command::new(&tool).arg("--version").output().is_ok_and(|o| o.status.success());
    let refuse = |name: &str, w: &[u32], want: &str| {
        let (status, text) = validate(&dir, name, &bytes_of(w));
        assert!(status != 0 && text.contains(want), "{name}: expected `{want}`, got status {status}: {text}");
        if have_tool {
            let o = Command::new(&tool).arg("--target-env").arg("vulkan1.1").arg(dir.join(name)).output().unwrap();
            assert!(!o.status.success(), "{name}: spirv-val accepts what the validator refuses");
        }
    };
    let h = words_of(&std::fs::read(gold.join("gpu_tests.atomics.hist.spv")).unwrap());
    let (s, text) = validate(&dir, "ok.spv", &bytes_of(&h));
    assert_eq!(s, 0, "{text}");
    let hi = instructions(&h);
    let adds: Vec<_> = hi.iter().filter(|i| i.1 == 234).collect();
    let cmpx: Vec<_> = hi.iter().filter(|i| i.1 == 230).collect();
    assert!(adds.len() >= 3 && !cmpx.is_empty() && hi.iter().any(|i| i.1 == 236) && hi.iter().any(|i| i.1 == 238), "the module has the five atomics");
    let float_t = hi.iter().find(|i| i.1 == 22).map(|i| h[i.0 + 1]).unwrap();
    let a = adds[0].0;
    // The result is a float.
    let mut m = h.clone();
    m[a + 1] = float_t;
    refuse("float_result.spv", &m, "does not give an integer");
    // The scope is the pointer's own id, not a constant; so is the memory semantics.
    let mut m = h.clone();
    m[a + 4] = h[a + 3];
    refuse("scope.spv", &m, "scope that is not a constant");
    let mut m = h.clone();
    m[a + 5] = h[a + 3];
    refuse("semantics.spv", &m, "semantics that are not a constant");
    // The pointer is the one of the first read: a block the stage does not write (`NonWritable`). Only our validator refuses this (`spirv-val` accepts an atomic on a `NonWritable` block, as
    // it accepts none of the other stores either: `the_validator_refuses_stores_through_read_only_blocks` has no cross-check for the same reason).
    let first_chain = hi.iter().find(|i| i.1 == 65).map(|i| h[i.0 + 2]).unwrap();
    let mut m = h.clone();
    m[a + 3] = first_chain;
    let (status, text) = validate(&dir, "nonwritable.spv", &bytes_of(&m));
    assert!(status != 0 && text.contains("NonWritable"), "nonwritable.spv: {text}");
    // The pointer is the Input variable of the invocation id (a pointer to a vector, in the Input class).
    let input = hi.iter().find(|i| i.1 == 59 && h[i.0 + 3] == 1).map(|i| h[i.0 + 2]).unwrap();
    let mut m = h.clone();
    m[a + 3] = input;
    refuse("input_pointer.spv", &m, "pointer to a type other than its result's");
    // The value, and the one a compare-exchange compares with, is the `Bool` of the comparison `g < 1000` (OpSLessThan, which comes before every atomic).
    let lt = hi.iter().find(|i| i.1 == 177).map(|i| h[i.0 + 2]).expect("the comparison of the guard");
    let mut m = h.clone();
    m[a + 6] = lt;
    refuse("value_type.spv", &m, "not of its result's type");
    let c = cmpx[0].0;
    let mut m = h.clone();
    m[c + 8] = lt;
    refuse("compared_type.spv", &m, "not of its result's type");
    let mut m = h.clone();
    m[c + 6] = h[c + 3];
    refuse("unequal_semantics.spv", &m, "semantics that are not a constant");
    // The workgroup module: the barrier's semantics constant (AcquireRelease | WorkgroupMemory = 264) made two ordering bits (Release | AcquireRelease = 268), and an atomic told to use it.
    let w = words_of(&std::fs::read(gold.join("gpu_tests.atomics.wgat.spv")).unwrap());
    let (s, text) = validate(&dir, "ok_wg.spv", &bytes_of(&w));
    assert_eq!(s, 0, "{text}");
    let wi = instructions(&w);
    let sem = wi.iter().find(|i| i.1 == 43 && w[i.0 + 3] == 264).expect("the barrier's semantics constant");
    let barrier = wi.iter().find(|i| i.1 == 224).unwrap();
    assert_eq!(w[barrier.0 + 3], w[sem.0 + 2]);
    let atom = wi.iter().find(|i| i.1 == 234).unwrap();
    for (name, value) in [("two_bits.spv", 268)] {
        let mut m = w.clone();
        m[sem.0 + 3] = value;
        m[atom.0 + 5] = w[sem.0 + 2];
        refuse(name, &m, "more than one of the ordering bits");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// C39: bit operators and float bits in a shader. `ops` of `src/bitops.sq` (`& | ^ ~ << >>` of `Int`, `I32` and `U32`, `wrap_*`, unsigned `/ % < >=`, `bits()`, `F32.from_bits`) gives, on the
/// CPU and as the stage on `gpu.soft`, the 1,312 words of an independent model in Python (`tools/golden_bits.py`); `tests/vulkan` compares the module on a device.
#[test]
fn bit_operators_and_float_bits_give_the_words_of_the_model_on_the_cpu_and_the_soft_device() {
    run_tests("src/bitops_tests.sq", "gpu-bitops");
}

/// C46: `log2`, `exp2` and `powf` of an `F32` in a shader (GLSL.std.450 Log2, Exp2, Pow): the CPU gives the values of the mathematics and the stage on `gpu.soft` the CPU's bits (the same
/// source); `tests/vulkan` compares a device within a stated tolerance.
#[test]
fn log2_exp2_and_powf_of_a_shader_are_the_cpus_on_the_soft_device() {
    run_tests("src/mathfn_tests.sq", "gpu-mathfn");
}

/// C51: `gpu.pack_half2` and `gpu.unpack_half2` (GLSL.std.450 PackHalf2x16 and UnpackHalf2x16): the CPU rounds to nearest even as an independent oracle says (and every half is itself again), and the stage on
/// `gpu.soft` writes the CPU's words for 4,096 pairs and 4,096 words (the same source); `tests/vulkan` compares a device with the same words.
#[test]
fn pack_half2_and_unpack_half2_are_ieee_halves_on_the_cpu_and_the_soft_device() {
    run_tests("src/half2_tests.sq", "gpu-half2");
}

/// C51b: `sin`, `cos`, `atan2`, `fract` (methods of an `F32`), `gpu.smoothstep` and `gpu.mod` in a shader: the CPU gives the values of the mathematics and the stage on `gpu.soft` the CPU's bits (the same
/// source); `tests/vulkan` compares a device within a stated tolerance.
#[test]
fn sin_cos_atan2_fract_smoothstep_and_mod_of_a_shader_are_the_cpus_on_the_soft_device() {
    run_tests("src/trigfn_tests.sq", "gpu-trigfn");
}

/// C48: `std.gpusort`, the stable radix sort of keys with values: the CPU reference is the order of an ordinary sort, and the five stages on `gpu.soft` (workgroup memory, barriers, atomics; the same
/// source a card runs as SPIR-V) give the reference's words for sizes around the tile and block edges and for several shapes of keys; `tests/vulkan` sorts a million keys on a device.
#[test]
fn the_radix_sort_of_the_library_equals_the_reference_on_the_soft_device() {
    run_tests("src/gpusort_tests.sq", "gpu-gpusort");
}

/// C39: the validator knows the new instructions (shifts, bitwise operations, `OpNot`, `OpBitcast`, the unsigned division and comparisons and the unsigned conversions): damaged copies of the
/// module `bitops` are refused, each for its own reason (and by `spirv-val` too where it is installed).
#[test]
fn the_validator_knows_bit_operations_and_conversions() {
    let dir = common::scratch("gpu-spirv-bits");
    std::fs::create_dir_all(&dir).unwrap();
    let gold = common::root().join("compiler/tests/gpu/spirv");
    let tool = std::env::var("SPIRV_VAL").unwrap_or_else(|_| "spirv-val".to_string());
    let have_tool = Command::new(&tool).arg("--version").output().is_ok_and(|o| o.status.success());
    let refuse = |name: &str, w: &[u32], want: &str| {
        let (status, text) = validate(&dir, name, &bytes_of(w));
        assert!(status != 0 && text.contains(want), "{name}: expected `{want}`, got status {status}: {text}");
        if have_tool {
            let o = Command::new(&tool).arg("--target-env").arg("vulkan1.1").arg(dir.join(name)).output().unwrap();
            assert!(!o.status.success(), "{name}: spirv-val accepts what the validator refuses");
        }
    };
    let h = words_of(&std::fs::read(gold.join("gpu_tests.bitops.bitops.spv")).unwrap());
    let (s, text) = validate(&dir, "ok.spv", &bytes_of(&h));
    assert_eq!(s, 0, "{text}");
    let hi = instructions(&h);
    let first = |op: u32| *hi.iter().find(|i| i.1 == op).unwrap_or_else(|| panic!("the module has no instruction {op}"));
    for op in [109, 112, 124, 134, 137, 176, 174, 194, 195, 196, 197, 198, 199, 200] {
        first(op);
    }
    let float_t = hi.iter().find(|i| i.1 == 22).map(|i| h[i.0 + 1]).unwrap();
    let int_t = hi.iter().find(|i| i.1 == 21 && h[i.0 + 3] == 1).map(|i| h[i.0 + 1]).unwrap();
    let a_float = h[first(111).0 + 2];
    // A bitwise operation whose result is a float, or one of whose operands is.
    let and = first(199).0;
    let mut m = h.clone();
    m[and + 1] = float_t;
    refuse("and_float_result.spv", &m, "is not on integers of its result type");
    let mut m = h.clone();
    m[and + 4] = a_float;
    refuse("and_float_operand.spv", &m, "is not on integers of its result type");
    // A shift of a float.
    let shl = first(196).0;
    let mut m = h.clone();
    m[shl + 3] = a_float;
    refuse("shift_float.spv", &m, "is not on integers of its result type");
    // `OpNot` of a float, and with a float result.
    let not = first(200).0;
    let mut m = h.clone();
    m[not + 3] = a_float;
    refuse("not_float_operand.spv", &m, "is not on an integer of its result type");
    let mut m = h.clone();
    m[not + 1] = float_t;
    refuse("not_float_result.spv", &m, "is not on an integer of its result type");
    // `OpConvertUToF` with an integer result, `OpConvertFToU` with a float result.
    let utof = first(112).0;
    let mut m = h.clone();
    m[utof + 1] = int_t;
    refuse("utof_int_result.spv", &m, "is not from an integer to a float");
    let ftou = first(109).0;
    let mut m = h.clone();
    m[ftou + 1] = float_t;
    refuse("ftou_float_result.spv", &m, "is not from a float to an integer");
    // The rule of the specification that `spirv-val` states and an older emitter broke: the result of `OpConvertFToU` (and of `OpUDiv`, `OpUMod`) is an unsigned integer type.
    let mut m = h.clone();
    m[ftou + 1] = int_t;
    refuse("ftou_signed_result.spv", &m, "has a signed result type");
    // `OpBitcast` of a `Bool`, the result of the first unsigned comparison.
    let ult = h[first(176).0 + 2];
    let cast = first(124).0;
    let mut m = h.clone();
    m[cast + 3] = ult;
    refuse("bitcast_bool.spv", &m, "is not between a float and an integer, or two integers");
    // The unsigned division and remainder work on `u32` words (a result type that is `u32`): an operand that is a float is refused.
    let udiv = first(134).0;
    let mut m = h.clone();
    m[udiv + 3] = a_float;
    refuse("udiv_float_operand.spv", &m, "not of its result type");
    let umod = first(137).0;
    let mut m = h.clone();
    m[umod + 4] = a_float;
    refuse("umod_float_operand.spv", &m, "not of its result type");
    let mut m = h.clone();
    m[udiv + 1] = int_t;
    refuse("udiv_signed_result.spv", &m, "has a signed result type");
    // An unsigned comparison of two operands of different types.
    let mut m = h.clone();
    m[first(174).0 + 4] = a_float;
    refuse("uge_mixed.spv", &m, "operands of the comparison");
    let _ = std::fs::remove_dir_all(&dir);
}

/// C39: what a shader's bit operators do not do is said by the compiler: a constant shift count outside 0 to 31 is `E0499` (a shader shifts 32-bit words), a count that is a value is masked with 31,
/// `~` and the forms `x.bits()`, `F32.from_bits(n)`, `wrap_add`, `wrap_sub` and `wrap_mul` are accepted.
#[test]
fn a_constant_shift_count_outside_the_word_is_refused_and_the_other_forms_compile() {
    let dir = package("gpu-bit-forms");
    let head = "struct CIn {
    @builtin(global_invocation_id) gid: (Int, Int, Int)
}
";
    let shader = |tag: &str, body: &str| -> (i32, String) {
        let file = format!("src/{tag}.sq");
        std::fs::write(dir.join(&file), format!("{head}{body}")).unwrap();
        let o = common::siq_in(&dir, &["shader", &file]);
        (o.status, format!("{}{}", o.stdout, o.stderr))
    };
    let stage = |expr: &str| format!("@shader(compute, 8, 1, 1)\nfn k(i: CIn, @group(0) @binding(0) mut o: gpu.Storage[Int]) {{\n    let n = o.items[0]\n    o.items[i.gid.0] = {expr}\n}}\n");
    for (tag, expr) in [("sh32", "1 << 32"), ("shneg", "n >> -1"), ("sh40u", "(n.to[U32]() << 40).to[Int]()")] {
        let (s, t) = shader(tag, &stage(expr));
        assert!(s != 0 && t.contains("E0499") && t.contains("outside 0 to 31"), "{tag}: {t}");
    }
    for (tag, expr) in [
        ("sh31", "(1 << 31) | (n >> 31)"),
        ("shvar", "(n << (n & 31)) ^ ~n"),
        ("bitsf", "F32.from_bits(n).bits()"),
        ("wraps", "n.to[U32]().wrap_mul(2654435761).wrap_add(3).wrap_sub(1).to[Int]()"),
    ] {
        let (s, t) = shader(tag, &stage(expr));
        assert_eq!(s, 0, "{tag}: {t}");
        assert!(t.contains(" compute "), "{tag}: {t}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// C42: `siq shader` says when there is nothing to write. A module with entry points that `main` does not reach gives `0 entry points (module ... is not reachable from main)`, a program with no entry
/// point at all says so, both on stderr with status 1; once the module is reached the command writes it and says nothing.
#[test]
fn siq_shader_says_when_it_finds_no_entry_point() {
    let dir = common::scratch("gpu-no-entry");
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::write(dir.join("siq.toml"), "[package]\nname = \"noentry\"\nversion = \"0.1.0\"\nedition = \"2027\"\n").unwrap();
    std::fs::write(dir.join("src/main.sq"), "fn main() {\n}\n").unwrap();
    std::fs::write(
        dir.join("src/fx.sq"),
        "@shader(fragment)\nfn fs(f: gpu.FragIn, b: gpu.Binds) -> gpu.FragOut {\n    gpu.color(gpu.v4(1.0, 0.0, 0.0, 1.0))\n}\n",
    )
    .unwrap();
    let o = common::siq_in(&dir, &["shader"]);
    assert_eq!((o.status, o.stdout.as_str()), (1, ""), "{}", o.stderr);
    assert!(o.stderr.contains("error: 0 entry points (module src/fx.sq is not reachable from main"), "{}", o.stderr);
    // A second module with an entry point: both are named.
    std::fs::write(dir.join("src/gx.sq"), "@shader(compute, 8, 1, 1)\nfn k(i: gpu.ComputeIn, b: gpu.Binds) -> List[gpu.Store] {\n    []\n}\n").unwrap();
    let o = common::siq_in(&dir, &["shader"]);
    assert_eq!(o.status, 1, "{}", o.stderr);
    assert!(o.stderr.contains("0 entry points (modules src/fx.sq, src/gx.sq are not reachable from main") || o.stderr.contains("0 entry points (modules src/gx.sq, src/fx.sq are not reachable from main"), "{}", o.stderr);
    let _ = std::fs::remove_file(dir.join("src/gx.sq"));
    // Reached from main: the module is written, nothing on stderr, status 0.
    std::fs::write(dir.join("src/main.sq"), "use pkg.fx\nfn main() {\n}\n").unwrap();
    let out = dir.join("spv");
    let o = common::siq_in(&dir, &["shader", "-o", &out.to_string_lossy()]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""), "{}", o.stdout);
    assert!(o.stdout.contains("noentry.fx.fs fragment "), "{}", o.stdout);
    assert!(out.join("noentry.fx.fs.spv").exists());
    // No entry point anywhere (a helper is not one): the program is named, not a module.
    std::fs::write(dir.join("src/fx.sq"), "@shader\nfn half(x: F32) -> F32 {\n    x * 0.5\n}\n").unwrap();
    let o = common::siq_in(&dir, &["shader"]);
    assert_eq!((o.status, o.stdout.as_str()), (1, ""), "{}", o.stderr);
    assert!(o.stderr.contains("error: 0 entry points (the program has no `@shader(vertex)`"), "{}", o.stderr);
    // A single file that is no package.
    let single = common::scratch("gpu-no-entry-file");
    std::fs::write(single.join("a.sq"), "fn main() {\n}\n").unwrap();
    let o = common::siq_in(&single, &["shader", "a.sq"]);
    assert_eq!((o.status, o.stdout.as_str()), (1, ""), "{}", o.stderr);
    assert!(o.stderr.contains("error: 0 entry points (the program has no"), "{}", o.stderr);
}

/// 5.9g2d2: the blocks of `gpu.Uniform[T]` and `gpu.Storage[T]` (std140 and std430 layouts, access chains into structs) are checked by the validator: damaged copies of
/// the typed vertex module (a uniform block of five members and a storage block of structs) are refused, each for its reason, and the intact module passes.
#[test]
fn the_validator_refuses_damaged_blocks() {
    let dir = common::scratch("gpu-spirv-blocks");
    std::fs::create_dir_all(&dir).unwrap();
    let gold = common::root().join("compiler/tests/gpu/spirv");
    let vs = words_of(&std::fs::read(gold.join("gpu_tests.typed.tvs.spv")).unwrap());
    let (s, text) = validate(&dir, "ok.spv", &bytes_of(&vs));
    assert_eq!(s, 0, "{text}");
    let ins = instructions(&vs);
    let refuse = |name: &str, w: &[u32], want: &str| {
        let (status, text) = validate(&dir, name, &bytes_of(w));
        assert!(status != 0 && text.contains(want), "{name}: expected `{want}`, got status {status}: {text}");
    };
    // An Offset removed (OpMemberDecorate struct member 35 offset).
    let off: Vec<_> = ins.iter().filter(|i| i.1 == 72 && vs[i.0 + 3] == 35).collect();
    assert!(off.len() >= 7, "{}", off.len());
    let mut m = vs.clone();
    m.drain(off[1].0..off[1].0 + off[1].2);
    refuse("no_offset.spv", &m, "has no Offset");
    // The `vec2` at byte 24 moved to 20: not 8-aligned.
    let at24 = off.iter().find(|i| vs[i.0 + 4] == 24).unwrap();
    let mut m = vs.clone();
    m[at24.0 + 4] = 20;
    refuse("misaligned.spv", &m, "does not allow");
    // An offset that is not above the one before it.
    let at16 = off.iter().find(|i| vs[i.0 + 4] == 16).unwrap();
    let mut m = vs.clone();
    m[at16.0 + 4] = 0;
    refuse("order.spv", &m, "not above");
    // The stride of the array (OpDecorate id ArrayStride) removed, once for the matrix rows and once for the runtime array of items.
    let strides: Vec<_> = ins.iter().filter(|i| i.1 == 71 && vs[i.0 + 2] == 6).collect();
    assert_eq!(strides.len(), 2);
    for (k, st) in strides.iter().enumerate() {
        let mut m = vs.clone();
        m.drain(st.0..st.0 + st.2);
        refuse(&format!("stride{k}.spv"), &m, "no ArrayStride");
    }
    // The block without its Block decoration is a buffer variable that points at a struct without Block.
    let blocks: Vec<_> = ins.iter().filter(|i| i.1 == 71 && vs[i.0 + 2] == 2).collect();
    assert_eq!(blocks.len(), 2);
    let mut m = vs.clone();
    m.drain(blocks[1].0..blocks[1].0 + blocks[1].2);
    refuse("no_block.spv", &m, "without Block");
    // A uniform block without its binding.
    let binds: Vec<_> = ins.iter().filter(|i| i.1 == 71 && vs[i.0 + 2] == 33).collect();
    let mut m = vs.clone();
    m.drain(binds[0].0..binds[0].0 + binds[0].2);
    refuse("no_binding.spv", &m, "DescriptorSet or Binding");
    // An access chain that indexes a struct by something that is not a member constant: the member index replaced by the id of the variable's own pointer type.
    let chain = ins.iter().find(|i| i.1 == 65 && i.2 == 6).unwrap();
    let mut m = vs.clone();
    m[chain.0 + 4] = vs[chain.0 + 1];
    refuse("chain.spv", &m, "access chain");
    let _ = std::fs::remove_dir_all(&dir);
}

/// 5.9g2d2: the checker and the adapter the compiler writes accept exactly the same types in a block: for each `T` below the stage `k` over a `mut gpu.Storage[T]` and a `gpu.Uniform[T]`
/// is a right entry point and `k_soft` exists (a program that names it checks) and its module is valid (`spirv-val` where installed), and for the types a block cannot hold the checker refuses the stage (`E0498`) and no adapter is written.
#[test]
fn the_checker_and_the_adapter_accept_the_same_types_in_a_block() {
    let dir = package("gpu-adapter-types");
    let check = |tag: &str, decls: &str, ty: &str| -> (i32, String) {
        let file = format!("src/{tag}.sq");
        let text = format!("{decls}
struct CIn {{
    @builtin(global_invocation_id) gid: (Int, Int, Int)
}}
@shader(compute, 1, 1, 1)
fn k(i: CIn, @group(0) @binding(0) u: gpu.Uniform[{ty}], @group(0) @binding(1) mut s: gpu.Storage[{ty}]) {{
}}
pub fn adapter() -> |gpu.ComputeIn, gpu.Binds| -> List[gpu.Poke] {{
    k_soft
}}
");
        std::fs::write(dir.join(&file), text).unwrap();
        let o = common::siq_in(&dir, &["check", &file]);
        (o.status, format!("{}{}", o.stdout, o.stderr))
    };
    let pair = "struct Pair { a: F32, b: F32 }
";
    for (tag, decls, ty) in [
        ("t_bool", "", "Bool"),
        ("t_vec3s", "", "Array[gpu.Vec3, 2]"),
        ("t_mats", "", "Array[gpu.Mat4, 2]"),
        ("t_grid", "", "Array[Array[F32, 2], 3]"),
        ("t_nested", "struct Outer { p: Pair, f: F32, q: Pair, b: Bool }
struct Pair { a: F32, b: F32 }
", "Outer"),
        ("t_structs", "struct Row { ps: Array[Pair, 3], n: Int, ok: Bool }
struct Pair { a: gpu.Vec2, b: Int }
", "Row"),
        ("t_edge", pair, "Array[Pair, 128]"),
    ] {
        let (s, t) = check(tag, decls, ty);
        assert_eq!((s, t.trim()), (0, "ok"), "{tag}: {t}");
        // The module of the stage is valid for the structural validator (`siq shader` says `invalid:` otherwise) and for Khronos' `spirv-val` where it is installed.
        let spv = dir.join("spv").join(tag);
        std::fs::create_dir_all(&spv).unwrap();
        let o = common::siq_in(&dir, &["shader", &format!("src/{tag}.sq"), "-o", &spv.to_string_lossy()]);
        assert!(o.status == 0 && !o.stdout.contains("invalid") && !o.stderr.contains("invalid"), "{tag}: {}{}", o.stdout, o.stderr);
        common::spirv_val_dir(&spv);
    }
    // 256 scalars are the most (`Array[F32, 257]`), a list or a string is no block member, an empty struct is none.
    for (tag, decls, ty) in [("t_big", "", "Array[F32, 257]"), ("t_list", "struct L { xs: List[F32] }\n", "L"), ("t_empty", "struct E {}\n", "E"), ("t_float", "", "Float")] {
        let (s, t) = check(tag, decls, ty);
        assert!(s != 0 && t.contains("E0498"), "{tag}: {t}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// 5.9g2d2: the layout rules of std140 and std430 for `Bool`, arrays and nested structs: the module of `tests/gpu/src/blocks.sq` (one `Item` as a uniform block and as two storage
/// blocks, offsets and strides worked out by hand in that file) is valid as written, and damaged copies are refused by the validator and by Khronos' `spirv-val` where it is installed.
#[test]
fn the_validator_knows_the_layout_rules_of_std140_and_std430() {
    let dir = common::scratch("gpu-spirv-layout");
    std::fs::create_dir_all(&dir).unwrap();
    let gold = common::root().join("compiler/tests/gpu/spirv");
    let tool = std::env::var("SPIRV_VAL").unwrap_or_else(|_| "spirv-val".to_string());
    let have_tool = Command::new(&tool).arg("--version").output().is_ok_and(|o| o.status.success());
    let refuse = |name: &str, w: &[u32], want: &str| {
        let (status, text) = validate(&dir, name, &bytes_of(w));
        assert!(status != 0 && text.contains(want), "{name}: expected `{want}`, got status {status}: {text}");
        if have_tool {
            let o = Command::new(&tool).arg("--target-env").arg("vulkan1.1").arg(dir.join(name)).output().unwrap();
            assert!(!o.status.success(), "{name}: spirv-val accepts what the validator refuses");
        }
    };
    let w = words_of(&std::fs::read(gold.join("gpu_tests.blocks.blk.spv")).unwrap());
    let (s, text) = validate(&dir, "ok.spv", &bytes_of(&w));
    assert_eq!(s, 0, "{text}");
    let ins = instructions(&w);
    // The strides, in the order the writer decorates them: the uniform block arrays (`w`, `vs`, `ps`: 16 each), then those of the two storage blocks (`w` 4, `ps` 8, the runtime array of items 96; the second block shares the array of `w`).
    let strides: Vec<_> = ins.iter().filter(|i| i.1 == 71 && w[i.0 + 2] == 6).map(|i| (i.0, w[i.0 + 3])).collect();
    assert_eq!(strides.iter().map(|s| s.1).collect::<Vec<_>>(), [16, 16, 16, 4, 8, 96, 8, 96], "the strides of the module");
    let with_stride = |k: usize, to: u32| {
        let mut m = w.clone();
        m[strides[k].0 + 3] = to;
        m
    };
    refuse("std140_stride.spv", &with_stride(0, 4), "multiple of 16");
    refuse("std140_struct_stride.spv", &with_stride(2, 8), "less than");
    refuse("std430_small_stride.spv", &with_stride(4, 4), "less than");
    refuse("runtime_stride.spv", &with_stride(5, 92), "multiple of");
    // The offsets of the uniform block's struct (the member after `p` is `tail`: `p` at 112 has the alignment 16 and the size 16, so `tail` cannot start below 128).
    let offs: Vec<_> = ins.iter().filter(|i| i.1 == 72 && w[i.0 + 3] == 35).collect();
    let tail = offs.iter().find(|i| w[i.0 + 4] == 128).expect("tail at 128");
    let mut m = w.clone();
    m[tail.0 + 4] = 124;
    refuse("overlap.spv", &m, "overlaps");
    let p = offs.iter().find(|i| w[i.0 + 4] == 112).expect("p at 112");
    let mut m = w.clone();
    m[p.0 + 4] = 104;
    refuse("struct_align.spv", &m, "does not allow");
    let _ = std::fs::remove_dir_all(&dir);
}

/// 5.9g2d2: workgroup memory and the barrier: the module of `tests/gpu/src/shared.sq` (`reduce`: a variable in the Workgroup storage class and `OpControlBarrier` in a loop) is valid as
/// written, and damaged copies are refused by the validator and by Khronos' `spirv-val` where it is installed: a barrier whose execution scope is not Workgroup or Subgroup, one whose memory
/// scope is not a constant, and workgroup memory and a barrier in a module that is not a compute shader.
#[test]
fn the_validator_knows_workgroup_memory_and_the_barrier() {
    let dir = common::scratch("gpu-spirv-barrier");
    std::fs::create_dir_all(&dir).unwrap();
    let gold = common::root().join("compiler/tests/gpu/spirv");
    let tool = std::env::var("SPIRV_VAL").unwrap_or_else(|_| "spirv-val".to_string());
    let have_tool = Command::new(&tool).arg("--version").output().is_ok_and(|o| o.status.success());
    let refuse = |name: &str, w: &[u32], want: &str| {
        let (status, text) = validate(&dir, name, &bytes_of(w));
        assert!(status != 0 && text.contains(want), "{name}: expected `{want}`, got status {status}: {text}");
        if have_tool {
            let o = Command::new(&tool).arg("--target-env").arg("vulkan1.1").arg(dir.join(name)).output().unwrap();
            assert!(!o.status.success(), "{name}: spirv-val accepts what the validator refuses");
        }
    };
    let w = words_of(&std::fs::read(gold.join("gpu_tests.shared.reduce.spv")).unwrap());
    let (s, text) = validate(&dir, "ok.spv", &bytes_of(&w));
    assert_eq!(s, 0, "{text}");
    let ins = instructions(&w);
    let barriers: Vec<_> = ins.iter().filter(|i| i.1 == 224).collect();
    assert!(barriers.len() >= 2, "the reduction has a barrier after the first write and one in the loop");
    // The id of the integer constant 0 (OpConstant: type, id, value).
    let zero = ins.iter().find(|i| i.1 == 43 && w[i.0 + 3] == 0).map(|i| w[i.0 + 2]).unwrap();
    let mut m = w.clone();
    m[barriers[0].0 + 1] = zero;
    refuse("scope.spv", &m, "execution scope");
    // The memory scope is the id of the function's entry point instead of a constant.
    let entry = ins.iter().find(|i| i.1 == 15).unwrap();
    let mut m = w.clone();
    m[barriers[0].0 + 2] = w[entry.0 + 2];
    refuse("memory_scope.spv", &m, "memory scope");
    // A vertex shader (the execution model of the entry point 5 -> 0) with workgroup memory and a barrier.
    let mut m = w.clone();
    m[entry.0 + 1] = 0;
    refuse("not_compute.spv", &m, "not a compute shader");
    let _ = std::fs::remove_dir_all(&dir);
}

/// 5.9g2d2: stores to a storage block (`mut s: gpu.Storage[T]`): the typed compute module is valid as written (no `NonWritable`), and damaged copies are refused: the
/// block marked `NonWritable` (as a read-only one is), a store redirected to the uniform block, and a store of a value of another type than its pointer's.
#[test]
fn the_validator_refuses_stores_through_read_only_blocks() {
    let dir = common::scratch("gpu-spirv-stores");
    std::fs::create_dir_all(&dir).unwrap();
    let gold = common::root().join("compiler/tests/gpu/spirv");
    let cs = words_of(&std::fs::read(gold.join("gpu_tests.compute_typed.step.spv")).unwrap());
    let (s, text) = validate(&dir, "ok.spv", &bytes_of(&cs));
    assert_eq!(s, 0, "{text}");
    let ins = instructions(&cs);
    assert!(ins.iter().any(|i| i.1 == 62), "the module stores");
    assert!(!ins.iter().any(|i| i.1 == 72 && cs[i.0 + 3] == 24), "a written block has no NonWritable");
    let refuse = |name: &str, w: &[u32], want: &str| {
        let (status, text) = validate(&dir, name, &bytes_of(w));
        assert!(status != 0 && text.contains(want), "{name}: expected `{want}`, got status {status}: {text}");
    };
    // The block marked NonWritable (OpMemberDecorate top 0 NonWritable) after the fact: its struct is the one whose only member is the runtime array.
    let rt = ins.iter().find(|i| i.1 == 29).map(|i| cs[i.0 + 1]).unwrap();
    let top = ins.iter().find(|i| i.1 == 30 && i.2 == 3 && cs[i.0 + 2] == rt).map(|i| cs[i.0 + 1]).unwrap();
    let at = ins.iter().find(|i| i.1 == 72).unwrap().0;
    let mut m = cs.clone();
    for (k, w) in [(4u32 << 16) | 72, top, 0, 24].iter().enumerate() {
        m.insert(at + k, *w);
    }
    refuse("nonwritable.spv", &m, "NonWritable");
    // A store whose pointer is a chain into the uniform block: the first chain whose base is the uniform variable.
    let uvar = ins.iter().find(|i| i.1 == 59 && cs[i.0 + 3] == 2).map(|i| cs[i.0 + 2]).unwrap();
    let uchain = ins.iter().find(|i| i.1 == 65 && cs[i.0 + 3] == uvar).map(|i| cs[i.0 + 2]).unwrap();
    let store = ins.iter().find(|i| i.1 == 62).unwrap();
    let mut m = cs.clone();
    m[store.0 + 1] = uchain;
    refuse("uniform_store.spv", &m, "read-only storage class");
    // A store of an integer where the pointer is to a float: the value replaced by a loaded integer.
    let int_t = ins.iter().find(|i| i.1 == 21 && cs[i.0 + 2] == 32 && cs[i.0 + 3] == 1).map(|i| cs[i.0 + 1]).unwrap();
    let an_int = ins.iter().find(|i| i.1 == 61 && cs[i.0 + 1] == int_t).map(|i| cs[i.0 + 2]).unwrap();
    let mut m = cs.clone();
    m[store.0 + 2] = an_int;
    refuse("store_type.spv", &m, "writes a type other than its pointer");
    let _ = std::fs::remove_dir_all(&dir);
}

/// 5.9g2d2 (the classes of Khronos' `spirv-val` that `spirvval.sq` did not have): an id decorated twice with a decoration that is given once, a member decoration naming a
/// member the struct does not have, `Block` on a type that is no struct, an entry point function with parameters, a phi whose pairs are not its block's predecessors, and a value that does not dominate its use. Each
/// damaged copy of a golden is refused by `siq shader --validate`, and by `spirv-val` where it is installed (so each class is one of its own, not an invention of ours).
#[test]
fn the_validator_refuses_the_classes_that_spirv_val_refuses() {
    let dir = common::scratch("gpu-spirv-classes");
    std::fs::create_dir_all(&dir).unwrap();
    let gold = common::root().join("compiler/tests/gpu/spirv");
    let tool = std::env::var("SPIRV_VAL").unwrap_or_else(|_| "spirv-val".to_string());
    let have_tool = Command::new(&tool).arg("--version").output().is_ok_and(|o| o.status.success());
    let refuse = |name: &str, w: &[u32], want: &str| {
        let (status, text) = validate(&dir, name, &bytes_of(w));
        assert!(status != 0 && text.contains(want), "{name}: expected `{want}`, got status {status}: {text}");
        if have_tool {
            let o = Command::new(&tool).arg("--target-env").arg("vulkan1.1").arg(dir.join(name)).output().unwrap();
            assert!(!o.status.success(), "{name}: spirv-val accepts what the validator refuses");
        }
    };
    let vs = words_of(&std::fs::read(gold.join("gpu_tests.typed.tvs.spv")).unwrap());
    let (s, text) = validate(&dir, "ok.spv", &bytes_of(&vs));
    assert_eq!(s, 0, "{text}");
    let ins = instructions(&vs);
    // A decoration given twice: the Binding of the first resource, copied.
    let bind = ins.iter().find(|i| i.1 == 71 && vs[i.0 + 2] == 33).unwrap();
    let mut m = vs.clone();
    let copy: Vec<u32> = vs[bind.0..bind.0 + bind.2].to_vec();
    for (k, w) in copy.iter().enumerate() {
        m.insert(bind.0 + bind.2 + k, *w);
    }
    refuse("twice.spv", &m, "more than once");
    // The same for a member (an Offset).
    let off = ins.iter().find(|i| i.1 == 72 && vs[i.0 + 3] == 35).unwrap();
    let mut m = vs.clone();
    let copy: Vec<u32> = vs[off.0..off.0 + off.2].to_vec();
    for (k, w) in copy.iter().enumerate() {
        m.insert(off.0 + off.2 + k, *w);
    }
    refuse("member_twice.spv", &m, "more than once");
    // A member decoration that names member 99 of a struct that has fewer.
    let mut m = vs.clone();
    m[off.0 + 2] = 99;
    refuse("member99.spv", &m, "which has");
    // `Block` on a type that is no struct: the target replaced by the id of `float`.
    let float = ins.iter().find(|i| i.1 == 22).map(|i| vs[i.0 + 1]).unwrap();
    let block = ins.iter().find(|i| i.1 == 71 && vs[i.0 + 2] == 2).unwrap();
    let mut m = vs.clone();
    m[block.0 + 1] = float;
    refuse("block_float.spv", &m, "not a struct");
    // An entry point function whose type has a parameter: one id (`float`) added to `OpTypeFunction`.
    let ft = ins.iter().find(|i| i.1 == 33).unwrap();
    let mut m = vs.clone();
    m.insert(ft.0 + ft.2, float);
    m[ft.0] = (((ft.2 + 1) as u32) << 16) | 33;
    refuse("entry_param.spv", &m, "parameters");
    // A phi with one pair too few: the last pair (two words) of the first phi of a module that has loops.
    let fs = words_of(&std::fs::read(gold.join("gpu_tests.scenes8.blur_fs.spv")).unwrap());
    let (s, text) = validate(&dir, "ok_blur.spv", &bytes_of(&fs));
    assert_eq!(s, 0, "{text}");
    let fi = instructions(&fs);
    let phi = fi.iter().find(|i| i.1 == 245 && i.2 >= 7).unwrap();
    let mut m = fs.clone();
    m.drain(phi.0 + phi.2 - 2..phi.0 + phi.2);
    m[phi.0] = (((phi.2 - 2) as u32) << 16) | 245;
    refuse("phi_pairs.spv", &m, "parents");
    // Dominance: the two values of a loop's phi exchanged, so the value the body makes is used at the end of the block before the loop (it does not dominate it).
    let mut m = fs.clone();
    m.swap(phi.0 + 3, phi.0 + 5);
    refuse("phi_dominance.spv", &m, "does not dominate");
    let _ = std::fs::remove_dir_all(&dir);
}

/// 5.9g2d2: what the checker says of a typed entry point that is not one: a resource without `@group` and `@binding`, a block of a type a block cannot hold, a stage
/// struct with a field that has no attribute, a vertex output without `@builtin(position)`; and the typed forms that are right pass.
#[test]
fn the_checker_refuses_malformed_typed_entry_points_and_accepts_the_right_ones() {
    let dir = package("gpu-typed-diag");
    let head = "struct P { k: F32, v: gpu.Vec4 }
struct Bad { ok: List[F32] }
struct VI { @location(0) p: gpu.Vec4 }
struct VO { @builtin(position) pos: gpu.Vec4, @location(0) c: gpu.Vec4 }
struct FI { @location(0) c: gpu.Vec4 }
struct FO { @location(0) c: gpu.Vec4 }
struct Loose { @location(0) c: gpu.Vec4, d: gpu.Vec4 }
struct NoPos { @location(0) c: gpu.Vec4 }
";
    let check = |tag: &str, body: &str| -> (i32, String) {
        let file = format!("src/{tag}.sq");
        std::fs::write(dir.join(&file), format!("{head}{body}
")).unwrap();
        let o = common::siq_in(&dir, &["check", &file]);
        (o.status, format!("{}{}", o.stdout, o.stderr))
    };
    let (s, t) = check("right", "@shader(vertex)
fn vs(i: VI, @group(0) @binding(0) u: gpu.Uniform[P], @group(1) @binding(2) s: gpu.Storage[P]) -> VO {
    VO { pos: i.p + u.value.v + s.items[0].v, c: i.p }
}
@shader(fragment)
fn fs(f: FI, @group(0) @binding(0) u: gpu.Uniform[P]) -> FO {
    FO { c: f.c * u.value.v }
}");
    assert_eq!((s, t.trim()), (0, "ok"), "{t}");
    let (s, t) = check("nobind", "@shader(fragment)
fn fs(f: FI, u: gpu.Uniform[P]) -> FO {
    FO { c: f.c }
}");
    assert!(s != 0 && t.contains("E0498"), "{t}");
    let (s, t) = check("badblock", "@shader(fragment)
fn fs(f: FI, @group(0) @binding(0) u: gpu.Uniform[Bad]) -> FO {
    FO { c: f.c }
}");
    assert!(s != 0 && t.contains("E0498"), "{t}");
    // 5.9g2d2: a `Bool`, arrays and nested structs are right in a block (the checker and the adapter agree on the type); more than 256 scalars or a field that has no layout are `E0498`.
    let (s, t) = check("goodblock", "struct Deep { b: Bool, xs: Array[F32, 3], ps: Array[P, 2], q: P }
@shader(fragment)
fn fs(f: FI, @group(0) @binding(0) u: gpu.Uniform[Deep], @group(0) @binding(1) s: gpu.Storage[Deep]) -> FO {
    if u.value.b and s.items[0].b {
        FO { c: f.c * u.value.xs[1] + s.items[1].ps[0].v }
    } else {
        FO { c: u.value.q.v }
    }
}");
    assert_eq!((s, t.trim()), (0, "ok"), "{t}");
    let (s, t) = check("bigblock", "struct Big { xs: Array[F32, 300] }
@shader(fragment)
fn fs(f: FI, @group(0) @binding(0) u: gpu.Uniform[Big]) -> FO {
    FO { c: f.c }
}");
    assert!(s != 0 && t.contains("E0498"), "{t}");
    let (s, t) = check("intloc", "struct IL { @location(0) n: Int }\n@shader(fragment)\nfn fs(f: IL) -> FO {\n    FO { c: gpu.v4(0.0, 0.0, 0.0, 1.0) }\n}");
    assert!(s != 0 && t.contains("E0498"), "{t}");
    let (s, t) = check("typo", "struct TY { @loction(0) c: gpu.Vec4 }\n@shader(fragment)\nfn fs(f: TY) -> FO {\n    FO { c: f.c }\n}");
    assert!(s != 0 && t.contains("E0207") && t.contains("loction"), "{t}");
    let (s, t) = check("loose", "@shader(fragment)
fn fs(f: Loose) -> FO {
    FO { c: f.c }
}");
    assert!(s != 0 && t.contains("E0498"), "{t}");
    let (s, t) = check("nopos", "@shader(vertex)
fn vs(i: VI) -> NoPos {
    NoPos { c: i.p }
}");
    assert!(s != 0 && t.contains("E0498"), "{t}");
    let (s, t) = check("noloc", "@shader(vertex)
fn vs(i: VI, @group(0) @binding(0) u: gpu.Uniform[P]) -> gpu.FragOut {
    gpu.color(i.p)
}");
    assert!(s != 0 && t.contains("E0498"), "{t}");
    // 5.9g2d2, typed compute stages: a `mut` storage block that the stage writes is the right form; `mut` on a uniform block, a result, a write without `mut`, and a
    // compute input struct with a field of the wrong type or no attribute are refused.
    let (s, t) = check("cright", "struct CI { @builtin(global_invocation_id) g: (Int, Int, Int), @builtin(workgroup_id) w: (Int, Int, Int) }
@shader(compute, 4, 1, 1)
fn cs(i: CI, @group(0) @binding(0) u: gpu.Uniform[P], @group(0) @binding(1) mut s: gpu.Storage[P]) {
    s.items[i.g.0].k = u.value.k + i.w.0.to[F32]()
}");
    assert_eq!((s, t.trim()), (0, "ok"), "{t}");
    // 5.9g2d2, workgroup memory: `@workgroup(n)` on a `gpu.Workgroup[T]` of a compute stage, with `!gpu` for the barrier, is right; in another stage, with `mut`, with a count of 0 or
    // above 4096, with a type a block cannot hold or with another effect it is refused, and a misspelled attribute is `E0207`.
    let wg = "struct CI { @builtin(local_invocation_id) l: (Int, Int, Int) }\n";
    let (s, t) = check("wgright", &format!("{wg}@shader(compute, 4, 1, 1)
fn cs(i: CI, @group(0) @binding(0) mut s: gpu.Storage[F32], @workgroup(4) t: gpu.Workgroup[F32]) !gpu {{
    t.set(i.l.0, 1.0)
    t.barrier()
    s.items[i.l.0] = t.get((i.l.0 + 1) % 4)
}}"));
    assert_eq!((s, t.trim()), (0, "ok"), "{t}");
    let (s, t) = check("wgfrag", "@shader(fragment)
fn fs(f: FI, @workgroup(4) t: gpu.Workgroup[F32]) -> FO {
    FO { c: f.c }
}");
    assert!(s != 0 && t.contains("E0498"), "{t}");
    for (tag, param) in [("wgmut", "@workgroup(4) mut t: gpu.Workgroup[F32]"), ("wgzero", "@workgroup(0) t: gpu.Workgroup[F32]"), ("wghuge", "@workgroup(5000) t: gpu.Workgroup[F32]"), ("wgbad", "@workgroup(4) t: gpu.Workgroup[List[F32]]"), ("wgnoattr", "t: gpu.Workgroup[F32]")] {
        let (s, t) = check(tag, &format!("{wg}@shader(compute)\nfn cs(i: CI, {param}) {{\n}}"));
        assert!(s != 0 && (t.contains("E0498") || t.contains("E0490")), "{tag}: {t}");
    }
    let (s, t) = check("wgtypo", &format!("{wg}@shader(compute)\nfn cs(i: CI, @worgroup(4) t: gpu.Workgroup[F32]) {{\n}}"));
    assert!(s != 0 && t.contains("E0207") && t.contains("worgroup"), "{t}");
    let (s, t) = check("wgio", &format!("{wg}@shader(compute)\nfn cs(i: CI, @workgroup(4) t: gpu.Workgroup[F32]) !io {{\n}}"));
    assert!(s != 0 && t.contains("E0496"), "{t}");
    let (s, t) = check("cmutuniform", "struct CI { @builtin(global_invocation_id) g: (Int, Int, Int) }
@shader(compute)
fn cs(i: CI, @group(0) @binding(0) mut u: gpu.Uniform[P]) {
}");
    assert!(s != 0 && t.contains("E0490"), "{t}");
    let (s, t) = check("cresult", "struct CI { @builtin(global_invocation_id) g: (Int, Int, Int) }
@shader(compute)
fn cs(i: CI, @group(0) @binding(0) s: gpu.Storage[P]) -> F32 {
    s.items[0].k
}");
    assert!(s != 0 && t.contains("E0498"), "{t}");
    let (s, t) = check("cnomut", "struct CI { @builtin(global_invocation_id) g: (Int, Int, Int) }
@shader(compute)
fn cs(i: CI, @group(0) @binding(0) s: gpu.Storage[P]) {
    s.items[0].k = 1.0
}");
    assert!(s != 0 && t.contains("E0408"), "{t}");
    let (s, t) = check("cbadin", "struct CI { @builtin(global_invocation_id) g: Int }
@shader(compute)
fn cs(i: CI, @group(0) @binding(0) mut s: gpu.Storage[P]) {
}");
    assert!(s != 0 && t.contains("E0498"), "{t}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// 5.9g2d2, the oracle: Khronos' `spirv-val` accepts every module of the corpus (all 40 goldens, SPIR-V 1.3 under Vulkan 1.1's rules, and under the plain 1.3
/// rules). The tool is not part of the compiler: where it is not installed (Windows, macOS; Linux: `apt install spirv-tools`) the test says so and passes. The
/// Linux run is part of the documented check (`docs/tasks.md`, 5.9g2d2).
#[test]
fn spirv_val_accepts_every_golden_module_where_it_is_installed() {
    let tool = std::env::var("SPIRV_VAL").unwrap_or_else(|_| "spirv-val".to_string());
    if !Command::new(&tool).arg("--version").output().is_ok_and(|o| o.status.success()) {
        eprintln!("skipped: no spirv-val here (apt install spirv-tools)");
        return;
    }
    let gold = common::root().join("compiler/tests/gpu/spirv");
    let mut names: Vec<String> = std::fs::read_dir(&gold).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    names.sort();
    assert!(names.len() >= 40, "{names:?}");
    for n in &names {
        for env in ["vulkan1.1", "spv1.3"] {
            let o = Command::new(&tool).arg("--target-env").arg(env).arg(gold.join(n)).output().unwrap();
            assert!(o.status.success(), "spirv-val ({env}) refuses {n}: {}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr));
        }
    }
}

/// 5.9g2d: the SPIR-V modules of the shaders with loops, `match`, early `return`, dynamic indexes and `discard` are run, pixel by pixel, by `tools/spv_run.py` (a
/// second reading of the module, in Python with numpy `float32`: nothing of the compiler) and give exactly what the Python mirror's shader gives, the same
/// discard decisions and the same colours (the mirror's shaders are the ones that draw the golden scenes, equal to `gpu.soft`'s). Where Python with numpy is
/// not installed the test is skipped. This is not `spirv-val` (the oracle of 5.9g2d is still open).
#[test]
fn the_compiled_shaders_compute_what_the_software_device_computes() {
    let tools = common::root().join("compiler/tests/gpu/tools");
    let python = ["python", "python3"].iter().find(|p| Command::new(p).arg("-c").arg("import numpy").output().is_ok_and(|o| o.status.success()));
    let Some(python) = python else {
        eprintln!("skipped: no Python with numpy");
        return;
    };
    let o = Command::new(python).arg("-I").arg(tools.join("golden_gpu.py")).arg("spv").arg(common::root().join("compiler/tests/gpu/spirv")).output().unwrap();
    let text = common::text(&o.stdout);
    assert!(o.status.success(), "{text}{}", String::from_utf8_lossy(&o.stderr));
    assert_eq!(text.lines().count(), 11, "{text}");
    for l in text.lines() {
        assert!(l.ends_with(" 0 differ"), "{l}");
    }
    assert!(text.contains("1748 discarded") && text.contains("lights_fs") && text.contains("forms_fs"), "{text}");
    // 5.12j: the sphere impostors write FragDepth, and the same depth as the mirror's shader, bit for bit.
    assert!(text.contains("scenes9.ball_fs 48x48: 2304 pixels, 1764 discarded") && text.contains("scenes9.ramp_fs 16x4: 64 pixels, 0 discarded"), "{text}");
}

/// 5.12j: a fragment stage that writes the depth (`gpu.color_depth`) is a module with a `BuiltIn FragDepth` output and the execution mode `DepthReplacing`,
/// and one that does not write it has neither; the validator holds the two together and refuses a module that has one without the other.
#[test]
fn a_module_that_writes_the_depth_has_frag_depth_and_depth_replacing_and_the_validator_holds_them_together() {
    let dir = common::scratch("gpu-spirv-fragdepth");
    std::fs::create_dir_all(&dir).unwrap();
    let gold = common::root().join("compiler/tests/gpu/spirv");
    let read = |n: &str| words_of(&std::fs::read(gold.join(n)).unwrap());
    let ball = read("gpu_tests.scenes9.ball_fs.spv");
    let plain = read("gpu_tests.scenes9.tone_fs.spv");
    let modes = |w: &[u32]| instructions(w).iter().filter(|i| i.1 == 16).map(|i| w[i.0 + 2]).collect::<Vec<_>>();
    let frag_depth = |w: &[u32]| instructions(w).iter().any(|i| i.1 == 71 && w[i.0 + 2] == 11 && w[i.0 + 3] == 22);
    assert_eq!((modes(&ball), frag_depth(&ball)), (vec![7, 12], true));
    assert_eq!((modes(&plain), frag_depth(&plain)), (vec![7], false));
    let refuse = |name: &str, w: &[u32], want: &str| {
        let (status, text) = validate(&dir, name, &bytes_of(w));
        assert!(status != 0 && text.contains(want), "{name}: expected `{want}`, got status {status}: {text}");
    };
    // FragDepth without DepthReplacing.
    let mut m = ball.clone();
    let em = instructions(&ball).into_iter().find(|i| i.1 == 16 && ball[i.0 + 2] == 12).unwrap();
    m.drain(em.0..em.0 + em.2);
    refuse("norepl.spv", &m, "needs the execution mode DepthReplacing");
    // DepthReplacing without FragDepth.
    let mut m = plain.clone();
    let first = instructions(&plain).into_iter().find(|i| i.1 == 16).unwrap();
    let at = first.0 + first.2;
    m.splice(at..at, [(3u32 << 16) | 16, plain[first.0 + 1], 12]);
    refuse("nodepth.spv", &m, "DepthReplacing without a FragDepth output");
    // FragDepth that is not an output (its storage class changed from Output (3) to Input (1)).
    let mut m = ball.clone();
    let var = instructions(&ball).into_iter().find(|i| i.1 == 71 && ball[i.0 + 2] == 11 && ball[i.0 + 3] == 22).unwrap();
    let id = ball[var.0 + 1];
    let ptr = instructions(&ball).into_iter().find(|i| i.1 == 59 && ball[i.0 + 2] == id).unwrap();
    m[ptr.0 + 3] = 1;
    refuse("notout.spv", &m, "not an output variable");
    let _ = std::fs::remove_dir_all(&dir);
}

/// 5.12j: `gpu.color_depth` and `gpu.colors_depth` are fragment forms (`E0501` in a vertex or compute stage), the checker accepts a depth written after a `discard`
/// and with loops and `match`, and a stage that gives a depth on some paths only is not lowered (there is no module, and the message says what to do).
#[test]
fn the_depth_of_a_fragment_is_a_fragment_form_written_on_every_path_or_on_none() {
    let dir = common::scratch("gpu-fragdepth-check");
    std::fs::create_dir_all(&dir).unwrap();
    let vertex = "@shader(vertex)
fn vs(v: gpu.VertexIn, b: gpu.Binds) -> gpu.VertexOut {
    let _o = gpu.color_depth(v.attrs[0], 0.5)
    gpu.VertexOut { pos: v.attrs[0], v: [] }
}

fn main() {
}
";
    std::fs::write(dir.join("vs.sq"), vertex).unwrap();
    let o = common::siq_in(&dir, &["check", "vs.sq"]);
    let text = format!("{}{}", o.stdout, o.stderr);
    assert!(o.status != 0 && text.contains("E0501") && text.contains("vertex shader"), "{text}");
    let ok = "@shader
fn height(x: F32, y: F32) -> F32 {
    var h = 0.0
    for _i in 0..4 {
        h = h + x * 0.25
    }
    match (y > 0.5, i_of(x)) {
        (true, 0) => h
        _ => h + y
    }
}

@shader
fn i_of(x: F32) -> Int {
    if x > 1.0 {
        1
    } else {
        0
    }
}

@shader(fragment)
fn ok_fs(f: gpu.FragIn, b: gpu.Binds) -> gpu.FragOut {
    if f.frag_coord.x < 2.0 {
        return gpu.discard()
    }
    gpu.colors_depth([gpu.v4(1.0, 0.0, 0.0, 1.0), gpu.v4(0.0, 1.0, 0.0, 1.0)], height(f.frag_coord.x, f.frag_coord.y) * 0.01)
}

fn main() {
}
";
    std::fs::write(dir.join("ok.sq"), ok).unwrap();
    let o = common::siq_in(&dir, &["check", "ok.sq"]);
    assert_eq!((o.status, o.stderr.trim()), (0, "ok"), "{}", o.stdout);
    let o = common::siq_in(&dir, &["shader", "ok.sq", "-o", "out"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""), "{}", o.stdout);
    common::spirv_val_dir(&dir.join("out"));
    let w = words_of(&std::fs::read(dir.join("out/ok_fs.spv")).unwrap());
    assert!(instructions(&w).iter().any(|i| i.1 == 16 && w[i.0 + 2] == 12), "DepthReplacing");
    let some = "@shader(fragment)
fn some_fs(f: gpu.FragIn, b: gpu.Binds) -> gpu.FragOut {
    if f.frag_coord.x < 8.0 {
        gpu.color_depth(gpu.v4(1.0, 0.0, 0.0, 1.0), 0.5)
    } else {
        gpu.color(gpu.v4(0.0, 0.0, 1.0, 1.0))
    }
}

fn main() {
}
";
    std::fs::write(dir.join("some.sq"), some).unwrap();
    let o = common::siq_in(&dir, &["shader", "some.sq", "-o", "out2"]);
    let text = format!("{}{}", o.stdout, o.stderr);
    assert!(o.status == 1 && text.contains("a depth on every path or on none") && !dir.join("out2").exists(), "{text}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The validator knows loops: damaged copies of a module with a loop (the light accumulation of `scenes8.sq`, a loop inside a loop) are refused, each for its reason.
#[test]
fn the_validator_refuses_damaged_loops() {
    let dir = common::scratch("gpu-spirv-loops");
    std::fs::create_dir_all(&dir).unwrap();
    let gold = common::root().join("compiler/tests/gpu/spirv");
    let m = words_of(&std::fs::read(gold.join("gpu_tests.scenes8.lights_fs.spv")).unwrap());
    let (s, text) = validate(&dir, "loops.spv", &bytes_of(&m));
    assert_eq!(s, 0, "{text}");
    let refuse = |name: &str, w: &[u32], want: &str| {
        let (status, text) = validate(&dir, name, &bytes_of(w));
        assert!(status != 0 && text.contains(want), "{name}: expected `{want}`, got status {status}: {text}");
    };
    let ins = instructions(&m);
    let lm: Vec<_> = ins.iter().filter(|i| i.1 == 246).collect();
    assert!(lm.len() >= 2, "the module has {} loops", lm.len());
    // The loop merge removed: the branch back to the header goes to a block that is no loop header.
    let mut w = m.clone();
    w.drain(lm[0].0..lm[0].0 + lm[0].2);
    refuse("nomerge.spv", &w, "not a loop header");
    // A merge target that is no block, a continue target that is no block.
    let mut w = m.clone();
    w[lm[0].0 + 1] = 9999;
    refuse("badmerge.spv", &w, "no label of the function");
    let mut w = m.clone();
    w[lm[0].0 + 2] = 9999;
    refuse("badcont.spv", &w, "no label of the function");
    // The continue target and the merge target swapped: the blocks are not in the order header, continue, merge.
    let mut w = m.clone();
    w.swap(lm[0].0 + 1, lm[0].0 + 2);
    refuse("order.spv", &w, "in that order");
    // A phi that takes a value that is never defined.
    let phi = ins.iter().find(|i| i.1 == 245 && i.2 == 7).expect("a loop phi");
    let mut w = m.clone();
    w[phi.0 + 5] = 99_990;
    refuse("phi.spv", &w, "never defined");
    // The back edge removed: the branch that ends the continue block goes to the merge block instead of the header.
    let header = ins.iter().filter(|i| i.1 == 248 && i.0 < lm[0].0).last().map(|i| m[i.0 + 1]).unwrap();
    let back = ins.iter().find(|i| i.1 == 249 && i.0 > lm[0].0 && m[i.0 + 1] == header).expect("a back edge");
    let mut w = m.clone();
    w[back.0 + 1] = m[lm[0].0 + 1];
    refuse("noback.spv", &w, "does not branch back");
    let _ = std::fs::remove_dir_all(&dir);
}

/// Loops (and `break`) in a vertex stage and in a compute stage lower to modules that the structural validator accepts (the scenes' loops are in fragment stages).
#[test]
fn loops_in_vertex_and_compute_stages_are_modules() {
    let dir = common::scratch("gpu-spirv-vc");
    std::fs::create_dir_all(&dir).unwrap();
    let src = "@shader(vertex)
fn vs(v: gpu.VertexIn, b: gpu.Binds) -> gpu.VertexOut {
    var y: F32 = 0.0
    for i in 0..4 {
        y = y + b.f32(0, 0, i)
    }
    gpu.VertexOut { pos: gpu.v4(v.attrs[0].x, y, 0.0, 1.0), v: [v.attrs[1]] }
}

@shader(compute, 8, 1, 1)
fn cs(inv: gpu.ComputeIn, b: gpu.Binds) -> List[gpu.Store] {
    let i = inv.global_id.0
    var s: F32 = 0.0
    var k = 0
    while k <= i {
        if k > 5 {
            break
        }
        s = s + b.f32(0, 0, k)
        k += 1
    }
    [gpu.Store { group: 0, binding: 1, index: i, value: gpu.v4(s, 0.0, 0.0, 1.0) }]
}

fn main() {
}
";
    std::fs::write(dir.join("vc.sq"), src).unwrap();
    let o = common::siq_in(&dir, &["shader", "vc.sq", "-o", "out"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""), "{}", o.stdout);
    common::spirv_val_dir(&dir.join("out"));
    assert!(o.stdout.contains("vs vertex") && o.stdout.contains("cs compute"), "{}", o.stdout);
    for n in ["vs.spv", "cs.spv"] {
        let (status, text) = validate(&dir, n, &std::fs::read(dir.join("out").join(n)).unwrap());
        assert_eq!(status, 0, "{n}: {text}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// The checker (`siq check`) accepts loops (a count that is a value, `while`, `break`, `continue`), `match` on numbers, enums and pairs with guards, an early
/// `return`, a list indexed by a value and written through it, and `discard`; what stays out keeps its code: `loop` and `for` over a collection are `E0497`, a
/// recursion is `E0494`. (The recorded diagnostics of `tests/diag/shader_rules.sq` do not hold these, so that file and its recordings stay as they were.)
#[test]
fn the_checker_accepts_the_forms_that_are_lowered_and_names_what_stays_out() {
    let dir = common::scratch("gpu-check-forms");
    std::fs::create_dir_all(&dir).unwrap();
    let ok = "enum Kind {
    Soft
    Hard
}

@shader
fn ok_kind(i: Int) -> Kind {
    match i {
        0 => Kind.Soft
        _ => Kind.Hard
    }
}

@shader
fn ok_forms(n: Int, k: Int) -> F32 {
    var acc = [0.0, 0.0, 0.0]
    for i in 0..n {
        if i == k {
            continue
        }
        var j = 0
        while j < 3 {
            if j > i {
                break
            }
            acc[j] = acc[j] + 1.0
            j += 1
        }
    }
    if n > 100 {
        return 0.0
    }
    match (ok_kind(k), n) {
        (Kind.Soft, 0) => acc[k % 3]
        (Kind.Hard, m) if m > 2 => acc[0] + acc[2]
        _ => acc[1]
    }
}

@shader(fragment)
fn ok_fs(f: gpu.FragIn, b: gpu.Binds) -> gpu.FragOut {
    let v = ok_forms(f.frag_coord.x.to[Int](), 1)
    if v < 0.5 {
        return gpu.discard()
    }
    gpu.color(gpu.v4(v, v, v, 1.0))
}

fn main() {
}
";
    std::fs::write(dir.join("ok.sq"), ok).unwrap();
    let o = common::siq_in(&dir, &["check", "ok.sq"]);
    assert_eq!((o.status, o.stderr.trim()), (0, "ok"), "{}", o.stdout);
    let o = common::siq_in(&dir, &["shader", "ok.sq", "-o", "out"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""), "{}", o.stdout);
    common::spirv_val_dir(&dir.join("out"));
    let bad = "@shader
fn spins(x: F32) -> F32 {
    var s = x
    loop {
        s = s * 0.5
        if s < 0.01 {
            break
        }
    }
    s
}

@shader
fn forever(n: Int) -> Int {
    if n <= 0 {
        0
    } else {
        forever(n - 1) + 1
    }
}

fn main() {
}
";
    std::fs::write(dir.join("bad.sq"), bad).unwrap();
    let o = common::siq_in(&dir, &["check", "bad.sq"]);
    let text = format!("{}{}", o.stdout, o.stderr);
    assert!(o.status != 0 && text.contains("E0497") && text.contains("E0494"), "{text}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// What the compiler does not lower is an `E0499`, and a resource named by a value is `E0500` (the checker): never a crash and never a module.
#[test]
fn what_is_not_lowered_is_a_diagnostic_and_not_a_crash() {
    let dir = common::scratch("gpu-spirv-diag");
    std::fs::create_dir_all(&dir).unwrap();
    let src = "@shader(fragment)
fn varies(f: gpu.FragIn, b: gpu.Binds) -> gpu.FragOut {
    let k = f.frag_coord.x.to[Int]()
    gpu.color(f.v[k])
}

fn main() {
}
";
    std::fs::write(dir.join("varies.sq"), src).unwrap();
    let o = common::siq_in(&dir, &["shader", "varies.sq", "-o", "out"]);
    let text = format!("{}{}", o.stdout, o.stderr);
    assert!(o.status == 1 && text.contains("E0499") && text.contains("not a constant") && !dir.join("out").exists(), "{text}");
    let src = "@shader(fragment)
fn picks(f: gpu.FragIn, b: gpu.Binds) -> gpu.FragOut {
    let k = if f.front_facing { 1 } else { 2 }
    gpu.color(b.sample(0, 0, k, f.v[0].xy()))
}

fn main() {
}
";
    std::fs::write(dir.join("picks.sq"), src).unwrap();
    let o = common::siq_in(&dir, &["shader", "picks.sq"]);
    let text = format!("{}{}", o.stdout, o.stderr);
    assert!(o.status == 1 && text.contains("E0500"), "{text}");
    // A fragment stage that writes a storage buffer (`mut`): checked, but not lowered (5.9g2d2: only a compute stage writes).
    let src = "struct W { k: F32 }
struct FI { @location(0) c: gpu.Vec4 }
struct FO { @location(0) c: gpu.Vec4 }
@shader(fragment)
fn writes(f: FI, @group(0) @binding(0) mut s: gpu.Storage[W]) -> FO {
    s.items[0].k = 1.0
    FO { c: f.c }
}

fn main() {
}
";
    std::fs::write(dir.join("writes.sq"), src).unwrap();
    let o = common::siq_in(&dir, &["shader", "writes.sq"]);
    let text = format!("{}{}", o.stdout, o.stderr);
    assert!(o.status == 1 && text.contains("E0499") && text.contains("only a compute stage writes"), "{text}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// C43: `Bc1`, `Bc5` and `Bc7` textures on `gpu.soft`: blocks written and read back as they are, texels sampled as the decoder gives them, zero blocks for a texture never written, mips written
/// block by block, and the refusals (a target, `generate_mips`, a copy to a buffer, a wrong size).
#[test]
fn compressed_textures_hold_blocks_and_sample_as_the_decoded_texels_on_the_soft_device() {
    run_tests("src/bc_tests.sq", "gpu-bc");
}

/// C46: texture arrays on `gpu.soft` (`tests/gpu/src/array_tests.sq`): layers written and read alone, the layer of `b.sample_layer` rounded (a half to the even layer) and clamped, NaN as layer 0, a Bc7 array, mip
/// levels by layer, one draw of 16 layers picked per vertex (Rgba8 and Bc7, whole and fractional layers) equal to the picture worked out on the CPU, and every refusal (`GPU110` to `GPU114`).
#[test]
fn texture_arrays_are_written_read_and_sampled_by_layer_on_the_soft_device() {
    run_tests("src/array_tests.sq", "gpu-arrays");
}

/// C47 and C53: `draw_indirect` and `draw_indexed_indirect` on `gpu.soft` (`tests/gpu/src/indirect_tests.sq`): the counts read when the pass runs and clamped to the caps, the refusals (`GPU120`), `write_buffer` of a
/// range, and the overlap of a copy inside one buffer (`GPU061`).
#[test]
fn indirect_draws_and_buffer_ranges_work_on_the_soft_device() {
    run_tests("src/indirect_tests.sq", "gpu-indirect");
}

/// C46: a texture binding is read as an array (`sample_layer`) or as a plain texture (`sample`, `load`), not both (the image type of the module is one or the other); a binding of its own for each is fine,
/// `b.dimensions` works on an array, and the group, binding and sampler of `sample_layer` are literals like those of `sample`.
#[test]
fn a_binding_is_an_array_or_a_plain_texture_in_a_shader() {
    let dir = common::scratch("gpu-array-use");
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::write(dir.join("siq.toml"), "[package]\nname = \"arruse\"\nversion = \"0.1.0\"\nedition = \"2027\"\n").unwrap();
    std::fs::write(dir.join("src/main.sq"), "use pkg.fx\nfn main() {\n}\n").unwrap();
    let stage = |body: &str| format!("@shader(fragment)\npub fn fs(f: gpu.FragIn, b: gpu.Binds) -> gpu.FragOut {{\n{body}\n}}\n");
    let out = dir.join("spv");
    // The same binding as an array and as a plain texture: refused, in either order.
    for body in [
        "    let a = b.sample(0, 0, 1, f.v[0].xy())\n    let c = b.sample_layer(0, 0, 1, f.v[0].xy(), 1.0)\n    gpu.color(a + c)",
        "    let c = b.sample_layer(0, 0, 1, f.v[0].xy(), 1.0)\n    let a = b.load(0, 0, 1, 1)\n    gpu.color(a + c)",
        "    let c = b.sample_layer_level(0, 0, 1, f.v[0].xy(), 1.0, 0.0)\n    let a = b.sample_level(0, 0, 1, f.v[0].xy(), 0.0)\n    gpu.color(a + c)",
    ] {
        std::fs::write(dir.join("src/fx.sq"), stage(body)).unwrap();
        let o = common::siq_in(&dir, &["shader", "-o", &out.to_string_lossy()]);
        assert!(o.status != 0 && o.stderr.contains("read both as an array (`sample_layer`) and as a plain texture"), "{body}: {}{}", o.stdout, o.stderr);
    }
    // Two bindings, one of each, and the size of an array: written, and valid for the structural validator.
    std::fs::write(
        dir.join("src/fx.sq"),
        stage("    let a = b.sample(0, 0, 1, f.v[0].xy())\n    let c = b.sample_layer(0, 2, 1, f.v[0].xy(), f.v[0].z)\n    let d = b.dimensions(0, 2)\n    let e = b.dimensions(0, 0)\n    gpu.color(a + c * d.0.to[F32]() + gpu.v4(e.1.to[F32](), 0.0, 0.0, 0.0))"),
    )
    .unwrap();
    let o = common::siq_in(&dir, &["shader", "-o", &out.to_string_lossy()]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""), "{}", o.stdout);
    common::spirv_val_dir(&out);
    // The binding is a literal.
    std::fs::write(dir.join("src/fx.sq"), stage("    let t = 2\n    gpu.color(b.sample_layer(0, t, 1, f.v[0].xy(), 1.0))")).unwrap();
    let o = common::siq_in(&dir, &["shader", "-o", &out.to_string_lossy()]);
    assert!(o.status != 0 && o.stderr.contains("E0500"), "{}{}", o.stdout, o.stderr);
}
