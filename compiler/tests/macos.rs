//! The macOS AArch64 target: every program that builds for Linux builds for macOS, into a Mach-O image
//! whose code signature covers it; on an Apple Silicon Mac the programs run and print what the
//! interpreter prints (`bench/perf/scaled.py` checks the scaled workloads against Rust there). The images are
//! built by the compiler under test.

mod common;

use std::path::{Path, PathBuf};

/// The targets `siq build --target` names.
#[derive(Clone, Copy)]
enum Target {
    Linux,
    MacOS,
}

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
    common::build_target("t.sq", text, match target {
        Target::Linux => "linux",
        Target::MacOS => "macos",
    }, check_leaks)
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
        assert_eq!(&b[hashes + 32 * i..hashes + 32 * (i + 1)], &common::sha256::sha256(page), "{name}: hash of page {i}");
    }
}

#[test]
fn programs_build_for_macos_where_they_build_for_linux() {
    // The programs are independent: eight at a time.
    let built: usize = common::parallel(&programs(), |path| {
        let text = std::fs::read_to_string(path).unwrap().replace("\r\n", "\n");
        let name = path.file_name().unwrap().to_string_lossy().to_string();
        let (Some(linux), Some(macos)) = (executable(&text, Target::Linux, false), executable(&text, Target::MacOS, false)) else { return 0 };
        match (linux, macos) {
            (Ok(_), Ok(image)) => {
                check_image(&name, &image);
                1
            }
            (Err(a), Err(b)) => {
                assert_eq!(a, b, "{name}: the errors differ");
                0
            }
            (a, b) => panic!("{name}: linux {:?}, macos {:?}", a.err(), b.err()),
        }
    })
    .into_iter()
    .sum();
    assert!(built >= 100, "{built} programs built");
}

