//! `std.vulkan` presenting to a window (5.9g3b): `examples/vulkan_cube` is built, its SPIR-V written by `siq shader`, and it runs a window of its own for 40 frames, drawn straight into the swap chain: the swap chain of the
//! window, a lit cube spinning (drawn straight into its images, no blit; the frames are read back from the swap chain), a resize of the window in the middle (the swap chain is rebuilt and has the new size), the pictures drawn on the device compared with `gpu.soft` at 2/255,
//! and the compositor's picture of the window (`PrintWindow`) checked for the background at the corners and the cube in the middle. A machine without a Vulkan loader, a device that can
//! present, or a desktop (a Linux or macOS machine, a service session, CI) prints `skip: REASON` and the test passes with a note: it never fails for want of Vulkan or a window.
#![cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]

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

/// C45: three labelled spans of draws (`gbuffer`, `light`, `paint`) drawn into the swap chain and into a picture of our own with `d.set_timing(true)`: `end_frame` (`Shown.timings`, the frame two back) and `render`
/// (`d.timings()`) give the milliseconds of each label, and the labels add up to the time from the first to the last command of the frame within 10 percent. Where the queue has no timestamps the line says so.
#[test]
fn labelled_spans_are_timed_on_the_gpu_in_a_window_or_the_machine_has_none() {
    let dir = package("vulkan-cube-timing");
    let exe = dir.join(if cfg!(windows) { "cube.exe" } else { "cube" });
    let o = common::siq_in(&dir, &["build", "src/main.sq", "-o", &exe.to_string_lossy()]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    let spv = dir.join("spv");
    let o = common::siq_in(&dir, &["shader", "-o", &spv.to_string_lossy()]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""), "{}", o.stdout);
    let ran = common::run_exe(&exe, &[&spv.to_string_lossy(), "--timing", "120"]);
    let out = common::text(&ran.stdout);
    let err = String::from_utf8_lossy(&ran.stderr).into_owned();
    assert_eq!((ran.status.code(), err.as_str()), (Some(0), ""), "{out}");
    if let Some(why) = out.strip_prefix("skip: ") {
        eprintln!("skipped: no Vulkan window here ({})", why.trim());
    } else {
        assert!(!out.contains("FAILED") && out.ends_with("closed 0\n"), "{out}");
        let lines: Vec<&str> = out.lines().filter(|l| l.starts_with("64 cubes: ")).collect();
        let timed: Vec<&&str> = lines.iter().filter(|l| l.contains("GPU ms by label")).collect();
        if timed.is_empty() {
            // A queue without timestamps: the lists are empty and the program says so (never an error).
            assert!(lines.iter().any(|l| l.contains("no GPU timings")), "{out}");
        } else {
            // The swap chain and the picture of our own, each with the three labels in order, and the labels are 90 to 100.5 percent of the frame.
            assert_eq!(timed.len(), 2, "{out}");
            for l in timed {
                assert!(l.contains(" gbuffer ") && l.contains(" light ") && l.contains(" paint "), "{l}");
                let pct: f64 = l.split("the labels are ").nth(1).and_then(|r| r.split(' ').next()).and_then(|n| n.parse().ok()).unwrap_or(0.0);
                assert!((90.0..=100.5).contains(&pct), "labels are {pct} percent of the frame: {l}");
            }
        }
        eprintln!("{}", lines.join("\n"));
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// C47: `examples/vulkan_cull` checks as a package, runs headless (2,000,000 instances cut to a tenth by a compute stage and drawn with `render_indirect`, no read-back in the frame) and in a window (`--window`:
/// `end_frame_indirect` into the swap chain; the captured pictures of the frames equal the plain draw of the CPU's list byte for byte and the counter equals the CPU's count). Without a loader, a device that can present or a
/// desktop it prints `skip: REASON` and the test passes with a note.
#[test]
fn the_vulkan_cull_example_draws_with_counts_the_card_wrote_or_the_machine_has_none() {
    let dir = common::scratch("vulkan-cull-run");
    copy(&common::root().join("examples/vulkan_cull"), &dir);
    let o = common::siq_in(&dir, &["check", "src/main.sq"]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    let exe = dir.join(if cfg!(windows) { "cull.exe" } else { "cull" });
    let o = common::siq_in(&dir, &["build", "src/main.sq", "-o", &exe.to_string_lossy()]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    let spv = dir.join("spv");
    let o = common::siq_in(&dir, &["shader", "-o", &spv.to_string_lossy()]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""), "{}", o.stdout);
    common::spirv_val_dir(&spv);
    let ran = common::run_exe(&exe, &[&spv.to_string_lossy(), "20000"]);
    let out = common::text(&ran.stdout);
    let err = String::from_utf8_lossy(&ran.stderr).into_owned();
    assert_eq!((ran.status.code(), err.as_str()), (Some(0), ""), "{out}");
    if let Some(why) = out.strip_prefix("skip: ") {
        eprintln!("skipped: no usable Vulkan here ({})", why.trim());
    } else {
        assert!(out.starts_with("20000 instances, 1896 visible (9 percent): culling ") && out.trim_end().ends_with("no read-back in the loop"), "{out}");
        let ran = common::run_exe(&exe, &[&spv.to_string_lossy(), "--window", "6"]);
        let out = common::text(&ran.stdout);
        let err = String::from_utf8_lossy(&ran.stderr).into_owned();
        assert_eq!((ran.status.code(), err.as_str()), (Some(0), ""), "{out}");
        if let Some(why) = out.strip_prefix("skip: ") {
            eprintln!("skipped: no Vulkan window here ({})", why.trim());
        } else {
            assert!(out.contains("window: 6 frames, 6 shown, counter 20224 of 20224 visible, ") && out.contains(" 0 bytes differ from the plain draw of the CPU's list
") && out.ends_with("window ok
"), "{out}");
            assert!(!out.contains("FAILED"), "{out}");
            eprintln!("ran on a window:
{out}");
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}
