//! The Linux RISC-V target (`--target linux-riscv64`): every program that builds for Linux x86-64 builds for RV64
//! (except those that call C, which a static image has no library for), into a static ELF image of the same runtime
//! translated to RISC-V. Where RISC-V Linux can run it (a RISC-V host, or `qemu-riscv64` on a Linux host; skipped
//! otherwise) the programs run and print what the interpreter prints, and on an x86-64 Linux host the same standard
//! output, standard error (traces included) and status as the x86-64 executables.

mod common;

use std::path::{Path, PathBuf};
use std::process::Command;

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

fn executable(text: &str, name: &str, target: &str, check_leaks: bool, debug: bool) -> Option<Result<Vec<u8>, Vec<String>>> {
    let mut flags = vec![];
    if check_leaks {
        flags.push("--check-leaks");
    }
    if debug {
        flags.push("-g");
    }
    common::build_target_with(name, text, target, &flags)
}

fn u16_at(b: &[u8], at: usize) -> u16 {
    u16::from_le_bytes(b[at..at + 2].try_into().unwrap())
}

fn u64_at(b: &[u8], at: usize) -> u64 {
    u64::from_le_bytes(b[at..at + 8].try_into().unwrap())
}

/// Check the ELF header of a RISC-V image: `EM_RISCV`, the double-precision float ABI, three program headers.
fn check_image(name: &str, b: &[u8]) {
    assert_eq!(&b[..4], b"\x7fELF", "{name}: not ELF");
    assert_eq!(u16_at(b, 18), 243, "{name}: not RISC-V");
    assert_eq!(u32::from_le_bytes(b[48..52].try_into().unwrap()) & 6, 4, "{name}: float ABI");
    assert_eq!(u16_at(b, 56), 3, "{name}: program headers");
    assert!(u64_at(b, 24) >= 0x1000, "{name}: entry before the code");
}

