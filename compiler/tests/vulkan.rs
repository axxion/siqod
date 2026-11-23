//! `std.vulkan` (5.9g3, G3 of `docs/gpu-design.md`): the first Vulkan device. The package `tests/vulkan` is built and run natively. A machine without a Vulkan loader or
//! device (Linux without Mesa's drivers, a Mac) prints `skip: REASON` and the test passes with a note: these tests never fail for want of Vulkan. Where a device exists the
//! program checks what the specification guarantees of every device and submits an empty command buffer to its queue.
#![cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", target_os = "macos")))]

mod common;

use std::path::{Path, PathBuf};

/// A copy of the package in a new directory (the build leaves nothing in the repository).
fn package(tag: &str) -> PathBuf {
    let dir = common::scratch(tag);
    copy(&common::root().join("compiler/tests/vulkan"), &dir);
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

/// The device opens, answers with plausible limits and runs an empty submission, or the machine says why it has none.
#[test]
fn a_vulkan_device_opens_and_its_queue_works_or_the_machine_has_none() {
    let dir = package("vulkan-open");
    let exe = dir.join(if cfg!(windows) { "vk.exe" } else { "vk" });
    let o = common::siq_in(&dir, &["build", "src/main.sq", "-o", &exe.to_string_lossy(), "--check-leaks"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    let ran = common::run_exe(&exe, &[]);
    let out = common::text(&ran.stdout);
    let err = String::from_utf8_lossy(&ran.stderr).into_owned();
    assert_eq!((ran.status.code(), err.as_str()), (Some(0), ""), "{out}");
    if let Some(why) = out.strip_prefix("skip: ") {
        eprintln!("skipped: no usable Vulkan here ({})", why.trim());
    } else {
        assert!(out.starts_with("device: "), "{out}");
        assert!(out.ends_with("queue ok\nclosed\n"), "{out}");
        eprintln!("ran on {}", out.lines().next().unwrap());
    }
    let _ = std::fs::remove_dir_all(&dir);
}
