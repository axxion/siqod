//! `std.ffi` (5.9g0, P3 and P4): a library and a symbol found at run time (`ffi.open`, `lib.symbol`, called through a `@fnptr`
//! function), a library or symbol that is not there as a value, and a C union as a byte image (`ffi.Image`). Native programs only:
//! the interpreter cannot call C and `wasm` refuses raw memory.
#![cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]

mod common;

#[test]
fn a_library_is_opened_at_run_time_and_a_union_is_a_byte_image() {
    let dir = common::scratch("ffi-open");
    std::fs::copy(common::root().join("compiler/tests/ffi_open/ffi_open.sq"), dir.join("ffi_open.sq")).unwrap();
    let exe = dir.join(if cfg!(windows) { "ffi_open.exe" } else { "ffi_open" });
    let o = common::siq_in(&dir, &["build", "ffi_open.sq", "-o", &exe.to_string_lossy(), "--check-leaks"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    let ran = common::run_exe(&exe, &[]);
    assert_eq!((ran.status.code(), String::from_utf8_lossy(&ran.stderr).into_owned()), (Some(0), String::new()));
    assert_eq!(
        common::text(&ran.stdout),
        "abs 42 7\nmissing: true\nsymbols true\ncolor 0.25 0.5 1.0 2.0 1065353216 1073741824\ndepth 1.0 stencil 255 1065353216\ndouble 1.5 4609434218613702656 4609434218613702656 63\n"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// The image traps outside its bytes.
#[test]
fn an_access_outside_the_image_traps() {
    let dir = common::scratch("ffi-image-trap");
    std::fs::write(dir.join("t.sq"), "use std.io\nuse std.ffi\npub fn main() !io !unsafe {\n    let img = ffi.Image.new(8)\n    img.set_f32(4, 1.0)\n    io.print(\"{img.f32(4)}\")\n    img.set_f32(6, 1.0)\n}\n").unwrap();
    let exe = dir.join(if cfg!(windows) { "t.exe" } else { "t" });
    let o = common::siq_in(&dir, &["build", "t.sq", "-o", &exe.to_string_lossy()]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    let ran = common::run_exe(&exe, &[]);
    assert_ne!(ran.status.code(), Some(0));
    assert_eq!(common::text(&ran.stdout), "1.0\n");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The test of a range does not add to the offset: near the end of `Int` it overflowed and stopped with "integer overflow" instead of
/// saying that the access is outside, in `ffi.Image` and in the interpreter's memory.
#[test]
fn an_access_near_the_end_of_int_is_outside() {
    let image = "use std.ffi\nfn main() !stdio !unsafe {\n    let img = ffi.Image.new(8)\n    print(img.u8(9223372036854775807))\n}\n";
    let trap = common::interp(image).unwrap_err();
    assert!(trap.contains("are outside an image of 8"), "{trap}");
    let memory = "fn main() !stdio !unsafe {\n    unsafe {\n        let a: Ptr[Int] = Ptr.alloc(1)\n        a.write(1)\n        let p: Ptr[Int] = Ptr.from_addr(9223372036854775804)\n        print(p.read())\n    }\n}\n";
    let trap = common::interp(memory).unwrap_err();
    assert!(trap.contains("invalid memory access"), "{trap}");
}

fn contains(haystack: &[u8], needle: &str) -> bool {
    haystack.windows(needle.len()).any(|w| w == needle.as_bytes())
}

/// Each target links the library of its own loader and no other: `libdl.so.2` on Linux, libSystem on a Mac, `kernel32` on Windows
/// (an import is named by its symbol, so a second `dlopen` block once gave the Linux program libSystem, and a Mac one libdl).
#[test]
fn each_target_imports_only_its_own_loader() {
    let dir = common::scratch("ffi-imports");
    std::fs::write(dir.join("t.sq"), "use std.io\nuse std.ffi\npub fn main() !io !ffi !unsafe {\n    match ffi.open(\"m\") {\n        ok(l) => {\n            io.print(\"{l.symbol(\"cos\").is_some()}\")\n            l.close()\n        }\n        err(e) => io.print(e)\n    }\n}\n").unwrap();
    for (target, kernel32, libdl, libsystem) in [("windows", true, false, false), ("linux", false, true, false), ("linux-arm64", false, true, false), ("macos", false, false, true)] {
        let out = dir.join(format!("out-{target}"));
        let o = common::siq_in(&dir, &["build", "t.sq", "--target", target, "-o", out.to_str().unwrap()]);
        assert_eq!(o.status, 0, "{target}: {}{}", o.stdout, o.stderr);
        let bytes = std::fs::read(&out).unwrap();
        assert_eq!(contains(&bytes, "kernel32") && contains(&bytes, "LoadLibraryA"), kernel32, "{target}: kernel32");
        assert_eq!(contains(&bytes, "libdl.so.2") && contains(&bytes, "dlopen"), libdl, "{target}: libdl");
        assert_eq!(contains(&bytes, "libSystem.B.dylib") && contains(&bytes, "dlopen"), libsystem, "{target}: libSystem");
        assert!(libdl || !contains(&bytes, "libdl"), "{target}: libdl");
        assert!(libsystem || !contains(&bytes, "libSystem"), "{target}: libSystem");
        assert!(kernel32 || !contains(&bytes, "kernel32"), "{target}: kernel32");
    }
    let _ = std::fs::remove_dir_all(&dir);
}
