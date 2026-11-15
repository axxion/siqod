//! The compiler of record builds itself: the compiler under test compiles `selfhost/` (stage 2) for every
//! target, and stage 2 compiles it again (stage 3) into the same bytes; `bootstrap/bootstrap.sh`
//! (`bootstrap.ps1` on Windows) does the same from a seed and installs the result.

#![cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", target_os = "macos")))]

mod common;

use std::path::{Path, PathBuf};
use std::process::Command;

const TARGETS: [&str; 4] = ["windows", "linux", "linux-arm64", "macos"];

fn host() -> &'static str {
    if cfg!(windows) {
        "windows"
    } else if cfg!(target_os = "macos") {
        "macos"
    } else {
        "linux"
    }
}

fn ext(target: &str) -> &'static str {
    if target == "windows" { ".exe" } else { "" }
}

fn selfhost() -> PathBuf {
    common::root().join("selfhost")
}

/// `compiler build selfhost -o OUT --target TARGET`.
fn compile_selfhost(compiler: &Path, target: &str, out: &Path) {
    let run = Command::new(compiler).arg("build").arg(selfhost()).arg("-o").arg(out).arg("--target").arg(target).output().unwrap();
    let text = common::text(&run.stdout) + &common::text(&run.stderr);
    assert!(run.status.success() && text.lines().any(|l| l.starts_with("wrote ")), "{} failed on the selfhost package for {target}:\n{text}", compiler.display());
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(out, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
}

/// Stage 2 of `target`: the compiler under test's build of `selfhost/`, made once per test run.
fn stage2(target: &str) -> PathBuf {
    static DIR: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
    static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let dir = DIR.get_or_init(|| common::scratch("stages"));
    let _held = LOCK.lock().unwrap();
    let out = dir.join(format!("stage2-{target}{}", ext(target)));
    if !out.exists() {
        compile_selfhost(&common::siq(), target, &out);
    }
    out
}

/// Stage 2 for each target, compiled by the compiler under test; stage 3, compiled by stage 2 of this system,
/// must be the same bytes for each. About half a minute: a pass over the compiler's own lines takes a few seconds.
#[test]
fn the_compiler_compiles_itself_and_the_result_compiles_itself_to_the_same_bytes() {
    let compiler = stage2(host());
    let dir = common::scratch("stage3");
    for target in TARGETS {
        let stage3 = dir.join(format!("stage3-{target}{}", ext(target)));
        compile_selfhost(&compiler, target, &stage3);
        let (want, got) = (std::fs::read(stage2(target)).unwrap(), std::fs::read(&stage3).unwrap());
        assert!(want == got, "stage 3 for {target} differs from stage 2 (lengths {} and {})", want.len(), got.len());
    }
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
        c.args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"]).arg(root.join("bootstrap/bootstrap.ps1"));
        c
    } else {
        let mut c = Command::new("sh");
        c.arg(root.join("bootstrap/bootstrap.sh"));
        c
    };
    let out = cmd.env("SIQ_SEED", common::siq()).env("SIQ_INSTALL", &install).output().unwrap();
    let text = common::text(&out.stdout) + &common::text(&out.stderr);
    assert!(out.status.success(), "{text}");
    assert!(text.contains("stage 2 = stage 3"), "{text}");
    assert_eq!(text.lines().filter(|l| l.starts_with("stage ") && l.contains(": ")).count(), 3, "{text}");
    let installed = install.join(if cfg!(windows) { "siq.exe" } else { "siq" });
    assert!(std::fs::read(&installed).unwrap() == std::fs::read(stage2(host())).unwrap(), "the installed compiler is not stage 2");
    let _ = std::fs::remove_dir_all(&install);
}

/// The tests of the compiler (`test` blocks in `selfhost/src`) pass on its interpreter.
#[test]
fn the_tests_of_the_compiler_pass() {
    let o = common::siq_in(&selfhost(), &["test"]);
    assert!(o.status == 0 && o.stdout.contains(" 0 failed"), "{}\n{}", o.stdout, o.stderr);
    let passed: usize = o.stdout.lines().find_map(|l| l.strip_suffix(" failed")).and_then(|l| l.split(' ').next()).and_then(|n| n.parse().ok()).unwrap_or(0);
    assert!(passed >= 5, "only {passed} tests ran:\n{}", o.stdout);
}
