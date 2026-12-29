//! `--target x86_64-none` (9.638, REQ-007 of the operating-system plan): a program for Ring 3 of a kernel of its own, as an ELF64 image. What is tested without a machine: the
//! headers and segments as a loader reads them (the rules of `os/libs/kernel_core/src/elf_loader.sq`, written out here: `ET_EXEC`, x86-64, no segment writable and executable,
//! the file inside the buffer, `filesz <= memsz`, the user half, no overlap, the entry in an executable segment), the image the same at every base but its addresses, the
//! table of system calls against the file of the kernel when it is there, the refusals. With a machine (QEMU and OVMF through `tests/uefi/run_qemu.sh`; skipped where they are not
//! installed): `tests/x86_none/kernel.sq`, a UEFI application written for this test, loads the image into pages of tables of its own, enters it in Ring 3 and serves its system calls.

mod common;

use std::path::{Path, PathBuf};
use std::process::Command;

const USER_LIMIT: u64 = 0x0000_8000_0000_0000;

fn src_of(name: &str) -> String {
    std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/x86_none").join(name)).unwrap()
}

fn build(src: &str, flags: &[&str]) -> Result<Vec<u8>, Vec<String>> {
    match common::build_target_with("t.sq", src, "x86_64-none", flags) {
        Some(r) => r,
        None => panic!("the program does not check:\n{src}"),
    }
}

struct Seg {
    kind: u32,
    flags: u32,
    offset: u64,
    vaddr: u64,
    filesz: u64,
    memsz: u64,
    align: u64,
}

struct Elf {
    kind: u16,
    machine: u16,
    entry: u64,
    segs: Vec<Seg>,
}

fn u16_at(b: &[u8], at: usize) -> u16 {
    u16::from_le_bytes(b[at..at + 2].try_into().unwrap())
}
fn u32_at(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(b[at..at + 4].try_into().unwrap())
}
fn u64_at(b: &[u8], at: usize) -> u64 {
    u64::from_le_bytes(b[at..at + 8].try_into().unwrap())
}

/// The headers of `b`, read as a loader reads them (nothing but what is in the buffer).
fn parse(b: &[u8]) -> Result<Elf, String> {
    if b.len() < 64 {
        return Err("shorter than the header".into());
    }
    if b[..4] != [0x7F, b'E', b'L', b'F'] {
        return Err("magic".into());
    }
    if b[4] != 2 || b[5] != 1 {
        return Err("not 64-bit little-endian".into());
    }
    let kind = u16_at(b, 16);
    if kind != 2 && kind != 3 {
        return Err("type".into());
    }
    let machine = u16_at(b, 18);
    if machine != 62 {
        return Err("machine".into());
    }
    let (phoff, phentsize, phnum) = (u64_at(b, 32) as usize, u16_at(b, 54) as usize, u16_at(b, 56) as usize);
    if phentsize < 56 || phnum == 0 || phnum > 64 || phoff + phentsize * phnum > b.len() {
        return Err("program headers".into());
    }
    let mut segs = Vec::new();
    for i in 0..phnum {
        let h = phoff + i * phentsize;
        segs.push(Seg { kind: u32_at(b, h), flags: u32_at(b, h + 4), offset: u64_at(b, h + 8), vaddr: u64_at(b, h + 16), filesz: u64_at(b, h + 32), memsz: u64_at(b, h + 40), align: u64_at(b, h + 48) });
    }
    Ok(Elf { kind, machine, entry: u64_at(b, 24), segs })
}

/// The loader's checks of `elf_loader.sq` on every `PT_LOAD`, in its order, and the entry.
fn validate(b: &[u8], e: &Elf) -> Result<(), String> {
    let mut loads: Vec<&Seg> = Vec::new();
    for s in e.segs.iter().filter(|s| s.kind == 1) {
        if s.flags & 2 != 0 && s.flags & 1 != 0 {
            return Err("W^X: a segment both writable and executable".into());
        }
        if s.memsz == 0 {
            return Err("zero memsz".into());
        }
        if s.filesz > s.memsz {
            return Err("filesz exceeds memsz".into());
        }
        if s.offset > b.len() as u64 || s.filesz > b.len() as u64 - s.offset {
            return Err("file data outside the buffer".into());
        }
        if s.vaddr == 0 || s.vaddr >= USER_LIMIT || s.memsz > USER_LIMIT - s.vaddr {
            return Err("outside the user half".into());
        }
        if s.align == 0 || s.vaddr % s.align != s.offset % s.align {
            return Err("address and offset disagree modulo the alignment".into());
        }
        loads.push(s);
    }
    if loads.is_empty() {
        return Err("no PT_LOAD".into());
    }
    loads.sort_by_key(|s| s.vaddr);
    for w in loads.windows(2) {
        if w[1].vaddr < w[0].vaddr + w[0].memsz {
            return Err("overlapping segments".into());
        }
    }
    if !loads.iter().any(|s| s.flags & 1 != 0 && e.entry >= s.vaddr && e.entry < s.vaddr + s.memsz) {
        return Err("the entry is not in an executable segment".into());
    }
    Ok(())
}

