//! The Linux AArch64 target (`--target linux-arm64`): every program that builds for Linux x86-64
//! builds for AArch64, into a static ELF image of the same runtime translated to AArch64. Where an
//! AArch64 Linux can run it (an AArch64 Linux host, or `qemu-aarch64` on a Linux host), the programs
//! run and print what the interpreter prints, and on an x86-64 Linux host the same standard output,
//! standard error (traces included) and status as the x86-64 executables. Without a way to run them
//! the run tests say so and pass.

use std::path::{Path, PathBuf};
use std::process::Command;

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
    for dir in ["../examples", "tests/opt", "tests/opt_traps", "tests/heap", "tests/lib", "tests/slow", "tests/comptime"] {
        sources(&root.join(dir), &mut files);
    }
    files.retain(|p| !p.ends_with("errors.sq") && !p.ends_with("concurrency.sq"));
    files
}

fn executable(text: &str, name: &str, target: Target, check_leaks: bool, debug: bool) -> Option<Result<Vec<u8>, Vec<String>>> {
    let file = SourceFile::new(name, text);
    let mut diags = vec![];
    let (prog, mut cx) = driver::build(&file, &mut diags, Options::default())?;
    Some(siqod::codegen::executable(&prog, &mut cx, target, siqod::runtime::RuntimeOptions { check_leaks, debug }))
}

fn u16_at(b: &[u8], at: usize) -> u16 {
    u16::from_le_bytes(b[at..at + 2].try_into().unwrap())
}

fn u64_at(b: &[u8], at: usize) -> u64 {
    u64::from_le_bytes(b[at..at + 8].try_into().unwrap())
}

/// Check the ELF header and program headers of an AArch64 image: segments on 64 KiB pages, the code
/// on a 4 KiB page.
fn check_image(name: &str, b: &[u8]) {
    assert_eq!(&b[..4], b"\x7fELF", "{name}: not ELF");
    assert_eq!(u16_at(b, 18), 183, "{name}: not AArch64");
    let (phoff, phnum) = (u64_at(b, 32) as usize, u16_at(b, 56) as usize);
    for k in 0..phnum {
        let at = phoff + 56 * k;
        if u32::from_le_bytes(b[at..at + 4].try_into().unwrap()) == 1 {
            assert_eq!(u64_at(b, at + 48), 0x1_0000, "{name}: segment {k} alignment");
            assert_eq!(u64_at(b, at + 16) % 0x1_0000, u64_at(b, at + 8) % 0x1_0000, "{name}: segment {k} offset");
        }
    }
    assert_eq!(u64_at(b, 24) >= 0x1000, true, "{name}: entry before the code");
}

/// How to run an AArch64 Linux executable here: directly on an AArch64 Linux host, through
/// `qemu-aarch64` (or `qemu-aarch64-static`) on another Linux host, or not at all.
fn runner() -> Option<Vec<String>> {
    if cfg!(all(target_os = "linux", target_arch = "aarch64")) {
        return Some(vec![]);
    }
    if !cfg!(target_os = "linux") {
        return None;
    }
    for q in ["qemu-aarch64-static", "qemu-aarch64"] {
        if Command::new(q).arg("--version").output().is_ok_and(|o| o.status.success()) {
            return Some(vec![q.to_string()]);
        }
    }
    None
}

fn command(runner: &[String], exe: &Path) -> Command {
    match runner.split_first() {
        Some((q, rest)) => {
            let mut c = Command::new(q);
            c.args(rest).arg(exe);
            c
        }
        None => Command::new(exe),
    }
}

fn write_exe(path: &Path, image: &[u8]) {
    std::fs::write(path, image).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
}

fn output(mut c: Command) -> std::process::Output {
    // Linux refuses to run a file another test's child still holds open for writing.
    for _ in 0..50 {
        match c.output() {
            Err(e) if e.kind() == std::io::ErrorKind::ExecutableFileBusy => std::thread::sleep(std::time::Duration::from_millis(20)),
            r => return r.unwrap(),
        }
    }
    c.output().unwrap()
}

