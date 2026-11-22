//! `std.gpu` (5.9g1, G1 of `docs/gpu-design.md`): the API with its validation on `gpu.null`, and the software device `gpu.soft`. The package
//! `tests/gpu` holds the programs: `src/validate.sq` (error codes), and later the rasteriser's properties and golden scenes. The goldens are
//! checked against the Python mirror of the rasteriser (`tests/gpu/tools`), not against the library: two implementations of the same rules agree to the bit.

mod common;

use std::path::{Path, PathBuf};

/// A copy of the package in a new directory (the build leaves nothing in the repository).
fn package(tag: &str) -> PathBuf {
    let dir = common::scratch(tag);
    copy(&common::root().join("compiler/tests/gpu"), &dir);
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

/// The tests of a file of the package on the interpreter: all pass.
fn run_tests(file: &str, tag: &str) {
    let dir = package(tag);
    let o = common::siq_in(&dir, &["test", file, "--jobs", "4"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""), "{}", o.stdout);
    assert!(o.stdout.contains(" passed, 0 failed"), "{}", o.stdout);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_api_validates_on_a_null_device() {
    run_tests("src/validate.sq", "gpu-validate");
}
