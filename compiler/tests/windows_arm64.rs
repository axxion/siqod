//! The Windows on ARM64 target (`--target windows-arm64`, 5.8): the x86-64 Windows runtime and code generator translated to AArch64 (the `linux-arm64` and `macos`
//! translation) and written as a PE32+ image of machine type ARM64 that imports `kernel32.dll`. Two kinds of test:
//!
//! - the images any host can make: their headers, that they are the same bytes every time, that what the target does not do yet is refused with a code;
//! - the programs run, where an ARM64 Windows machine is at hand: this host when it is one, else the one `SIQ_WINARM_SSH` names (`user@host`, reached with `ssh` and `scp`
//!   without a password prompt; `SIQ_WINARM_KEY`: the key file; `SIQ_WINARM_DIR`: a directory there that these tests may fill and empty, for example `C:\scratch`). With neither
//!   the run test says so and passes: no machine is needed to run the suite.

mod common;

use std::path::{Path, PathBuf};
use std::process::Command;

fn u16_at(b: &[u8], at: usize) -> usize {
    u16::from_le_bytes(b[at..at + 2].try_into().unwrap()) as usize
}

fn u32_at(b: &[u8], at: usize) -> usize {
    u32::from_le_bytes(b[at..at + 4].try_into().unwrap()) as usize
}

fn u64_at(b: &[u8], at: usize) -> u64 {
    u64::from_le_bytes(b[at..at + 8].try_into().unwrap())
}

fn source(path: &str) -> PathBuf {
    common::root().join(path)
}

/// `siq build SRC --target TARGET` into a file of `dir`: the image, or the compiler's stderr.
fn build(dir: &Path, src: &Path, target: &str, flags: &[&str]) -> Result<Vec<u8>, String> {
    let out = dir.join(format!("image-{target}.exe"));
    let mut args = vec!["build", src.to_str().unwrap(), "--target", target, "-o", out.to_str().unwrap()];
    args.extend_from_slice(flags);
    let o = common::siq_in(dir, &args);
    if o.status != 0 {
        return Err(o.stderr);
    }
    Ok(std::fs::read(&out).unwrap())
}

/// The sections of a PE image: (name, virtual address, virtual size, file offset, raw size).
fn sections(b: &[u8]) -> Vec<(String, usize, usize, usize, usize)> {
    let pe = u32_at(b, 60);
    let n = u16_at(b, pe + 6);
    let opt = u16_at(b, pe + 20);
    (0..n)
        .map(|k| {
            let at = pe + 24 + opt + 40 * k;
            let name = String::from_utf8_lossy(&b[at..at + 8]).trim_end_matches('\0').to_string();
            (name, u32_at(b, at + 12), u32_at(b, at + 8), u32_at(b, at + 20), u32_at(b, at + 16))
        })
        .collect()
}

#[test]
fn the_image_is_a_pe_file_of_machine_type_arm64() {
    let dir = common::scratch("winarm64-pe");
    for rel in ["examples/hello.sq", "compiler/tests/winarm64/surface.sq", "bench/ai-written/nbody.sq"] {
        let b = build(&dir, &source(rel), "windows-arm64", &[]).unwrap_or_else(|e| panic!("{rel}: {e}"));
        assert_eq!(&b[..2], b"MZ", "{rel}");
        let pe = u32_at(&b, 60);
        assert_eq!(&b[pe..pe + 4], b"PE\0\0", "{rel}");
        assert_eq!(u16_at(&b, pe + 4), 0xAA64, "{rel}: machine type");
        assert_eq!(u16_at(&b, pe + 24), 0x20B, "{rel}: PE32+");
        let (entry, base) = (u32_at(&b, pe + 24 + 16), u64_at(&b, pe + 24 + 24));
        assert_eq!(base, 0x1_4000_0000, "{rel}: image base");
        assert_eq!(u16_at(&b, pe + 24 + 68), 3, "{rel}: console subsystem");
        let text = sections(&b).into_iter().find(|s| s.0 == ".text").expect(".text");
        assert!(entry >= text.1 && entry < text.1 + text.2 && entry % 4 == 0, "{rel}: the entry is a word inside .text");
        assert_eq!(text.1 % 4096, 0, "{rel}: the code starts on a page, as the `adrp` offsets of the assembler assume");
        // The import table names kernel32 and the functions the runtime calls.
        let s = String::from_utf8_lossy(&b);
        for name in ["kernel32.dll", "ExitProcess", "GetStdHandle", "WriteFile", "VirtualAlloc"] {
            assert!(s.contains(name), "{rel}: no import of {name}");
        }
        // The first instruction is not an x86-64 one: an `adrp`, `mov`, `sub` or `stp` of the entry, never a `0xCC` or `0x55` byte pattern of the x86-64 runtime.
        let first = u32_at(&b, text.3 + entry - text.1);
        assert_ne!(first & 0xFF, 0xCC, "{rel}: x86-64 padding at the entry");
    }
}

