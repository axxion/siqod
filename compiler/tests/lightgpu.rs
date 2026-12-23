//! `std.lightgpu` (5.11h1, the GPU counterpart of `std.light`): the package `tests/lightgpu` is built and run natively. A hand-made G-buffer (a ground and walls) is lit 33 ways (noon, shadows, morning, dusk
//! with a fire and fog, night with two lamps, cloud, rain, snow, wet ground in the look `art.flat()`; the pixel look and gouache in the same weathers; `zoom`, `checker`; the snow at other thirds of a second and seeds) by the CPU path (`light.render_serial`), by the shader as closures on `gpu.soft` (every channel within 3 of
//! 255 but for 0.1% of the channels of the pixel and gouache looks, on every target: both are deterministic) and, where a Vulkan device exists, by the same shader as SPIR-V (`siq shader`) on it, compared with `gpu.soft` (within 2 but for 0.2% of the channels), and
//! the time of a frame of 1280 by 720 is printed. A machine without a Vulkan loader or device prints `skip: REASON` for that half and the test passes with a note.
#![cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]

mod common;

use std::path::{Path, PathBuf};

fn package(tag: &str) -> PathBuf {
    let dir = common::scratch(tag);
    copy(&common::root().join("compiler/tests/lightgpu"), &dir);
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

/// The package checks everywhere (`std.vulkan` is native only, but `check` works on every system).
#[test]
fn the_lightgpu_package_checks() {
    let dir = package("lightgpu-check");
    let o = common::siq_in(&dir, &["check", "src/main.sq"]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    let _ = std::fs::remove_dir_all(&dir);
}

/// The shaders are written as SPIR-V and `spirv-val` accepts them where it is installed; the scenes agree on the three devices.
#[test]
fn the_light_shader_agrees_on_the_cpu_path_gpu_soft_and_a_vulkan_device() {
    let dir = package("lightgpu-run");
    let exe = dir.join(if cfg!(windows) { "lg.exe" } else { "lg" });
    let o = common::siq_in(&dir, &["build", "src/main.sq", "-o", &exe.to_string_lossy(), "--check-leaks"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    let spv = dir.join("spv");
    let o = common::siq_in(&dir, &["shader", "-o", &spv.to_string_lossy()]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""), "{}", o.stdout);
    assert!(spv.join("light_vs.spv").exists() && spv.join("light_fs.spv").exists(), "{}", o.stdout);
    common::spirv_val_dir(&spv);
    // Khronos' validation layer, where it is installed as a package, is switched on and may say nothing (as in `vulkan.rs`).
    let layer = ["/usr/share/vulkan/explicit_layer.d", "/etc/vulkan/explicit_layer.d"].iter().any(|d| Path::new(d).join("VkLayer_khronos_validation.json").exists());
    let env: Vec<(&str, &std::ffi::OsStr)> = if layer && std::env::var_os("VK_INSTANCE_LAYERS").is_none() { vec![("VK_INSTANCE_LAYERS", "VK_LAYER_KHRONOS_validation".as_ref())] } else { vec![] };
    let ran = common::run_exe_env(&exe, &[&spv.to_string_lossy()], &env);
    let out = common::text(&ran.stdout);
    let err = String::from_utf8_lossy(&ran.stderr).into_owned();
    assert_eq!((ran.status.code(), err.as_str()), (Some(0), ""), "{out}");
    for scene in [
        "noon plain", "noon shadows", "morning shadows", "dusk fire fog", "night 2 lamps", "cloud", "rain", "snow", "wet", "pixel noon", "pixel dusk fire fog", "pixel rain", "gouache noon", "gouache night 2 lamps",
        "gouache snow", "zoom 3 flat", "zoom 2 pixel", "checker flat", "checker gouache zoom 2", "snow t 1.05", "snow t 30", "snow seed 11",
    ] {
        assert!(out.lines().any(|l| l.starts_with(&format!("soft vs cpu {scene}:"))), "{scene} missing: {out}");
    }
    assert!(out.contains("soft ok\n"), "{out}");
    // C40: 1, 16, 17, 64, 256 and 300 lights, lights on tile borders, radius 0, overlapping: the shader (tiles of 32 by 32 pixels) against the CPU path, which has none
    for scene in ["lamps 0", "lamps 1", "lamps 16", "lamps 17", "lamps 64", "lamps 256", "lamps 300 (256 lit)", "lamp 17 only", "lamps on tile borders", "lamps odd (radius 0, partly off the frame)", "lamps 30 on one place", "lamps 40 no shadows"] {
        assert!(out.lines().any(|l| l.starts_with(&format!("soft vs cpu {scene}:"))), "{scene} missing: {out}");
    }
    assert!(out.contains("lamps ok\n") && !out.contains("FAILED"), "{out}");
    if out.contains("skip: ") {
        eprintln!("skipped the device half: {}", out.lines().find(|l| l.starts_with("skip: ")).unwrap());
    } else {
        assert!(!out.contains("VUID-") && !out.contains("Validation Error") && !out.contains("Validation Warning"), "the validation layer says: {out}");
        assert!(out.ends_with("lightgpu ok\n"), "{out}");
        // C38: a G-buffer that is in images on the card is lit with no copy through the host, byte for byte as `upload` + `render` do (the depth as bytes, as R32F and as Depth32F through a `DepthMap`; a mat image never
        // written reads as zeros; a wrong size and a wrong format are errors), and the time of a frame of 1920 by 1080 is printed for both paths.
        assert!(out.lines().any(|l| l.starts_with("render_images: 28 scenes (3 zoomed) byte-identical to upload + render")), "render_images scenes missing: {out}");
        assert!(out.lines().any(|l| l.starts_with("render_images: depth as R32F (codes) and as Depth32F") && l.contains("0 and 0 bytes differ")), "float depth missing: {out}");
        assert!(out.lines().any(|l| l == "render_images: a mat image never written reads as zeros: 0 bytes differ"), "blank mat missing: {out}");
        assert!(out.lines().any(|l| l.starts_with("1920x1080 noon shadows: render_images ")), "1080p time missing: {out}");
        assert!(out.contains("images ok\n"), "{out}");
        // C45: the lighting pass is labelled `light` in the GPU timings (or the queue has no timestamps and the list is empty).
        assert!(out.lines().any(|l| l.starts_with("render_images: GPU timings of the lighting pass: labels ")), "timing label missing: {out}");
        assert!(out.contains("lamps device ok\n") && out.lines().any(|l| l.starts_with("vulkan vs soft lamps 256:")) && out.lines().any(|l| l.starts_with("1920x1080 scale 48.0 64 lights:")), "lamps on the device missing: {out}");
        eprintln!("{}", out.lines().filter(|l| l.starts_with("device: ") || l.starts_with("vulkan vs soft") || l.starts_with("1280x720") || l.starts_with("1920x1080") || l.starts_with("render_images")).collect::<Vec<_>>().join("\n"));
    }
    let _ = std::fs::remove_dir_all(&dir);
}
