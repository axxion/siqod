//! 9.714: the register probe of the C calls on AArch64 (`tests/regs_probe/`): the registers x19-x29 and the low halves of d8-d15 that AAPCS64 asks a callee to
//! keep, across a call from Siqod into C and across a call from C back into Siqod (`@export(c)`). `regs_probe.c` has the two C functions in assembly, `regs_probe.sq`
//! the Siqod side; it prints `ok` for each case and `bad 0` at the end. Where it runs: on an AArch64 Linux host or under `qemu-aarch64` with an AArch64 C library
//! (the C side is built by the cross compiler `aarch64-linux-gnu-gcc`) for `--target linux-arm64`, and natively on macOS on Apple silicon for the host target.
//! RISC-V has no C calls (a static image: `E0218` for `extern "c"`), so there is no counterpart for `s0-s11` and `fs0-fs11`.

#![cfg(any(target_os = "linux", target_os = "macos"))]

mod common;

use std::path::{Path, PathBuf};
use std::process::Command;

const SRC: &str = include_str!("regs_probe/regs_probe.sq");
const WANT: &str = include_str!("regs_probe/regs_probe.out");
const SYSROOT: &str = "/usr/aarch64-linux-gnu";

fn lf(s: &str) -> String {
    s.replace("\r\n", "\n")
}

fn c_source() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/regs_probe/regs_probe.c")
}

fn run_ok(c: &mut Command, what: &str) -> std::process::Output {
    let out = common::output_within(c).unwrap_or_else(|e| panic!("{what}: {e}"));
    assert!(out.status.success(), "{what}: {}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    out
}

#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
#[test]
fn the_callee_saved_registers_survive_calls_into_c_and_back_on_the_mac() {
    let dir = common::scratch("regs-probe");
    let lib = dir.join("libregsprobe.dylib");
    run_ok(Command::new("cc").args(["-dynamiclib", "-o"]).arg(&lib).arg(c_source()), "cc");
    let exe = common::build_exe("regs-probe", &lf(SRC), &["--check-leaks"]).unwrap_or_else(|e| panic!("{e}"));
    let out = common::output_within(Command::new(&exe).env("SIQ_PROBE_LIB", &lib)).unwrap();
    let _ = std::fs::remove_dir_all(exe.parent().unwrap());
    assert_eq!((out.status.code(), lf(&String::from_utf8_lossy(&out.stdout))), (Some(0), lf(WANT)), "{}", String::from_utf8_lossy(&out.stderr));
}

/// An AArch64 Linux host runs the image itself, another Linux host through qemu with the C library of the cross toolchain.
#[cfg(target_os = "linux")]
#[test]
fn the_callee_saved_registers_survive_calls_into_c_and_back_on_linux_arm64() {
    let native = cfg!(target_arch = "aarch64");
    let runner: Vec<String> = if native {
        vec![]
    } else {
        let Some(q) = ["qemu-aarch64-static", "qemu-aarch64"].into_iter().find(|q| Command::new(q).arg("--version").output().is_ok_and(|o| o.status.success())) else {
            eprintln!("regs_probe: no qemu-aarch64, not run");
            return;
        };
        if !Path::new(SYSROOT).join("lib/ld-linux-aarch64.so.1").exists() {
            eprintln!("regs_probe: no AArch64 C library under {SYSROOT}, not run");
            return;
        }
        vec![q.to_string(), "-L".to_string(), SYSROOT.to_string()]
    };
    let cc = if native { "cc" } else { "aarch64-linux-gnu-gcc" };
    if !Command::new(cc).arg("--version").output().is_ok_and(|o| o.status.success()) {
        eprintln!("regs_probe: no `{cc}`, not run");
        return;
    }
    let dir = common::scratch("regs-probe");
    let lib = dir.join("libregsprobe.so");
    run_ok(Command::new(cc).args(["-shared", "-fPIC", "-o"]).arg(&lib).arg(c_source()), cc);
    let image = common::build_target_with("regs_probe.sq", &lf(SRC), "linux-arm64", &["--check-leaks"]).expect("the probe checks").unwrap_or_else(|e| panic!("{e:?}"));
    let exe = dir.join("regs_probe");
    std::fs::write(&exe, &image).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let mut c = match runner.split_first() {
        None => Command::new(&exe),
        Some((q, rest)) => {
            let mut c = Command::new(q);
            c.args(rest).arg("-E").arg(format!("SIQ_PROBE_LIB={}", lib.display())).arg(&exe);
            c
        }
    };
    c.env("SIQ_PROBE_LIB", &lib).current_dir(&dir);
    // Linux refuses to run a file another process still holds open for writing: ask again.
    let mut out = None;
    for _ in 0..50 {
        match common::output_within(&mut c) {
            Err(e) if e.kind() == std::io::ErrorKind::ExecutableFileBusy => std::thread::sleep(std::time::Duration::from_millis(20)),
            r => {
                out = Some(r.unwrap());
                break;
            }
        }
    }
    let out = out.expect("the probe starts");
    assert_eq!((out.status.code(), lf(&String::from_utf8_lossy(&out.stdout))), (Some(0), lf(WANT)), "{}", String::from_utf8_lossy(&out.stderr));
}