#[test]
fn the_same_program_builds_to_the_same_bytes_and_not_to_the_x86_64_ones() {
    let (a, b) = (common::scratch("winarm64-a"), common::scratch("winarm64-deeper-b"));
    let src = source("compiler/tests/winarm64/surface.sq");
    let one = build(&a, &src, "windows-arm64", &[]).unwrap();
    let two = build(&b, &src, "windows-arm64", &[]).unwrap();
    assert!(one == two, "two builds of one program differ ({} and {} bytes)", one.len(), two.len());
    let x64 = build(&a, &src, "windows", &[]).unwrap();
    assert_ne!(one, x64);
    assert_eq!(u16_at(&x64, u32_at(&x64, 60) + 4), 0x8664);
}

#[test]
fn what_the_target_does_not_do_yet_is_refused_by_name() {
    let dir = common::scratch("winarm64-refused");
    let g = build(&dir, &source("examples/hello.sq"), "windows-arm64", &["-g"]).unwrap_err();
    assert!(g.contains("E0218") && g.contains("`-g` is not made for `--target windows-arm64`") && !g.contains("error: error"), "{g}");
    // A window program takes C callbacks (`Ptr.of`): the entry a C caller makes is not written for ARM64 yet.
    let w = build(&dir, &source("examples/breakout/src/win_main.sq"), "windows-arm64", &[]).unwrap_err();
    assert!(w.contains("E0218") && w.contains("windows-arm64"), "{w}");
    let help = common::siq_in(&dir, &["help"]).stdout;
    assert!(help.contains("windows-arm64"), "`siq help` does not name the target");
    let topic = common::siq_in(&dir, &["topic", "targets"]).stdout;
    assert!(topic.contains("`windows-arm64`"), "`siq topic targets` does not name the target");
}

/// Where an ARM64 Windows program can be run: here, or on the machine of the environment.
enum Host {
    Here,
    Remote { ssh: String, key: Option<String>, dir: String },
}

fn ssh_options(key: &Option<String>) -> Vec<String> {
    let mut v: Vec<String> = ["-o", "BatchMode=yes", "-o", "ConnectTimeout=15", "-o", "IdentitiesOnly=yes"].iter().map(|s| s.to_string()).collect();
    if let Some(k) = key {
        v.push("-i".into());
        v.push(k.clone());
    }
    v
}

fn host() -> Option<Host> {
    if cfg!(all(windows, target_arch = "aarch64")) {
        return Some(Host::Here);
    }
    let ssh = std::env::var("SIQ_WINARM_SSH").ok().filter(|s| !s.is_empty())?;
    let dir = std::env::var("SIQ_WINARM_DIR").ok().filter(|s| !s.is_empty())?;
    let key = std::env::var("SIQ_WINARM_KEY").ok().filter(|s| !s.is_empty());
    let mut cmd = Command::new("ssh");
    cmd.args(ssh_options(&key)).arg(&ssh).arg("echo ready");
    match common::run_limited(cmd, 40) {
        o if o.status == 0 && o.stdout.contains("ready") => Some(Host::Remote { ssh, key, dir }),
        o => {
            eprintln!("SIQ_WINARM_SSH does not answer (status {}): the run test is skipped", o.status);
            None
        }
    }
}

/// Run `exe` (a file of `dir`) on the host with `args`: its status and its two streams.
fn run_there(h: &Host, exe: &Path, args: &str) -> common::Out {
    run_command(h, exe, &[], &format!("{} {args}", exe.file_name().unwrap().to_string_lossy()))
}

