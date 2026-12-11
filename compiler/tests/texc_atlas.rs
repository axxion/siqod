//! `std.texc` on a card (C43): `examples/texc_atlas` makes an atlas and a normal map, encodes them to BC7 and BC5 on all the cores, writes them to `std.vulkan` images, samples them with a shader
//! on a full-screen triangle and compares the picture with the source (the card decodes the blocks), reads the Bc7 image back (the blocks written, decoded here) and prints PSNRs. A machine without a
//! Vulkan loader or device (or one that cannot sample BC) prints what it encoded and `skip: REASON`: the test passes with a note, it never fails for want of Vulkan.
#![cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", target_os = "macos")))]

mod common;

use std::path::{Path, PathBuf};

fn package(tag: &str) -> PathBuf {
    let dir = common::scratch(tag);
    copy(&common::root().join("examples/texc_atlas"), &dir);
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

/// The PSNR in a line `... N.NN dB ...` after `key`.
fn db_after(line: &str, key: &str) -> f64 {
    let rest = &line[line.find(key).unwrap_or_else(|| panic!("`{key}` missing in `{line}`")) + key.len()..];
    rest.trim_start().split(' ').next().unwrap().parse().unwrap()
}

#[test]
fn an_atlas_is_encoded_sampled_on_the_card_and_read_back_or_the_machine_has_no_card() {
    let dir = package("texc-atlas");
    let exe = dir.join(if cfg!(windows) { "atlas.exe" } else { "atlas" });
    let o = common::siq_in(&dir, &["build", "src/main.sq", "-o", &exe.to_string_lossy()]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    let spv = dir.join("spv");
    let o = common::siq_in(&dir, &["shader", "-o", &spv.to_string_lossy()]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""), "{}", o.stdout);
    common::spirv_val_dir(&spv);
    // The validation layer, where it is installed as a package (Linux), is switched on and may say nothing.
    let layer = ["/usr/share/vulkan/explicit_layer.d", "/etc/vulkan/explicit_layer.d"].iter().any(|d| Path::new(d).join("VkLayer_khronos_validation.json").exists());
    let env: Vec<(&str, &std::ffi::OsStr)> = if layer && std::env::var_os("VK_INSTANCE_LAYERS").is_none() { vec![("VK_INSTANCE_LAYERS", "VK_LAYER_KHRONOS_validation".as_ref())] } else { vec![] };
    let ran = common::run_exe_env(&exe, &[&spv.to_string_lossy()], &env);
    let out = common::text(&ran.stdout);
    let err = String::from_utf8_lossy(&ran.stderr).into_owned();
    assert_eq!((ran.status.code(), err.as_str()), (Some(0), ""), "{out}");
    assert!(out.starts_with("atlas 1024x256: 1048576 bytes as Rgba8\n"), "{out}");
    let l: Vec<&str> = out.lines().collect();
    // a quarter of the memory, the 40 dB the encoder reaches on this atlas
    assert!(l[1].starts_with("bc7: 262144 bytes, a quarter of Rgba8 (25%), encoded in ") && l[1].contains("bc5: 262144 bytes in "), "{out}");
    assert!(db_after(l[2], "bc7 decoded here:") > 40.0 && db_after(l[2], "dB; bc5:") > 40.0, "{out}");
    if let Some(why) = l[3].strip_prefix("skip: ") {
        eprintln!("skipped: no Vulkan with BC here ({why})");
    } else {
        assert!(l[3].starts_with("device: "), "{out}");
        assert!(!out.contains("VUID-") && !out.contains("Validation Error") && !out.contains("Validation Warning") && !out.contains("FAILED"), "{out}");
        assert!(db_after(l[4], "bc7 sampled on the card:") > 40.0, "{out}");
        assert!(l[5].starts_with("bc5 sampled on the card: ") && l[5].ends_with("z = 0 and w = 1: true") && db_after(l[5], "bc5 sampled on the card:") > 40.0, "{out}");
        assert!(l[6].contains("the blocks written: true"), "{out}");
        assert_eq!(l[7], "atlas ok", "{out}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}