/// How to run a RISC-V Linux executable here: directly on a RISC-V Linux host, through `qemu-riscv64` (or
/// `qemu-riscv64-static`) on another Linux host, or not at all.
fn runner() -> Option<Vec<String>> {
    if cfg!(all(target_os = "linux", target_arch = "riscv64")) {
        return Some(vec![]);
    }
    if !cfg!(target_os = "linux") {
        return None;
    }
    for q in ["qemu-riscv64-static", "qemu-riscv64"] {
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

/// A program run under the emulator, which is started again (twice) when it has not ended within a few minutes: threads
/// that spin on `sched_yield` under an emulator on a loaded machine (the TLS and HTTP programs) can starve each other
/// for a long time, which no instruction of the program is the cause of. The first attempt that ends is the result.
fn run_program(runner: &[String], exe: &Path, dir: &Path) -> std::process::Output {
    use std::process::Stdio;
    for attempt in 0..3 {
        let mut cmd = command(runner, exe);
        cmd.current_dir(dir).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            cmd.process_group(0);
        }
        let child = loop {
            match cmd.spawn() {
                Err(e) if e.kind() == std::io::ErrorKind::ExecutableFileBusy => std::thread::sleep(std::time::Duration::from_millis(20)),
                r => break r.unwrap(),
            }
        };
        let pid = child.id();
        let (done, wait) = std::sync::mpsc::channel::<()>();
        let watch = std::thread::spawn(move || {
            if wait.recv_timeout(std::time::Duration::from_secs(240)) == Err(std::sync::mpsc::RecvTimeoutError::Timeout) {
                let _ = Command::new("kill").args(["-9", &format!("-{pid}")]).output();
                true
            } else {
                false
            }
        });
        let out = child.wait_with_output().unwrap();
        let _ = done.send(());
        if !watch.join().unwrap_or(false) || attempt == 2 {
            return out;
        }
    }
    unreachable!()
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
fn programs_build_for_linux_riscv64_where_they_build_for_linux() {
    // The programs are independent: eight at a time. Each gives (built, refused).
    let counts = common::parallel(&programs(), |path| {
        let text = std::fs::read_to_string(path).unwrap().replace("\r\n", "\n");
        let name = path.file_name().unwrap().to_string_lossy().to_string();
        let (Some(linux), Some(rv)) = (executable(&text, "t.sq", "linux", false, false), executable(&text, "t.sq", "linux-riscv64", false, false)) else { return (0, 0) };
        match (linux, rv) {
            (Ok(_), Ok(image)) => {
                check_image(&name, &image);
                (1, 0)
            }
            (Err(a), Err(b)) => {
                assert_eq!(a, b, "{name}: the errors differ");
                (0, 0)
            }
            // A static image has no C library: `extern "c"` is E0218.
            (Ok(_), Err(e)) if e.iter().any(|m| m.contains("E0218")) => {
                assert!(text.contains("extern \"c\"") || text.contains("Ptr.of") || text.contains("std.vulkan") || text.contains("std.ffi"), "{name}: E0218 without C: {e:?}");
                (0, 1)
            }
            (a, b) => panic!("{name}: linux {:?}, linux-riscv64 {:?}", a.err(), b.err()),
        }
    });
    let (built, refused): (usize, usize) = counts.iter().fold((0, 0), |a, c| (a.0 + c.0, a.1 + c.1));
    assert!(built >= 100, "{built} programs built");
    assert!(refused >= 1, "no program was refused for calling C");
}

/// Run every program natively with leak checks: the output of the interpreter (or the `.out` file of programs too
/// slow for it), a trap (an `error:` line and its trace, exit code 101) where the interpreter traps; on an x86-64
/// Linux host also exactly what the x86-64 executable prints.
#[test]
fn programs_run_on_linux_riscv64_like_on_the_interpreter() {
    let Some(runner) = runner() else {
        eprintln!("skipped: no RISC-V Linux host and no qemu-riscv64");
        return;
    };
    let dir = common::tmp_base().join(format!("siqod-riscv64-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let x86 = cfg!(all(target_os = "linux", target_arch = "x86_64"));
    let mut compared = 0;
    for path in programs() {
        let text = std::fs::read_to_string(&path).unwrap().replace("\r\n", "\n");
        let name = path.file_stem().unwrap().to_string_lossy().to_string();
        // The servers (`http_server`, `netplay_echo/src/server`) serve until they are stopped; C needs a library.
        // `concat` (a tool of `examples/forge`) returns an error without its arguments, which `interp_status` reads as a program that
        // does not compile. A program of `std.vulkan` names the device it finds, and `regex_kernel` says whether there is a matching
        // kernel, which only the interpreter has.
        // These print measured frame times, so two runs differ (`opt.rs` and `macos.rs` leave them out for the same reason).
        if name == "background_worker" || name == "chunk_queue" || name == "http_server" || name == "server" || name == "concat" || name == "regex_kernel" || text.contains("use std.vulkan") || text.contains("extern \"c\"") {
            continue;
        }
        let Some(Ok(image)) = executable(&text, &format!("{name}.sq"), "linux-riscv64", true, false) else { continue };
        let exe = dir.join(&name);
        write_exe(&exe, &image);
        let native = run_program(&runner, &exe, &dir);
        let stdout = String::from_utf8_lossy(&native.stdout).to_string();
        let stderr = String::from_utf8_lossy(&native.stderr).to_string();
        let expected = path.with_extension("out");
        if expected.exists() {
            assert_eq!(stdout, std::fs::read_to_string(&expected).unwrap().replace("\r\n", "\n"), "{name}: output");
            // (`wide_reads` ends in a trap on purpose, as `range_programs.rs` says)
            assert_eq!(native.status.code(), Some(if name == "wide_reads" { 101 } else { 0 }), "{name}: {stderr}");
        } else {
            let (out, trap, status) = common::interp_status(&text, &[]).unwrap_or_else(|| panic!("the interpreter does not run {}", path.display()));
            assert_eq!(stdout, out, "{name}: output");
            match trap {
                None => assert_eq!(native.status.code(), Some(status), "{name}: {stderr}"),
                Some(msg) => {
                    assert_eq!(native.status.code(), Some(101), "{name}: exit status");
                    let err = stderr.trim_end();
                    // The message, the two sides of a failed contract, then the call trace (as in macos.rs).
                    assert!(err.starts_with("error: ") && err.lines().skip(1).all(|l| ["  in ", "  left: ", "  right: "].iter().any(|p| l.starts_with(p))), "{name}: trap `{err}`, interpreter `{msg}`");
                }
            }
        }
        // The x86-64 executable of the same program: the same bytes out, the same trace.
        if x86 && path.parent().is_some_and(|p| !p.ends_with("slow")) {
            let image = executable(&text, &format!("{name}.sq"), "linux", true, false).unwrap().unwrap();
            let exe86 = dir.join(format!("{name}-x86"));
            write_exe(&exe86, &image);
            let mut cmd = Command::new(&exe86);
            cmd.current_dir(&dir);
            let other = output(cmd);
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

/// `F32.from_bits` on RISC-V: a single moved from an integer register must be NaN-boxed (`fmv.w.x`) or `fcvt.d.s` reads
/// it as a NaN. Every pattern, the arithmetic on the result and the narrowing back print what the interpreter prints.
#[test]
fn f32_from_bits_runs_on_linux_riscv64_like_on_the_interpreter() {
    let Some(runner) = runner() else {
        eprintln!("skipped: no RISC-V Linux host and no qemu-riscv64");
        return;
    };
    let text = include_str!("lib/f32_bits.sq").replace("\r\n", "\n");
    let (want, trap) = common::interp_full(&text, &[]).expect("the interpreter runs it");
    assert!(trap.is_none());
    let dir = common::tmp_base().join(format!("siqod-riscv64-f32-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let image = executable(&text, "f32_bits.sq", "linux-riscv64", true, false).unwrap().unwrap();
    let exe = dir.join("f32_bits");
    write_exe(&exe, &image);
    let out = run_program(&runner, &exe, &dir);
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(String::from_utf8_lossy(&out.stdout), want);
    assert_eq!(out.status.code(), Some(0));
}

/// The crash handler (`sigaltstack` and `rt_sigaction` with the RISC-V machine context): a stack overflow and a wild
/// pointer stop with a message, the trace and exit code 101, and so does a program that asks for more memory than there
/// is.
#[test]
fn crashes_end_with_a_message_and_a_trace() {
    let Some(runner) = runner() else {
        eprintln!("skipped: no RISC-V Linux host and no qemu-riscv64");
        return;
    };
    let cases = [
        ("fn depth(n: Int) -> Int {\n    if n == 0 { 0 } else { 1 + depth(n - 1) }\n}\npub fn main() {\n    let _x = depth(100000000)\n}\n", "error: stack overflow: recursion too deep", "  in depth"),
        ("use std.io\nfn peek(n: Int) -> Int !io !unsafe {\n    if n > 0 {\n        return peek(n - 1) + 1\n    }\n    unsafe {\n        let p: Ptr[Int] = Ptr.from_addr(16)\n        p.read()\n    }\n}\npub fn main() !io !unsafe {\n    io.print(\"{peek(3)}\")\n}\n", "error: invalid memory access", "  in peek at c.sq:8"),
        // 2^45 words: more than the 48-bit address space.
        ("use std.io\npub fn main() !io {\n    let xs: List[Int] = List.with_capacity(1 << 45)\n    io.print(\"{xs.len()}\")\n}\n", "error: out of memory", ""),
    ];
    let dir = common::tmp_base().join(format!("siqod-riscv64-crash-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    for (i, (text, want, frame)) in cases.iter().enumerate() {
        let image = executable(text, "c.sq", "linux-riscv64", false, false).unwrap().unwrap();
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

/// What a RISC-V static image has no way to do is refused with a diagnostic that `siq explain` has: C functions and
/// callbacks.
#[test]
fn c_functions_are_refused_with_e0218() {
    let text = "@link(\"m\")\nextern\"c\"{\nfn cbrt(x:Float)->Float\n}\npub fn main()!ffi!unsafe!io{\nunsafe{\nio.print(\"{cbrt(8.0)}\")\n}\n}\n";
    let text = format!("use std.io\n{text}");
    let Some(Err(e)) = executable(&text, "c.sq", "linux-riscv64", false, false) else { panic!("built") };
    assert!(e.iter().any(|m| m.contains("E0218") && m.contains("RISC-V")), "{e:?}");
    let explained = common::siq_in(&common::tmp_base(), &["explain", "E0218"]);
    assert!(explained.stdout.contains("RISC-V"), "{}", explained.stdout);
}
