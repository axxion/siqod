//! Text keys in `Map`, `Set` and the text routines under them (9.585): `map_text/model.sq` runs a `Map[Str, V]` and a `Set[Str]` against a
//! reference of two sorted lists and a byte-by-byte comparison through both sizes of a map (sorted below `Int.sorted_cap`, hash table
//! above) and back; `compare.sq` is the order and the equality of text against a byte loop (the runtime compares a word at a time);
//! `find.sq` is `find`, `contains`, `split` and `replace` against a byte loop (the search looks 16 bytes at a time and ends on an
//! overlapping vector); `probe.sq` is `Str.word_at` and the hash of the tables against a plain version, through shims appended to a copy
//! of the library. The lines are the same on the interpreter, natively and on `wasm`, and a library with a fault in it (the mutants
//! below: the last word left out of the hash, the last place left out of the search) must not pass.

mod common;

use std::path::{Path, PathBuf};
use std::process::Command;

const MODEL: &str = "pool 700\n\
map steps 30000 bad 0 small true mid true big true down true len 488\n\
map steps 6000 bad 0 small true mid true big false down false len 31\n\
set steps 24000 bad 0 mid true big true len 474\n";
const COMPARE: &str = "compare keys 1474 pairs 673836 equal 1614 less 336111 bad 0 distinct 1424\n";
const FIND: &str = "find cases 5481 hits true bad 0\n";
const PROBE: &str = "word 11604 bad 0\n\
hash texts 455 distinct texts 455 bad 0 collisions 0 spread true\n\
caps 16 256\n";

/// The shims `probe.sq` calls: public ways into the private primitives.
const SHIMS: &str = "impl Str{\npub fn test_word_at(self,i:Int)->Int{\nself.word_at(i)\n}\n}\nimpl Int{\npub fn test_text_hash(s:Str)->Int{\nInt.table_hash_of(s)\n}\npub fn test_sorted_cap_text()->Int{\nInt.sorted_cap(\"\")\n}\npub fn test_sorted_cap_int()->Int{\nInt.sorted_cap(0)\n}\n}\n";

fn source(name: &str) -> String {
    std::fs::read_to_string(common::root().join("compiler/tests/map_text").join(name)).unwrap().replace("\r\n", "\n")
}

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap() {
        let e = e.unwrap();
        let (src, dst) = (e.path(), to.join(e.file_name()));
        if src.is_dir() {
            copy_dir(&src, &dst);
        } else {
            std::fs::copy(&src, &dst).unwrap();
        }
    }
}

/// A copy of the library in `dir/std`, with the shims appended to `core.sq` and, when `mutant` is given, one replacement made in it.
fn library(dir: &Path, mutant: Option<(&str, &str)>) -> PathBuf {
    let std_dir = dir.join("std");
    copy_dir(&common::root().join("compiler/std"), &std_dir);
    let core = std_dir.join("core.sq");
    let mut text = std::fs::read_to_string(&core).unwrap().replace("\r\n", "\n");
    if let Some((from, to)) = mutant {
        assert_eq!(text.matches(from).count(), 1, "the mutant `{from}` must match once");
        text = text.replacen(from, to, 1);
    }
    text.push_str(SHIMS);
    std::fs::write(&core, text).unwrap();
    std_dir
}

/// Runs `file` of `map_text/` in a scratch directory with the library given (or the one of the compiler), on the interpreter or natively.
fn run(file: &str, std_dir: Option<&Path>, dir: &Path, native: bool) -> (i32, String) {
    std::fs::write(dir.join("t.sq"), source(file)).unwrap();
    let std_arg = std_dir.map(|d| d.to_string_lossy().into_owned());
    let mut args: Vec<String> = Vec::new();
    if native {
        let exe = dir.join(if cfg!(windows) { "t.exe" } else { "t" });
        args.extend(["build", "t.sq", "-o", &exe.to_string_lossy(), "--check-leaks"].map(String::from));
        if let Some(d) = &std_arg {
            args.extend(["--std".into(), d.clone()]);
        }
        let b = common::siq_in(dir, &args.iter().map(String::as_str).collect::<Vec<_>>());
        assert_eq!(b.status, 0, "{}{}", b.stdout, b.stderr);
        let o = common::run_exe(&exe, &[]);
        return (o.status.code().unwrap_or(-1), common::text(&o.stdout));
    }
    args.extend(["run", "t.sq"].map(String::from));
    if let Some(d) = &std_arg {
        args.extend(["--std".into(), d.clone()]);
    }
    let o = common::siq_in(dir, &args.iter().map(String::as_str).collect::<Vec<_>>());
    (o.status, o.stdout.replace("\r\n", "\n"))
}

