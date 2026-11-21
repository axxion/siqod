//! `std.ffi` (5.9g0, P3 and P4): a library and a symbol found at run time (`ffi.open`, `lib.symbol`, called through a `@fnptr`
//! function), a library or symbol that is not there as a value, and a C union as a byte image (`ffi.Image`). Native programs only:
//! the interpreter cannot call C and `wasm` refuses raw memory.
#![cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", target_os = "macos")))]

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
