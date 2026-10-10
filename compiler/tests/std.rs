//! The standard library: checked like user code, run on the interpreter and natively.

use siqod::driver;
use siqod::interp::Interp;
use siqod::lower::Options;
use siqod::source::SourceFile;

fn interp(src: &'static str) -> Result<String, String> {
    driver::with_big_stack(move || {
        let file = SourceFile::new("t.sq", src);
        let mut diags = vec![];
        let Some((prog, cx)) = driver::build(&file, &mut diags, Options::default()) else {
            panic!("{}", siqod::diag::render_human(&diags, &file));
        };
        let mut it = Interp::new(&prog, &cx);
        let r = it.call(prog.main.unwrap(), vec![]);
        let out = it.out.borrow().clone();
        r.map(|_| out).map_err(|t| t.msg)
    })
}

fn codes(src: &str) -> Vec<&'static str> {
    let file = SourceFile::new("t.sq", src);
    let mut diags = vec![];
    driver::check(&file, &mut diags);
    diags.iter().map(|d| d.code).collect()
}

const MATH: &str = "use std.io\nuse std.math\npub fn main() !io !panic {\n    io.print(\"{math.min(3, 9)} {math.max(3, 9)} {math.min(\"b\", \"a\")} {math.clamp(15, 0, 10)}\")\n    io.print(\"{math.gcd(-1071, 462)} {math.pow(3, 13)} {math.abs(-7)}\")\n    let r = math.sqrt(2.0)\n    io.print(\"{r > 1.414 and r < 1.415} {math.PI > 3.14}\")\n}\n";

#[test]
fn math_module() {
    assert_eq!(interp(MATH).unwrap(), "3 9 a 10\n21 1594323 7\ntrue true\n");
}

#[test]
fn option_and_result_methods() {
    let out = interp("use std.io\nfn half(n: Int) -> Opt[Int] {\n    if n % 2 == 0 { some(n / 2) } else { none }\n}\npub fn main() !io !panic {\n    let a = half(10).unwrap()\n    let b = half(3).unwrap_or(-1)\n    let c = half(3).ok_or(\"odd\")\n    io.print(\"{a} {b} {half(4).is_some()} {half(5).is_none()} {c.is_err()} {c.ok().is_none()}\")\n}\n").unwrap();
    assert_eq!(out, "5 -1 true true true true\n");
    let err = interp("pub fn main() !panic {\n    let x: Opt[Int] = none\n    let _y = x.unwrap()\n}\n").unwrap_err();
    assert_eq!(err, "called `unwrap` on `none`");
}

#[test]
fn unknown_members_and_effects() {
    let file = SourceFile::new("t.sq", "use std.io\npub fn main() !io {\n    io.pritn(\"x\")\n}\n");
    let mut diags = vec![];
    driver::check(&file, &mut diags);
    assert_eq!(diags[0].code, "E0209");
    assert_eq!(diags[0].fixes[0].with, "print");
    // `io.print` performs `!io`, so `main` must declare it.
    assert_eq!(codes("use std.io\npub fn main() {\n    io.print(\"x\")\n}\n"), vec!["E0440"]);
    // Library code is checked but never reported against the user's file.
    assert!(codes("pub fn main() {\n}\n").is_empty());
}

#[cfg(all(target_arch = "x86_64", any(windows, target_os = "linux")))]
#[test]
fn library_runs_natively() {
    let src = "use std.io\nuse std.math\nfn half(n: Int) -> Opt[Int] {\n    if n % 2 == 0 { some(n / 2) } else { none }\n}\npub fn main() !io !panic {\n    io.print(\"{math.gcd(-1071, 462)} {math.pow(3, 13)} {math.max(4, 2)} {half(10).unwrap()} {half(3).unwrap_or(-1)}\")\n    io.print(\"{math.sqrt(16.0) == 4.0}\")\n    let _boom = half(1).expect(\"odd input\")\n}\n";
    let file = SourceFile::new("t.sq", src);
    let mut diags = vec![];
    let (prog, mut cx) = driver::build(&file, &mut diags, Options::default()).unwrap();
    let opts = siqod::runtime::RuntimeOptions { check_leaks: true };
    #[cfg(windows)]
    let bytes = siqod::pe::build_exe(&prog, &mut cx, opts).unwrap();
    #[cfg(target_os = "linux")]
    let bytes = siqod::elf::build_elf(&prog, &mut cx, opts).unwrap();
    let path = std::env::temp_dir().join(format!("siqod-std-{}.exe", std::process::id()));
    std::fs::write(&path, bytes).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let out = std::process::Command::new(&path).output().unwrap();
    let _ = std::fs::remove_file(&path);
    assert_eq!(String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n"), "21 1594323 4 5 -1\ntrue\n");
    assert_eq!(out.status.code(), Some(101));
    assert_eq!(String::from_utf8_lossy(&out.stderr).trim(), "error: odd input");
}
