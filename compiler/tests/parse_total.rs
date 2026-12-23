//! The readers of numbers in the library never trap (item 9.622, finding F-005 of an independent review): `date.duration` multiplied and added
//! without a check, so `P99999999999999999999999999999999999D` ended the program with `integer overflow` instead of the `err` its type promises.
//! The program `tests/lib/parse_total.sq` feeds every reader that returns a `Res` or an `Opt` (`date`, `json`, `toml`, `semver`, `decimal`, `rational`,
//! `tz`, `url`, the frames of `ws`, `h2`, `hpack`, `cbor`, the headers of `zstd`, `png`, `jpeg`) the values at the edges of 8 to 64 bits and numbers of up
//! to 400 digits in every place a number stands, and prints the counts of the `ok` and `err` answers: a trap ends the program, so a program that
//! prints its lines has not trapped. The lines are the same on the interpreter, natively and on `wasm`.

mod common;

use std::path::Path;
use std::process::Command;

fn lf(s: &str) -> String {
    s.replace("\r\n", "\n")
}

fn wasm_runtime() -> Option<Vec<String>> {
    if let Ok(cmd) = std::env::var("SIQOD_WASMTIME") {
        return Some(cmd.split_whitespace().map(String::from).collect());
    }
    let works = |cmd: &str| Command::new(cmd).arg("--version").output().is_ok_and(|o| o.status.success());
    if works("wasmtime") {
        return Some(["wasmtime", "-W", "max-wasm-stack=67108864", "--env", "PATH"].map(String::from).to_vec());
    }
    if works("node") {
        let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/wasm_node.mjs");
        return Some(vec!["node".into(), "--no-warnings".into(), script.to_string_lossy().into_owned()]);
    }
    None
}

const SRC: &str = include_str!("lib/parse_total.sq");
const WANT: &str = include_str!("lib/parse_total.out");

#[test]
fn a_duration_that_does_not_fit_is_an_error() {
    let src = "use std.date\nfn main() {\n    match date.duration(\"P99999999999999999999999999999999999D\") {\n        ok(v) => print(\"ok {v}\")\n        err(e) => print(\"err {e}\")\n    }\n}\n";
    let got = common::interp(src).unwrap_or_else(|e| panic!("the interpreter trapped: {e}"));
    assert_eq!(lf(&got), "err not an ISO 8601 duration: `P99999999999999999999999999999999999D`\n");
}

#[test]
fn no_reader_traps_on_the_interpreter() {
    let got = common::interp_named("parse_total.sq", &lf(SRC), &[], &[]).unwrap_or_else(|e| panic!("the interpreter trapped: {e}"));
    assert_eq!(lf(&got), lf(WANT));
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn no_reader_traps_natively() {
    let exe = common::build_exe("parse_total", &lf(SRC), &["--check-leaks"]).unwrap_or_else(|e| panic!("{e}"));
    let out = common::run_exe(&exe, &[]);
    assert_eq!((out.status.code(), String::from_utf8_lossy(&out.stderr).as_ref()), (Some(0), ""));
    assert_eq!(lf(&String::from_utf8_lossy(&out.stdout)), lf(WANT));
    let _ = std::fs::remove_dir_all(exe.parent().unwrap());
}

#[test]
fn no_reader_traps_on_wasm() {
    let Some(cmd) = wasm_runtime() else { return };
    let bytes = common::build_target("parse_total.sq", &lf(SRC), "wasm", true).expect("it has a main").unwrap_or_else(|e| panic!("{e:?}"));
    let dir = common::scratch("parse-total-wasm");
    let path = dir.join("parse_total.wasm");
    std::fs::write(&path, &bytes).unwrap();
    let out = Command::new(&cmd[0]).args(&cmd[1..]).arg(&path).output().unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(lf(&String::from_utf8_lossy(&out.stdout)), lf(WANT), "wasm: {}", String::from_utf8_lossy(&out.stderr));
}
