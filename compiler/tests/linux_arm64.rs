//! The Linux AArch64 target (`--target linux-arm64`): every program that builds for Linux x86-64
//! builds for AArch64, into a static ELF image of the same runtime translated to AArch64. Where an
//! AArch64 Linux can run it (an AArch64 Linux host, or `qemu-aarch64` on a Linux host), the programs
//! run and print what the interpreter prints, and on an x86-64 Linux host the same standard output,
//! standard error (traces included) and status as the x86-64 executables. Without a way to run them
//! the run tests say so and pass.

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

/// `siq build NAME --target TARGET` (with `--check-leaks`, `-g`): the image, the backend's errors, or `None` for a
/// program that does not check.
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

/// The AArch64 C library of a cross toolchain (Debian's `libc6-arm64-cross`), for qemu to load
/// dynamically linked programs from.
const SYSROOT: &str = "/usr/aarch64-linux-gnu";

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
            let mut r = vec![q.to_string()];
            if Path::new(SYSROOT).join("lib/ld-linux-aarch64.so.1").exists() {
                r.extend(["-L".to_string(), SYSROOT.to_string()]);
            }
            return Some(r);
        }
    }
    None
}

/// Whether `runner` runs programs that call C (a C library for AArch64 is there).
fn runs_c(runner: &[String]) -> bool {
    runner.is_empty() || runner.iter().any(|a| a == "-L")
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
    // The programs are independent: eight at a time.
    let built: usize = common::parallel(&programs(), |path| {
        let text = std::fs::read_to_string(path).unwrap().replace("\r\n", "\n");
        let name = path.file_name().unwrap().to_string_lossy().to_string();
        let (Some(linux), Some(arm)) = (executable(&text, "t.sq", "linux", false, false), executable(&text, "t.sq", "linux-arm64", false, false)) else { return 0 };
        match (linux, arm) {
            (Ok(_), Ok(image)) => {
                check_image(&name, &image);
                1
            }
            (Err(a), Err(b)) => {
                assert_eq!(a, b, "{name}: the errors differ");
                0
            }
            (a, b) => panic!("{name}: linux {:?}, linux-arm64 {:?}", a.err(), b.err()),
        }
    })
    .into_iter()
    .sum();
    assert!(built >= 100, "{built} programs built");
}