fn check(file: &str, want: &str, shims: bool, native: bool) {
    let dir = common::scratch("map-text");
    let lib = if shims { Some(library(&dir, None)) } else { None };
    let (status, out) = run(file, lib.as_deref(), &dir, native);
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(status, 0, "{out}");
    assert_eq!(out, want);
}

#[test]
fn text_keys_against_the_reference_on_the_interpreter() {
    check("model.sq", MODEL, false, false);
}

#[test]
fn the_order_of_text_on_the_interpreter() {
    check("compare.sq", COMPARE, false, false);
}

#[test]
fn the_search_of_text_on_the_interpreter() {
    check("find.sq", FIND, false, false);
}

#[test]
fn the_word_and_the_hash_on_the_interpreter() {
    check("probe.sq", PROBE, true, false);
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn text_keys_against_the_reference_natively() {
    check("model.sq", MODEL, false, true);
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn the_order_of_text_natively() {
    check("compare.sq", COMPARE, false, true);
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn the_search_of_text_natively() {
    check("find.sq", FIND, false, true);
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn the_word_and_the_hash_natively() {
    check("probe.sq", PROBE, true, true);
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
fn the_same_lines_on_wasm() {
    for (file, want, shims) in [("model.sq", MODEL, false), ("compare.sq", COMPARE, false), ("find.sq", FIND, false), ("probe.sq", PROBE, true)] {
        let dir = common::scratch("map-text-wasm");
        std::fs::write(dir.join("t.sq"), source(file)).unwrap();
        let module = dir.join("t.wasm");
        let mut args: Vec<String> = ["build", "t.sq", "--target", "wasm", "-o", &module.to_string_lossy(), "--check-leaks"].map(String::from).to_vec();
        if shims {
            args.extend(["--std".into(), library(&dir, None).to_string_lossy().into_owned()]);
        }
        let o = common::siq_in(&dir, &args.iter().map(String::as_str).collect::<Vec<_>>());
        assert_eq!(o.status, 0, "{file}: {}{}", o.stdout, o.stderr);
        match runtime() {
            None => eprintln!("skipped: no WASI runtime (wasmtime or node)"),
            Some(cmd) => {
                let ran = Command::new(&cmd[0]).args(&cmd[1..]).arg(&module).output().unwrap();
                assert_eq!((ran.status.code(), common::text(&ran.stderr)), (Some(0), String::new()), "{file}");
                assert_eq!(common::text(&ran.stdout), want, "{file}");
            }
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// A library with a fault in it must not pass: the hash without the last partial word of a text (texts that differ only there collide),
/// and the search without the last place of the overlapping vector. Each is found natively (the interpreter has its own search).
#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn a_fault_in_the_hash_or_the_search_is_found() {
    let hash = ("var i=8\nwhile i<n{\nh=(h^s.word_at(i))", "var i=8\nwhile i+8<=n{\nh=(h^s.word_at(i))");
    let tail = ("mask=mask&((1<<(17-m))-1)", "mask=mask&((1<<(16-m))-1)");
    for (file, want, fault) in [("probe.sq", PROBE, hash), ("find.sq", FIND, tail)] {
        let dir = common::scratch("map-text-mutant");
        let lib = library(&dir, Some(fault));
        let (status, out) = run(file, Some(&lib), &dir, true);
        let _ = std::fs::remove_dir_all(&dir);
        assert!(status != 0 || out != want, "the fault `{}` was not found by {file}:\n{out}", fault.1);
    }
}
