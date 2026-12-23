//! `std.fixint` (8.1): fixed-width integers of 1 to 256 bits. The package `tests/fixint` applies every operation to every value (all
//! patterns up to 4 bits, up to 8 bits with `full`, else the special patterns and random ones) of 25 widths and both signs and
//! prints per operation the count and the FNV-1a digest of the results (`src/main.sq`); `tools/model.py` prints the same lines with
//! plain Python integers and explicit masks (nothing shared), `expected.txt` and `expected_full.txt` hold them. The accept test of the
//! task, a 4-bit signed multiply feeding a 24-bit accumulator over 10^6 random vectors (`src/mac.sq`, `tools/mac_model.py`,
//! `golden_mac.txt`), runs natively, on `wasm`, on the interpreter (`siq test`), and under qemu for `linux-arm64` and `linux-riscv64`.
//! What traps (`src/traps.sq`) traps with the same message everywhere.

mod common;

use std::path::{Path, PathBuf};
use std::process::Command;

fn package(tag: &str) -> PathBuf {
    let dir = common::scratch(tag);
    copy(&common::root().join("compiler/tests/fixint"), &dir);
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

fn file(name: &str) -> String {
    std::fs::read_to_string(common::root().join("compiler/tests/fixint").join(name)).unwrap().replace("\r\n", "\n")
}

fn assert_same(got: &str, want: &str, what: &str) {
    let got = got.replace("\r\n", "\n");
    if got != want {
        let n = got.lines().zip(want.lines()).position(|(a, b)| a != b).unwrap_or(got.lines().count().min(want.lines().count()));
        panic!("{what}: the lines differ, first at line {}:\n got: {}\nwant: {}", n + 1, got.lines().nth(n).unwrap_or("(none)"), want.lines().nth(n).unwrap_or("(none)"));
    }
}

/// The first `n` lines of a text with their line feeds.
fn head(text: &str, n: usize) -> String {
    text.lines().take(n).map(|l| format!("{l}\n")).collect()
}

/// The command that runs a `wasm` module (the module's path follows it), if there is one.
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

fn python() -> Option<&'static str> {
    ["python3", "python"].into_iter().find(|c| Command::new(c).arg("--version").output().is_ok_and(|o| o.status.success()))
}

fn run_python(py: &str, script: &str, args: &[&str]) -> String {
    let path = common::root().join("compiler/tests/fixint/tools").join(script);
    let o = Command::new(py).arg("-I").arg(path).args(args).output().unwrap();
    assert!(o.status.success(), "{script}: {}", String::from_utf8_lossy(&o.stderr));
    common::text(&o.stdout)
}

