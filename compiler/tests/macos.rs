//! The macOS AArch64 target: every program that builds for Linux builds for macOS, into a Mach-O image
//! whose code signature covers it; on an Apple Silicon Mac the programs run and print what the
//! interpreter prints (`bench/perf/scaled.py` checks the scaled workloads against Rust there).

use std::path::{Path, PathBuf};

use siqod::codegen::Target;
use siqod::driver;
use siqod::lower::Options;
use siqod::source::SourceFile;

fn sources(dir: &Path, out: &mut Vec<PathBuf>) {
    let mut entries: Vec<_> = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().path()).collect();
    entries.sort();
    for p in entries {
        if p.is_dir() {
            sources(&p, out);
        } else if p.extension().is_some_and(|e| e == "sq") {
            out.push(p);
        }
    }
}

/// The examples and the test programs of the repository.
fn programs() -> Vec<PathBuf> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut files = vec![];
    for dir in ["../examples", "tests/opt", "tests/opt_traps", "tests/heap", "tests/lib", "tests/comptime"] {
        sources(&root.join(dir), &mut files);
    }
    files.retain(|p| !p.ends_with("errors.sq") && !p.ends_with("concurrency.sq"));
    files
}

fn executable(text: &str, target: Target, check_leaks: bool) -> Option<Result<Vec<u8>, Vec<String>>> {
    let file = SourceFile::new("t.sq", text);
    let mut diags = vec![];
    let (prog, mut cx) = driver::build(&file, &mut diags, Options::default())?;
    Some(siqod::codegen::executable(&prog, &mut cx, target, siqod::runtime::RuntimeOptions { check_leaks }))
}

fn u32_at(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(b[at..at + 4].try_into().unwrap())
}

fn be32_at(b: &[u8], at: usize) -> u32 {
    u32::from_be_bytes(b[at..at + 4].try_into().unwrap())
}

/// Check the Mach-O header and that the code signature's page hashes are those of the file.
fn check_image(name: &str, b: &[u8]) {
    assert_eq!(u32_at(b, 0), 0xFEED_FACF, "{name}: not a 64-bit Mach-O image");
    assert_eq!(u32_at(b, 4), 0x0100_000C, "{name}: not ARM64");
    let (ncmds, mut at) = (u32_at(b, 16), 32);
    let mut signature = None;
    for _ in 0..ncmds {
        if u32_at(b, at) == 0x1D {
            signature = Some((u32_at(b, at + 8) as usize, u32_at(b, at + 12) as usize));
        }
        at += u32_at(b, at + 4) as usize;
    }
    let (off, size) = signature.unwrap_or_else(|| panic!("{name}: no code signature"));
    assert_eq!(off + size, b.len(), "{name}: the signature ends the file");
    assert_eq!(be32_at(b, off), 0xFADE_0CC0);
    let cd = off + be32_at(b, off + 16) as usize;
    assert_eq!(be32_at(b, cd), 0xFADE_0C02);
    let (hashes, slots, limit) = (cd + be32_at(b, cd + 16) as usize, be32_at(b, cd + 28) as usize, be32_at(b, cd + 32) as usize);
    assert_eq!(limit, off, "{name}: the signature covers everything before it");
    for (i, page) in b[..limit].chunks(0x1000).enumerate() {
        assert!(i < slots);
        assert_eq!(&b[hashes + 32 * i..hashes + 32 * (i + 1)], &siqod::lock::sha256(page), "{name}: hash of page {i}");
    }
}

#[test]
fn programs_build_for_macos_where_they_build_for_linux() {
    let mut built = 0;
    for path in programs() {
        let text = std::fs::read_to_string(&path).unwrap().replace("\r\n", "\n");
        let name = path.file_name().unwrap().to_string_lossy().to_string();
        let (Some(linux), Some(macos)) = (executable(&text, Target::Linux, false), executable(&text, Target::MacOS, false)) else { continue };
        match (linux, macos) {
            (Ok(_), Ok(image)) => {
                check_image(&name, &image);
                built += 1;
            }
            (Err(a), Err(b)) => assert_eq!(a, b, "{name}: the errors differ"),
            (a, b) => panic!("{name}: linux {:?}, macos {:?}", a.err(), b.err()),
        }
    }
    assert!(built >= 100, "{built} programs built");
}