const HELLO: &str = "fn main() {\nio.print(\"hello\")\n}\n";

#[test]
fn the_image_is_an_elf64_a_loader_accepts() {
    let img = build(HELLO, &[]).expect("builds");
    let e = parse(&img).expect("parses");
    validate(&img, &e).expect("loadable");
    assert_eq!((e.kind, e.machine), (2, 62), "ET_EXEC for x86-64");
    let loads: Vec<&Seg> = e.segs.iter().filter(|s| s.kind == 1).collect();
    assert_eq!(loads.len(), 2, "code and strings, zero-filled state");
    // Read and execute, then read and write: W^X; the second has no bytes in the file (a loader maps zero pages).
    assert_eq!(loads[0].flags, 5);
    assert_eq!((loads[1].flags, loads[1].filesz), (6, 0));
    assert_eq!((loads[0].vaddr, loads[0].offset), (0x400000, 0), "the default base, the headers are in the first segment");
    assert!(loads[1].vaddr >= loads[0].vaddr + loads[0].memsz && loads[1].vaddr % 4096 == 0);
    assert!(loads[1].memsz >= 1 << 20, "the arena: 1 MiB when the program says nothing");
    assert!(e.entry >= 0x400000 + 64 && e.entry < 0x400000 + loads[0].filesz, "the entry is `_start`, in the code");
    // The stack is not executable (`PT_GNU_STACK`, read and write), and no segment is both.
    assert!(e.segs.iter().any(|s| s.kind == 0x6474e551 && s.flags == 6));
    assert!(e.segs.iter().all(|s| s.kind != 1 || s.flags & 3 != 3));
    // The bytes of an image are the same twice.
    assert_eq!(img, build(HELLO, &[]).expect("builds"));
}

/// The stack of the program (128 KiB), the room below its limit and the stack an overflow is reported on (8 KiB each).
const STACKS: u64 = 131072 + 2 * 8192;

#[test]
fn the_arena_is_the_size_main_asks_for() {
    let src = "@arena(2097152)\nfn main() {\nio.print(\"x\")\n}\n";
    let img = build(src, &[]).expect("builds");
    let e = parse(&img).unwrap();
    let bss = e.segs.iter().find(|s| s.kind == 1 && s.flags == 6).unwrap();
    assert!(bss.memsz >= (2 << 20) + STACKS && bss.memsz < (2 << 20) + STACKS + 8192, "{}", bss.memsz);
}

#[test]
fn the_image_is_the_same_at_every_base() {
    let default = build(HELLO, &[]).expect("builds");
    for base in ["0x1000", "0x7F0000400000", "0x8000400000", "4194304", "0x7FFFFFE00000"] {
        let img = build(HELLO, &["--base", base]).expect("builds");
        let b = if let Some(h) = base.strip_prefix("0x") { u64::from_str_radix(h, 16).unwrap() } else { base.parse().unwrap() };
        let (d, e) = (parse(&default).unwrap(), parse(&img).unwrap());
        validate(&img, &e).unwrap_or_else(|m| panic!("{base}: {m}"));
        let delta = b.wrapping_sub(0x400000);
        assert_eq!(e.entry, d.entry.wrapping_add(delta), "{base}");
        for (x, y) in d.segs.iter().zip(&e.segs) {
            assert_eq!((x.kind, x.flags, x.filesz, x.memsz, x.offset), (y.kind, y.flags, y.filesz, y.memsz, y.offset), "{base}");
            if x.kind == 1 {
                assert_eq!(y.vaddr, x.vaddr.wrapping_add(delta), "{base}");
            }
        }
        // Everything after the headers (the code, with every reference relative to itself) is byte for byte the same: nothing is relocated.
        assert_eq!(&img[64 + 56 * 3..], &default[64 + 56 * 3..], "{base}");
    }
}

#[test]
fn base_is_checked() {
    let one = |flags: &[&str]| match common::build_target_with("t.sq", HELLO, "x86_64-none", flags) {
        Some(Err(e)) => e.join("\n"),
        Some(Ok(_)) => String::new(),
        None => panic!("did not check"),
    };
    for (v, why) in [("0", "multiple of 4096"), ("4097", "multiple of 4096"), ("0x400001", "multiple of 4096"), ("abc", "takes an address"), ("0x", "takes an address"), ("-4096", "takes an address"), ("0x7FFFFFFFF000", "no room")] {
        let e = one(&["--base", v]);
        assert!(e.contains(why), "--base {v}: {e}");
    }
    // `--base` is for this target only.
    let dir = common::program("t.sq", HELLO);
    let o = common::siq_in(&dir, &["build", "t.sq", "--target", "linux", "--base", "0x400000", "-o", "x"]);
    let _ = std::fs::remove_dir_all(&dir);
    assert!(o.status != 0 && o.stderr.contains("`--base` is for `--target x86_64-none`"), "{}", o.stderr);
}

