//! The compiler of record builds itself: the compiler under test compiles `selfhost/` (stage 2) for every
//! target, and stage 2 compiles it again (stage 3) into the same bytes; `bootstrap/bootstrap.sh`
//! (`bootstrap.ps1` on Windows) does the same from a seed and installs the result.

#![cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]

mod common;

use std::path::{Path, PathBuf};
use std::process::Command;

const TARGETS: [&str; 4] = ["windows", "linux", "linux-arm64", "macos"];

fn ext(target: &str) -> &'static str {
    if target == "windows" { ".exe" } else { "" }
}

fn selfhost() -> PathBuf {
    common::root().join("selfhost")
}

/// A turn to build the compiler, given back when dropped. A build takes 1.8 GB, and with more of them at once than fit in the memory the
/// machine swaps (an hour in place of twenty minutes, on one of 6 GB). Linux tells its memory; elsewhere all run at once.
struct Turn;
static FREE: std::sync::OnceLock<(std::sync::Mutex<usize>, std::sync::Condvar)> = std::sync::OnceLock::new();

fn turn() -> Turn {
    let (free, given) = FREE.get_or_init(|| {
        let info = std::fs::read_to_string("/proc/meminfo").unwrap_or_default();
        let kb = info.lines().find_map(|l| l.strip_prefix("MemTotal:")?.trim().strip_suffix(" kB")?.parse::<usize>().ok());
        (std::sync::Mutex::new(kb.map_or(8, |kb| (kb / 2_000_000).max(1))), std::sync::Condvar::new())
    });
    let mut n = given.wait_while(free.lock().unwrap(), |n| *n == 0).unwrap();
    *n -= 1;
    Turn
}

impl Drop for Turn {
    fn drop(&mut self) {
        let (free, given) = FREE.get().unwrap();
        *free.lock().unwrap_or_else(|e| e.into_inner()) += 1;
        given.notify_one();
    }
}

/// `compiler build selfhost -o OUT --target TARGET`.
fn compile_selfhost(compiler: &Path, target: &str, out: &Path) {
    let _turn = turn();
    let run = Command::new(compiler).arg("build").arg(selfhost()).arg("-o").arg(out).arg("--target").arg(target).output().unwrap();
    let text = common::text(&run.stdout) + &common::text(&run.stderr);
    assert!(run.status.success() && text.lines().any(|l| l.starts_with("wrote ")), "{} failed on the selfhost package for {target}:\n{text}", compiler.display());
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(out, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
}

/// Stage 2 of `target`: the compiler under test's build of `selfhost/`, made once per test run, for every target at the same time (a
/// build of the compiler takes tens of seconds and the four are independent).
fn stage2(target: &str) -> PathBuf {
    static DIR: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
    let dir = DIR.get_or_init(|| {
        let dir = common::scratch_shared("stages");
        common::parallel(&TARGETS, |t| compile_selfhost(&common::siq(), t, &dir.join(format!("stage2-{t}{}", ext(t)))));
        dir
    });
    dir.join(format!("stage2-{target}{}", ext(target)))
}

/// Stage 2 for each target, compiled by the compiler under test; stage 3, compiled by stage 2 of this system,
/// must be the same bytes for each. The targets are built at the same time.
#[test]
fn the_compiler_compiles_itself_and_the_result_compiles_itself_to_the_same_bytes() {
    let compiler = stage2(common::host_target());
    let dir = common::scratch("stage3");
    common::parallel(&TARGETS, |target| {
        let stage3 = dir.join(format!("stage3-{target}{}", ext(target)));
        compile_selfhost(&compiler, target, &stage3);
        let (want, got) = (std::fs::read(stage2(target)).unwrap(), std::fs::read(&stage3).unwrap());
        assert!(want == got, "stage 3 for {target} differs from stage 2 (lengths {} and {})", want.len(), got.len());
    });
    let _ = std::fs::remove_dir_all(&dir);
}

/// `bootstrap/bootstrap.sh` (`bootstrap.ps1` on Windows) with the compiler under test as the seed: three stages,
/// stage 2 = stage 3, the result installed where `SIQ_INSTALL` says, the bytes of stage 2.
#[test]
fn the_bootstrap_script_builds_siq_from_a_seed() {
    let root = common::root();
    let install = common::scratch("install");
    let mut cmd = if cfg!(windows) {
        let mut c = Command::new("powershell");
        // Let Windows PowerShell find its own Get-FileHash even when cargo inherited PowerShell 7 modules.
        c.env_remove("PSModulePath");
        c.args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"]).arg(root.join("bootstrap/bootstrap.ps1"));
        c
    } else {
        let mut c = Command::new("sh");
        c.arg(root.join("bootstrap/bootstrap.sh"));
        c
    };
    let siq = common::siq();
    let turn = turn();
    let out = cmd.env("SIQ_SEED", siq).env("SIQ_INSTALL", &install).output().unwrap();
    drop(turn);
    let text = common::text(&out.stdout) + &common::text(&out.stderr);
    assert!(out.status.success(), "{text}");
    assert!(text.contains("stage 2 = stage 3"), "{text}");
    assert_eq!(text.lines().filter(|l| l.starts_with("stage ") && l.contains(": ")).count(), 3, "{text}");
    let installed = install.join(if cfg!(windows) { "siq.exe" } else { "siq" });
    assert!(std::fs::read(&installed).unwrap() == std::fs::read(stage2(common::host_target())).unwrap(), "the installed compiler is not stage 2");
    let _ = std::fs::remove_dir_all(&install);
}