/// Run every program that calls no C function natively (with leak checks) and on the interpreter:
/// same output, and a trap (one `error:` line, exit code 101) where the interpreter traps.
#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
#[test]
fn programs_run_on_macos_like_on_the_interpreter() {
    let dir = std::env::temp_dir().join(format!("siqod-macos-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut compared = 0;
    for path in programs() {
        let text = std::fs::read_to_string(&path).unwrap().replace("\r\n", "\n");
        let name = path.file_stem().unwrap().to_string_lossy().to_string();
        // The HTTP server example serves until it is stopped.
        if text.contains("extern \"c\"") || name == "http_server" {
            continue;
        }
        let Some(Ok(image)) = executable(&text, Target::MacOS, true) else { continue };
        let exe = dir.join(&name);
        std::fs::write(&exe, image).unwrap();
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755)).unwrap();
        let native = std::process::Command::new(&exe).current_dir(&dir).output().unwrap();
        let t = text.clone();
        let (out, trap) = driver::with_big_stack(move || {
            let file = SourceFile::new("t.sq", t);
            let mut diags = vec![];
            let (prog, cx) = driver::build(&file, &mut diags, Options::default()).unwrap();
            let mut it = siqod::interp::Interp::new(&prog, &cx);
            let r = it.call(prog.main.unwrap(), vec![]);
            let out = it.out.borrow().clone();
            (out, r.err().map(|t| t.msg))
        });
        assert_eq!(String::from_utf8_lossy(&native.stdout), out, "{name}: output");
        match trap {
            None => assert_eq!(native.status.code(), Some(0), "{name}: {}", String::from_utf8_lossy(&native.stderr)),
            Some(msg) => {
                // The interpreter words some messages with the values (`index 7 out of bounds for length 3`).
                assert_eq!(native.status.code(), Some(101), "{name}: exit status");
                let err = String::from_utf8_lossy(&native.stderr).trim_end().to_string();
                assert!(err.starts_with("error: ") && !err.contains('\n'), "{name}: trap `{err}`, interpreter `{msg}`");
            }
        }
        compared += 1;
    }
    let _ = std::fs::remove_dir_all(&dir);
    assert!(compared >= 100, "{compared} programs compared");
}

/// The crash handler and the heap limit: a stack overflow, a wild pointer and a program that takes
/// too much memory stop with a message and exit code 101.
#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
#[test]
fn crashes_and_exhausted_memory_end_with_a_message() {
    let cases = [
        ("fn depth(n: Int) -> Int {\n    if n == 0 { 0 } else { 1 + depth(n - 1) }\n}\npub fn main() {\n    let _x = depth(100000000)\n}\n", "error: stack overflow: recursion too deep"),
        ("use std.io\npub fn main() !io !unsafe {\n    unsafe {\n        let p: Ptr[Int] = Ptr.from_addr(16)\n        io.print(\"{p.read()}\")\n    }\n}\n", "error: invalid memory access"),
        ("use std.io\npub fn main() !io {\n    var s = \"x\"\n    loop {\n        s = s + s\n        if s.len() > 1 << 40 {\n            io.print(s)\n        }\n    }\n}\n", "error: out of memory"),
    ];
    let dir = std::env::temp_dir().join(format!("siqod-macos-crash-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    for (i, (text, want)) in cases.iter().enumerate() {
        let image = executable(text, Target::MacOS, false).unwrap().unwrap();
        let exe = dir.join(format!("c{i}"));
        std::fs::write(&exe, image).unwrap();
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755)).unwrap();
        let out = std::process::Command::new(&exe).output().unwrap();
        assert_eq!(out.status.code(), Some(101), "{want}");
        assert_eq!(String::from_utf8_lossy(&out.stderr).trim_end(), *want);
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// A C function with seven arguments (2.7d): the seventh goes in x6, as AAPCS64 wants, not on the
/// stack as System V would put it; `getnameinfo` then honours its flags (`NI_NUMERICHOST` or none).
#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
#[test]
fn c_calls_use_eight_integer_registers() {
    let text = "use std.io\nextern \"c\" {\n    fn getnameinfo(sa: Ptr[U8], salen: U32, host: Ptr[U8], hostlen: U32, serv: Ptr[U8], servlen: U32, flags: I32) -> I32\n}\nfn name(flags: I32) -> Str !ffi !unsafe {\n    unsafe {\n        let sa: Ptr[U8] = Ptr.alloc(16)\n        sa.write(16)\n        sa.offset(1).write(2)\n        sa.offset(4).write(127)\n        sa.offset(7).write(1)\n        let host: Ptr[U8] = Ptr.alloc(256)\n        let serv: Ptr[U8] = Ptr.alloc(32)\n        let r = getnameinfo(sa, 16, host, 256, serv, 32, flags)\n        let s = \"{r} {Str.from_c(host)}\"\n        sa.free()\n        host.free()\n        serv.free()\n        s\n    }\n}\npub fn main() !io !ffi !unsafe {\n    io.print(name(2))\n    io.print(name(0))\n}\n";
    let image = executable(text, Target::MacOS, false).unwrap().unwrap();
    let dir = std::env::temp_dir().join(format!("siqod-macos-ffi-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let exe = dir.join("gni");
    std::fs::write(&exe, image).unwrap();
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755)).unwrap();
    let out = std::process::Command::new(&exe).output().unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(String::from_utf8_lossy(&out.stdout), "0 127.0.0.1\n0 localhost\n");
}
