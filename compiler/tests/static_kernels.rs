//! The 32 kernels of `bench/perf/static_kernels` (9.889), each written twice (`NN_name.sq` and `NN_name.rs`) for the static comparison of
//! `bench/perf/static_gap.py`, which counts the instructions of the hot loop and times nothing. A count means something only when the two
//! programs compute the same thing, so every kernel prints a checksum and `expected.txt` holds the line of the Rust program (compiled by
//! the host's `rustc -O` when the file was made; the interpreter agreed with it on all 32). This test runs each `.sq` on the interpreter
//! and as native code with the default switches and with every speed switch the tool compares (`SIQ_VECX`, `SIQ_TAIL`, `SIQ_IV`,
//! `--flat-lists`), so a switch that changes a result is found here and not in a table of counts.

#![cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]

mod common;

use std::path::PathBuf;
use std::process::Command;

fn dir() -> PathBuf {
    common::root().join("bench/perf/static_kernels")
}

fn expected() -> Vec<(String, String)> {
    let text = std::fs::read_to_string(dir().join("expected.txt")).unwrap().replace("\r\n", "\n");
    text.lines().map(|l| {
        let (name, v) = l.split_once(' ').unwrap_or_else(|| panic!("expected.txt: `{l}`"));
        (name.to_string(), v.to_string())
    }).collect()
}

#[test]
fn every_kernel_has_both_programs_and_a_checksum() {
    let want = expected();
    assert_eq!(want.len(), 32, "{} kernels in expected.txt", want.len());
    let mut names: Vec<String> = std::fs::read_dir(dir()).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().to_string()).filter(|n| n.ends_with(".sq")).map(|n| n.trim_end_matches(".sq").to_string()).collect();
    names.sort();
    let listed: Vec<String> = want.iter().map(|(n, _)| n.clone()).collect();
    assert_eq!(names, listed, "the `.sq` files and expected.txt differ");
    for n in &names {
        assert!(dir().join(format!("{n}.rs")).is_file(), "{n}: no Rust partner");
    }
}

#[test]
fn the_kernels_print_the_checksum_of_the_rust_program_on_the_interpreter() {
    let want = expected();
    let dir = dir();
    let bad: Vec<String> = common::parallel(&want, |(name, v)| {
        let scratch = common::scratch("kernels-run");
        let o = common::siq_in(&scratch, &["run", &dir.join(format!("{name}.sq")).to_string_lossy()]);
        let _ = std::fs::remove_dir_all(&scratch);
        (o.status != 0 || o.stdout.trim() != v).then(|| format!("{name}: want {v}, got `{}{}`", o.stdout.trim(), o.stderr.trim()))
    })
    .into_iter()
    .flatten()
    .collect();
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

#[test]
fn the_kernels_print_the_same_as_native_code_under_every_speed_switch() {
    let want = expected();
    let dir = dir();
    // (label, environment, flags)
    let profiles: [(&str, &[(&str, &str)], &[&str]); 5] = [
        ("default", &[], &[]),
        ("vecx", &[("SIQ_VECX", "1")], &[]),
        ("tail", &[("SIQ_TAIL", "1")], &[]),
        ("iv", &[("SIQ_IV", "1")], &[]),
        ("all", &[("SIQ_VECX", "1"), ("SIQ_TAIL", "1"), ("SIQ_IV", "1")], &["--flat-lists"]),
    ];
    let bad: Vec<String> = common::parallel(&want, |(name, v)| {
        let scratch = common::scratch("kernels-native");
        let mut out = Vec::new();
        for (label, env, flags) in &profiles {
            let exe = scratch.join(format!("{label}.exe"));
            let mut cmd = Command::new(common::siq());
            cmd.current_dir(&scratch).arg("build").arg(dir.join(format!("{name}.sq"))).arg("-o").arg(&exe).args(*flags);
            for (k, val) in *env {
                cmd.env(k, val);
            }
            let built = common::out_of(common::output_within(&mut cmd).unwrap());
            if built.status != 0 {
                out.push(format!("{name} [{label}]: build failed: {}{}", built.stdout, built.stderr));
                continue;
            }
            let run = common::run_exe(&exe, &[]);
            let got = common::text(&run.stdout);
            if got.trim() != v {
                out.push(format!("{name} [{label}]: want {v}, got `{}`", got.trim()));
            }
        }
        let _ = std::fs::remove_dir_all(&scratch);
        out
    })
    .into_iter()
    .flatten()
    .collect();
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}