/// The numbers of the system calls are the kernel's: a table in `runtime.sq`, compared with `syscall.sq` of the operating system when the tree has it.
#[test]
fn the_system_call_numbers_are_the_ones_of_the_kernel() {
    let root = common::root();
    let runtime = std::fs::read_to_string(root.join("selfhost/src/runtime.sq")).unwrap();
    let mine = |name: &str| -> u64 {
        let key = format!("pub const {name}=");
        let at = runtime.find(&key).unwrap_or_else(|| panic!("{name} is not in runtime.sq"));
        runtime[at + key.len()..].lines().next().unwrap().trim().parse().unwrap()
    };
    assert_eq!((mine("NONE_SYS_EXIT"), mine("NONE_SYS_YIELD"), mine("NONE_SYS_WRITE"), mine("NONE_WRITE_MAX")), (0, 1, 10, 256));
    let kernel = root.join("os/libs/kernel_core/src/syscall.sq");
    let Ok(text) = std::fs::read_to_string(&kernel) else {
        eprintln!("skipped: {} is not in this tree", kernel.display());
        return;
    };
    let theirs = |name: &str| -> u64 {
        let key = format!("pub const {name}:U64=");
        let at = text.find(&key).unwrap_or_else(|| panic!("{name} is not in syscall.sq"));
        text[at + key.len()..].lines().next().unwrap().trim().parse().unwrap()
    };
    assert_eq!(theirs("SYS_EXIT"), mine("NONE_SYS_EXIT"));
    assert_eq!(theirs("SYS_YIELD"), mine("NONE_SYS_YIELD"));
    assert_eq!(theirs("SYS_WRITE"), mine("NONE_SYS_WRITE"));
    assert_eq!(theirs("MAX_IPC_INLINE"), mine("NONE_WRITE_MAX"), "the kernel refuses a write of more bytes than its inline limit");
}

fn find(hay: &[u8], needle: &[u8]) -> Option<usize> {
    hay.windows(needle.len()).position(|w| w == needle)
}

#[test]
fn the_code_writes_in_chunks_with_the_system_call_and_leaves_with_exit() {
    let img = build("use std.proc\n\nfn main() {\nio.print(\"hi\")\nproc.exit(5)\n}\n", &[]).expect("builds");
    // `mov eax, 10; syscall` (SYS_WRITE) and the chunk limit `cmp r13, 256` (49 81 FD 00 01 00 00).
    assert!(find(&img, &[0xB8, 0x0A, 0, 0, 0, 0x0F, 0x05]).is_some(), "no SYS_WRITE");
    assert!(find(&img, &[0x49, 0x81, 0xFD, 0x00, 0x01, 0x00, 0x00]).is_some(), "no limit of 256 bytes");
    // The end of the program: `mov rdi, rax; mov eax, 0; syscall; ud2` (SYS_EXIT with the status).
    assert!(find(&img, &[0x48, 0x89, 0xC7, 0xB8, 0, 0, 0, 0, 0x0F, 0x05, 0x0F, 0x0B]).is_some(), "no SYS_EXIT");
    // The entry leaves the stack of the kernel for the program's own (`lea rsp, [rip + top]`, in the zero-filled segment) and makes a return address (`xor eax, eax; push rax`):
    // the program never executes `ret` at its top.
    let e = parse(&img).unwrap();
    let at = (e.entry - 0x400000) as usize;
    assert_eq!(&img[at..at + 3], &[0x48, 0x8D, 0x25], "{:02X?}", &img[at..at + 12]);
    let top = e.entry + 7 + u32_at(&img, at + 3) as u64;
    let bss = e.segs.iter().find(|s| s.kind == 1 && s.flags == 6).unwrap();
    assert!(top % 16 == 0 && top >= bss.vaddr + STACKS && top <= bss.vaddr + STACKS + 4096, "{top:x}");
}