/// Run `command` in a directory of the host that holds `exe` and `files`: its status and its two streams, in files named after `exe`.
fn run_command(h: &Host, exe: &Path, files: &[&Path], command: &str) -> common::Out {
    match h {
        Host::Here => {
            let mut c = Command::new("cmd");
            c.arg("/d").arg("/c").current_dir(exe.parent().unwrap());
            for w in command.split_whitespace() {
                c.arg(w);
            }
            common::out_of(c.output().unwrap())
        }
        Host::Remote { ssh, key, dir } => {
            let name = exe.file_name().unwrap().to_string_lossy().to_string();
            let mut cp = Command::new("scp");
            cp.args(ssh_options(key)).arg(exe).arg(format!("{ssh}:{}/{name}", dir.replace('\\', "/")));
            let c = common::run_limited(cp, 120);
            assert_eq!(c.status, 0, "scp: {}", c.stderr);
            let mut names = String::new();
            for f in files {
                let n = f.file_name().unwrap().to_string_lossy().to_string();
                let mut cp = Command::new("scp");
                cp.args(ssh_options(key)).arg(f).arg(format!("{ssh}:{}/{n}", dir.replace('\\', "/")));
                let c = common::run_limited(cp, 120);
                assert_eq!(c.status, 0, "scp: {}", c.stderr);
                names += &format!(" {n}");
            }
            // The standard streams go to files and come back, so that the status is the program's and not the shell's.
            let cmd = format!("cd /d {dir} && {command} > {name}.out 2> {name}.err & call echo %^errorlevel% > {name}.rc");
            let mut r = Command::new("ssh");
            r.args(ssh_options(key)).arg(ssh).arg(cmd);
            let o = common::run_limited(r, 300);
            assert_eq!(o.status, 0, "ssh: {}", o.stderr);
            let fetch = |ext: &str| {
                let local = exe.with_file_name(format!("{name}.{ext}"));
                let mut g = Command::new("scp");
                g.args(ssh_options(key)).arg(format!("{ssh}:{}/{name}.{ext}", dir.replace('\\', "/"))).arg(&local);
                let c = common::run_limited(g, 120);
                assert_eq!(c.status, 0, "scp back: {}", c.stderr);
                std::fs::read(&local).unwrap()
            };
            let (out, err, rc) = (fetch("out"), fetch("err"), fetch("rc"));
            let mut rm = Command::new("ssh");
            rm.args(ssh_options(key)).arg(ssh).arg(format!("cd /d {dir} && del /q {name} {name}.out {name}.err {name}.rc{names}"));
            let _ = common::run_limited(rm, 60);
            common::Out { status: String::from_utf8_lossy(&rc).trim().parse().unwrap_or(-1), stdout: common::text(&out), stderr: common::text(&err) }
        }
    }
}

const TRAP: &str = "use std.io\nuse std.env\nfn get(v:List[Int],i:Int)->Int{\nv[i]\n}\nfn deep(n:Int)->Int{\nif n==0{0}else{1+deep(n+1)}\n}\nfn main()!io!env{\nlet v=[1,2,3]\nio.print(\"before\")\nif env.args().len()==0{\nio.print(\"{get(v,7)}\")\n}else{\nio.print(\"{deep(1)}\")\n}\n}\n";

#[test]
fn programs_run_natively_and_print_what_the_interpreter_prints() {
    let Some(h) = host() else {
        eprintln!("no Windows on ARM64 machine (this host is not one, SIQ_WINARM_SSH and SIQ_WINARM_DIR are not set): the run test is skipped");
        return;
    };
    let dir = common::scratch("winarm64-run");
    // What the interpreter prints for the programs that have no timing in their output.
    for rel in ["examples/hello.sq", "compiler/tests/winarm64/surface.sq"] {
        let src = source(rel);
        let want = common::siq_in(&dir, &["run", src.to_str().unwrap()]);
        assert_eq!(want.status, 0, "{rel}: {}", want.stderr);
        let name = src.file_stem().unwrap().to_string_lossy().to_string();
        let exe = dir.join(format!("w{name}.exe"));
        let img = build(&dir, &src, "windows-arm64", &[]).unwrap();
        std::fs::write(&exe, img).unwrap();
        let got = run_there(&h, &exe, "");
        assert_eq!(got.status, 0, "{rel}: {}", got.stderr);
        assert_eq!(got.stdout, want.stdout, "{rel}: the native program prints what the interpreter prints");
    }
    // A trap: the message, the trace and the status 101 are those of the other targets; a recursion that never ends is a stack overflow, caught and named.
    let tsrc = dir.join("trap.sq");
    std::fs::write(&tsrc, TRAP).unwrap();
    let exe = dir.join("wtrap.exe");
    std::fs::write(&exe, build(&dir, &tsrc, "windows-arm64", &[]).unwrap()).unwrap();
    let t = run_there(&h, &exe, "");
    assert_eq!(t.status, 101, "{}", t.stderr);
    assert!(t.stdout.starts_with("before") && t.stderr.starts_with("error: index 7 out of bounds for length 3\n  in get at trap.sq:4\n  in main at trap.sq:13\n"), "{}", t.stderr);
    let s = run_there(&h, &exe, "deep");
    assert_eq!(s.status, 101, "{}", s.stderr);
    assert!(s.stderr.starts_with("error: stack overflow: recursion too deep\n"), "{}", s.stderr);
}