#[test]
fn the_checker_prints_the_python_lines_on_the_interpreter() {
    let dir = package("fixint-interp");
    let o = common::siq_in(&dir, &["run", "src/main.sq"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""));
    assert_same(&o.stdout, &file("expected.txt"), "interpreter");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn python_writes_the_expected_files() {
    let Some(py) = python() else {
        eprintln!("skipped: no Python");
        return;
    };
    assert_same(&run_python(py, "model.py", &[]), &file("expected.txt"), "model.py");
    assert_same(&run_python(py, "model.py", &["full"]), &file("expected_full.txt"), "model.py full");
    assert_same(&run_python(py, "mac_model.py", &[]), &file("golden_mac.txt"), "mac_model.py");
    // The digest the `test` block of mac.sq compares.
    assert_eq!(run_python(py, "mac_model.py", &["--digest"]).trim(), "c7a419fb3c0fb917");
    // The generated end of std/fixint.sq is what gen_fixint.py writes.
    let o = Command::new(py).arg("-I").arg(common::root().join("compiler/tests/fixint/tools/gen_fixint.py")).arg("--check").output().unwrap();
    assert!(o.status.success(), "{}", common::text(&o.stdout));
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
fn build(dir: &Path, src: &str, name: &str) -> PathBuf {
    let exe = dir.join(if cfg!(windows) { format!("{name}.exe") } else { name.to_string() });
    let o = common::siq_in(dir, &["build", src, "-o", &exe.to_string_lossy(), "--check-leaks"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    exe
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn the_checker_is_the_same_natively_with_every_pair_of_the_small_widths() {
    let dir = package("fixint-native");
    let exe = build(&dir, "src/main.sq", "check");
    for (arg, want, what) in [(None, "expected.txt", "native"), (Some("full"), "expected_full.txt", "native, full")] {
        let mut c = Command::new(&exe);
        if let Some(a) = arg {
            c.arg(a);
        }
        let ran = common::output_within(&mut c).unwrap();
        assert_eq!((ran.status.code(), String::from_utf8_lossy(&ran.stderr).into_owned()), (Some(0), String::new()), "{what}");
        assert_same(&common::text(&ran.stdout), &file(want), what);
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn a_million_multiply_accumulates_are_the_python_models_natively() {
    let dir = package("fixint-mac");
    let exe = build(&dir, "src/mac.sq", "mac");
    let ran = common::output_within(&mut Command::new(&exe)).unwrap();
    assert_eq!((ran.status.code(), String::from_utf8_lossy(&ran.stderr).into_owned()), (Some(0), String::new()));
    assert_same(&common::text(&ran.stdout), &file("golden_mac.txt"), "mac, 10^6 vectors");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_multiply_accumulate_runs_on_the_interpreter_and_its_test_passes() {
    let dir = package("fixint-mac-interp");
    // 100,000 vectors: the first 4,000 and ten checkpoints are the head of the golden file.
    let o = common::siq_in(&dir, &["run", "src/mac.sq", "100000"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""));
    let golden = file("golden_mac.txt");
    let shown: Vec<&str> = golden.lines().collect();
    let mut want = String::new();
    for l in shown.iter().take(4000) {
        want.push_str(l);
        want.push('\n');
    }
    for l in shown.iter().skip(4000).take(10) {
        want.push_str(l);
        want.push('\n');
    }
    assert_same(&o.stdout, &want, "interpreter, 10^5 vectors");
    // The test block runs the million and compares the digest of the lines.
    let t = common::siq_in(&dir, &["test", "src/mac.sq"]);
    assert_eq!(t.status, 0, "{}{}", t.stdout, t.stderr);
    assert!(t.stdout.contains("1 passed, 0 failed"), "{}", t.stdout);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_narrow_path_and_the_wide_path_agree_on_wasm() {
    let dir = package("fixint-wasm");
    let module = dir.join("check.wasm");
    let o = common::siq_in(&dir, &["build", "src/main.sq", "--target", "wasm", "-o", &module.to_string_lossy(), "--check-leaks"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    let mac = dir.join("mac.wasm");
    let o = common::siq_in(&dir, &["build", "src/mac.sq", "--target", "wasm", "-o", &mac.to_string_lossy(), "--check-leaks"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    match runtime() {
        None => eprintln!("skipped: no WASI runtime (wasmtime or node)"),
        Some(cmd) => {
            let ran = Command::new(&cmd[0]).args(&cmd[1..]).arg(&module).output().unwrap();
            assert_eq!((ran.status.code(), common::text(&ran.stderr)), (Some(0), String::new()));
            assert_same(&common::text(&ran.stdout), &file("expected.txt"), "wasm");
            // The multiply-accumulate has no argument here: the whole million, as on every target.
            let ran = Command::new(&cmd[0]).args(&cmd[1..]).arg(&mac).output().unwrap();
            assert_eq!((ran.status.code(), common::text(&ran.stderr)), (Some(0), String::new()));
            assert_same(&common::text(&ran.stdout), &file("golden_mac.txt"), "wasm, mac");
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// `qemu-aarch64` or `qemu-riscv64` (the static user-mode emulators), by name.
fn emulator(names: &[&str]) -> Option<Vec<String>> {
    if cfg!(all(target_os = "linux", target_arch = "aarch64")) && names[0].contains("aarch64") {
        return Some(vec![]);
    }
    names.iter().find(|n| Command::new(n).arg("--version").output().is_ok_and(|o| o.status.success())).map(|n| vec![n.to_string()])
}

#[test]
fn the_checker_and_the_accumulator_are_the_same_on_arm64_and_riscv64_under_qemu() {
    for (target, names) in [("linux-arm64", ["qemu-aarch64-static", "qemu-aarch64"]), ("linux-riscv64", ["qemu-riscv64-static", "qemu-riscv64"])] {
        let Some(runner) = emulator(&names) else {
            eprintln!("skipped: no {} on this host", names[1]);
            continue;
        };
        let dir = package("fixint-qemu");
        for (src, want, what) in [("src/main.sq", "expected.txt", "checker"), ("src/mac.sq", "golden_mac.txt", "mac")] {
            let exe = dir.join(format!("{what}-{target}"));
            let o = common::siq_in(&dir, &["build", src, "--target", target, "-o", &exe.to_string_lossy(), "--check-leaks"]);
            assert_eq!(o.status, 0, "{}", o.stderr);
            let mut c = match runner.split_first() {
                Some((q, rest)) => {
                    let mut c = Command::new(q);
                    c.args(rest).arg(&exe);
                    c
                }
                None => Command::new(&exe),
            };
            let ran = common::output_within(&mut c).unwrap();
            assert_eq!((ran.status.code(), String::from_utf8_lossy(&ran.stderr).into_owned()), (Some(0), String::new()), "{what} on {target}");
            assert_same(&common::text(&ran.stdout), &file(want), &format!("{what} on {target}"));
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}

const TRAPS: [(&str, &str); 21] = [
    ("add", "fixint: add overflows U4"),
    ("sub", "fixint: sub overflows U4"),
    ("mul", "fixint: mul overflows I4"),
    ("neg", "fixint: neg overflows I4"),
    ("neg_unsigned", "fixint: neg overflows U4"),
    ("div_overflow", "fixint: div overflows I4"),
    ("div_zero", "fixint: division by zero"),
    ("rem_zero", "fixint: division by zero"),
    ("wide_add", "fixint: add overflows U200"),
    ("zext_narrower", "fixint: zext from U24 to 4 bits is narrower, use trunc"),
    ("sext_narrower", "fixint: sext from U24 to 4 bits is narrower, use trunc"),
    ("trunc_wider", "fixint: trunc from U4 to 24 bits is wider, use zext or sext"),
    ("slice_width", "fixint: the slice [9:4] of U24 is not 4 bits"),
    ("slice_range", "fixint: the slice [30:27] of U24 is not 4 bits"),
    ("cat_width", "fixint: U4 and U4 make 8 bits, not 24"),
    ("bit_range", "fixint: bit 4 of U4"),
    ("shift_negative", "fixint: shift by -1"),
    ("of_big", "fixint: 16 does not fit U4"),
    ("of_negative", "fixint: -1 does not fit U24"),
    ("mul_wide", "fixint: the product of two U24 does not fit U4"),
    ("to_int", "does not fit an Int"),
];

fn assert_traps(run: &dyn Fn(&str) -> (i32, String, String), what: &str) {
    for (case, message) in TRAPS {
        let (status, stdout, stderr) = run(case);
        assert_eq!(status, 101, "{what}: {case}: {stderr}");
        assert!(stderr.contains(message), "{what}: {case}: the message is `{stderr}`, not `{message}`");
        assert!(!stdout.contains("done"), "{what}: {case} went on after the trap");
    }
    let (status, stdout, stderr) = run("ok");
    assert_eq!((status, stderr.as_str()), (0, ""), "{what}: ok");
    assert_eq!(stdout, "2 -8 -8 0 -1 12 -8\n0 true true\ndone\n", "{what}: ok");
}

#[test]
fn what_traps_traps_with_the_same_message_on_the_interpreter() {
    let dir = package("fixint-traps");
    assert_traps(
        &|case| {
            let o = common::siq_in(&dir, &["run", "src/traps.sq", case]);
            (o.status, o.stdout, o.stderr)
        },
        "interpreter",
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn what_traps_traps_with_the_same_message_natively() {
    let dir = package("fixint-traps-native");
    let exe = build(&dir, "src/traps.sq", "traps");
    assert_traps(
        &|case| {
            let o = common::run_exe(&exe, &[case]);
            (o.status.code().unwrap_or(-1), common::text(&o.stdout), common::text(&o.stderr))
        },
        "native",
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// `fixint.U24.of(5)`: a type alias is the head of an associated call; a plain program's alias too.
#[test]
fn an_alias_of_a_type_heads_an_associated_call() {
    let src = "struct Box[T] { v: T }\nimpl[T] Box[T] {\n    fn of(x: T) -> Box[T] { Box { v: x } }\n    fn get(self) -> T { self.v }\n}\ntype IntBox = Box[Int]\nfn main() {\n    let b: IntBox = IntBox.of(7)\n    print(\"{b.get()}\")\n}\n";
    assert_eq!(common::interp(src).unwrap().trim(), "7");
}

/// An index that looks like a type argument stays an index (`cells[Color.Red]`), and a type of a library module is one (`zext[fixint.Bit8]()`).
#[test]
fn indexes_that_look_like_type_arguments_stay_indexes() {
    let src = "use std.fixint\n@derive(Eq, Ord)\nenum Color { Red, Green }\nstruct Table { cells: Map[Color, Int] }\nfn main() {\n    var cells: Map[Color, Int] = Map.new()\n    cells[Color.Red] = 4\n    let t = Table { cells: cells }\n    print(\"{t.cells[Color.Red]}\")\n    let c = fixint.U4.of(9)\n    print(\"{c.bit(3)} {c.zext[fixint.Bit8]().to_int()}\")\n}\n";
    assert_eq!(common::interp(src).unwrap().trim(), "4\ntrue 9");
}

#[test]
fn the_text_of_a_value_shows_its_type() {
    let src = "use std.fixint\nfn main() {\n    let a = fixint.I24.of(-5)\n    print(\"{a} {a.hex()} {a.bin()} {fixint.U12.max_value()} {fixint.I4.min_value()}\")\n    print(\"{fixint.I4.parse(\\\"0xF\\\").unwrap()} {fixint.U4.try_of(3).unwrap()} {fixint.U4.try_of(16).is_none()}\")\n}\n";
    assert_eq!(common::interp(src).unwrap().trim(), "-5 fffffb 111111111111111111111011 4095 -8\n-1 3 true");
}
