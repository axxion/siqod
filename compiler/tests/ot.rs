//! `std.ot` (the OpenType reader): the package `tests/ot` has the test blocks (`src/ot_cases.sq`: fonts made byte by byte by `src/fontgen.sq`, the four fonts of `compiler/fonts` against the
//! numbers of an independent reader `tools/oracle.py`, hostile input and a seeded fuzz of 5,000 changes) and `src/main.sq`, which prints a checksum of many lookups on built fonts: the same
//! lines (`expected.txt`) on the interpreter, natively and on wasm. The lookups make no allocation (`src/allocs.sq` counts the same for any number of them), and a program that uses the reader
//! is no more than 64 KB larger than one that only reads the file (natively and on wasm): about 52 KB is `open`, which checks every table, and a lookup is a few hundred bytes; the guard is for growth.

mod common;

use std::path::{Path, PathBuf};
use std::process::Command;

fn package(tag: &str) -> PathBuf {
    let dir = common::scratch(tag);
    copy(&common::root().join("compiler/tests/ot"), &dir);
    let fonts = dir.join("fonts");
    std::fs::create_dir_all(&fonts).unwrap();
    for e in std::fs::read_dir(common::root().join("compiler/fonts")).unwrap() {
        let p = e.unwrap().path();
        if p.extension().is_some_and(|x| x == "ttf") {
            std::fs::copy(&p, fonts.join(p.file_name().unwrap())).unwrap();
        }
    }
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

fn expected() -> String {
    std::fs::read_to_string(common::root().join("compiler/tests/ot/expected.txt")).unwrap().replace("\r\n", "\n")
}

/// The guard for growth of a native image, in KB. A Mach-O image pads each segment to the 16 KB page of arm64 macOS (the other targets pad to 512 bytes or 4 KB), so the
/// difference of two images there is the growth rounded up to a page: one page more is allowed, which is the 66,048 and 33,024 bytes a Mac measured against 61,952 and 23,552. The
/// instructions of AArch64 are 4 bytes each and the same code is a tenth larger than on x86-64 (67,872 bytes were measured on Linux): 4 KB more there.
fn limit(kb: i64) -> i64 {
    let more = if cfg!(target_os = "macos") {
        16
    } else if cfg!(target_arch = "aarch64") {
        4
    } else {
        0
    };
    (kb + more) * 1024
}

#[test]
fn the_cases_pass_on_the_interpreter() {
    let dir = package("ot-cases");
    let o = common::siq_in(&dir, &["test", "src/ot_cases.sq", "--jobs", "4"]);
    eprintln!("{}", o.stdout.lines().filter(|l| l.contains("fuzz:") || l.contains("passed")).collect::<Vec<_>>().join("\n"));
    assert_eq!(o.status, 0, "{}\n{}", o.stdout, o.stderr);
    assert!(o.stdout.contains(" passed, 0 failed"), "{}", o.stdout);
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn the_cases_pass_natively() {
    let dir = package("ot-cases-native");
    let o = common::siq_in(&dir, &["test", "--native", "src/ot_cases.sq", "--jobs", "4"]);
    assert_eq!(o.status, 0, "{}\n{}", o.stdout, o.stderr);
    assert!(o.stdout.contains(" passed, 0 failed"), "{}", o.stdout);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_lookups_are_the_same_on_the_interpreter() {
    let dir = package("ot-interp");
    let o = common::siq_in(&dir, &["run", "src/main.sq"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""));
    assert_eq!(o.stdout, expected(), "the interpreter's lines differ from tests/ot/expected.txt");
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn the_lookups_are_the_same_natively() {
    let dir = package("ot-native");
    let exe = dir.join(if cfg!(windows) { "ot_check.exe" } else { "ot_check" });
    let o = common::siq_in(&dir, &["build", "src/main.sq", "-o", &exe.to_string_lossy(), "--check-leaks"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    let ran = common::output_within(&mut Command::new(&exe)).unwrap();
    assert_eq!((ran.status.code(), String::from_utf8_lossy(&ran.stderr).into_owned()), (Some(0), String::new()));
    assert_eq!(common::text(&ran.stdout), expected(), "native lines differ");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The command that runs a `wasm` module (the module's path follows it), if there is one: `SIQOD_WASMTIME`, `wasmtime`, or node's `wasi`.
fn runtime() -> Option<Vec<String>> {
    if let Ok(cmd) = std::env::var("SIQOD_WASMTIME") {
        return Some(cmd.split_whitespace().map(String::from).collect());
    }
    let works = |cmd: &str| Command::new(cmd).arg("--version").output().is_ok_and(|o| o.status.success());
    if works("wasmtime") {
        return Some(["wasmtime", "-W", "max-wasm-stack=67108864", "--env", "PATH"].map(String::from).to_vec());
    }
    if works("node") {
        let script = common::root().join("compiler/tests/wasm_node.mjs");
        return Some(vec!["node".into(), "--no-warnings".into(), script.to_string_lossy().into_owned()]);
    }
    None
}

#[test]
fn the_lookups_are_the_same_on_wasm() {
    let dir = package("ot-wasm");
    let module = dir.join("ot_check.wasm");
    let o = common::siq_in(&dir, &["build", "src/main.sq", "--target", "wasm", "-o", &module.to_string_lossy(), "--check-leaks"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    match runtime() {
        None => eprintln!("skipped: no WASI runtime (wasmtime or node)"),
        Some(cmd) => {
            let ran = Command::new(&cmd[0]).args(&cmd[1..]).arg(&module).output().unwrap();
            assert_eq!((ran.status.code(), common::text(&ran.stderr)), (Some(0), String::new()));
            assert_eq!(common::text(&ran.stdout), expected(), "wasm lines differ");
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// The number after `allocations: ` in the report of `siq profile --allocs`.
fn allocations(report: &str) -> u64 {
    let at = report.find("allocations: ").unwrap_or_else(|| panic!("no allocation count in\n{report}")) + "allocations: ".len();
    report[at..].split(|c: char| !c.is_ascii_digit()).next().unwrap().parse().unwrap()
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn a_lookup_makes_no_allocation() {
    let dir = package("ot-allocs");
    let few = common::siq_in(&dir, &["profile", "--allocs", "src/allocs.sq", "10"]);
    assert_eq!(few.status, 0, "{}\n{}", few.stdout, few.stderr);
    let many = common::siq_in(&dir, &["profile", "--allocs", "src/allocs.sq", "400000"]);
    assert_eq!(many.status, 0, "{}\n{}", many.stdout, many.stderr);
    let (a, b) = (allocations(&few.stdout), allocations(&many.stdout));
    eprintln!("allocations of opening and reading the file: {a}; with 400,000 rounds of nine lookups: {b}");
    assert_eq!(a, b, "the lookups allocate");
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn a_program_that_uses_the_reader_is_at_most_64_kb_larger() {
    let dir = package("ot-size");
    let ext = if cfg!(windows) { ".exe" } else { "" };
    let mut sizes = vec![];
    for (name, extra) in [("size_base", vec![]), ("size_ot", vec![])] as [(&str, Vec<&str>); 2] {
        let exe = dir.join(format!("{name}{ext}"));
        let mut args = vec!["build", "-o"];
        let out = exe.to_string_lossy().into_owned();
        let src = format!("src/{name}.sq");
        args.push(&out);
        args.push(&src);
        args.extend(extra);
        let o = common::siq_in(&dir, &args);
        assert_eq!(o.status, 0, "{}", o.stderr);
        sizes.push(std::fs::metadata(&exe).unwrap().len());
        let font = dir.join("fonts/Inter-Regular-subset.ttf");
        let ran = common::output_within(Command::new(&exe).arg(&font)).unwrap();
        let text = common::text(&ran.stdout);
        let want = if name == "size_ot" { "62336 2048 1 1413 -140\n" } else { "62336\n" };
        assert_eq!(text, want, "{name}");
    }
    eprintln!("native: base {} bytes, with std.ot {} bytes, added {}", sizes[0], sizes[1], sizes[1] as i64 - sizes[0] as i64);
    assert!(sizes[1] as i64 - sizes[0] as i64 <= limit(64), "std.ot adds {} bytes to a native program", sizes[1] as i64 - sizes[0] as i64);
    let mut wasm = vec![];
    for name in ["size_base_w", "size_ot_w"] {
        let module = dir.join(format!("{name}.wasm"));
        let o = common::siq_in(&dir, &["build", &format!("src/{name}.sq"), "--target", "wasm", "-o", &module.to_string_lossy()]);
        assert_eq!(o.status, 0, "{}", o.stderr);
        wasm.push(std::fs::metadata(&module).unwrap().len());
    }
    eprintln!("wasm: base {} bytes, with std.ot {} bytes, added {}", wasm[0], wasm[1], wasm[1] as i64 - wasm[0] as i64);
    assert!(wasm[1] as i64 - wasm[0] as i64 <= 64 * 1024, "std.ot adds {} bytes to a wasm program", wasm[1] as i64 - wasm[0] as i64);
    let _ = std::fs::remove_dir_all(&dir);
}
