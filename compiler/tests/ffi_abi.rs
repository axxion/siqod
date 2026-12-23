//! `@layout(c)` structs by value (5.6c5d): a bounded sample of the differential test. `tests/ffi_abi/gen.py` writes, from a seed,
//! random struct shapes (one to five fields of every scalar kind, nested structs, C arrays, 1 to 40 bytes) and functions that
//! take and return them after 0 to 10 other arguments, in C (the library) and in Siqod (the program that calls it and,
//! as `@export(c)` functions, is called by it); both sides fold every field into a number and the program compares
//! them with numbers Python computed. The samples here are 40 cases of each kind (`sample_posix.*` through `dlopen`,
//! `sample_win.*` through `LoadLibraryA` and a DLL named by `@link`); thousands are run by hand with `gen.py`
//! (see the log of 5.6c5d in `docs/tasks.md`). The C library is built by the C compiler of the host (`cl`, `gcc`, `clang`);
//! without one the test is skipped.
#![cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]

mod common;

use std::path::{Path, PathBuf};
use std::process::Command;

/// Build `abi.c` of `dir` as a shared library named `lib` in it; `false` when the host has no C compiler.
fn build_library(dir: &Path, lib: &str) -> bool {
    let ok = |o: std::io::Result<std::process::Output>| o.is_ok_and(|o| o.status.success());
    if cfg!(windows) {
        if ok(Command::new("cl").args(["/nologo", "/LD", "/O1", &format!("/Fe:{lib}"), "abi.c"]).current_dir(dir).output()) {
            return true;
        }
        let mut roots = vec![];
        for var in ["ProgramFiles(x86)", "ProgramFiles"] {
            if let Ok(p) = std::env::var(var) {
                for year in ["2022", "2019", "2017"] {
                    for edition in ["BuildTools", "Community", "Professional", "Enterprise"] {
                        roots.push(PathBuf::from(&p).join("Microsoft Visual Studio").join(year).join(edition).join(r"VC\Auxiliary\Build\vcvars64.bat"));
                    }
                }
            }
        }
        if let Some(vc) = roots.into_iter().find(|p| p.exists()) {
            let _ = &vc;
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                let line = format!("call \"{}\" >nul 2>&1 && cl /nologo /LD /O1 /Fe:{lib} abi.c", vc.display());
                if ok(Command::new("cmd").arg("/C").raw_arg(format!("\"{line}\"")).current_dir(dir).output()) {
                    return true;
                }
            }
        }
        return ["gcc", "clang"].into_iter().any(|cc| ok(Command::new(cc).args(["-shared", "-O1", "-w", "-o", lib, "abi.c"]).current_dir(dir).output()));
    }
    let pic: &[&str] = if cfg!(target_os = "macos") { &[] } else { &["-fPIC"] };
    ["cc", "gcc", "clang"].into_iter().any(|cc| ok(Command::new(cc).args(["-shared", "-O1", "-w"]).args(pic).args(["-o", lib, "abi.c"]).current_dir(dir).output()))
}

/// The 40 cases of the sample for this host, in both directions, with leak checks.
#[test]
fn structs_cross_the_c_convention_by_value() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/ffi_abi");
    let (name, lib) = if cfg!(windows) {
        ("sample_win", "abi.dll")
    } else if cfg!(target_os = "macos") {
        ("sample_posix", "libabi.dylib")
    } else {
        ("sample_posix", "libabi.so")
    };
    let work = common::scratch("ffi-abi");
    std::fs::copy(root.join(format!("{name}.c")), work.join("abi.c")).unwrap();
    if !build_library(&work, lib) {
        eprintln!("skipped: no C compiler");
        let _ = std::fs::remove_dir_all(&work);
        return;
    }
    let src = std::fs::read_to_string(root.join(format!("{name}.sq"))).unwrap();
    let exe = common::build_exe("ffi-abi", &src, &["--check-leaks"]).unwrap_or_else(|e| panic!("{e}"));
    let dir = exe.parent().unwrap().to_path_buf();
    // The DLL goes beside the program (`@link("abi")` finds it there); the library of the other systems is named by the environment.
    std::fs::copy(work.join(lib), dir.join(lib)).unwrap();
    let mut run = Command::new(&exe);
    run.current_dir(&dir).env("SIQ_ABI_LIB", dir.join(lib));
    if cfg!(target_os = "linux") {
        // `sample_posix` has no plain `extern` functions: the library comes in through `dlopen` only.
        run.env_remove("LD_PRELOAD");
    }
    let out = common::output_within(&mut run).unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(&work);
    assert_eq!((out.status.code(), common::text(&out.stdout).as_str()), (Some(0), "ok 40\n"), "{}", common::text(&out.stderr));
}

/// `NSMakeRect`-shaped calls (macOS): `CGRect` (four doubles, in vector registers both ways), `CGPoint` and `NSRange` (two
/// words) by value into CoreGraphics and Foundation.
#[cfg(target_os = "macos")]
#[test]
fn core_graphics_takes_rects_by_value() {
    let src = include_str!("standalone/cgrect_by_value.sq");
    let exe = common::build_exe("cgrect", src, &["--check-leaks"]).unwrap_or_else(|e| panic!("{e}"));
    let out = common::run_exe(&exe, &[]);
    let _ = std::fs::remove_dir_all(exe.parent().unwrap());
    assert_eq!(out.status.code(), Some(0), "{}", common::text(&out.stderr));
    assert_eq!(common::text(&out.stdout), include_str!("standalone/cgrect_by_value.out"));
}
