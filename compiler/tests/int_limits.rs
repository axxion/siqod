//! The named limits of the number types (`Int.min_value()`, `U8.max_value()`, `Float.epsilon()`, `F32.infinity()` ...): the program
//! `tests/lib/int_limits.sq` prints them, and its first four lines are the numbers the sheet `fixint` prints under "Limits of the
//! built-in types", so the text and the compiler cannot drift apart. The lines are the same on the interpreter (optimized or not),
//! natively (optimized or not, with the leak check) and on `wasm`. The spellings other languages use (`Int.MIN`, `MAX_VALUE`) are
//! E0425 with a fix that names the library's own.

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

const SRC: &str = include_str!("lib/int_limits.sq");
const WANT: &str = include_str!("lib/int_limits.out");
const SHEET: &str = include_str!("../../spec/topics/fixint.md");

/// The first `output` block after the heading "Limits of the built-in types".
fn sheet_numbers() -> String {
    let sheet = lf(SHEET);
    let at = sheet.find("## Limits of the built-in types").expect("the sheet has the section");
    let rest = &sheet[at..];
    let open = rest.find("```output\n").expect("the section has an output block") + "```output\n".len();
    let close = rest[open..].find("```").unwrap();
    rest[open..open + close].to_string()
}

#[test]
fn the_sheet_prints_what_the_program_prints() {
    let want = lf(WANT);
    let sheet = sheet_numbers();
    assert!(want.starts_with(&sheet), "the sheet's numbers are not the first lines of int_limits.out:\n{sheet}\n{want}");
}

#[test]
fn the_limits_are_the_same_on_every_backend() {
    let (src, want) = (lf(SRC), lf(WANT));
    for flags in [vec![], vec!["--no-opt"]] {
        let got = common::interp_named("int_limits.sq", &src, &[], &flags).unwrap_or_else(|e| panic!("the interpreter trapped: {e}"));
        assert_eq!(lf(&got), want, "interpreter {flags:?}");
    }
    #[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
    for flags in [vec!["--check-leaks", "--verify"], vec!["--no-opt", "--check-leaks"]] {
        let exe = common::build_exe("int_limits", &src, &flags).unwrap_or_else(|e| panic!("{flags:?}: {e}"));
        let out = common::run_exe(&exe, &[]);
        assert_eq!((out.status.code(), String::from_utf8_lossy(&out.stderr).as_ref()), (Some(0), ""), "{flags:?}");
        assert_eq!(lf(&String::from_utf8_lossy(&out.stdout)), want, "native {flags:?}");
        let _ = std::fs::remove_dir_all(exe.parent().unwrap());
    }
    if let Some(cmd) = wasm_runtime() {
        let bytes = common::build_target("int_limits.sq", &src, "wasm", true).expect("it has a main").unwrap_or_else(|e| panic!("{e:?}"));
        let dir = common::scratch("int-limits-wasm");
        let path = dir.join("int_limits.wasm");
        std::fs::write(&path, &bytes).unwrap();
        let out = Command::new(&cmd[0]).args(&cmd[1..]).arg(&path).output().unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(lf(&String::from_utf8_lossy(&out.stdout)), want, "wasm: {}", String::from_utf8_lossy(&out.stderr));
    }
}

#[test]
fn the_spellings_of_other_languages_name_the_library_s_own() {
    for (wrong, fix) in [("Int.MIN", "min_value"), ("Int.MAX_VALUE", "max_value"), ("I32.max", "max_value"), ("Float.INF", "infinity"), ("Float.EPSILON", "epsilon"), ("Float.MIN_POSITIVE", "min_positive")] {
        let src = format!("fn main() {{\n    print(\"{{{wrong}}}\")\n}}\n");
        let (ok, text) = common::check(&src);
        assert!(!ok && text.contains("E0425") && text.contains(&format!("with `{fix}`")), "{wrong}: {text}");
    }
    let (ok, text) = common::check("fn main() {\n    print(\"{Int.min}\")\n}\n");
    assert!(!ok && text.contains("`Int.min_value()`"), "{text}");
}