#[test]
fn what_an_image_without_an_operating_system_cannot_have_is_refused() {
    let refused = |src: &str| match common::build_target("t.sq", src, "x86_64-none", false) {
        Some(Err(e)) => e.join("\n"),
        Some(Ok(_)) => String::new(),
        None => panic!("did not check:\n{src}"),
    };
    // Files, the environment, standard input, the clock, a process, the network: there is no operating system to ask.
    for (src, what) in [
        ("use std.fs\n\nfn main() {\nlet _t = fs.read_text(\"a\")\n}\n", "fs"),
        ("fn main() {\nlet _l = io.read_line()\n}\n", "read_line"),
        ("use std.time\n\nfn main() {\nlet _t = time.now()\n}\n", "time"),
    ] {
        let e = refused(src);
        assert!(e.contains("E0218") && e.contains("x86_64-none"), "{what}: {e}");
    }
    // Ring 0 is not here: `std.x86`, an interrupt handler and a naked function are refused (the program is not in ring 0).
    let e = refused("use std.x86\n\nfn main() !ring0 !unsafe {\nunsafe {\nx86.cli()\n}\n}\n");
    assert!(e.contains("E0218") && e.contains("ring 0"), "{e}");
    let e = refused("@interrupt(3)\nfn h() !noalloc !nopanic {\n}\n\nfn main() {\n}\n");
    assert!(e.contains("E0218") && e.contains("@interrupt"), "{e}");
    let e = refused("use std.x86\n\n@naked\nfn e() !ring0 !unsafe !noalloc !nopanic {\nunsafe {\nasm(\"ret\")\n}\n}\n\nfn main() {\n}\n");
    assert!(e.contains("E0218") && e.contains("@naked"), "{e}");
    // Nor is there a C library that calls back.
    let e = refused("@export(c)\nfn cb(x: Int) -> Int {\nx + 1\n}\n\nfn main() !unsafe {\nlet p = unsafe { Ptr.of(cb) }\nio.print(\"{p.is_null()}\")\n}\n");
    assert!(e.contains("E0218") && e.contains("x86_64-none") && e.contains("Ptr.of"), "{e}");
    // The plain program builds, with `proc.exit`, the console, text, lists, maps.
    let ok = "use std.proc\n\nfn main() {\nlet m: Map[Str, Int] = Map.new()\nlet xs = [3, 1, 2]\nio.print(\"{xs.len()} {m.len()}\")\nproc.exit(2)\n}\n";
    assert_eq!(refused(ok), "");
}

// ---- a machine

const FORWARDED: [&str; 6] = ["SIQ_QEMU_LOCK", "SIQ_QEMU_LOCK_WAIT", "SIQ_OVMF_CODE", "SIQ_OVMF_VARS", "SIQ_QEMU", "SIQ_QEMU_EXIT_DEVICE"];

fn wsl_path(p: &Path) -> String {
    let s = p.to_string_lossy().replace('\\', "/");
    let s = s.trim_start_matches("//?/").to_string();
    match s.split_once(':') {
        Some((d, rest)) => format!("/mnt/{}{}", d.to_lowercase(), rest),
        None => s,
    }
}

/// Run `image` under `tests/uefi/run_qemu.sh` with the exit device: `None` where the machine is not there, else (script status, standard output, standard error).
fn run_qemu(image: &Path) -> Option<(i32, String, String)> {
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/uefi/run_qemu.sh");
    let mut vars: Vec<(String, String)> = vec![("SIQ_QEMU_EXIT_DEVICE".into(), "1".into())];
    for k in FORWARDED {
        if k != "SIQ_QEMU_EXIT_DEVICE" {
            if let Ok(v) = std::env::var(k) {
                if !v.is_empty() {
                    vars.push((k.into(), v));
                }
            }
        }
    }
    let o = if cfg!(windows) {
        let distro = common::qemu_wsl()?;
        let mut args: Vec<String> = vec!["-d".into(), distro, "--".into(), "env".into()];
        for (k, v) in &vars {
            args.push(format!("{k}={v}"));
        }
        args.extend(["bash".into(), wsl_path(&script), wsl_path(image)]);
        Command::new("wsl").args(args).output().expect("wsl")
    } else {
        let mut c = Command::new("bash");
        c.arg(&script).arg(image);
        for (k, v) in &vars {
            c.env(k, v);
        }
        c.output().ok()?
    };
    let code = o.status.code().unwrap_or(-1);
    if code == 77 {
        eprintln!("skipped: {}", String::from_utf8_lossy(&o.stderr).trim());
        return None;
    }
    Some((code, String::from_utf8_lossy(&o.stdout).into_owned(), String::from_utf8_lossy(&o.stderr).into_owned()))
}

