//! `std.vulkan` presenting to a window (5.9g3b): `examples/vulkan_cube` is built, its SPIR-V written by `siq shader`, and it runs a window of its own for 40 frames, drawn straight into the swap chain: the swap chain of the
//! window, a lit cube spinning (drawn straight into its images, no blit; the frames are read back from the swap chain), a resize of the window in the middle (the swap chain is rebuilt and has the new size), the pictures drawn on the device compared with `gpu.soft` at 2/255,
//! and the compositor's picture of the window (`PrintWindow`) checked for the background at the corners and the cube in the middle. A machine without a Vulkan loader, a device that can
//! present, or a desktop (a Linux or macOS machine, a service session, CI) prints `skip: REASON` and the test passes with a note: it never fails for want of Vulkan or a window.
#![cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", target_os = "macos")))]

mod common;

use std::path::{Path, PathBuf};

fn package(tag: &str) -> PathBuf {
    let dir = common::scratch(tag);
    copy(&common::root().join("examples/vulkan_cube"), &dir);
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

/// The example checks as a package everywhere (the module `vulkan` and `window` are native only, but `check` works on every system).
#[test]
fn the_vulkan_cube_checks_as_a_package() {
    let dir = package("vulkan-cube-check");
    for file in ["src/main.sq"] {
        let o = common::siq_in(&dir, &["check", file]);
        assert_eq!(o.status, 0, "{file}: {}{}", o.stdout, o.stderr);
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_cube_spins_in_a_window_on_vulkan_or_the_machine_has_none() {
    // Not built with `--check-leaks`: where the program skips (no loader, no presentation off Windows) it has opened a window and leaves without a `frame_loop`, which keeps the state of the
    // window alive (a closed window leaves nothing: `window.rs`). The device is opened before `gpu.soft` starts its threads, which failed (`cannot start a thread`) while the runtime refused a
    // thread-local index of 64 or more, as the driver's DLLs make it.
    let dir = package("vulkan-cube-run");
    let exe = dir.join(if cfg!(windows) { "cube.exe" } else { "cube" });
    let o = common::siq_in(&dir, &["build", "src/main.sq", "-o", &exe.to_string_lossy()]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    let spv = dir.join("spv");
    let o = common::siq_in(&dir, &["shader", "-o", &spv.to_string_lossy()]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""), "{}", o.stdout);
    // The modules of the example `examples/vulkan_cube` (a copy of the package) are Khronos' `spirv-val`'s to accept too, where it is installed.
    common::spirv_val_dir(&spv);
    let ran = common::run_exe(&exe, &[&spv.to_string_lossy(), "--auto", "40"]);
    let out = common::text(&ran.stdout);
    let err = String::from_utf8_lossy(&ran.stderr).into_owned();
    assert_eq!((ran.status.code(), err.as_str()), (Some(0), ""), "{out}");
    if let Some(why) = out.strip_prefix("skip: ") {
        eprintln!("skipped: no Vulkan window here ({})", why.trim());
    } else {
        assert!(out.starts_with("device: "), "{out}");
        assert!(out.contains("swapchain: ") && out.contains("window ok\n") && out.ends_with("closed 0\n"), "{out}");
        assert!(!out.contains("FAILED"), "{out}");
        assert!(out.contains("shown ") && out.contains("swap chain rebuilt "), "{out}");
        eprintln!("ran on {}\n{}", out.lines().next().unwrap(), out.lines().skip(2).collect::<Vec<_>>().join("\n"));
    }
    let _ = std::fs::remove_dir_all(&dir);
}
