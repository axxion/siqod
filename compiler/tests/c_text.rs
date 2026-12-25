//! Text that crosses to C and back (`docs/semantics.md` U2b): a NUL inside a text, where C would end it, and bytes from C that are not
//! UTF-8 trap on the interpreter and natively, `Bytes` crosses as it is, and a name with a NUL is an error of `std.ffi` and `std.mmap`.

mod common;

fn body(lines: &str) -> String {
    let lines: String = lines.lines().map(|l| format!("        {l}\n")).collect();
    format!("fn main() !unsafe {{\n    unsafe {{\n{lines}    }}\n}}\n")
}

/// The output and the message of the trap ("" without one), the same on the interpreter and natively.
fn both(src: &str) -> (String, String) {
    let (out, trap) = common::interp_full(src, &[]).expect("the program checks");
    let here = (out, trap.unwrap_or_default());
    if cfg!(any(target_arch = "x86_64", target_arch = "aarch64")) {
        let exe = common::build_exe("c_text", src, &[]).unwrap();
        let ran = common::run_exe(&exe, &[]);
        let trap = if ran.status.success() { String::new() } else { common::trap_message(&common::text(&ran.stderr)) };
        assert_eq!((common::text(&ran.stdout), trap), here, "native and interpreter differ:\n{src}");
    }
    here
}

const BAD: &str = "let p: Ptr[U8] = Ptr.alloc(8)\nfor (i, x) in [97, 255, 206, 187, 226, 130, 0].enumerate() {\n    p.offset(i).write(x.to[U8]())\n}\n";

#[test]
fn a_nul_inside_a_text_traps() {
    let (out, trap) = both(&body("print(\"before\")\nlet n = Char.from_code(0)\nlet p = \"ab{n}cd\".to_c()\np.free()"));
    assert_eq!(out, "before\n");
    assert!(trap.contains("to_c: the text holds a NUL at byte 2"), "{trap}");
    let (_, trap) = both(&body("let n = Char.from_code(0)\nlet p = \"é{n}\".to_utf16_c()\np.free()"));
    assert!(trap.contains("to_utf16_c: the text holds a NUL at byte 2"), "{trap}");
}

#[test]
fn text_from_c_that_is_not_utf8_traps() {
    let (_, trap) = both(&body(&format!("{BAD}print(Str.from_c(p))")));
    assert!(trap.contains("from_c: the text is not UTF-8 at byte 1"), "{trap}");
}

#[test]
fn bytes_cross_as_they_are() {
    let rest = "let b = Bytes.from_c(p)\nprint(b.text().is_none())\nprint(b.text_lossy())\np.free()\nlet n = Char.from_code(0)\nlet q = \"ab{n}cd\".to_bytes().to_c()\nprint(q.offset(3).read())\nprint(q.offset(5).read())\nprint(Str.from_c(q))\nq.free()\nlet r = \"\".to_c()\nprint(Str.from_c(r) == \"\")\nr.free()\nprint(\"ünï\".to_bytes().text_lossy())";
    let (out, trap) = both(&body(&format!("{BAD}{rest}")));
    assert_eq!((out.as_str(), trap.as_str()), ("true\na\u{fffd}λ\u{fffd}\u{fffd}\n99\n0\nab\ntrue\nünï\n", ""));
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn a_name_with_a_nul_is_an_error_of_the_library() {
    let src = r#"use std.ffi
use std.fs
use std.mmap
fn main() !fs !ffi !unsafe {
    let n = Char.from_code(0)
    let _w = fs.write_text("m", "x")
    match mmap.map("m{n}zz") {
        ok(_) => print("mapped")
        err(_) => print("no map")
    }
    match ffi.open("m{n}zz") {
        ok(_) => print("opened")
        err(e) => print(e)
    }
    let name = if Int.os_windows() { "kernel32" } else if Int.os_macos() { "/usr/lib/libSystem.B.dylib" } else { "libc.so.6" }
    match ffi.open(name) {
        ok(l) => print(l.symbol("abs{n}zz").is_some())
        err(e) => print(e)
    }
}
"#;
    let exe = common::build_exe("c_name", src, &[]).unwrap();
    let ran = std::process::Command::new(&exe).current_dir(exe.parent().unwrap()).output().unwrap();
    assert_eq!(common::text(&ran.stdout), "no map\ncannot load a library whose name holds a NUL\nfalse\n", "{}", common::text(&ran.stderr));
}
