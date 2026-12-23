//! `std.cheader` and `siq bind` (6.6): the C header reader. `tests/cheader/headers` holds the headers (one of each construct, in the style of
//! zlib, SQLite and the stb libraries, what cannot be declared, the system dependent types and a few functions of the C runtime);
//! `tests/cheader/golden` what `siq bind` writes for them on each data model, which also pass `siq check` and `siq fmt --check`. Then the
//! tests of the library (`library.sq`), the command line, and the bindings of the C runtime called natively. `SIQ_BLESS=1` writes the
//! goldens (read the difference before committing it).

mod common;

use std::path::{Path, PathBuf};
use std::process::Command;

fn dir() -> PathBuf {
    common::root().join("compiler/tests/cheader")
}

fn lf(s: &str) -> String {
    s.replace("\r\n", "\n")
}

fn blessing() -> bool {
    std::env::var_os("SIQ_BLESS").is_some_and(|v| !v.is_empty())
}

/// The header, the data model and the options of one golden: `golden/NAME.OS.txt`.
const CASES: &[(&str, &str, &[&str])] = &[
    ("demo.h", "linux", &["--link", "demo"]),
    ("demo.h", "windows", &["--link", "demo"]),
    ("demo.h", "macos", &["--link", "demo"]),
    ("zlibish.h", "linux", &["--link", "z"]),
    ("zlibish.h", "windows", &["--link", "z"]),
    ("sqliteish.h", "linux", &["--link", "sqlite3"]),
    ("sqliteish.h", "windows", &["--link", "sqlite3"]),
    ("stbish.h", "linux", &["--link", "stb"]),
    ("unsupported.h", "linux", &[]),
    ("unsupported.h", "windows", &[]),
    ("platform.h", "linux", &[]),
    ("platform.h", "windows", &[]),
    ("platform.h", "macos", &[]),
    ("libc_mini.h", "linux", &[]),
    ("libc_mini.h", "windows", &[]),
];

fn golden_name(header: &str, os: &str) -> String {
    format!("{}.{os}.txt", header.trim_end_matches(".h"))
}

#[test]
fn the_bindings_of_each_header_are_the_goldens() {
    let d = dir();
    for (header, os, flags) in CASES {
        let mut args = vec!["bind".to_string(), format!("headers/{header}"), "--os".to_string(), os.to_string()];
        args.extend(flags.iter().map(|s| s.to_string()));
        let args: Vec<&str> = args.iter().map(|s| s.as_str()).collect();
        let o = common::siq_in(&d, &args);
        assert_eq!(o.status, 0, "{header} {os}: {}", o.stderr);
        let path = d.join("golden").join(golden_name(header, os));
        if blessing() {
            std::fs::write(&path, lf(&o.stdout)).unwrap();
            continue;
        }
        let want = lf(&std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display())));
        assert_eq!(lf(&o.stdout), want, "{header} {os}: the bindings differ from golden/{}", golden_name(header, os));
        // The notes go to the error output, one for each line of the header's comment, and the last line is the count.
        let notes = lf(&o.stderr);
        let last = notes.lines().last().unwrap_or("");
        assert!(last.contains(" functions, ") && last.contains(" declarations skipped"), "{header} {os}: {notes}");
    }
}

#[test]
fn every_golden_is_a_module_that_checks_and_is_formatted() {
    let d = dir();
    let scratch = common::scratch("cheader-check");
    for (header, os, _) in CASES {
        let name = golden_name(header, os);
        let file = scratch.join(format!("{}.sq", name.trim_end_matches(".txt").replace('.', "_")));
        std::fs::copy(d.join("golden").join(&name), &file).unwrap();
        let path = file.to_string_lossy().to_string();
        let o = common::siq_in(&scratch, &["check", &path]);
        assert_eq!(o.status, 0, "{name}: {}{}", o.stdout, o.stderr);
        let o = common::siq_in(&scratch, &["fmt", "--check", &path]);
        assert_eq!(o.status, 0, "{name} is not in the layout of `siq fmt`: {}{}", o.stdout, o.stderr);
    }
}