/// `deep.sq` with thirty arrays of 256 numbers in the frame of `down`.
fn wide() -> String {
    // (every element another number: equal ones are computed once and the frame shrinks to a few values, which would test nothing)
    let arrays: String = (0..30).map(|i| format!("  let a{i}: Array[Int, 256] = [{}]\n", (0..256).map(|j| format!("n + {}", i * 256 + j)).collect::<Vec<_>>().join(", "))).collect();
    let sum: Vec<String> = (0..30).map(|i| format!("a{i}[n % 256]")).collect();
    let src = src_of("deep.sq").replace("\r\n", "\n");
    let (head, tail) = src.split_once("fn down(n: Int) -> Int {\n").unwrap();
    format!("{head}fn down(n: Int) -> Int {{\n{arrays}  if {} < 0 {{\n    return 0\n  }}\n{}", sum.join(" + "), tail.replace("down(1000)", "500500"))
}

/// The program `user` (a file of `tests/x86_none`) built for Ring 3 at `0x7F0000400000` and run by the kernel of `tests/x86_none/kernel.sq` under QEMU: (the serial text after the
/// kernel's own line, QEMU's status), or `None` where the machine is not there.
fn run_in_ring_3(user: &str) -> Option<(String, i32)> {
    let program = if user == "wide.sq" { wide() } else if user == "no_memory.sq" { include_str!("bare/no_memory.sq").to_string() } else { src_of(user) };
    let elf = build(&program, &["--base", "0x7F0000400000"]).expect("the program builds");
    let dir: PathBuf = std::env::temp_dir().join(format!("siq-x86-none-{}-{}", std::process::id(), user.trim_end_matches(".sq")));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("user.elf"), &elf).unwrap();
    std::fs::write(dir.join("kernel.sq"), src_of("kernel.sq")).unwrap();
    let o = common::siq_in(&dir, &["build", "kernel.sq", "--target", "uefi-x86_64", "-o", "kernel.efi"]);
    assert_eq!(o.status, 0, "the kernel does not build: {}", o.stderr);
    let r = run_qemu(&dir.join("kernel.efi"));
    let _ = std::fs::remove_dir_all(&dir);
    let (code, out, err) = r?;
    assert_eq!(code, 0, "{user}: {err}");
    let (text, last) = out.trim_end().rsplit_once('\n').expect("a text and a status");
    let status = last.strip_prefix("qemu-exit: ").unwrap_or_else(|| panic!("{user}: no exit status in {out:?}")).parse().unwrap();
    Some((format!("{text}\n"), status))
}

#[test]
fn a_program_runs_in_ring_3_prints_and_exits_under_qemu() {
    let Some((text, status)) = run_in_ring_3("ok.sq") else { return };
    // `proc.exit(7)`: the kernel ends the machine with 7, QEMU says 2 * 7 + 1.
    assert_eq!(status, 15, "{text}");
    assert!(text.starts_with("kernel: 2 segments, entry 7f00004"), "{text}");
    // Both lines, the standard output and the standard error, and one system call for each text and each line feed, and the exit.
    assert!(text.contains("\nsum of squares 55\nto stderr\nkernel: syscalls 5\n"), "{text}");
}

#[test]
fn a_trap_in_ring_3_prints_its_message_and_exits_with_101_under_qemu() {
    let Some((text, status)) = run_in_ring_3("trap.sq") else { return };
    assert_eq!(status, 203, "2 * 101 + 1: {text}");
    assert!(text.contains("\nbefore\nerror: index 7 out of bounds for length 3\n  in main at t.sq:5\n"), "{text}");
}

/// 9.895: the arena is used up: the fallible functions of a list say so as a value, and a trap keeps its message.
#[test]
fn an_arena_that_is_used_up_is_a_value_under_qemu() {
    let Some((text, status)) = run_in_ring_3("no_memory.sq") else { return };
    assert_eq!(status, 203, "2 * 101 + 1: {text}");
    assert!(text.contains("\nerr(OutOfMemory) err(OutOfMemory) ok(0)\ntrue\ntrue true true true\ntrue true true true\ntrue true true true\nitem 999\nerror: index 1000 out of bounds for length 1000\n"), "{text}");
}

#[test]
fn a_long_text_is_written_in_chunks_of_at_most_256_bytes_and_an_empty_one_makes_no_call() {
    let Some((text, status)) = run_in_ring_3("long.sq") else { return };
    assert_eq!(status, 7, "proc.exit(3): {text}");
    // 600 bytes: 256 + 256 + 88 (three calls), the line feed (one), `io.write("")` (none), the empty `io.print` (its line feed: one), the exit (one) = 6.
    assert!(text.contains(&format!("\n{}\n\nkernel: syscalls 6\n", "x".repeat(600))), "{text}");
}

#[test]
fn a_trap_three_calls_deep_prints_every_frame_of_its_trace_under_qemu() {
    let Some((text, status)) = run_in_ring_3("trap2.sq") else { return };
    assert_eq!(status, 203, "2 * 101 + 1: {text}");
    // The trace loop keeps its state across the calls that write each line: all four frames are there, in order.
    assert!(text.contains("\ndeep\nerror: index 7 out of bounds for length 3\n  in level3 at t.sq:2\n  in level2 at t.sq:6\n  in level1 at t.sq:10\n  in main at t.sq:17\n"), "{text}");
}