/// Run every program that calls no C function natively (with leak checks) and on the interpreter:
/// same output, and a trap (one `error:` line, exit code 101) where the interpreter traps.
#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
#[test]
fn programs_run_on_macos_like_on_the_interpreter() {
    let dir = common::tmp_base().join(format!("siqod-macos-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut compared = 0;
    for path in programs() {
        let text = std::fs::read_to_string(&path).unwrap().replace("\r\n", "\n");
        if common::left_out_here(&path) {
            continue;
        }
        let name = path.file_stem().unwrap().to_string_lossy().to_string();
        // The servers (`http_server`, `netplay_echo/src/server`) serve until they are stopped.
        if text.contains("extern \"c\"") || name == "http_server" || name == "server" {
            continue;
        }
        // These print measured frame times, so two runs differ (`opt.rs` leaves them out for the same reason); `chunk_queue` also takes minutes on the interpreter.
        if name == "background_worker" || name == "chunk_queue" {
            continue;
        }
        // `regex_kernel.sq` prints whether the interpreter's regex kernel is on (`kernel 1` there, `kernel 0` in every built program, by design), so its first line differs
        // from the interpreter's; `tests/regex_kernel.rs` (`the_same_digest_natively`) runs it on this target and compares the rest, as `wasm.rs` leaves it out for the same reason.
        if name == "regex_kernel" {
            continue;
        }
        let Some(Ok(image)) = executable(&text, Target::MacOS, true) else { continue };
        let exe = dir.join(&name);
        std::fs::write(&exe, image).unwrap();
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755)).unwrap();
        let native = std::process::Command::new(&exe).current_dir(&dir).output().unwrap();
        // A program that uses the GPU says `skip: VK...` where there is no Vulkan loader (the Mac has none), and the interpreter has no GPU to ask: nothing to compare.
        if String::from_utf8_lossy(&native.stdout).lines().any(|l| l.starts_with("skip: VK")) {
            continue;
        }
        let (out, trap, status) = {
            let d = common::program("t.sq", &text);
            let o = common::siq_in(&d, &["run", "t.sq"]);
            let _ = std::fs::remove_dir_all(&d);
            (o.stdout, (o.status == 101).then(|| common::trap_message(&o.stderr)), o.status)
        };
        assert_eq!(String::from_utf8_lossy(&native.stdout), out, "{name}: output");
        match trap {
            None => assert_eq!(native.status.code(), Some(status), "{name}: {}", String::from_utf8_lossy(&native.stderr)),
            Some(msg) => {
                // The same words as the interpreter's, values included (`index 7 out of bounds for length 3`).
                assert_eq!(native.status.code(), Some(101), "{name}: exit status");
                // The message, the two sides of a failed contract, then the call trace (`  in NAME at FILE:LINE`).
                let err = String::from_utf8_lossy(&native.stderr).trim_end().to_string();
                assert!(err.lines().next() == Some(format!("error: {msg}").as_str()) && err.lines().skip(1).all(|l| ["  in ", "  left: ", "  right: "].iter().any(|p| l.starts_with(p))), "{name}: trap `{err}`, interpreter `{msg}`");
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
    let dir = common::tmp_base().join(format!("siqod-macos-crash-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    for (i, (text, want)) in cases.iter().enumerate() {
        let image = executable(text, Target::MacOS, false).unwrap().unwrap();
        let exe = dir.join(format!("c{i}"));
        std::fs::write(&exe, image).unwrap();
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755)).unwrap();
        let out = std::process::Command::new(&exe).output().unwrap();
        assert_eq!(out.status.code(), Some(101), "{want}");
        // The message, then the call trace (none for memory that ran out).
        assert_eq!(String::from_utf8_lossy(&out.stderr).lines().next(), Some(*want));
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
    let dir = common::tmp_base().join(format!("siqod-macos-ffi-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let exe = dir.join("gni");
    std::fs::write(&exe, image).unwrap();
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755)).unwrap();
    let out = std::process::Command::new(&exe).output().unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(String::from_utf8_lossy(&out.stdout), "0 127.0.0.1\n0 localhost\n");
}

/// `File.sync_full` on macOS issues `fcntl(fd, F_FULLFSYNC)` (what `fsync` does not do: it leaves the data in the drive's cache) and, when
/// the system refuses that request, `fsync`; `sync` and `sync_data` are `fsync` and never `fcntl`. The calls are seen by a library that is
/// inserted into the program (`DYLD_INSERT_LIBRARIES`, no privilege needed) and wraps `fsync` and `fcntl`, written in C
/// (`tests/macos_sync/interpose.c`), so a C compiler is needed (the command line tools); without one the test says so and passes.
#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
#[test]
fn sync_full_issues_the_full_flush_and_falls_back_to_fsync() {
    let dir = common::scratch("macos-sync");
    let lib = dir.join("interpose.dylib");
    let built = std::process::Command::new("cc").args(["-dynamiclib", "-o"]).arg(&lib).arg(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/macos_sync/interpose.c")).output();
    if !built.is_ok_and(|o| o.status.success()) {
        eprintln!("skipped: no C compiler (xcode-select --install): the calls of the sync functions are not observed");
        return;
    }
    let text = "use std.fs\nfn main() {\n    let f = fs.create(\"f.bin\").unwrap()\n    f.write_text(\"data\").unwrap()\n    print(\"sync {f.sync().is_ok()}\")\n    print(\"data {f.sync_data().is_ok()}\")\n    print(\"full {f.sync_full().is_ok()}\")\n    f.close().unwrap()\n}\n";
    let image = executable(text, Target::MacOS, false).unwrap().unwrap();
    let exe = dir.join("sync");
    std::fs::write(&exe, image).unwrap();
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755)).unwrap();
    for (refuse, want) in [(false, "fsync\nfsync\nfcntl F_FULLFSYNC\n"), (true, "fsync\nfsync\nfcntl F_FULLFSYNC\nfsync\n")] {
        let mut cmd = std::process::Command::new(&exe);
        cmd.current_dir(&dir).env("DYLD_INSERT_LIBRARIES", &lib);
        if refuse {
            cmd.env("SIQ_FAIL_FULLFSYNC", "1");
        }
        let out = cmd.output().unwrap();
        assert_eq!(String::from_utf8_lossy(&out.stdout), "sync true\ndata true\nfull true\n", "refuse {refuse}");
        assert_eq!(String::from_utf8_lossy(&out.stderr).replace("interposed: ", ""), want, "refuse {refuse}");
    }
    // 9.547: `write_atomic` flushes the temporary file with the full flush and the directory with `fsync` (a drive's cache is not the disk).
    let text = "use std.fs\nfn main() {\n    fs.write_atomic(\"a.bin\", Bytes.of([1, 2, 3])).unwrap()\n    print(\"done\")\n}\n";
    let image = executable(text, Target::MacOS, false).unwrap().unwrap();
    let exe = dir.join("atomic");
    std::fs::write(&exe, image).unwrap();
    std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755)).unwrap();
    for (refuse, want) in [(false, "fcntl F_FULLFSYNC\nfsync\n"), (true, "fcntl F_FULLFSYNC\nfsync\nfsync\n")] {
        let mut cmd = std::process::Command::new(&exe);
        cmd.current_dir(&dir).env("DYLD_INSERT_LIBRARIES", &lib);
        if refuse {
            cmd.env("SIQ_FAIL_FULLFSYNC", "1");
        }
        let out = cmd.output().unwrap();
        assert_eq!(String::from_utf8_lossy(&out.stdout), "done\n", "refuse {refuse}");
        assert_eq!(String::from_utf8_lossy(&out.stderr).replace("interposed: ", ""), want, "write_atomic, refuse {refuse}");
        assert_eq!(std::fs::read(dir.join("a.bin")).unwrap(), [1, 2, 3]);
    }
}

