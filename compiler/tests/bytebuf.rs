//! `std.bytebuf` and the byte-order readers of `Bytes` and `Buf[U8]` (9.529): the package `tests/bytebuf` prints the cases (sizes around
//! every chunk limit of the builder, the integers in both orders, the edges of the readers); `expected.txt` holds the lines: the same on
//! the interpreter, natively (1, 2 and 8 threads) and on wasm. The `test` and `prop` blocks of `src/main.sq` run on the interpreter.

mod common;

use std::path::{Path, PathBuf};
use std::process::Command;

fn package(tag: &str, rel: &str) -> PathBuf {
    let dir = common::scratch(tag);
    copy(&common::root().join(rel), &dir);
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

fn expected(rel: &str) -> String {
    std::fs::read_to_string(common::root().join(rel).join("expected.txt")).unwrap().replace("\r\n", "\n")
}

fn assert_lines(out: &str, rel: &str, what: &str) {
    let got = out.replace("\r\n", "\n");
    let want = expected(rel);
    if got != want {
        let first = got.lines().zip(want.lines()).position(|(a, b)| a != b).unwrap_or(got.lines().count().min(want.lines().count()));
        panic!(
            "{what}: the lines differ from {rel}/expected.txt, first at line {}:\n got: {}\nwant: {}",
            first + 1,
            got.lines().nth(first).unwrap_or("(none)"),
            want.lines().nth(first).unwrap_or("(none)")
        );
    }
}

const CHECK: &str = "compiler/tests/bytebuf";

fn main_of(_rel: &str) -> &'static str {
    "src/main.sq"
}

#[test]
fn the_cases_and_runs_are_the_same_on_the_interpreter() {
    let dir = package("bytebuf-interp", CHECK);
    let o = common::siq_in(&dir, &["run", main_of(CHECK)]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""));
    assert_lines(&o.stdout, CHECK, "interpreter");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_blocks_hold() {
    let dir = package("bytebuf-props", CHECK);
    let o = common::siq_in(&dir, &["test", "src/main.sq", "--jobs", "4"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""), "{}", o.stdout);
    assert!(o.stdout.contains(" passed, 0 failed"), "{}", o.stdout);
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn the_cases_and_runs_are_the_same_natively_for_every_number_of_threads() {
    for (rel, tag) in [(CHECK, "bytebuf-native")] {
        let dir = package(tag, rel);
        let exe = dir.join(if cfg!(windows) { "run.exe" } else { "run" });
        let o = common::siq_in(&dir, &["build", main_of(rel), "-o", &exe.to_string_lossy(), "--check-leaks"]);
        assert_eq!(o.status, 0, "{}", o.stderr);
        for threads in ["1", "2", "8"] {
            let ran = common::output_within(Command::new(&exe).env("SIQ_THREADS", threads)).unwrap();
            assert_eq!((ran.status.code(), String::from_utf8_lossy(&ran.stderr).into_owned()), (Some(0), String::new()), "{rel}, {threads} threads");
            assert_lines(&common::text(&ran.stdout), rel, &format!("{rel}: native, {threads} threads"));
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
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
fn the_cases_and_runs_are_the_same_on_wasm() {
    for (rel, tag) in [(CHECK, "bytebuf-wasm")] {
        let dir = package(tag, rel);
        let module = dir.join("run.wasm");
        let o = common::siq_in(&dir, &["build", main_of(rel), "--target", "wasm", "-o", &module.to_string_lossy(), "--check-leaks"]);
        assert_eq!(o.status, 0, "{}", o.stderr);
        match runtime() {
            None => eprintln!("skipped: no WASI runtime (wasmtime or node)"),
            Some(cmd) => {
                let ran = Command::new(&cmd[0]).args(&cmd[1..]).arg(&module).output().unwrap();
                assert_eq!((ran.status.code(), common::text(&ran.stderr)), (Some(0), String::new()));
                assert_lines(&common::text(&ran.stdout), rel, &format!("{rel}: wasm"));
            }
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// The mutants: the module is copied into a package as `bb` with one change that a builder must not have, and the printed cases must differ
/// from `expected.txt` (the cases are those of `src/main.sq` with `bytebuf` read as `bb`).
#[test]
fn the_cases_find_the_mutants() {
    let module = std::fs::read_to_string(common::root().join("compiler/std/bytebuf.sq")).unwrap().replace("\r\n", "\n").replace("bytebuf.", "bb.");
    let main = std::fs::read_to_string(common::root().join(CHECK).join("src/main.sq")).unwrap().replace("\r\n", "\n").replace("use std.bytebuf\n", "use pkg.bb\n").replace("bytebuf.", "bb.");
    let mutants: [(&str, &str); 8] = [
        ("self.size=next\nself.used=0", "self.size=next+1\nself.used=0"),
        ("self.done.push(self.cur.slice(0,self.used).to_bytes())", "self.done.push(self.cur.slice(0,self.used-1).to_bytes())"),
        ("if self.used>0{\nself.seal()\n}\nself.done.push(b)", "self.done.push(b)\nif self.used>0{\nself.seal()\n}"),
        ("var k=n-1\nwhile k>=0{", "var k=n-2\nwhile k>=0{"),
        ("for k in 0..n{\nself.push((v>>(8*k))&255)", "for k in 0..n{\nself.push((v>>(8*(n-1-k)))&255)"),
        ("self.cur[self.used]=(b&255).to[U8]()", "self.cur[self.used]=(b&127).to[U8]()"),
        ("if parts.len()==1{\nreturn parts[0]\n}", "if parts.len()==1{\nreturn parts[0].slice(0,parts[0].len()-1)\n}"),
        ("self.total+=n\nreturn", "self.total+=n+1\nreturn"),
    ];
    for (i, (from, to)) in mutants.iter().enumerate() {
        assert_eq!(module.matches(from).count(), 1, "mutant {i}: the anchor is not unique: {from}");
        let dir = package(&format!("bytebuf-mutant{i}"), CHECK);
        std::fs::write(dir.join("src/bb.sq"), module.replace(from, to)).unwrap();
        std::fs::write(dir.join("src/main.sq"), &main).unwrap();
        let o = common::siq_in(&dir, &["run", "src/main.sq"]);
        let same = o.status == 0 && o.stdout.replace("\r\n", "\n") == expected(CHECK);
        assert!(!same, "mutant {i} ({from}) passes the cases");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