#[test]
fn the_notes_say_the_line_and_what_was_left_out() {
    let d = dir();
    let o = common::siq_in(&d, &["bind", "headers/unsupported.h", "--os", "linux"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    let e = lf(&o.stderr);
    for want in [
        "unsupported.h:2: `#include <stdio.h>` is ignored",
        "unsupported.h:9: macro `SHIFT_TOO_FAR` is not a constant I can use: a shift by 40 of a 32-bit number",
        "unsupported.h:17: cannot work out `#if UNKNOWN_FUNCTION(2) > 1`",
        "unsupported.h:27: `#error this is read, so it is reported` is in the part that was read",
        "unsupported.h:37: `bit_fields` is not declared: the bit-field `a`",
        "unsupported.h:43: `has_long_double` is not declared: `long double` has no Siqod type",
        "unsupported.h:56: the function `takes_union` is skipped",
        "unsupported.h:62: unknown type name `unknown_type`",
        "unsupported.h:68: the variable `variable_below` is skipped",
        "unsupported.h:72: `inline_with_body` has a body",
        "unsupported.h:78: `;` is expected after `missing_semicolon`",
    ] {
        assert!(e.contains(want), "no note `{want}` in:\n{e}");
    }
    // What was skipped is not written under another name.
    for gone in ["takes_union", "takes_bits", "returns_union", "vector_call", "inline_with_body", "returns_long_double", "BitFields", "HasLongDouble", "missing_semicolon("] {
        assert!(!o.stdout.contains(&format!("pub fn {gone}")) && !o.stdout.contains(&format!("pub struct {gone}")), "{gone} is written:\n{}", o.stdout);
    }
    // The next declaration after a mistake is read.
    for kept in ["next_after_missing", "last_one", "takes_bad_pointer"] {
        assert!(o.stdout.contains(&format!("pub fn {kept}(")), "{kept} is lost:\n{}", o.stdout);
    }
}

#[test]
fn the_command_line_asks_for_what_it_needs() {
    let d = dir();
    let s = common::scratch("cheader-cli");
    let o = common::siq_in(&d, &["bind"]);
    assert_eq!(o.status, 2, "{}", o.stderr);
    assert!(o.stderr.contains("usage: siq bind FILE.h"), "{}", o.stderr);
    let o = common::siq_in(&d, &["bind", "no_such_file.h"]);
    assert_eq!((o.status, o.stderr.contains("cannot read `no_such_file.h`")), (1, true), "{}", o.stderr);
    let o = common::siq_in(&d, &["bind", "headers/demo.h", "--os", "plan9"]);
    assert_eq!((o.status, o.stderr.contains("--os is linux, macos or windows")), (2, true), "{}", o.stderr);
    let o = common::siq_in(&d, &["bind", "headers/demo.h", "--bogus"]);
    assert_eq!((o.status, o.stderr.contains("unknown option `--bogus`")), (2, true), "{}", o.stderr);
    let o = common::siq_in(&d, &["bind", "headers/demo.h", "headers/platform.h"]);
    assert_eq!(o.status, 2, "{}", o.stderr);
    let o = common::siq_in(&d, &["bind", "headers/demo.h", "-o"]);
    assert_eq!(o.status, 2, "{}", o.stderr);
    let o = common::siq_in(&d, &["bind", "headers/demo.h", "-o", &s.join("no_dir/out.sq").to_string_lossy()]);
    assert_eq!((o.status, o.stderr.contains("cannot write")), (1, true), "{}", o.stderr);
    // `-o` writes the file and keeps the text off the standard output; `-D` and `-I` work.
    std::fs::create_dir_all(s.join("inc")).unwrap();
    std::fs::write(s.join("inc/conf.h"), "#define CONF_N 5\ntypedef unsigned int u32_t;\n").unwrap();
    std::fs::write(s.join("api.h"), "#include <conf.h>\n#ifdef WANT_EXTRA\nint extra(u32_t x);\n#endif\nAPI_DECL int main_fn(u32_t a, int b[CONF_N]);\nint after(u32_t a[CONF_N * 2]);\n").unwrap();
    let out = s.join("out.sq");
    let o = common::siq_in(&s, &["bind", "api.h", "-I", "inc", "-DWANT_EXTRA", "-D", "API_DECL=extern", "--os", "linux", "-o", &out.to_string_lossy(), "--link", "mylib"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    assert_eq!(o.stdout, "");
    let text = lf(&std::fs::read_to_string(&out).unwrap());
    for want in ["@link(\"mylib\")\n", "pub const CONF_N:I32=5\n", "pub type U32t=U32\n", "pub fn extra(x:U32t)->I32\n", "pub fn main_fn(a:U32t,b:Ptr[I32])->I32\n", "pub fn after(a:Ptr[U32t])->I32\n"] {
        assert!(text.contains(want), "no `{want}` in:\n{text}");
    }
    // Without `-I` the include is ignored with a note and the type is unknown.
    let o = common::siq_in(&s, &["bind", "api.h", "-D", "API_DECL=extern", "--os", "linux"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    assert!(o.stderr.contains("api.h:1: `#include <conf.h>` is ignored"), "{}", o.stderr);
    assert!(o.stderr.contains("unknown type name `u32_t`"), "{}", o.stderr);
    assert!(!o.stdout.contains("pub fn main_fn"), "{}", o.stdout);
}

#[test]
fn the_library_tests_pass() {
    let d = dir();
    let o = common::siq_in(&d, &["test", "library.sq"]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    assert!(o.stdout.contains(" passed, 0 failed") || o.stdout.contains("0 failed"), "{}", o.stdout);
}

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap() {
        let p = e.unwrap().path();
        let target = to.join(p.file_name().unwrap());
        if p.is_dir() {
            copy_dir(&p, &target);
        } else {
            std::fs::copy(&p, &target).unwrap();
        }
    }
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn the_bindings_of_the_c_runtime_are_called_natively() {
    let os = if cfg!(windows) {
        "windows"
    } else if cfg!(target_os = "macos") {
        "macos"
    } else {
        "linux"
    };
    let work = common::scratch("cheader-native");
    copy_dir(&dir().join("native"), &work);
    std::fs::create_dir_all(work.join("headers")).unwrap();
    std::fs::copy(dir().join("headers/libc_mini.h"), work.join("headers/libc_mini.h")).unwrap();
    let o = common::siq_in(&work, &["bind", "headers/libc_mini.h", "--os", os, "-o", "src/libc.sq"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    let exe = work.join(if cfg!(windows) { "cheader_native.exe" } else { "cheader_native" });
    let o = common::siq_in(&work, &["build", "src/main.sq", "-o", &exe.to_string_lossy(), "--check-leaks"]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    let ran = common::run_exe(&exe, &[]);
    assert_eq!((ran.status.code(), common::text(&ran.stderr)), (Some(0), String::new()), "{}", common::text(&ran.stdout));
    let want = lf(&std::fs::read_to_string(dir().join("native_expected.txt")).unwrap());
    assert_eq!(lf(&common::text(&ran.stdout)), want);
}

/// The text `portable.sq` prints: the goldens of `demo.h` (linux, windows) and `platform.h` (macos).
fn portable_lines() -> String {
    let g = |n: &str| lf(&std::fs::read_to_string(dir().join("golden").join(n)).unwrap());
    format!("{}{}{}", g("demo.linux.txt"), g("demo.windows.txt"), g("platform.macos.txt"))
}

#[test]
fn the_reader_is_the_same_on_the_interpreter_natively_and_on_wasm() {
    let d = dir();
    let o = common::siq_in(&d, &["run", "portable.sq"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""));
    assert_eq!(lf(&o.stdout), portable_lines(), "interpreter");
    let work = common::scratch("cheader-portable");
    #[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
    {
        let exe = work.join(if cfg!(windows) { "portable.exe" } else { "portable" });
        let o = common::siq_in(&d, &["build", "portable.sq", "-o", &exe.to_string_lossy(), "--check-leaks"]);
        assert_eq!(o.status, 0, "{}", o.stderr);
        for threads in ["1", "8"] {
            let ran = common::output_within(Command::new(&exe).env("SIQ_THREADS", threads)).unwrap();
            assert_eq!((ran.status.code(), common::text(&ran.stderr)), (Some(0), String::new()), "{threads} threads");
            assert_eq!(lf(&common::text(&ran.stdout)), portable_lines(), "native, {threads} threads");
        }
    }
    let module = work.join("portable.wasm");
    let o = common::siq_in(&d, &["build", "portable.sq", "--target", "wasm", "-o", &module.to_string_lossy()]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    match runtime() {
        None => eprintln!("skipped: no WASI runtime (wasmtime or node)"),
        Some(cmd) => {
            let ran = common::output_within(Command::new(&cmd[0]).args(&cmd[1..]).arg(&module)).unwrap();
            assert_eq!((ran.status.code(), common::text(&ran.stderr)), (Some(0), String::new()));
            assert_eq!(lf(&common::text(&ran.stdout)), portable_lines(), "wasm");
        }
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
