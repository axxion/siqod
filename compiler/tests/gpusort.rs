//! `std.gpusort` on a card (C48): `examples/gpusort` sorts 262,144 splats by depth (the key is the bits of the depth, the value the splat) with the library's five compute stages as SPIR-V written by `siq shader`,
//! and checks the order against the CPU reference. A machine without a Vulkan loader or device sorts 300 splats on `gpu.soft` and says `skip: REASON`: the test passes with a note, it never fails for want of Vulkan.
//! `examples/half_pack.sq` (packed half floats in a compute stage on `gpu.soft`) is run too.
#![cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]

mod common;

use std::path::{Path, PathBuf};

fn package(tag: &str) -> PathBuf {
    let dir = common::scratch(tag);
    copy(&common::root().join("examples/gpusort"), &dir);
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

#[test]
fn splats_are_sorted_by_depth_on_the_card_or_on_the_soft_device_where_there_is_none() {
    let dir = package("gpusort-example");
    let exe = dir.join(if cfg!(windows) { "sorter.exe" } else { "sorter" });
    let o = common::siq_in(&dir, &["build", "src/main.sq", "-o", &exe.to_string_lossy()]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    // The modules of the library's stages come out of a program that only uses `std.gpusort`: five of them, valid.
    let spv = dir.join("spv");
    let o = common::siq_in(&dir, &["shader", "-o", &spv.to_string_lossy()]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""), "{}", o.stdout);
    for name in ["radix_count", "scan_blocks", "scan_sums", "scan_add", "radix_scatter"] {
        assert!(o.stdout.contains(&format!("gpusort.{name} compute ")), "{name} missing: {}", o.stdout);
        assert!(spv.join(format!("gpusort.{name}.spv")).is_file(), "{name}");
    }
    common::spirv_val_dir(&spv);
    let layer = ["/usr/share/vulkan/explicit_layer.d", "/etc/vulkan/explicit_layer.d"].iter().any(|d| Path::new(d).join("VkLayer_khronos_validation.json").exists());
    let env: Vec<(&str, &std::ffi::OsStr)> = if layer && std::env::var_os("VK_INSTANCE_LAYERS").is_none() { vec![("VK_INSTANCE_LAYERS", "VK_LAYER_KHRONOS_validation".as_ref())] } else { vec![] };
    let ran = common::run_exe_env(&exe, &[&spv.to_string_lossy()], &env);
    let out = common::text(&ran.stdout);
    let err = String::from_utf8_lossy(&ran.stderr).into_owned();
    assert_eq!((ran.status.code(), err.as_str()), (Some(0), ""), "{out}");
    let l: Vec<&str> = out.lines().collect();
    assert_eq!(l[0], "sorting 262144 splats by depth (the key is the bits of the depth, the value the splat)", "{out}");
    assert_eq!(l[1], "reference: 262144 pairs sorted on the CPU", "{out}");
    if let Some(why) = l[2].strip_prefix("skip: ") {
        eprintln!("skipped: no Vulkan here ({why})");
        assert_eq!(l[3], "soft: 300 splats, near to far true, equal to the reference: true", "{out}");
    } else {
        assert!(l[2].starts_with("device: "), "{out}");
        assert!(!out.contains("VUID-") && !out.contains("Validation Error") && !out.contains("Validation Warning") && !out.contains("FAILED"), "{out}");
        assert!(l[3].starts_with("card: 262144 splats near to far true, ") && l[3].ends_with("equal to the reference: true"), "{out}");
    }
    assert_eq!(*l.last().unwrap(), "gpusort ok", "{out}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// `examples/half_pack.sq`: four colours packed with `gpu.pack_half2` on the CPU, unpacked by a compute stage on `gpu.soft`, and the words and floats printed.
#[test]
fn packed_half_floats_are_unpacked_by_a_compute_stage_on_the_soft_device() {
    let dir = common::root().join("examples");
    let o = common::siq_in(&dir, &["run", "half_pack.sq"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""), "{}", o.stdout);
    let want = "38003c00 3c003400: 1.0 0.5 0.25 1.0  (from 1.0 0.5 0.25 1.0)
2e660000 38004100: 0.0 0.099975586 2.5 0.5  (from 0.0 0.1 2.5 0.5)
39563554 3c00: 0.3330078 0.6669922 1.0 0.0  (from 0.333 0.667 1.0 0.0)
7bffb800 3b3303ff: -0.5 65504.0 6.097555e-5 0.89990234  (from -0.5 65504.0 6.1e-5 0.9)
";
    assert_eq!(o.stdout, want);
}