/// Run every program natively with leak checks: the output of the interpreter (or the `.out` file
/// of programs too slow for it), a trap (an `error:` line and its trace, exit code 101) where the
/// interpreter traps; on an x86-64 Linux host also exactly what the x86-64 executable prints. Programs
/// that call C (dynamically linked) run where there is an AArch64 C library and are compared with
/// the x86-64 executables only.
#[test]
fn programs_run_on_linux_arm64_like_on_the_interpreter() {
    let Some(runner) = runner() else {
        eprintln!("skipped: no AArch64 Linux host and no qemu-aarch64");
        return;
    };
    let dir = common::tmp_base().join(format!("siqod-arm64-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let x86 = cfg!(all(target_os = "linux", target_arch = "x86_64"));
    let mut compared = 0;
    for path in programs() {
        let text = std::fs::read_to_string(&path).unwrap().replace("\r\n", "\n");
        let name = path.file_stem().unwrap().to_string_lossy().to_string();
        // The servers (`http_server`, `netplay_echo/src/server`) serve until they are stopped; `ffi_many_args` needs a library of its
        // own (`c_calls_pass_arguments_like_c`), `sqlite` the SQLite library; `concat` (a tool of `examples/forge`) returns an error
        // without its arguments, which `interp_status` reads as a program that does not compile. A program of `std.vulkan` reads SPIR-V
        // from a directory it is given or names the device it finds (a software one counts): the interpreter has no device to compare.
        // `regex_kernel` says whether there is a matching kernel, which only the interpreter has (`regex_kernel.rs` runs it).
        let card = text.contains("use std.vulkan");
        let c = text.contains("extern \"c\"");
        // These print measured frame times, so two runs differ (`opt.rs` and `macos.rs` leave them out for the same reason).
        if name == "background_worker" || name == "chunk_queue" || name == "http_server" || name == "server" || name == "ffi_many_args" || name == "sqlite" || name == "concat" || name == "regex_kernel" || card || c && !runs_c(&runner) {
            continue;
        }
        let Some(Ok(image)) = executable(&text, &format!("{name}.sq"), "linux-arm64", true, false) else { continue };
        let exe = dir.join(&name);
        write_exe(&exe, &image);
        let mut cmd = command(&runner, &exe);
        cmd.current_dir(&dir);
        let native = output(cmd);
        let stdout = String::from_utf8_lossy(&native.stdout).to_string();
        let stderr = String::from_utf8_lossy(&native.stderr).to_string();
        // A program that uses the GPU says `skip: VK...` where there is no Vulkan loader, and the interpreter has no GPU to ask: nothing to compare.
        if stdout.lines().any(|l| l.starts_with("skip: VK")) {
            continue;
        }
        let expected = path.with_extension("out");
        if c {
            assert_eq!(native.status.code(), Some(0), "{name}: {stderr}");
        } else if expected.exists() {
            assert_eq!(stdout, std::fs::read_to_string(&expected).unwrap().replace("\r\n", "\n"), "{name}: output");
            // (`wide_reads` ends in a trap on purpose, as `range_programs.rs` says)
            assert_eq!(native.status.code(), Some(if name == "wide_reads" { 101 } else { 0 }), "{name}: {stderr}");
        } else {
            let (out, trap, status) = common::interp_status(&text, &[]).unwrap_or_else(|| panic!("{}: the interpreter does not run it", path.display()));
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
            // Clocks, random numbers and ports differ from run to run; `ffi_libc` makes the x86-64 system
            // call 39 (`getpid`) through C.
            if !["time_clock", "net_random", "bench_alloc", "ffi_libc"].contains(&name.as_str()) && !text.contains("time.") {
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

/// Many threads, many times: the scheduler's test program and the programs whose values cross between threads (`crossing.rs`), on 24 threads and with the
/// threads the program starts itself, eight runs at once. (The runs on many threads used to end now and then with a leak or a bad access: the spawner of a
/// task kept a reference to closures that the scheduler had already handed on.) qemu keeps the memory order of its host, so a missing barrier shows only on
/// an AArch64 machine: `crossing/stress.sh`.
#[test]
fn programs_on_many_threads_run_the_same_every_time() {
    let Some(runner) = runner() else {
        eprintln!("skipped: no AArch64 Linux host and no qemu-aarch64");
        return;
    };
    let dir = common::tmp_base().join(format!("siqod-arm64-threads-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let programs = [
        ("threads_tasks", include_str!("lib/threads_tasks.sq")),
        ("borrowed", include_str!("crossing/borrowed.sq")),
        ("cell", include_str!("crossing/cell.sq")),
        ("channel", include_str!("crossing/channel.sq")),
        ("pool", include_str!("crossing/pool.sq")),
        ("result", include_str!("crossing/result.sq")),
        ("stress", include_str!("crossing/stress.sq")),
    ];
    for (name, src) in programs {
        let image = executable(&src.replace("\r\n", "\n"), &format!("{name}.sq"), "linux-arm64", true, false).unwrap().unwrap();
        let exe = dir.join(name);
        write_exe(&exe, &image);
        let want = output(command(&runner, &exe));
        assert_eq!(want.status.code(), Some(0), "{name}: {}", String::from_utf8_lossy(&want.stderr));
        let runs: Vec<usize> = (0..if name == "threads_tasks" { 200 } else { 24 }).collect();
        common::parallel(&runs, |run| {
            let mut c = command(&runner, &exe);
            c.env_remove("SIQ_THREADS");
            if run % 4 != 3 {
                c.env("SIQ_THREADS", "24");
            }
            let out = output(c);
            assert_eq!((out.status.code(), String::from_utf8_lossy(&out.stderr).as_ref()), (Some(0), ""), "{name}, run {run}");
            assert_eq!(String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&want.stdout), "{name}, run {run}");
        });
    }
    let _ = std::fs::remove_dir_all(&dir);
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
    // A recursion through C entries that takes the memory of a struct in areas below the frame, smaller and larger than the guard of the stack.
    let by_value = |words: usize, main: &str| format!("use std.task\n@layout(c)\nstruct Big {{\n    a: Array[U64, {words}]\n}}\nextern \"c\" {{\n    @fnptr\n    fn turn(f: Ptr[U8], b: Big) -> Big\n}}\n@export(c)\nfn next(b: Big) -> Big {{\n    Big {{ a: Array.fill(again(b.a[0]) + 1) }}\n}}\nfn again(n: U64) -> U64 {{\n    unsafe {{ turn(Ptr.from_addr(Ptr.of(next).addr()), Big {{ a: Array.fill(n) }}).a[7] }}\n}}\nfn main() {{\n    print({main})\n}}\n");
    let areas: Vec<String> = [300, 2000, 9000].iter().flat_map(|w| [by_value(*w, "again(1)"), by_value(*w, "task.spawn_thread(|| again(1)).join()")]).collect();
    let mut cases = vec![
        ("fn depth(n: Int) -> Int {\n    if n == 0 { 0 } else { 1 + depth(n - 1) }\n}\npub fn main() {\n    let _x = depth(100000000)\n}\n", "error: stack overflow: recursion too deep", "  in depth"),
        ("use std.io\nfn peek(n: Int) -> Int !io !unsafe {\n    if n > 0 {\n        return peek(n - 1) + 1\n    }\n    unsafe {\n        let p: Ptr[Int] = Ptr.from_addr(16)\n        p.read()\n    }\n}\npub fn main() !io !unsafe {\n    io.print(\"{peek(3)}\")\n}\n", "error: invalid memory access", "  in peek at c.sq:8"),
        // 2^45 words: more than the 48-bit address space.
        ("use std.io\npub fn main() !io {\n    let xs: List[Int] = List.with_capacity(1 << 45)\n    io.print(\"{xs.len()}\")\n}\n", "error: out of memory", ""),
    ];
    cases.extend(areas.iter().map(|s| (s.as_str(), "error: stack overflow: recursion too deep", "")));
    let dir = common::tmp_base().join(format!("siqod-arm64-crash-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    for (i, (text, want, frame)) in cases.iter().enumerate() {
        let image = executable(text, "c.sq", "linux-arm64", false, false).unwrap().unwrap();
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

/// `-g`: section headers with the functions as symbols and the DWARF sections (`.debug_frame` with the
/// rules over x28), after an image that is otherwise the one without `-g`.
#[test]
fn debug_information_follows_the_image() {
    let text = "use std.io\nfn down(n: Int) -> Int !io {\n    io.print(\"{n}\")\n    if n == 0 { 0 } else { down(n - 1) + 1 }\n}\npub fn main() !io {\n    io.print(\"{down(2)}\")\n}\n";
    let plain = executable(text, "g.sq", "linux-arm64", false, false).unwrap().unwrap();
    let image = executable(text, "g.sq", "linux-arm64", false, true).unwrap().unwrap();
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
    for n in [".text", ".debug_info", ".debug_line", ".debug_frame", ".symtab"] {
        assert!(names.iter().any(|x| x == n), "{n} in {names:?}");
    }
    if let Some(runner) = runner() {
        let dir = common::tmp_base().join(format!("siqod-arm64-debug-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let exe = dir.join("down");
        write_exe(&exe, &image);
        let out = output(command(&runner, &exe));
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(String::from_utf8_lossy(&out.stdout), "2\n1\n0\n2\n");
    }
}

/// C functions with more arguments than registers (the ninth integer and the ninth and tenth floats
/// in 8-byte stack slots, as AAPCS64 has them on Linux, not packed as on Darwin), narrow arguments
/// and results, from a library built by the C compiler for AArch64 when there is one; and a
/// dynamically linked image with its interpreter and `R_AARCH64_GLOB_DAT` relocations.
#[test]
fn c_calls_pass_arguments_like_c() {
    let text = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/lib/ffi_many_args.sq")).unwrap().replace("\r\n", "\n");
    let image = executable(&text, "ffi_many_args.sq", "linux-arm64", true, false).unwrap().unwrap();
    check_image("ffi_many_args", &image);
    let interp = b"/lib/ld-linux-aarch64.so.1\0";
    assert!(image.windows(interp.len()).any(|w| w == interp), "no AArch64 interpreter");
    let Some(runner) = runner().filter(|r| runs_c(r)) else {
        eprintln!("skipped: no AArch64 Linux host and no qemu-aarch64 with an AArch64 C library");
        return;
    };
    let cc = if runner.is_empty() { "cc" } else { "aarch64-linux-gnu-gcc" };
    let dir = common::tmp_base().join(format!("siqod-arm64-ffi-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("many.c"),
        "#include <stdint.h>\n#include <stdbool.h>\nint64_t many_ints(int64_t a, int64_t b, int64_t c, int64_t d, int64_t e, int64_t f, int64_t g, int64_t h, int32_t i) { return a + 2 * b + 3 * c + 4 * d + 5 * e + 6 * f + 7 * g + 8 * h + 9 * i; }\ndouble many_floats(double a, double b, double c, double d, double e, double f, double g, double h, double i, double j) { return a + b * c - d + e * f - g + h * i - j; }\nuint8_t mixed(int64_t a, double x, uint8_t b, double y, bool c, int16_t d) { return (uint8_t)(a + (int64_t)x + b + (int64_t)y + c + d); }\nint8_t small_ret(void) { return -5; }\nbool flag_ret(void) { return true; }\nuint16_t word_ret(void) { return 65000; }\nvoid nothing(int32_t a) { (void)a; }\n",
    )
    .unwrap();
    let lib = dir.join("libmany.so");
    let Ok(built) = Command::new(cc).args(["-shared", "-fPIC", "-o"]).arg(&lib).arg(dir.join("many.c")).output() else {
        eprintln!("skipped: no `{cc}`");
        let _ = std::fs::remove_dir_all(&dir);
        return;
    };
    assert!(built.status.success(), "{}", String::from_utf8_lossy(&built.stderr));
    let exe = dir.join("many");
    write_exe(&exe, &image);
    // The library comes in by `LD_PRELOAD`: the program names no library but the C one.
    let mut c = match runner.split_first() {
        None => {
            let mut c = Command::new(&exe);
            c.env("LD_PRELOAD", &lib);
            c
        }
        Some((q, rest)) => {
            let mut c = Command::new(q);
            c.args(rest).arg("-E").arg(format!("LD_PRELOAD={}", lib.display())).arg(&exe);
            c
        }
    };
    c.current_dir(&dir);
    let out = output(c);
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(String::from_utf8_lossy(&out.stdout), "285 true 9 -5 true 65000\n", "{}", String::from_utf8_lossy(&out.stderr));
}

/// Callbacks (5.6c4) on AArch64 Linux: the programs of `tests/standalone/callbacks_*.sq` built for the target and run
/// where it runs (`qemu-aarch64` with the C library of the cross toolchain): `qsort` and `bsearch` with Siqod
/// comparisons, a callback on a thread of the C library refused, and a C library built for AArch64 (user data, floats,
/// the most registers, nesting) loaded with `LD_PRELOAD`.
#[test]
fn c_callbacks_on_linux_arm64() {
    let Some(runner) = runner().filter(|r| runs_c(r)) else {
        eprintln!("skipped: no AArch64 Linux host and no qemu-aarch64 with an AArch64 C library");
        return;
    };
    let dir = common::tmp_base().join(format!("siqod-arm64-callbacks-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/standalone");
    let build = |name: &str| {
        let text = std::fs::read_to_string(root.join(format!("{name}.sq"))).unwrap().replace("\r\n", "\n");
        let image = executable(&text, &format!("{name}.sq"), "linux-arm64", true, false).unwrap().unwrap();
        check_image(name, &image);
        let exe = dir.join(name);
        write_exe(&exe, &image);
        exe
    };
    let out = output(command(&runner, &build("callbacks_qsort")));
    assert_eq!(String::from_utf8_lossy(&out.stdout), std::fs::read_to_string(root.join("callbacks_qsort.out")).unwrap().replace("\r\n", "\n"), "{}", String::from_utf8_lossy(&out.stderr));
    let out = output(command(&runner, &build("callbacks_thread_posix")));
    assert_eq!(out.status.code(), Some(101));
    assert!(String::from_utf8_lossy(&out.stderr).contains("a C callback arrived on a thread that Siqod did not start"), "{}", String::from_utf8_lossy(&out.stderr));
    let cc = if runner.is_empty() { "cc" } else { "aarch64-linux-gnu-gcc" };
    if Command::new(cc).arg("--version").output().is_ok_and(|o| o.status.success()) {
        let lib = dir.join("libcbprobe.so");
        let built = Command::new(cc).args(["-shared", "-fPIC", "-O1", "-o"]).arg(&lib).arg(root.join("callbacks_probe.c")).output().unwrap();
        assert!(built.status.success(), "{}", String::from_utf8_lossy(&built.stderr));
        let exe = build("callbacks_probe");
        let mut c = match runner.split_first() {
            None => {
                let mut c = Command::new(&exe);
                c.env("LD_PRELOAD", &lib);
                c
            }
            Some((q, rest)) => {
                let mut c = Command::new(q);
                c.args(rest).arg("-E").arg(format!("LD_PRELOAD={}", lib.display())).arg(&exe);
                c
            }
        };
        let out = output(c);
        assert_eq!(String::from_utf8_lossy(&out.stdout), std::fs::read_to_string(root.join("callbacks_probe.out")).unwrap(), "{}", String::from_utf8_lossy(&out.stderr));
    } else {
        eprintln!("skipped the C library: no `{cc}`");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// `@layout(c)` structs by value (5.6c5d) under AAPCS64 (Linux): the sample of `tests/ffi_abi` (40 shapes, calls into a C
/// library and callbacks from it, see `ffi_abi.rs`) built for the target, with the C library built for AArch64, and run where
/// the target runs (`qemu-aarch64` with the C library of the cross toolchain).
#[test]
fn structs_by_value_on_linux_arm64() {
    let Some(runner) = runner().filter(|r| runs_c(r)) else {
        eprintln!("skipped: no AArch64 Linux host and no qemu-aarch64 with an AArch64 C library");
        return;
    };
    let cc = if runner.is_empty() { "cc" } else { "aarch64-linux-gnu-gcc" };
    if !Command::new(cc).arg("--version").output().is_ok_and(|o| o.status.success()) {
        eprintln!("skipped: no `{cc}`");
        return;
    }
    let dir = common::tmp_base().join(format!("siqod-arm64-abi-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/ffi_abi");
    let lib = dir.join("libabi.so");
    let built = Command::new(cc).args(["-shared", "-fPIC", "-O1", "-w", "-o"]).arg(&lib).arg(root.join("sample_posix.c")).output().unwrap();
    assert!(built.status.success(), "{}", String::from_utf8_lossy(&built.stderr));
    let text = std::fs::read_to_string(root.join("sample_posix.sq")).unwrap().replace("
", "
");
    let image = executable(&text, "ffi-abi.sq", "linux-arm64", true, false).unwrap().unwrap();
    check_image("ffi-abi", &image);
    let exe = dir.join("ffi-abi");
    write_exe(&exe, &image);
    let mut c = match runner.split_first() {
        None => {
            let mut c = Command::new(&exe);
            c.env("SIQ_ABI_LIB", &lib);
            c
        }
        Some((q, rest)) => {
            let mut c = Command::new(q);
            c.args(rest).arg("-E").arg(format!("SIQ_ABI_LIB={}", lib.display())).arg(&exe);
            c
        }
    };
    c.current_dir(&dir);
    let out = output(c);
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(String::from_utf8_lossy(&out.stdout), "ok 40
", "{}", String::from_utf8_lossy(&out.stderr));
}

/// The Siqod compiler built for AArch64 Linux (it calls C for `lsp`, so the image is dynamically
/// linked) compiles itself there into the bytes it was made of (the compiler under test's build of it for
/// the target). About two minutes under qemu-user.
#[test]
fn the_siqod_compiler_compiles_itself_on_linux_arm64() {
    let Some(runner) = runner().filter(|r| runs_c(r)) else {
        eprintln!("skipped: no AArch64 Linux host and no qemu-aarch64 with an AArch64 C library");
        return;
    };
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let dir = common::tmp_base().join(format!("siqod-arm64-self-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let reference = dir.join("built");
    let out = Command::new(common::siq()).current_dir(root.join("../selfhost")).args(["build", "--target", "linux-arm64", "-o"]).arg(&reference).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let ours = dir.join("ours");
    let mut c = command(&runner, &reference);
    c.arg("build").arg(root.join("../selfhost")).args(["--target", "linux-arm64", "-o"]).arg(&ours);
    let run = output(c);
    assert!(run.status.success(), "{}{}", String::from_utf8_lossy(&run.stdout), String::from_utf8_lossy(&run.stderr));
    let (want, got) = (std::fs::read(&reference).unwrap(), std::fs::read(&ours).unwrap());
    // Without `--target` a compiler that is an AArch64 program builds for AArch64: its own system, not x86-64.
    let hello = dir.join("hello.sq");
    std::fs::write(&hello, "use std.io\npub fn main() !io {\n    io.print(\"hello\")\n}\n").unwrap();
    let mut c = command(&runner, &reference);
    c.current_dir(&dir).args(["build", "hello.sq", "-o", "hello"]);
    let built = output(c);
    assert!(built.status.success(), "{}", String::from_utf8_lossy(&built.stderr));
    let image = std::fs::read(dir.join("hello")).unwrap();
    assert_eq!(u16_at(&image, 18), 183, "the default target of the AArch64 compiler is not AArch64");
    assert_eq!(output(command(&runner, &dir.join("hello"))).stdout, b"hello\n");
    let _ = std::fs::remove_dir_all(&dir);
    assert!(want == got, "the AArch64 Siqod compiler wrote another executable (lengths {} and {})", want.len(), got.len());
}

/// 2.7c4: a dynamically linked AArch64 image (Linux, and Android, an executable and a shared object) has no padding between its code and its writable segment: the segment
/// follows the code in the file, its address is on a later 64 KiB page than the code's and congruent to its offset, which is what a loader asks. The image was 65 KB for a
/// hello world with one C call. Where a runner with an AArch64 C library is, the program is run.
#[test]
fn dynamically_linked_images_have_no_padding_to_a_page() {
    let src = "use std.io\nextern \"c\" {\n    fn labs(x: Int) -> Int\n}\nfn main() !io !unsafe !ffi {\n    unsafe {\n        io.print(\"hello {labs(0 - 3)}\")\n    }\n}\n";
    let image = executable(src, "hello.sq", "linux-arm64", true, false).unwrap().unwrap();
    check_image("hello", &image);
    let android = |flag: &str| common::build_target_with("hello.sq", src, "android-arm64", &[flag]).unwrap().unwrap();
    for (name, b) in [("linux", &image), ("android executable", &android("--exe")), ("android library", &android("--lib"))] {
        let (phoff, phnum) = (u64_at(b, 32) as usize, u16_at(b, 56) as usize);
        let loads: Vec<(u64, u64, u64, u64)> = (0..phnum)
            .map(|k| phoff + 56 * k)
            .filter(|&at| u32::from_le_bytes(b[at..at + 4].try_into().unwrap()) == 1)
            .map(|at| (u64_at(b, at + 8), u64_at(b, at + 16), u64_at(b, at + 32), u64_at(b, at + 40)))
            .collect();
        assert_eq!(loads.len(), 2, "{name}");
        let (code, data) = (loads[0], loads[1]);
        assert!(data.0 >= code.0 + code.2 && data.0 - (code.0 + code.2) < 16, "{name}: the writable segment starts at {:#x}, the code ends at {:#x}", data.0, code.0 + code.2);
        assert!(data.1 / 0x1_0000 > (code.1 + code.3 - 1) / 0x1_0000, "{name}: the two segments share a 64 KiB page");
        assert_eq!(data.1 % 0x1_0000, data.0 % 0x1_0000, "{name}");
    }
    assert!(image.len() < 32 * 1024, "hello world with a C call is {} bytes", image.len());
    let Some(runner) = runner().filter(|r| runs_c(r)) else {
        eprintln!("skipped: no AArch64 Linux host and no qemu-aarch64 with an AArch64 C library");
        return;
    };
    let dir = common::tmp_base().join(format!("siqod-arm64-small-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let exe = dir.join("hello");
    write_exe(&exe, &image);
    let o = output(command(&runner, &exe));
    assert_eq!((o.status.code(), String::from_utf8_lossy(&o.stdout).as_ref()), (Some(0), "hello 3\n"), "{}", String::from_utf8_lossy(&o.stderr));
    let _ = std::fs::remove_dir_all(&dir);
}

/// The drop of a recursive type keeps its queue as `next address | type index << 48` in the count word of the queued
/// object. An AArch64 Linux puts the heap above 2^47, so the next address must be widened with zeros: a sign extension
/// (`asr x, x, #16`) made the compiler itself fault on such a machine (qemu on x86-64 keeps the addresses low and does
/// not show it, so the image is read).
#[test]
fn the_drop_queue_widens_addresses_with_zeros() {
    let text = "enum Tree{\n    Leaf,\n    Node(Tree,Tree),\n}\nfn build(d:Int)->Tree{\n    if d==0{Tree.Leaf}else{Tree.Node(build(d-1),build(d-1))}\n}\nfn main(){\n    let t=build(3)\n}\n";
    let image = executable(text, "drop_queue.sq", "linux-arm64", false, false).expect("checks").expect("builds");
    // `sbfm Xd, Xn, #16, #63`, the word of `asr xd, xn, #16`.
    let found = image.chunks_exact(4).filter(|w| u32::from_le_bytes([w[0], w[1], w[2], w[3]]) & 0xFFFF_FC00 == 0x9350_FC00).count();
    assert_eq!(found, 0, "the image extends an address from bit 47");
}