#[test]
fn programs_build_for_linux_arm64_where_they_build_for_linux() {
    let mut built = 0;
    for path in programs() {
        let text = std::fs::read_to_string(&path).unwrap().replace("\r\n", "\n");
        let name = path.file_name().unwrap().to_string_lossy().to_string();
        let (Some(linux), Some(arm)) = (executable(&text, "t.sq", Target::Linux, false, false), executable(&text, "t.sq", Target::LinuxArm64, false, false)) else { continue };
        match (linux, arm) {
            (Ok(_), Ok(image)) => {
                check_image(&name, &image);
                built += 1;
            }
            (Err(a), Err(b)) => assert_eq!(a, b, "{name}: the errors differ"),
            // C functions need the C library, which static AArch64 images do not have (E0218).
            (Ok(_), Err(e)) if text.contains("extern \"c\"") => assert!(e.iter().any(|l| l.contains("E0218")), "{name}: {e:?}"),
            (a, b) => panic!("{name}: linux {:?}, linux-arm64 {:?}", a.err(), b.err()),
        }
    }
    assert!(built >= 100, "{built} programs built");
}

/// Run every program natively with leak checks: the output of the interpreter (or the `.out` file
/// of programs too slow for it), a trap (an `error:` line and its trace, exit code 101) where the
/// interpreter traps; on an x86-64 Linux host also exactly what the x86-64 executable prints.
#[test]
fn programs_run_on_linux_arm64_like_on_the_interpreter() {
    let Some(runner) = runner() else {
        eprintln!("skipped: no AArch64 Linux host and no qemu-aarch64");
        return;
    };
    let dir = std::env::temp_dir().join(format!("siqod-arm64-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let x86 = cfg!(all(target_os = "linux", target_arch = "x86_64"));
    let mut compared = 0;
    for path in programs() {
        let text = std::fs::read_to_string(&path).unwrap().replace("\r\n", "\n");
        let name = path.file_stem().unwrap().to_string_lossy().to_string();
        // The HTTP server example serves until it is stopped.
        if text.contains("extern \"c\"") || name == "http_server" {
            continue;
        }
        let Some(Ok(image)) = executable(&text, &format!("{name}.sq"), Target::LinuxArm64, true, false) else { continue };
        let exe = dir.join(&name);
        write_exe(&exe, &image);
        let mut c = command(&runner, &exe);
        c.current_dir(&dir);
        let native = output(c);
        let stdout = String::from_utf8_lossy(&native.stdout).to_string();
        let stderr = String::from_utf8_lossy(&native.stderr).to_string();
        let expected = path.with_extension("out");
        if expected.exists() {
            assert_eq!(stdout, std::fs::read_to_string(&expected).unwrap().replace("\r\n", "\n"), "{name}: output");
            assert_eq!(native.status.code(), Some(0), "{name}: {stderr}");
        } else {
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
            assert_eq!(stdout, out, "{name}: output");
            match trap {
                None => assert_eq!(native.status.code(), Some(0), "{name}: {stderr}"),
                Some(msg) => {
                    assert_eq!(native.status.code(), Some(101), "{name}: exit status");
                    let err = stderr.trim_end();
                    assert!(err.starts_with("error: ") && err.lines().skip(1).all(|l| l.starts_with("  in ")), "{name}: trap `{err}`, interpreter `{msg}`");
                }
            }
        }
        // The x86-64 executable of the same program: the same bytes out, the same trace.
        if x86 && path.parent().is_some_and(|p| !p.ends_with("slow")) {
            let image = executable(&text, &format!("{name}.sq"), Target::Linux, true, false).unwrap().unwrap();
            let exe86 = dir.join(format!("{name}-x86"));
            write_exe(&exe86, &image);
            let mut c = Command::new(&exe86);
            c.current_dir(&dir);
            let other = output(c);
            // Clocks, random numbers and ports differ from run to run.
            if !["time_clock", "net_random", "bench_alloc"].contains(&name.as_str()) && !text.contains("time.") {
                assert_eq!(stdout, String::from_utf8_lossy(&other.stdout), "{name}: x86-64 output");
                assert_eq!(stderr, String::from_utf8_lossy(&other.stderr), "{name}: x86-64 standard error");
            }
            assert_eq!(native.status.code(), other.status.code(), "{name}: x86-64 status");
        }
        compared += 1;
    }
    let _ = std::fs::remove_dir_all(&dir);
    assert!(compared >= 100, "{compared} programs compared");
}

/// The crash handler (`sigaltstack` and `rt_sigaction` with the AArch64 machine context): a stack
/// overflow and a wild pointer stop with a message, the trace and exit code 101, and so does a
/// program that asks for more memory than there is.
#[test]
fn crashes_end_with_a_message_and_a_trace() {
    let Some(runner) = runner() else {
        eprintln!("skipped: no AArch64 Linux host and no qemu-aarch64");
        return;
    };
    let cases = [
        ("fn depth(n: Int) -> Int {\n    if n == 0 { 0 } else { 1 + depth(n - 1) }\n}\npub fn main() {\n    let _x = depth(100000000)\n}\n", "error: stack overflow: recursion too deep", "  in depth"),
        ("use std.io\nfn peek(n: Int) -> Int !io !unsafe {\n    if n > 0 {\n        return peek(n - 1) + 1\n    }\n    unsafe {\n        let p: Ptr[Int] = Ptr.from_addr(16)\n        p.read()\n    }\n}\npub fn main() !io !unsafe {\n    io.print(\"{peek(3)}\")\n}\n", "error: invalid memory access", "  in peek"),
        // 2^45 words: more than the 48-bit address space.
        ("use std.io\npub fn main() !io {\n    let xs: List[Int] = List.with_capacity(1 << 45)\n    io.print(\"{xs.len()}\")\n}\n", "error: out of memory", ""),
    ];
    let dir = std::env::temp_dir().join(format!("siqod-arm64-crash-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    for (i, (text, want, frame)) in cases.iter().enumerate() {
        let image = executable(text, "c.sq", Target::LinuxArm64, false, false).unwrap().unwrap();
        let exe = dir.join(format!("c{i}"));
        write_exe(&exe, &image);
        let out = output(command(&runner, &exe));
        let err = String::from_utf8_lossy(&out.stderr);
        assert_eq!(out.status.code(), Some(101), "{want}: {err}");
        assert_eq!(err.lines().next(), Some(*want));
        assert!(err.lines().nth(1).unwrap_or("").starts_with(frame), "{want}: {err}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// `-g`: section headers with the functions as symbols and the DWARF sections (no `.debug_frame`:
/// the frames are the translation's), after an image that is otherwise the one without `-g`.
#[test]
fn debug_information_follows_the_image() {
    let text = "use std.io\nfn down(n: Int) -> Int !io {\n    io.print(\"{n}\")\n    if n == 0 { 0 } else { down(n - 1) + 1 }\n}\npub fn main() !io {\n    io.print(\"{down(2)}\")\n}\n";
    let plain = executable(text, "g.sq", Target::LinuxArm64, false, false).unwrap().unwrap();
    let image = executable(text, "g.sq", Target::LinuxArm64, false, true).unwrap().unwrap();
    check_image("debug", &image);
    assert_eq!(&image[64..plain.len()], &plain[64..], "the image itself is the same");
    let (shoff, shnum, shstrndx) = (u64_at(&image, 40) as usize, u16_at(&image, 60) as usize, u16_at(&image, 62) as usize);
    let strtab = u64_at(&image, shoff + 64 * shstrndx + 24) as usize;
    let names: Vec<String> = (0..shnum)
        .map(|k| {
            let at = strtab + u32::from_le_bytes(image[shoff + 64 * k..shoff + 64 * k + 4].try_into().unwrap()) as usize;
            let end = at + image[at..].iter().position(|&c| c == 0).unwrap();
            String::from_utf8_lossy(&image[at..end]).to_string()
        })
        .collect();
    for n in [".text", ".debug_info", ".debug_line", ".symtab"] {
        assert!(names.iter().any(|x| x == n), "{n} in {names:?}");
    }
    assert!(!names.iter().any(|x| x == ".debug_frame"), "{names:?}");
    if let Some(runner) = runner() {
        let dir = std::env::temp_dir().join(format!("siqod-arm64-debug-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let exe = dir.join("down");
        write_exe(&exe, &image);
        let out = output(command(&runner, &exe));
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(String::from_utf8_lossy(&out.stdout), "2\n1\n0\n2\n");
    }
}
