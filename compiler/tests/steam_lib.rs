//! `std.steam`, the real backend (5.12f, game id C4), against a stand-in for the Steam library: `steam_lib/fake_steam_api.c` exports the flat functions the module
//! calls, with the structures laid out as the public documentation describes them (a C compiler lays them out, so an offset the module reads wrong shows here),
//! raises a session request that the module must accept, and sends every message back. The library is built by the C compiler of the host; without one
//! the test is skipped. Linux on x86-64 and macOS on Apple Silicon (both run by hand with the cross-built program); Windows differs in the library name and the export macro only and was not run.
//! With the real library, see `siq topic steam` (manual check, item 5.12f).
#![cfg(any(all(target_os = "linux", target_arch = "x86_64"), all(target_os = "macos", target_arch = "aarch64")))]

mod common;

use std::path::Path;
use std::process::Command;

const LIB: &str = if cfg!(target_os = "macos") { "libsteam_api.dylib" } else { "libsteam_api.so" };

fn build_library(dir: &Path) -> bool {
    let flags: &[&str] = if cfg!(target_os = "macos") { &["-dynamiclib"] } else { &["-shared", "-fPIC"] };
    ["cc", "gcc", "clang"].into_iter().any(|cc| {
        Command::new(cc).args(flags).args(["-O1", "-w", "-o", LIB, "fake_steam_api.c"]).current_dir(dir).output().is_ok_and(|o| o.status.success())
    })
}

#[test]
fn the_real_backend_talks_to_a_stand_in_library() {
    let src = common::root().join("compiler/tests/steam_lib");
    let dir = common::scratch("steam-lib");
    std::fs::copy(src.join("main.sq"), dir.join("main.sq")).unwrap();
    std::fs::copy(src.join("fake_steam_api.c"), dir.join("fake_steam_api.c")).unwrap();
    if !build_library(&dir) {
        eprintln!("skipped: no C compiler");
        return;
    }
    let exe = dir.join("steam_lib");
    let o = common::siq_in(&dir, &["build", "main.sq", "-o", &exe.to_string_lossy(), "--check-leaks"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    let lib = dir.join(LIB).to_string_lossy().into_owned();
    let ran = common::run_exe(&exe, &[lib.as_str()]);
    assert_eq!((ran.status.code(), common::text(&ran.stderr)), (Some(0), String::new()));
    let want = std::fs::read_to_string(src.join("expected.txt")).unwrap().replace("\r\n", "\n");
    assert_eq!(common::text(&ran.stdout), want);
    // Steam that refuses to start (no client): an error value with Steam's own text.
    let ran = common::run_exe_env(&exe, &[lib.as_str()], &[("FAKE_STEAM_FAIL", std::ffi::OsStr::new("1"))]);
    assert_eq!((ran.status.code(), common::text(&ran.stderr)), (Some(0), String::new()));
    assert_eq!(common::text(&ran.stdout), "open failed: Steam did not start: Steam must be running to play this game (fake)\n");
    let _ = std::fs::remove_dir_all(&dir);
}
