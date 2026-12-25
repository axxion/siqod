//! `List.sort_by`, `sort_by_mut`, `sort_cmp` (7.35): the package `tests/sorting` sorts inputs with many ties, sorted, reversed, all-equal, empty and
//! of one element, with keys of eight types, with the sorts of the library and with the merge sorts they replaced (copied into the program), and
//! stops at the first order that differs; the lines (`expected.txt`: 100 000 elements; `expected_quick.txt`: 3 000, for the interpreter and wasm,
//! which are given an argument) are the same on every target.

mod common;

use std::path::{Path, PathBuf};
use std::process::Command;

fn package(tag: &str) -> PathBuf {
    let dir = common::scratch(tag);
    copy(&common::root().join("compiler/tests/sorting"), &dir);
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

fn expected(file: &str) -> String {
    std::fs::read_to_string(common::root().join("compiler/tests/sorting").join(file)).unwrap().replace("\r\n", "\n")
}

fn assert_lines(out: &str, file: &str, what: &str) {
    let got = out.replace("\r\n", "\n");
    let want = expected(file);
    if got != want {
        let first = got.lines().zip(want.lines()).position(|(a, b)| a != b).unwrap_or(got.lines().count().min(want.lines().count()));
        panic!(
            "{what}: the lines differ from {file}, first at line {}:\n got: {}\nwant: {}",
            first + 1,
            got.lines().nth(first).unwrap_or("(none)"),
            want.lines().nth(first).unwrap_or("(none)")
        );
    }
}

#[test]
fn the_sorts_give_the_order_of_the_old_merge_sorts_on_the_interpreter() {
    let dir = package("sorting-interp");
    let o = common::siq_in(&dir, &["run", "src/cases.sq", "--", "quick"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""));
    assert_lines(&o.stdout, "expected_quick.txt", "interpreter");
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn the_sorts_give_the_order_of_the_old_merge_sorts_natively() {
    let dir = package("sorting-native");
    let exe = dir.join(if cfg!(windows) { "run.exe" } else { "run" });
    let o = common::siq_in(&dir, &["build", "src/cases.sq", "-o", &exe.to_string_lossy(), "--check-leaks"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    let ran = common::output_within(&mut Command::new(&exe)).unwrap();
    assert_eq!((ran.status.code(), common::text(&ran.stderr)), (Some(0), String::new()));
    assert_lines(&common::text(&ran.stdout), "expected.txt", "native");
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
fn the_sorts_give_the_order_of_the_old_merge_sorts_on_wasm() {
    let dir = package("sorting-wasm");
    let module = dir.join("run.wasm");
    let o = common::siq_in(&dir, &["build", "src/cases.sq", "--target", "wasm", "-o", &module.to_string_lossy(), "--check-leaks"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    match runtime() {
        None => eprintln!("skipped: no WASI runtime (wasmtime or node)"),
        Some(cmd) => {
            let ran = Command::new(&cmd[0]).args(&cmd[1..]).arg(&module).output().unwrap();
            assert_eq!((ran.status.code(), common::text(&ran.stderr)), (Some(0), String::new()));
            assert_lines(&common::text(&ran.stdout), "expected.txt", "wasm");
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// `qemu-aarch64` or `qemu-riscv64` (the static user-mode emulators), by name.
fn emulator(names: &[&str]) -> Option<String> {
    names.iter().find(|n| Command::new(n).arg("--version").output().is_ok_and(|o| o.status.success())).map(|n| n.to_string())
}

#[test]
fn the_sorts_give_the_order_of_the_old_merge_sorts_on_arm64_and_riscv64_under_qemu() {
    for (target, names) in [("linux-arm64", ["qemu-aarch64-static", "qemu-aarch64"]), ("linux-riscv64", ["qemu-riscv64-static", "qemu-riscv64"])] {
        let Some(qemu) = emulator(&names) else {
            eprintln!("skipped: no {} on this host", names[1]);
            continue;
        };
        let dir = package("sorting-qemu");
        let exe = dir.join("run");
        let o = common::siq_in(&dir, &["build", "src/cases.sq", "--target", target, "-o", &exe.to_string_lossy(), "--check-leaks"]);
        assert_eq!(o.status, 0, "{target}: {}", o.stderr);
        let ran = common::output_within(Command::new(&qemu).arg(&exe)).unwrap();
        assert_eq!((ran.status.code(), common::text(&ran.stderr)), (Some(0), String::new()), "{target}");
        assert_lines(&common::text(&ran.stdout), "expected.txt", target);
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// Nearly sorted lists with ties, of every length to 100 and a few longer ones: the comparator sort (which leaves runs that are in order alone
/// and finds the ends of a merge by binary search) orders them as the keyed sort does, positions with equal keys in their first order.
const NEARLY: &str = r#"struct Item {
    key: Int
    at: Int
}

fn check(keys: List[Int]) {
    let items = (0..keys.len()).map(|i| Item { key: keys[i], at: i })
    let by_cmp = items.sort_by(|a, b| a.key.cmp(b.key))
    let by_key = items.sort_by(|x| (x.key, x.at))
    for i in 0..items.len() {
        if by_cmp[i].at != by_key[i].at {
            panic("at {i} of {keys}")
        }
    }
}

fn main() {
    var n = 0
    while n <= 1100 {
        let up = (0..n).map(|i| i / 3)
        check(up)
        check(up.reversed())
        check(up + [0])
        check(up + [n / 6])
        check([n / 6] + up)
        check(up + up)
        check((0..n).map(|i| (i * 7919) % 17))
        check((0..n).map(|i| if i % 23 == 0 { 0 } else { i / 3 }))
        n += if n < 100 { 1 } else { 333 }
    }
    print("ok")
}
"#;

#[test]
fn nearly_sorted_lists_with_ties_keep_the_order_of_a_stable_sort() {
    let dir = common::program("nearly.sq", NEARLY);
    let o = common::siq_in(&dir, &["run", "nearly.sq"]);
    assert_eq!((o.status, o.stdout.replace("\r\n", "\n").as_str()), (0, "ok\n"), "{}", o.stderr);
    let _ = std::fs::remove_dir_all(&dir);
}
