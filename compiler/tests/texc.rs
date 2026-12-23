//! `std.texc` (C43): the package `tests/texc` decodes blocks built by hand from the layout (BC1's four and three colours, BC4's two modes, a mode 6 block, a flat block of each of the
//! eight BC7 modes, the reserved mode, a rotation, a partition), encodes procedural textures in BC7 (three qualities), BC1 and BC5 and prints the PSNR of the round trip, the bytes of
//! small encodes as CRC-32, sizes at edge cases (1x1 to 17x1), alpha, mip chains. `expected.txt` holds the lines: the same on the interpreter and natively for 1, 2, 8 and the default
//! number of threads (the encoders cut the work by rows of blocks and never by threads). The decoders agree with a card's on random blocks of every mode (`tests/vulkan/src/bc.sq`).

mod common;

use std::path::{Path, PathBuf};
use std::process::Command;

fn package(tag: &str) -> PathBuf {
    let dir = common::scratch(tag);
    copy(&common::root().join("compiler/tests/texc"), &dir);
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

fn assert_lines(out: &str, what: &str) {
    let want = std::fs::read_to_string(common::root().join("compiler/tests/texc/expected.txt")).unwrap().replace("\r\n", "\n");
    assert_eq!(out.replace("\r\n", "\n"), want, "{what}: the lines differ from tests/texc/expected.txt");
}

#[test]
fn the_blocks_are_the_same_on_the_interpreter() {
    let dir = package("texc-interp");
    let o = common::siq_in(&dir, &["run", "src/main.sq"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""));
    assert_lines(&o.stdout, "interpreter");
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn the_blocks_are_the_same_natively_for_every_number_of_threads() {
    let dir = package("texc-native");
    let exe = dir.join(if cfg!(windows) { "texc_check.exe" } else { "texc_check" });
    let o = common::siq_in(&dir, &["build", "src/main.sq", "-o", &exe.to_string_lossy(), "--check-leaks"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    for threads in ["1", "2", "8"] {
        let ran = common::output_within(Command::new(&exe).env("SIQ_THREADS", threads)).unwrap();
        assert_eq!((ran.status.code(), String::from_utf8_lossy(&ran.stderr).into_owned()), (Some(0), String::new()), "{threads} threads");
        assert_lines(&common::text(&ran.stdout), &format!("native, {threads} threads"));
    }
    let ran = common::output_within(&mut Command::new(&exe)).unwrap();
    assert_eq!((ran.status.code(), String::from_utf8_lossy(&ran.stderr).into_owned()), (Some(0), String::new()), "default threads");
    assert_lines(&common::text(&ran.stdout), "native, default threads");
    let _ = std::fs::remove_dir_all(&dir);
}