/// `-g`: the functions as symbols and the DWARF sections in a `__DWARF` segment that is not loaded;
/// the signature still covers the file, the program runs and `dwarfdump` finds nothing to report.
#[test]
fn debug_information_is_a_segment_of_its_own() {
    let text = "use std.io\nfn down(n: Int) -> Int !io {\n    io.print(\"{n}\")\n    if n == 0 { 0 } else { down(n - 1) + 1 }\n}\npub fn main() !io {\n    io.print(\"{down(2)}\")\n}\n";
    let d = common::program("t.sq", text);
    let o = common::siq_in(&d, &["build", "t.sq", "--target", "macos", "-g", "-o", "image.out"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    let image = std::fs::read(d.join("image.out")).unwrap();
    let _ = std::fs::remove_dir_all(&d);
    check_image("debug", &image);
    let (ncmds, mut at) = (u32_at(&image, 16), 32);
    let mut segments = vec![];
    let mut symbols = 0;
    for _ in 0..ncmds {
        match u32_at(&image, at) {
            0x19 => segments.push(String::from_utf8_lossy(&image[at + 8..at + 24]).trim_end_matches('\0').to_string()),
            2 => symbols = u32_at(&image, at + 12),
            _ => {}
        }
        at += u32_at(&image, at + 4) as usize;
    }
    assert_eq!(segments, ["__PAGEZERO", "__TEXT", "__DATA", "__DWARF", "__LINKEDIT"]);
    assert!(image.windows(13).any(|w| w == b"__debug_frame"), "the frames are there");
    assert!(symbols >= 2, "{symbols} symbols");
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    {
        let dir = common::tmp_base().join(format!("siqod-macos-debug-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let exe = dir.join("down");
        std::fs::write(&exe, image).unwrap();
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755)).unwrap();
        let out = std::process::Command::new(&exe).output().unwrap();
        assert_eq!(String::from_utf8_lossy(&out.stdout), "2\n1\n0\n2\n");
        let nm = std::process::Command::new("nm").arg(&exe).output().unwrap();
        assert!(String::from_utf8_lossy(&nm.stdout).contains(" t down"), "{}", String::from_utf8_lossy(&nm.stdout));
        if let Ok(v) = std::process::Command::new("dwarfdump").arg("--verify").arg(&exe).output() {
            assert!(v.status.success(), "{}", String::from_utf8_lossy(&v.stdout));
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