/// The kernel of the test gives the program a stack of 16 KiB with nothing said about it; the program runs on its own and checks it, small frames and frames of 60 KB.
#[test]
fn a_recursion_without_end_in_ring_3_is_a_trap_under_qemu() {
    for user in ["deep.sq", "wide.sq"] {
        let Some((text, status)) = run_in_ring_3(user) else { return };
        assert_eq!(status, 203, "2 * 101 + 1: {user}: {text}");
        assert!(text.contains("\n500500\nerror: stack overflow: recursion too deep for the stack of the image\n  in down at t.sq:") && text.contains("  in main at t.sq:"), "{user}: {text}");
    }
}

// ---- 9.639: `std.sysc`, the raw system call of a Ring 3 program

const SYSC_SRC: &str = "use std.sysc\n\nfn main() !unsafe {\nunsafe {\nlet a = sysc.syscall4(7, 1, 2, 3, 4)\nlet b = sysc.syscall6(8, 1, 2, 3, 4, 5, 6)\nlet c = sysc.syscall0(1)\nio.print(\"{a} {b} {c}\")\n}\n}\n";

#[test]
fn the_raw_system_call_loads_number_and_arguments_and_makes_the_call() {
    let img = build(SYSC_SRC, &[]).expect("builds");
    // `syscall4`: five values pushed, popped r10, rdx, rsi, rdi, rax (the number), then `syscall`.
    assert!(find(&img, &[0x41, 0x5A, 0x5A, 0x5E, 0x5F, 0x58, 0x0F, 0x05]).is_some(), "no syscall4");
    // `syscall6` adds r8 and r9: r9, r8, r10, rdx, rsi, rdi, rax.
    assert!(find(&img, &[0x41, 0x59, 0x41, 0x58, 0x41, 0x5A, 0x5A, 0x5E, 0x5F, 0x58, 0x0F, 0x05]).is_some(), "no syscall6");
    // `syscall0`: one value, popped into rax.
    assert!(find(&img, &[0x58, 0x0F, 0x05]).is_some(), "no syscall0");
    let e = parse(&img).unwrap();
    assert!(e.segs.iter().all(|s| s.flags & 3 != 3), "W^X");
}

#[test]
fn the_raw_system_call_is_refused_on_every_other_target_and_the_interpreter_stops() {
    for target in ["linux", "windows", "macos", "wasm", "linux-arm64", "linux-riscv64", "freestanding", "freestanding-riscv64", "freestanding-riscv32", "uefi-x86_64"] {
        match common::build_target("t.sq", SYSC_SRC, target, false) {
            Some(Err(errs)) => {
                let all = errs.join("\n");
                assert!(all.contains("E0218") && all.contains("x86_64-none"), "{target}: {all}");
            }
            other => panic!("{target}: expected E0218, got {:?}", other.map(|r| r.map(|b| b.len()))),
        }
    }
    let (out, trap) = common::interp_full(SYSC_SRC, &[]).expect("the program checks");
    assert_eq!(out, "");
    assert!(trap.expect("a trap").contains("x86_64-none"));
}

/// Review 5, finding 11: the refusal is of the program, not of the code that is reached: a function that nothing calls is refused too (`siq check` has no target, so the build is where the target is known).
const SYSC_DEAD_SRC: &str = "use std.sysc\n\nfn unused_call() -> Int !unsafe {\nunsafe {\nsysc.syscall0(39)\n}\n}\n\nfn main() {\nio.print(\"hi\")\n}\n";

#[test]
fn the_raw_system_call_in_a_function_nobody_calls_is_refused_on_every_other_target() {
    for target in ["linux", "windows", "macos", "wasm", "linux-arm64", "linux-riscv64", "freestanding", "freestanding-riscv64", "freestanding-riscv32", "uefi-x86_64"] {
        match common::build_target("t.sq", SYSC_DEAD_SRC, target, false) {
            Some(Err(errs)) => {
                let all = errs.join("\n");
                assert!(all.contains("E0218") && all.contains("x86_64-none"), "{target}: {all}");
            }
            other => panic!("{target}: expected E0218, got {:?}", other.map(|r| r.map(|b| b.len()))),
        }
    }
    assert!(matches!(common::build_target("t.sq", SYSC_DEAD_SRC, "x86_64-none", false), Some(Ok(_))), "the target it is for builds it");
}

