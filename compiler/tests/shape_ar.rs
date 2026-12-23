//! `std.shape_ar` (the Arabic shaper before the font, 9.815 step 2): the package `tests/shape_ar` has the test blocks (`src/cases.sq`: the joining table on listed and unlisted code points, hand-verified words, the order of marks,
//! the features, hostile input; `src/prop.sq`: 50,000 random strings and 20,000 runs of marks against the slow reference `src/model.sq`) and `src/main.sq`, which prints checksums of the whole table and of random strings: the same
//! lines (`expected.txt`, `expected_quick.txt` for the interpreter) on the interpreter, natively and on wasm. The table lines are what `tools/golden_arabic.py` prints from ArabicShaping.txt and UnicodeData.txt (private, not in the
//! tree: skipped without them), and `std/shape_ar_data.sq` is what `unicode/tools/gen_arabic.py` writes from Perl's unicore (skipped without Perl's tables), which `--cross` compares with the files. The functions that run over
//! text make no allocation, and a program that uses the shaper is no more than 32 KB larger than one that does not (natively and on wasm: the joining table is 6,312 bytes).

mod common;

use std::path::{Path, PathBuf};
use std::process::Command;

fn package(tag: &str) -> PathBuf {
    let dir = common::scratch(tag);
    copy(&common::root().join("compiler/tests/shape_ar"), &dir);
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

fn expected(name: &str) -> String {
    std::fs::read_to_string(common::root().join("compiler/tests/shape_ar").join(name)).unwrap().replace("\r\n", "\n")
}

/// The guard for growth of a native image, in KB. A Mach-O image pads each segment to the 16 KB page of arm64 macOS (the other targets pad to 512 bytes or 4 KB), so the
/// difference of two images there is the growth rounded up to a page: one page more is allowed, which is the 66,048 and 33,024 bytes a Mac measured against 61,952 and 23,552.
fn limit(kb: i64) -> i64 {
    kb * 1024 + if cfg!(target_os = "macos") { 16 * 1024 } else { 0 }
}

#[test]
fn the_cases_pass_on_the_interpreter() {
    let dir = package("shape-ar-cases");
    let o = common::siq_in(&dir, &["test", "src/cases.sq", "--jobs", "4"]);
    assert_eq!(o.status, 0, "{}\n{}", o.stdout, o.stderr);
    assert!(o.stdout.contains(" passed, 0 failed"), "{}", o.stdout);
    let _ = std::fs::remove_dir_all(&dir);
}

/// T0: the 66 sequences of `t0.txt` (joining forms and the order of marks, written from the Unicode Character Database by `tools/gen_t0.py`, which shares no code with the shaper).
#[test]
fn t0_the_joining_forms_and_the_marks_of_66_sequences() {
    let dir = package("shape-ar-t0");
    let o = common::siq_in(&dir, &["test", "src/t0.sq"]);
    assert_eq!(o.status, 0, "{}\n{}", o.stdout, o.stderr);
    assert!(o.stdout.contains("1 passed, 0 failed"), "{}", o.stdout);
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn the_cases_and_the_property_tests_pass_natively() {
    let dir = package("shape-ar-native");
    for file in ["src/cases.sq", "src/prop.sq"] {
        let o = common::siq_in(&dir, &["test", "--native", file, "--jobs", "4"]);
        assert_eq!(o.status, 0, "{}\n{}", o.stdout, o.stderr);
        assert!(o.stdout.contains(" passed, 0 failed"), "{}", o.stdout);
        assert!(o.stderr.contains("; 0 ran on the interpreter") || o.stdout.contains("; 0 ran on the interpreter"), "{}\n{}", o.stdout, o.stderr);
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_lines_are_the_same_on_the_interpreter() {
    let dir = package("shape-ar-interp");
    let o = common::siq_in(&dir, &["run", "src/main.sq", "--", "quick"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""));
    assert_eq!(o.stdout, expected("expected_quick.txt"), "the interpreter's lines differ from tests/shape_ar/expected_quick.txt");
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn the_lines_are_the_same_natively() {
    let dir = package("shape-ar-lines");
    let exe = dir.join(if cfg!(windows) { "shape_check.exe" } else { "shape_check" });
    let o = common::siq_in(&dir, &["build", "src/main.sq", "-o", &exe.to_string_lossy(), "--check-leaks"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    let ran = common::output_within(&mut Command::new(&exe)).unwrap();
    assert_eq!((ran.status.code(), String::from_utf8_lossy(&ran.stderr).into_owned()), (Some(0), String::new()));
    assert_eq!(common::text(&ran.stdout), expected("expected.txt"), "native lines differ");
    let quick = common::output_within(Command::new(&exe).arg("quick")).unwrap();
    assert_eq!(common::text(&quick.stdout), expected("expected_quick.txt"), "native quick lines differ");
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
fn the_lines_are_the_same_on_wasm() {
    let dir = package("shape-ar-wasm");
    let module = dir.join("shape_check.wasm");
    let o = common::siq_in(&dir, &["build", "src/main.sq", "--target", "wasm", "-o", &module.to_string_lossy(), "--check-leaks"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    match runtime() {
        None => eprintln!("skipped: no WASI runtime (wasmtime or node)"),
        Some(cmd) => {
            let ran = Command::new(&cmd[0]).args(&cmd[1..]).arg(&module).output().unwrap();
            assert_eq!((ran.status.code(), common::text(&ran.stderr)), (Some(0), String::new()));
            assert_eq!(common::text(&ran.stdout), expected("expected.txt"), "wasm lines differ");
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

const BIG: &str = "letters 5000000 2 3 3 4 118288099\nmarks 5000000 511561600\nmixed 5000000 2 3 4 891924352\nodd 5000000 511561600\nrun 5000000 2 4 true true\n";

/// 10 MB of Arabic text as one letter, one mark, alternating, values that are not scalars and a run of two million marks: the answers are the same natively and on wasm, within the time limit of the harness (linear work).
#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn ten_megabytes_of_one_character_are_shaped_in_linear_time_natively() {
    let dir = package("shape-ar-big");
    let exe = dir.join(if cfg!(windows) { "big.exe" } else { "big" });
    let o = common::siq_in(&dir, &["build", "src/big.sq", "-o", &exe.to_string_lossy()]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    let t = std::time::Instant::now();
    let ran = common::output_within(&mut Command::new(&exe)).unwrap();
    eprintln!("native, five runs of 5,000,000 code points: {:?}", t.elapsed());
    assert_eq!((ran.status.code(), String::from_utf8_lossy(&ran.stderr).into_owned()), (Some(0), String::new()));
    assert_eq!(common::text(&ran.stdout), BIG);
    assert!(t.elapsed().as_secs() < 60, "{:?}", t.elapsed());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn ten_megabytes_of_one_character_are_the_same_on_wasm() {
    let dir = package("shape-ar-big-wasm");
    let module = dir.join("big.wasm");
    let o = common::siq_in(&dir, &["build", "src/big.sq", "--target", "wasm", "-o", &module.to_string_lossy()]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    match runtime() {
        None => eprintln!("skipped: no WASI runtime (wasmtime or node)"),
        Some(cmd) => {
            let t = std::time::Instant::now();
            let ran = Command::new(&cmd[0]).args(&cmd[1..]).arg(&module).output().unwrap();
            eprintln!("wasm, five runs of 5,000,000 code points: {:?}", t.elapsed());
            assert_eq!((ran.status.code(), common::text(&ran.stderr)), (Some(0), String::new()));
            assert_eq!(common::text(&ran.stdout), BIG, "wasm lines differ");
            assert!(t.elapsed().as_secs() < 120, "{:?}", t.elapsed());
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
fn shaping_makes_no_allocation() {
    let dir = package("shape-ar-allocs");
    let few = common::siq_in(&dir, &["profile", "--allocs", "src/allocs.sq", "10"]);
    assert_eq!(few.status, 0, "{}\n{}", few.stdout, few.stderr);
    let many = common::siq_in(&dir, &["profile", "--allocs", "src/allocs.sq", "400000"]);
    assert_eq!(many.status, 0, "{}\n{}", many.stdout, many.stderr);
    let (a, b) = (allocations(&few.stdout), allocations(&many.stdout));
    eprintln!("allocations of making the text and the buffers: {a}; with 400,000 rounds of shape, masks, reorder_marks and two lookups: {b}");
    assert_eq!(a, b, "the shaper allocates");
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn a_program_that_uses_the_shaper_is_at_most_32_kb_larger() {
    let dir = package("shape-ar-size");
    let ext = if cfg!(windows) { ".exe" } else { "" };
    let mut sizes = vec![];
    for name in ["size_base", "size_ar"] {
        let exe = dir.join(format!("{name}{ext}"));
        let out = exe.to_string_lossy().into_owned();
        let src = format!("src/{name}.sq");
        let o = common::siq_in(&dir, &["build", "-o", &out, &src]);
        assert_eq!(o.status, 0, "{}", o.stderr);
        sizes.push(std::fs::metadata(&exe).unwrap().len());
        let ran = common::output_within(Command::new(&exe).arg("\u{628}\u{64E}\u{654}\u{644}\u{627}")).unwrap();
        let text = common::text(&ran.stdout);
        let want = if name == "size_ar" { "5 [18, 0, 0, 187, 332] 990979\n" } else { "5\n" };
        assert_eq!(text, want, "{name}");
    }
    eprintln!("native: base {} bytes, with std.shape_ar {} bytes, added {}", sizes[0], sizes[1], sizes[1] as i64 - sizes[0] as i64);
    assert!(sizes[1] as i64 - sizes[0] as i64 <= limit(32), "std.shape_ar adds {} bytes to a native program", sizes[1] as i64 - sizes[0] as i64);
    let mut wasm = vec![];
    for name in ["size_base_w", "size_ar_w"] {
        let module = dir.join(format!("{name}.wasm"));
        let o = common::siq_in(&dir, &["build", &format!("src/{name}.sq"), "--target", "wasm", "-o", &module.to_string_lossy()]);
        assert_eq!(o.status, 0, "{}", o.stderr);
        wasm.push(std::fs::metadata(&module).unwrap().len());
    }
    eprintln!("wasm: base {} bytes, with std.shape_ar {} bytes, added {}", wasm[0], wasm[1], wasm[1] as i64 - wasm[0] as i64);
    assert!(wasm[1] as i64 - wasm[0] as i64 <= 32 * 1024, "std.shape_ar adds {} bytes to a wasm program", wasm[1] as i64 - wasm[0] as i64);
    let _ = std::fs::remove_dir_all(&dir);
}

fn python() -> Option<&'static str> {
    ["python3", "python"].into_iter().find(|c| Command::new(c).args(["-c", "import unicodedata"]).output().is_ok_and(|o| o.status.success()))
}

/// Runs a script; `None` (skipped) when Python is missing or the script says (status 77) that its data is not there or not the version of the tables.
fn run_script(script: &str, args: &[&str], ucd: bool) -> Option<std::process::Output> {
    let py = python().or_else(|| {
        eprintln!("skipped: no Python");
        None
    })?;
    let mut cmd = Command::new(py);
    cmd.arg("-I").arg(common::root().join(script)).args(args);
    if !ucd {
        cmd.env_remove("SIQ_UCD");
    }
    let o = common::output_within(&mut cmd).unwrap();
    if o.status.code() == Some(77) {
        eprintln!("skipped: {}", String::from_utf8_lossy(&o.stderr).trim());
        return None;
    }
    Some(o)
}

/// `std/shape_ar_data.sq` is what `gen_arabic.py` writes from Perl's unicore and Python's `unicodedata` (skipped without them).
#[test]
fn the_tables_are_what_the_generator_writes() {
    let Some(o) = run_script("compiler/tests/unicode/tools/gen_arabic.py", &["--check"], false) else { return };
    assert_eq!(o.status.code(), Some(0), "{}", String::from_utf8_lossy(&o.stderr));
    let have = std::fs::read_to_string(common::root().join("compiler/std/shape_ar_data.sq")).unwrap().replace("\r\n", "\n");
    let want = String::from_utf8_lossy(&o.stdout).replace("\r\n", "\n");
    assert!(have == want, "compiler/std/shape_ar_data.sq is not what compiler/tests/unicode/tools/gen_arabic.py writes; run the script");
}

/// Perl's Joining_Type and Joining_Group tables say the same, code point by code point, as ArabicShaping.txt with the default rule of its header for what it does not list (skipped without `SIQ_UCD`).
#[test]
fn perl_and_arabic_shaping_txt_agree_on_every_code_point() {
    let Some(o) = run_script("compiler/tests/unicode/tools/gen_arabic.py", &["--cross"], true) else { return };
    assert_eq!(o.status.code(), Some(0), "{}\n{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr));
}

/// The checksums of the joining table that `expected.txt` holds are those of the files of the Unicode Character Database (skipped without `SIQ_UCD`).
#[test]
fn the_expected_table_lines_are_what_arabic_shaping_txt_gives() {
    for (args, name) in [(vec![], "expected.txt"), (vec!["quick"], "expected_quick.txt")] {
        let Some(o) = run_script("compiler/tests/shape_ar/tools/golden_arabic.py", &args, true) else { return };
        assert_eq!(o.status.code(), Some(0), "{}", String::from_utf8_lossy(&o.stderr));
        let got = String::from_utf8_lossy(&o.stdout).replace("\r\n", "\n");
        let want: String = expected(name).lines().filter(|l| l.starts_with("joining ")).map(|l| format!("{l}\n")).collect();
        assert_eq!(got, want, "the joining lines of {name} are not those of ArabicShaping.txt");
    }
}
