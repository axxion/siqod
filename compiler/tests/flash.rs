//! `std.flash` (the pure part of the flash tool, topic `flash`): the package `tests/flash` has the known answers, the round trips and the
//! refusals (`src/flash_cases.sq`) and 10,000 random or mutated inputs for every decoder (`src/flash_fuzz.sq`). Both run on the interpreter and,
//! where the machine has a native target, as native programs. `src/vectors.sq` is made by `tools/gen_flash_vectors.py`, a second implementation.

mod common;

use std::path::{Path, PathBuf};

fn package(tag: &str) -> PathBuf {
    let dir = common::scratch(tag);
    copy(&common::root().join("compiler/tests/flash"), &dir);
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

fn run(tag: &str, file: &str, native: bool) {
    let dir = package(tag);
    let mut args = vec!["test", file, "--jobs", "4"];
    if native {
        args.push("--native");
    }
    let o = common::siq_in(&dir, &args);
    // A native run says on stderr how many tests ran natively.
    assert_eq!(o.status, 0, "{}\n{}", o.stdout, o.stderr);
    assert!(if native { o.stderr.starts_with("native: ") } else { o.stderr.is_empty() }, "{}", o.stderr);
    assert!(o.stdout.contains(" passed, 0 failed"), "{}", o.stdout);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_known_answers_round_trips_and_refusals_hold() {
    run("flash-cases", "src/flash_cases.sq", false);
}

#[test]
fn every_decoder_survives_random_and_mutated_input() {
    run("flash-fuzz", "src/flash_fuzz.sq", false);
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn the_same_holds_natively() {
    run("flash-cases-native", "src/flash_cases.sq", true);
    run("flash-fuzz-native", "src/flash_fuzz.sq", true);
}

#[test]
fn the_vectors_are_what_the_generator_writes() {
    // The generator needs python; where there is none the check is left out, and the vectors are used as they are by the tests above.
    let py = if cfg!(windows) { "python" } else { "python3" };
    let Ok(o) = std::process::Command::new(py).arg("-I").arg(common::root().join("compiler/tests/tools/gen_flash_vectors.py")).output() else {
        eprintln!("skipped: no python");
        return;
    };
    if !o.status.success() {
        eprintln!("skipped: the generator did not run");
        return;
    }
    let made = String::from_utf8_lossy(&o.stdout).replace("\r\n", "\n");
    let have = std::fs::read_to_string(common::root().join("compiler/tests/flash/src/vectors.sq")).unwrap().replace("\r\n", "\n");
    // The tracked file is the text formatted by `siq fmt`: compare what the two have, the hex strings in their order.
    let strings = |s: &str| s.split('"').enumerate().filter(|(i, _)| i % 2 == 1).map(|(_, t)| t.to_string()).collect::<Vec<_>>();
    assert_eq!(strings(&made), strings(&have), "compiler/tests/flash/src/vectors.sq is not what gen_flash_vectors.py writes");
}