#[test]
fn the_raw_system_call_needs_an_unsafe_block_and_the_instruction_stays_ring_0() {
    // Outside `unsafe { }` the call is refused by the checker (no build: the program does not check).
    let src = "use std.sysc\n\nfn main() !unsafe {\nlet _a = sysc.syscall0(1)\n}\n";
    assert!(common::build_target("t.sq", src, "x86_64-none", false).is_none());
    // `x86.syscall()` is still the kernel's instruction: E0218 here.
    let e = match common::build_target("t.sq", "use std.x86\n\nfn main() !ring0 !unsafe {\nunsafe {\nx86.syscall()\n}\n}\n", "x86_64-none", false) {
        Some(Err(e)) => e.join("\n"),
        _ => panic!("expected E0218"),
    };
    assert!(e.contains("E0218") && e.contains("ring 0"), "{e}");
}

#[test]
fn a_program_makes_raw_system_calls_in_ring_3_under_qemu() {
    let Some((text, status)) = run_in_ring_3("sysc.sq") else { return };
    // `syscall1(0, 9)` is the exit: 2 * 9 + 1.
    assert_eq!(status, 19, "{text}");
    // A yield (1), a write through a pointer (2), an unknown number answered with -ENOSYS (-38), the print (2), the exit (1) = 6.
    assert!(text.contains("\nraw\nyield 0 wrote 4 unknown -38\nkernel: syscalls 6\n"), "{text}");
}

/// The size of the image of a `std.ui` program for `x86_64-none` (9.785): the SiqodOS loader takes 1,048,576 bytes and a process has a 2 MiB window for the image, the arena and the stack,
/// so every kilobyte is a budget. `siq build -g` adds the functions as symbols after the segments; the size of the image is where its first segment ends, and the names of the biggest
/// functions are what a failure shows (what grew).
fn ui_image(dir: &Path, out: &Path, args: &[&str]) -> (u64, Vec<(u64, String)>) {
    let elf = out.join("image.elf");
    let mut a = vec!["build", "--target", "x86_64-none", "-g", "-o"];
    let out = elf.to_string_lossy().into_owned();
    a.push(&out);
    a.extend_from_slice(args);
    let o = common::siq_in(dir, &a);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    let b = std::fs::read(&elf).unwrap();
    let u16_at = |o: usize| u16::from_le_bytes(b[o..o + 2].try_into().unwrap()) as usize;
    let u32_at = |o: usize| u32::from_le_bytes(b[o..o + 4].try_into().unwrap()) as usize;
    let u64_at = |o: usize| u64::from_le_bytes(b[o..o + 8].try_into().unwrap()) as usize;
    // The first program header is the segment of the code and the data: its file size is the image a loader reads.
    let phoff = u64_at(32);
    let size = u64_at(phoff + 32) as u64;
    let (shoff, shentsize, shnum) = (u64_at(40), u16_at(58), u16_at(60));
    let mut names = Vec::new();
    for i in 0..shnum {
        let sh = shoff + i * shentsize;
        if u32_at(sh + 4) == 2 {
            let (off, len, link) = (u64_at(sh + 24), u64_at(sh + 32), u32_at(sh + 40));
            let strtab = u64_at(shoff + link * shentsize + 24);
            for k in 1..len / 24 {
                let s = off + k * 24;
                let name_at = strtab + u32_at(s);
                let end = b[name_at..].iter().position(|&c| c == 0).unwrap();
                names.push((u64_at(s + 16) as u64, String::from_utf8_lossy(&b[name_at..name_at + end]).into_owned()));
            }
        }
    }
    names.sort_by(|x, y| y.cmp(x));
    names.truncate(8);
    (size, names)
}

