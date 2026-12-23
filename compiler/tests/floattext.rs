//! `Float.show` and `F32.show` (7.35c): the package `tests/floattext` keeps the dragon algorithm the library used before (Steele and White on lists of
//! 32-bit limbs) as the reference and compares its text with the library's for the special values, the neighbours of every power of two and of ten,
//! random bit patterns, uniformly random exponents, subnormals, short decimals and integers; the interpreter and the native code must agree with
//! every case. The table of the library (`float_powers` in `compiler/std/core.sq`) is checked against exact integers by `tests/tools/gen_float_table.py --check`.

mod common;

use std::path::{Path, PathBuf};

fn package(tag: &str) -> PathBuf {
    let dir = common::scratch(tag);
    copy(&common::root().join("compiler/tests/floattext"), &dir);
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

#[test]
fn float_text_agrees_with_the_dragon_reference_on_the_interpreter() {
    let dir = package("floattext-interp");
    let o = common::siq_in(&dir, &["run", "src/check.sq", "--", "40", "16"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""), "{}", o.stdout);
    assert!(o.stdout.contains("checked ") && o.stdout.contains(", 0 differ"), "{}", o.stdout);
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn float_text_agrees_with_the_dragon_reference_natively() {
    let dir = package("floattext-native");
    let exe = dir.join(if cfg!(windows) { "run.exe" } else { "run" });
    let o = common::siq_in(&dir, &["build", "src/check.sq", "-o", &exe.to_string_lossy(), "--check-leaks"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    let ran = common::output_within(std::process::Command::new(&exe).args(["20000", "1"]).current_dir(&dir)).unwrap();
    let out = common::text(&ran.stdout);
    assert_eq!((ran.status.code(), common::text(&ran.stderr)), (Some(0), String::new()), "{out}");
    assert!(out.contains("checked ") && out.contains(", 0 differ"), "{out}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_table_of_float_text_is_the_one_the_script_writes() {
    let script = common::root().join("compiler/tests/tools/gen_float_table.py");
    let py = if cfg!(windows) { "python" } else { "python3" };
    match std::process::Command::new(py).arg(&script).arg("--check").output() {
        Ok(o) => {
            let out = common::text(&o.stdout);
            assert!(o.status.success() && out.contains("table: ok"), "{out}{}", common::text(&o.stderr));
        }
        Err(_) => eprintln!("skipped: no python"),
    }
}
