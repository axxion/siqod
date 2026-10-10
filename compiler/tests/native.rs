//! Native executables: build with `siq`'s own backend and linker, run them.
#![cfg(all(target_arch = "x86_64", any(windows, target_os = "linux")))]

use std::process::Command;

use siqod::driver;
use siqod::lower::Options;
use siqod::source::SourceFile;

fn exe(name: &str, src: &str) -> std::path::PathBuf {
    let file = SourceFile::new(format!("{name}.sq"), src);
    let mut diags = vec![];
    let (prog, cx) = driver::build(&file, &mut diags, Options::default()).unwrap_or_else(|| panic!("{}", siqod::diag::render_human(&diags, &file)));
    #[cfg(windows)]
    let bytes = siqod::pe::build_exe(&prog, &cx, siqod::runtime::RuntimeOptions { check_leaks: true });
    #[cfg(target_os = "linux")]
    let bytes = siqod::elf::build_elf(&prog, &cx, siqod::runtime::RuntimeOptions { check_leaks: true });
    let bytes = bytes.unwrap_or_else(|e| panic!("{}", e.join("\n")));
    let dir = std::env::temp_dir().join("siqod-native-tests");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(format!("{name}-{}.exe", std::process::id()));
    std::fs::write(&path, bytes).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    path
}

fn run(name: &str, src: &str) -> (i32, String, String) {
    let path = exe(name, src);
    let out = Command::new(&path).output().unwrap();
    let _ = std::fs::remove_file(&path);
    (out.status.code().unwrap_or(-1), String::from_utf8_lossy(&out.stdout).into_owned(), String::from_utf8_lossy(&out.stderr).into_owned())
}

#[test]
fn hello_world() {
    let (code, out, _) = run("hello", "use std.io\npub fn main() !io {\n    io.print(\"Hello, world!\")\n    io.print(\"Merhaba, dünya!\")\n}\n");
    assert_eq!(code, 0);
    assert_eq!(out.replace("\r\n", "\n"), "Hello, world!\nMerhaba, dünya!\n");
}

#[test]
fn computation_checked_by_assert() {
    let src = "use std.io\nfn fib(n: Int) -> Int {\n    if n < 2 { n } else { fib(n - 1) + fib(n - 2) }\n}\nfn depth(n: Int) -> Int {\n    if n == 0 { 0 } else { 1 + depth(n - 1) }\n}\npub fn main() !io !panic {\n    assert fib(25) == 75025, \"fib\"\n    assert depth(100000) == 100000, \"depth\"\n    io.print(\"ok\")\n}\n";
    let (code, out, err) = run("compute", src);
    assert_eq!((code, out.trim(), err.as_str()), (0, "ok", ""));
}

#[test]
fn traps_report_and_exit_101() {
    let (code, out, err) = run("overflow", "fn add(a: U8, b: U8) -> U8 {\n    a + b\n}\npub fn main() {\n    let _x = add(200, 100)\n}\n");
    assert_eq!(code, 101);
    assert_eq!(out, "");
    assert_eq!(err.trim(), "error: integer overflow");
    let (code, _, err) = run("assert", "pub fn main() !panic {\n    assert 1 + 1 == 3, \"math is broken\"\n}\n");
    assert_eq!((code, err.trim()), (101, "error: math is broken"));
    let (code, _, err) = run("contract", "fn half(n: Int) -> Int\n    requires n % 2 == 0\n{\n    n / 2\n}\npub fn main() {\n    var k = 7\n    let _h = half(k)\n}\n");
    assert_eq!((code, err.trim()), (101, "error: requires #1 of `half` failed"));
}

#[test]
fn builds_are_reproducible() {
    let src = "use std.io\npub fn main() !io {\n    io.print(\"same\")\n}\n";
    let a = std::fs::read(exe("repro-a", src)).unwrap();
    let b = std::fs::read(exe("repro-b", src)).unwrap();
    assert_eq!(a, b);
}