#[test]
fn the_image_of_a_lean_ui_program_stays_under_its_budget() {
    // A window with a label, drawn once: what every `std.ui` program for the kernel carries (9.785: 943,648 bytes before, 789,704 after the size policy of the inliner, the deflated Regular face and
    // the bidirectional algorithm left out of `Ui.lean`).
    // The check of the stack in every function that calls something is 7,040 bytes of it (798,240 without, 805,280 with).
    const HELLO_LIMIT: u64 = 807_000;
    // The SiqodOS client with a text field (`os/user/ui_notepad`): the loader's limit is 1,048,576 and the target is a margin below it (926,576 without the check of the stack, 934,720 with).
    const NOTEPAD_LIMIT: u64 = 938_000;
    let dir = common::scratch("ui-budget");
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::write(dir.join("siq.toml"), "[package]\nname = \"ui_budget\"\nversion = \"0.1.0\"\nedition = \"2027\"\n\n[caps]\nallow = [\"ui\"]\n").unwrap();
    std::fs::write(
        dir.join("src/main.sq"),
        "use std.ui\nuse std.gfx\n\n@arena(1048576)\nfn main() !ui {\n    let u = ui.Ui.lean(256, 176)\n    var img = gfx.Image.new(256, 176)\n    u.begin()\n    u.label(\"hello\")\n    u.finish()\n    img = u.repaint(img, 1)\n    io.print(\"{img.px[0].to[Int]()}\")\n}\n",
    )
    .unwrap();
    let (hello, biggest) = ui_image(&dir, &dir, &[]);
    assert!(hello <= HELLO_LIMIT, "the lean std.ui hello is {hello} bytes, over the budget of {HELLO_LIMIT}; the biggest functions: {biggest:?}. Find what grew (docs/performance.md, `siq build -g` and the symbols) before raising the limit");
    let notepad = common::root().join("os/user/ui_notepad");
    if notepad.join("siq.toml").exists() {
        let (n, biggest) = ui_image(&notepad, &dir, &["--base", "0x8000400000"]);
        assert!(n <= NOTEPAD_LIMIT, "os/user/ui_notepad is {n} bytes, over the budget of {NOTEPAD_LIMIT} (the loader's limit is 1,048,576); the biggest functions: {biggest:?}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// The sections of an image: name, type, address, offset, size.
fn sections(b: &[u8]) -> Vec<(String, u32, u64, u64, u64)> {
    let (at, n, names) = (u64_at(b, 40) as usize, u16_at(b, 60) as usize, u16_at(b, 62) as usize);
    let head = |k: usize| at + 64 * k;
    let strings = u64_at(b, head(names) + 24) as usize;
    (0..n)
        .map(|k| {
            let h = head(k);
            let name = strings + u32_at(b, h) as usize;
            let end = b[name..].iter().position(|&c| c == 0).unwrap();
            (String::from_utf8_lossy(&b[name..name + end]).into_owned(), u32_at(b, h + 4), u64_at(b, h + 16), u64_at(b, h + 24), u64_at(b, h + 32))
        })
        .collect()
}

#[test]
fn the_sections_of_g_say_where_the_code_is_at_every_base() {
    for (flags, base) in [(&["-g"][..], 0x400000u64), (&["-g", "--base", "0x800000"][..], 0x800000)] {
        let img = build(HELLO, flags).expect("builds");
        let e = parse(&img).unwrap();
        validate(&img, &e).unwrap();
        let code = e.segs.iter().find(|s| s.kind == 1 && s.flags == 5).unwrap();
        assert_eq!(code.vaddr, base);
        let all = sections(&img);
        for s in &all {
            assert!(s.3 + s.4 <= img.len() as u64, "{} ends outside the file: {s:x?}", s.0);
        }
        let text = all.iter().find(|s| s.0 == ".text").unwrap();
        assert_eq!(text.2 - code.vaddr, text.3 - code.offset, "the address and the offset of .text name one byte");
        assert!(text.2 >= base && text.2 + text.4 <= base + code.filesz, ".text is outside its segment: {text:x?}");
        // Every function lies in `.text`, and one of them holds the entry.
        let syms = all.iter().find(|s| s.0 == ".symtab").unwrap();
        let funcs: Vec<(u64, u64)> = (1..syms.4 / 24).map(|k| (syms.3 + 24 * k) as usize).map(|at| (u64_at(&img, at + 8), u64_at(&img, at + 16))).collect();
        assert!(!funcs.is_empty() && funcs.iter().all(|f| f.0 >= text.2 && f.0 + f.1 <= text.2 + text.4), "{base:x}: {funcs:x?}");
        // The compile unit of `.debug_info` begins where the code does: DW_AT_low_pc, after the header (11), the abbreviation, two strings and a language.
        let info = all.iter().find(|s| s.0 == ".debug_info").unwrap().3 as usize;
        assert_eq!(u64_at(&img, info + 11 + 1 + 4 + 2 + 4), text.2, "{base:x}");
    }
}

/// The unwind information of an image without an operating system is that of its processor: the column of the return address in `.debug_frame` (the
/// CIE: length, id, version, augmentation, the two factors, then the column) is `ra` (1) for RISC-V and the one of `rip` (16) for x86-64.
#[test]
fn the_debug_frames_are_those_of_the_processor() {
    for (target, column) in [("freestanding-riscv64", 1u8), ("freestanding", 16), ("x86_64-none", 16)] {
        let img = common::build_target_with("t.sq", HELLO, target, &["-g"]).unwrap().unwrap_or_else(|e| panic!("{target}: {e:?}"));
        let frame = sections(&img).into_iter().find(|s| s.0 == ".debug_frame").unwrap_or_else(|| panic!("{target}: no .debug_frame")).3 as usize;
        assert_eq!((img[frame + 8], img[frame + 9]), (1, 0), "{target}: version 1, no augmentation");
        assert_eq!(img[frame + 12], column, "{target}");
    }
}