/// The monotonic clock is the performance counter in nanoseconds. It went back to 0 every 31 minutes on ARM64 (the high half of a product of 128 bits was dropped), and a wait
/// that had begun before that never came to its time limit. A machine that has run for less than that shows nothing; that the translation refuses such a division is shown by
/// every image the tests of this file build.
#[test]
fn the_monotonic_clock_is_the_counter_of_the_system() {
    let dir = common::scratch("winarm64-clock");
    let src = source("compiler/tests/winarm64/clock.sq");
    if cfg!(windows) {
        let exe = dir.join("clock.exe");
        std::fs::write(&exe, build(&dir, &src, "windows", &[]).unwrap()).unwrap();
        let o = common::run_limited(Command::new(&exe), 60);
        assert_eq!((o.status, o.stdout.as_str()), (0, "one clock\n"), "x86-64: {}", o.stderr);
    }
    let Some(h) = host() else {
        eprintln!("no Windows on ARM64 machine (this host is not one, SIQ_WINARM_SSH and SIQ_WINARM_DIR are not set): the run test is skipped");
        return;
    };
    let exe = dir.join("wclock.exe");
    std::fs::write(&exe, build(&dir, &src, "windows-arm64", &[]).unwrap()).unwrap();
    let o = run_there(&h, &exe, "");
    assert_eq!((o.status, o.stdout.as_str()), (0, "one clock\n"), "{}", o.stderr);
}

/// `siq build --lib --target windows-arm64`: a DLL whose exports are called by code of the system and not of Siqod (`winarm64/callers.ps1`): .NET with integers and floats mixed, more arguments than
/// registers, structs in registers and in memory, traps, threads that .NET and the system started, `qsort` with an export as its comparison, and 200 loads; then by a Siqod program (`dll/host.sq`).
#[test]
fn a_dll_is_called_by_dotnet_the_c_runtime_the_system_and_a_siqod_program() {
    let dir = common::scratch("winarm64-dll");
    let lib = |name: &str| {
        let o = common::siq_in(&dir, &["build", source("compiler/tests/dll/mathlib.sq").to_str().unwrap(), "--target", "windows-arm64", "--lib", "-o", name]);
        assert_eq!(o.status, 0, "{}", o.stderr);
        dir.join(name)
    };
    let (dll, copy) = (lib("wmath.dll"), lib("wmath2.dll"));
    let Some(h) = host() else {
        eprintln!("no Windows on ARM64 machine (this host is not one, SIQ_WINARM_SSH and SIQ_WINARM_DIR are not set): the run test is skipped");
        return;
    };
    let script = dir.join("callers.ps1");
    std::fs::copy(source("compiler/tests/winarm64/callers.ps1"), &script).unwrap();
    let o = run_command(&h, &dll, &[&copy, &script], "powershell -NoProfile -ExecutionPolicy Bypass -File callers.ps1 .\\wmath.dll .\\wmath2.dll");
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    assert_eq!(o.stdout.replace("\r\n", "\n"), "process Arm64\nevery export\ntraps\nthreads\nthread start\nqsort\nloaded and freed 200 times\n");
    let exe = dir.join("whost.exe");
    std::fs::write(&exe, build(&dir, &source("compiler/tests/dll/host.sq"), "windows-arm64", &[]).unwrap()).unwrap();
    let dll = lib("wmath3.dll");
    let o = run_command(&h, &exe, &[&dll], "set SIQ_DLL_LIB=.\\wmath3.dll&& set SIQ_DLL_TRAPS=1&& whost.exe");
    assert_eq!(o.status, 0, "{}", o.stderr);
    let round = |n: u32| format!("round {n}: missing true\nadd 5 -2147483648 0\nscale 6.0\nfact 2432902008176640000 0\ntraps 2 integer overflow: does not fit in Int\nfill 4080 240 255 0 15\n");
    assert_eq!(o.stdout, format!("{}{}missing library: err\n", round(1), round(2)));
}
