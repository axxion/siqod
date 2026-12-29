//! The `uefi-x86_64` target (9.577): a PE32+ image of subsystem 10 whose entry is `efi_main(image_handle, system_table)` in the Microsoft x64
//! convention. Two kinds of test, none needing firmware: (1) the structure of the image, read by a parser written here from the PE
//! specification (headers, section table, no imports, the relocation directory, the entry); (2) the image mapped into this process at an address of
//! its own (the base relocations applied as a firmware loader does), called through a shim that puts sentinels in the registers the firmware
//! expects back (rbx, rbp, rdi, rsi, r12 to r15, xmm6 to xmm15) with a fake `EFI_SYSTEM_TABLE` whose `OutputString` records the UTF-16 text and the
//! alignment of the stack it was called with. What only a firmware can show (the offsets in the real system table, the loader, the status the shell
//! sees) is `tests/uefi/run_qemu.sh`, run by `tests/uefi_qemu.rs` where QEMU and OVMF are installed.

#![cfg(all(target_arch = "x86_64", any(windows, target_os = "linux")))]

mod common;

#[path = "uefi/host.rs"]
mod host;
use host::*;
use std::sync::Mutex;
use std::sync::atomic::Ordering;

fn build(src: &str, leaks: bool) -> Vec<u8> {
    match common::build_target("t.sq", src, "uefi-x86_64", leaks) {
        Some(Ok(image)) => image,
        other => panic!("not built: {:?}", other.map(|r| r.err())),
    }
}

/// Run the image: the status, what it wrote to `ConOut` and to `StdErr` (as text), after the checks every run must pass.
fn boot(img: &[u8]) -> (u64, String, String) {
    let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    CONOUT.lock().unwrap().clear();
    STDERR.lock().unwrap().clear();
    CALLS.lock().unwrap().clear();
    MISALIGNED.store(0, Ordering::SeqCst);
    // EFI_SIMPLE_TEXT_OUTPUT_PROTOCOL: Reset, OutputString, ... (UEFI 2.x 12.4); EFI_SYSTEM_TABLE: ConOut at offset 64, StdErr at 80 (4.3).
    let out_protocol: Box<[usize; 8]> = Box::new([0, output_string_stub as *const () as usize, 0, 0, 0, 0, 0, 0]);
    let err_protocol: Box<[usize; 8]> = Box::new([0, output_string_stub as *const () as usize, 0, 0, 0, 0, 0, 0]);
    CONOUT_AT.store(out_protocol.as_ptr() as usize, Ordering::SeqCst);
    STDERR_AT.store(err_protocol.as_ptr() as usize, Ordering::SeqCst);
    let mut table = Box::new([0usize; 16]);
    table[8] = out_protocol.as_ptr() as usize;
    table[10] = err_protocol.as_ptr() as usize;
    let (mapped, entry) = load(img);
    let kept = unsafe { call_efi(mapped.mem as usize + entry, 0xABCD, table.as_ptr() as usize) };
    assert_eq!(kept.gpr, GPR_SENTINELS, "a register the firmware expects back was changed (rbx, rbp, rdi, rsi, r12 to r15)");
    for (k, lanes) in kept.xmm.iter().enumerate() {
        let n = (k + 6) as u64;
        assert_eq!(*lanes, [0x00AA_0000_0000_0000 + n, 0x0F0F_0000_0000_0000 + n], "xmm{} was changed", k + 6);
    }
    assert_eq!(MISALIGNED.load(Ordering::SeqCst), 0, "OutputString was called with a stack that is not 16-aligned before the call");
    for n in CALLS.lock().unwrap().iter() {
        assert!(*n <= 255, "a string of {n} units: the firmware's buffer for it is not promised to be larger");
    }
    // The first word of the program's data is the image handle the entry was given.
    let text = |v: &Mutex<Vec<u16>>| String::from_utf16(&v.lock().unwrap()).expect("the console text is not valid UTF-16");
    let (o, e) = (text(&CONOUT), text(&STDERR));
    drop(mapped);
    (kept.status, o, e)
}

/// The text a program prints, as a terminal wants it: lines end with a carriage return and a line feed.
fn crlf(s: &str) -> String {
    s.replace('\n', "\r\n")
}

const ERROR_BIT: u64 = 1 << 63;

#[test]
fn the_image_is_a_uefi_application() {
    let img = build("fn main(){\nio.print(\"hi\")\n}\n", false);
    let pe = parse(&img);
    assert_eq!(pe.machine, 0x8664);
    // An executable image whose relocations are kept (no IMAGE_FILE_RELOCS_STRIPPED, bit 0) and that may sit above 2 GiB.
    assert_eq!(pe.characteristics & 1, 0);
    assert_eq!(pe.characteristics & 2, 2);
    assert_eq!(pe.subsystem, 10, "IMAGE_SUBSYSTEM_EFI_APPLICATION");
    assert_eq!(pe.dll_characteristics, 0x100, "NX_COMPAT and nothing else: no execute of data");
    assert_eq!(pe.section_align, 4096);
    assert_eq!(pe.file_align, 512);
    assert_eq!(pe.dirs.len(), 16);
    // No imports, no import address table, no exception, debug or resource directory: only the relocations.
    for k in [0, 1, 2, 3, 4, 6, 9, 10, 11, 12, 13, 14] {
        assert_eq!(pe.dirs[k], (0, 0), "directory {k}");
    }
    let names: Vec<&str> = pe.sections.iter().map(|s| s.0.as_str()).collect();
    assert_eq!(names, [".text", ".data", ".reloc"]);
    let mut next_rva = pe.section_align;
    let mut next_raw = pe.headers_size;
    for (name, vsize, rva, raw, ptr, flags) in &pe.sections {
        assert_eq!(*rva, next_rva, "{name}: sections follow each other by RVA");
        assert_eq!(rva % pe.section_align, 0);
        assert_eq!(raw % pe.file_align, 0);
        if *raw > 0 {
            assert_eq!(*ptr, next_raw, "{name}: raw data follows the headers and the sections before it");
            next_raw += raw;
            assert!(*raw >= *vsize.min(&(img.len() as u64)) || name == ".data");
        }
        next_rva = (rva + vsize + pe.section_align - 1) / pe.section_align * pe.section_align;
        // A section is never both writable and executable.
        assert!(!(flags & 0x2000_0000 != 0 && flags & 0x8000_0000 != 0), "{name} is writable and executable");
    }
    assert_eq!(pe.image_size, next_rva);
    assert_eq!(img.len() as u64, next_raw);
    let (text, data, reloc) = (&pe.sections[0], &pe.sections[1], &pe.sections[2]);
    assert!(text.5 & 0x20 != 0 && text.5 & 0x2000_0000 != 0, ".text holds code and is executable");
    assert_eq!(data.3, 0, ".data is zero-initialized: the file holds no bytes for it");
    assert!(data.5 & 0x80 != 0, ".data is uninitialized data");
    assert!(data.1 >= 16 << 20, "the arena of 16 MiB is in .data");
    assert!(pe.entry >= text.2 && pe.entry < text.2 + text.1, "the entry is in .text");
    // The relocation directory is the whole of .reloc: blocks of a page's RVA, a size, and 16-bit entries.
    assert_eq!(pe.dirs[5], (reloc.2, reloc.1));
    let mut at = reloc.4 as usize;
    let end = at + reloc.1 as usize;
    while at < end {
        let (page, block) = (word(&img, at, 4), word(&img, at + 4, 4) as usize);
        assert!(block >= 8 && block % 4 == 0 && page % 4096 == 0 && at + block <= end);
        for k in 0..(block - 8) / 2 {
            let e = word(&img, at + 8 + 2 * k, 2);
            assert!(e >> 12 == 0 || e >> 12 == 10, "only DIR64 and padding entries");
        }
        at += block;
    }
    assert_eq!(at, end);
}

/// The wrapper of the entry, checked against the output of a disassembler (`objdump -D -M intel` over the image, 2026-12-16): the image handle and the
/// system table are stored, the eight registers of the Microsoft convention pushed (rbx rbp rdi rsi r12 r13 r14 r15), 168 bytes of frame for xmm6 to
/// xmm15 and the alignment, the ten `movdqu` stores.
#[test]
fn the_entry_saves_what_the_firmware_expects_back() {
    let img = build("fn main(){\nio.print(\"hi\")\n}\n", false);
    let pe = parse(&img);
    let text = &pe.sections[0];
    let at = (text.4 + pe.entry - text.2) as usize;
    let code = &img[at..at + 128];
    // mov [rip+d], rcx ; mov [rip+d], rdx
    assert_eq!(&code[..3], [0x48, 0x89, 0x0d]);
    assert_eq!(&code[7..10], [0x48, 0x89, 0x15]);
    // push rbx; push rbp; push rdi; push rsi; push r12; push r13; push r14; push r15
    assert_eq!(&code[14..26], [0x53, 0x55, 0x57, 0x56, 0x41, 0x54, 0x41, 0x55, 0x41, 0x56, 0x41, 0x57]);
    // sub rsp, 0xa8
    assert_eq!(&code[26..33], [0x48, 0x81, 0xec, 0xa8, 0, 0, 0]);
    // movdqu [rsp], xmm6 ; movdqu [rsp+0x10], xmm7
    assert_eq!(&code[33..38], [0xf3, 0x0f, 0x7f, 0x34, 0x24]);
    assert_eq!(&code[38..44], [0xf3, 0x0f, 0x7f, 0x7c, 0x24, 0x10]);
}

#[test]
fn print_goes_to_conout_as_utf16_with_crlf() {
    let src = "fn main(){\nio.print(\"Hello from UEFI\")\nio.print(\"h\u{e9}llo \u{2713} \u{1F600} \u{fc}n\u{ef}\")\nio.write(\"no newline|\")\nio.print(\"next\\nline2\")\nlet xs=[1,2,3]\nvar t=0\nfor x in xs{\nt+=x\n}\nio.print(\"sum {t}\")\n}\n";
    let (status, out, err) = boot(&build(src, true));
    assert_eq!(status, 0);
    assert_eq!(out, crlf("Hello from UEFI\nh\u{e9}llo \u{2713} \u{1F600} \u{fc}n\u{ef}\nno newline|next\nline2\nsum 6\n"));
    assert_eq!(err, "");
}

#[test]
fn long_text_is_given_to_the_firmware_in_pieces_that_join_exactly() {
    // 1,000 two-byte letters, a line feed in the middle and astral characters near the cut of a piece.
    let src = "fn main(){\nvar s=\"\"\nfor i in 0..1000{\ns=s+\"\u{e9}\"\nif i==499{\ns=s+\"\\n\"\n}\nif i>=245 and i<=252{\ns=s+\"\u{1F600}\"\n}\n}\nio.print(s)\n}\n";
    let (status, out, _) = boot(&build(src, true));
    assert_eq!(status, 0);
    let mut want = String::new();
    for i in 0..1000 {
        want.push('\u{e9}');
        if i == 499 {
            want.push_str("\r\n");
        }
        if (245..=252).contains(&i) {
            want.push('\u{1F600}');
        }
    }
    want.push_str("\r\n");
    assert_eq!(out, want);
    assert!(CALLS.lock().unwrap().len() >= 5);
}

#[test]
fn the_status_and_the_failures_reach_the_firmware() {
    // `proc.exit(n)` is an error status carrying n; a trap is 101, its message and trace go to StdErr.
    let (status, out, err) = boot(&build("use std.proc\nfn main(){\nio.print(\"before\")\nio.eprint(\"to stderr\")\nproc.exit(3)\n}\n", true));
    assert_eq!((status, out.as_str(), err.as_str()), (ERROR_BIT | 3, "before\r\n", "to stderr\r\n"));
    let src = "fn f(n:Int)->Int{\nlet xs=[1,2,3]\nxs[n]\n}\nfn main(){\nio.print(\"trap next\")\nio.print(\"{f(7)}\")\n}\n";
    let (status, out, err) = boot(&build(src, false));
    assert_eq!(status, ERROR_BIT | 101);
    assert_eq!(out, "trap next\r\n");
    assert!(err.starts_with("error: index 7 out of bounds for length 3\r\n  in f at t.sq:3\r\n  in main at t.sq:7\r\n"), "{err:?}");
}

/// 9.895: the arena is used up: the fallible functions of a list say so as a value, and a trap keeps its message.
#[test]
fn an_arena_that_is_used_up_is_a_value() {
    let (status, out, err) = boot(&build(include_str!("bare/no_memory.sq"), false));
    assert_eq!(out, "err(OutOfMemory) err(OutOfMemory) ok(0)\r\ntrue\r\ntrue true true true\r\ntrue true true true\r\ntrue true true true\r\nitem 999\r\n", "{err}");
    assert_eq!((status, err.lines().next()), (ERROR_BIT | 101, Some("error: index 1000 out of bounds for length 1000")), "{err}");
}

#[test]
fn programs_with_tasks_floats_maps_and_big_lists_run_as_on_the_interpreter() {
    for src in [include_str!("cli/run/task_order.sq"), include_str!("cli/run/task_pingpong.sq"), include_str!("lib/task_channels.sq"), include_str!("lib/task_float_result.sq")] {
        let want = crlf(&common::interp(src).unwrap());
        let (status, out, _) = boot(&build(src, true));
        assert_eq!((status, out), (0, want));
    }
    let src = "fn fib(n:Int)->Int{\nif n<2{\nn\n}else{\nfib(n-1)+fib(n-2)\n}\n}\nfn main(){\nvar m:Map[Str,Int]=Map.new()\nfor i in 0..200{\nlet _p=m.insert(\"k{i}\",i*i)\n}\nvar tot=0\nfor i in 0..200{\ntot+=m.get(\"k{i}\").unwrap_or(0)\n}\nlet f=3.5*2.25\nlet words=\"the quick brown fox\".split(\" \")\nio.print(\"fib {fib(20)} tot {tot} f {f} words {words.len()} {words.join(\"-\")}\")\nvar big:List[Int]=[]\nfor i in 0..100000{\nbig.push(i)\n}\nio.print(\"big {big.len()}\")\n}\n";
    let (status, out, _) = boot(&build(src, true));
    assert_eq!((status, out.as_str()), (0, "fib 6765 tot 2646700 f 7.875 words 4 the-quick-brown-fox\r\nbig 100000\r\n"));
}

#[test]
fn what_the_target_lacks_is_refused_by_name() {
    for (src, what) in [("use std.fs\nfn main(){\nio.print(\"{fs.exists(\"x\")}\")\n}\n", "no operating system"), ("fn main(){\nio.print(io.read_line().unwrap_or(\"\"))\n}\n", "no standard input")] {
        let errs = common::build_target("t.sq", src, "uefi-x86_64", false).unwrap().unwrap_err();
        assert!(errs[0].contains("E0218") && errs[0].contains("uefi-x86_64") && errs[0].contains(what), "{errs:?}");
    }
}

#[test]
fn the_image_is_the_same_bytes_every_time() {
    let src = "fn main(){\nio.print(\"hi\")\n}\n";
    assert_eq!(build(src, false), build(src, false));
}

/// The numbers of the system calls in code: `mov eax, NUMBER` before `syscall`; -1 for one with another instruction before it.
fn system_calls(code: &[u8]) -> Vec<i64> {
    let at = |k: usize| code[k..k + 2] == [0x0F, 0x05];
    (5..code.len() - 1).filter(|&k| at(k)).map(|k| if code[k - 5] == 0xB8 { u32::from_le_bytes(code[k - 4..k].try_into().unwrap()) as i64 } else { -1 }).collect()
}

/// A value behind a lock, which on a system waits with a system call.
const SHARED: &str = "fn main() {\nlet sh = Shared.new(0)\nfor i in 0..5 {\nsh.update(|x| x + i)\n}\nio.print(\"{sh.read(|x| x)}\")\n}\n";

#[test]
fn shared_values_need_no_system_where_there_is_none() {
    // The firmware has no system calls at all, the kernel of `x86_64-none` has its own write (10) and exit (0), and the bare machine none.
    let image = build(SHARED, false);
    assert_eq!(system_calls(&image), Vec::<i64>::new(), "uefi-x86_64");
    assert_eq!(boot(&image), (0, "10\r\n".to_string(), String::new()));
    let user = common::build_target("t.sq", SHARED, "x86_64-none", false).unwrap().unwrap();
    assert!(system_calls(&user).iter().all(|n| [-1, 0, 10].contains(n)), "x86_64-none: {:?}", system_calls(&user));
    let plain = common::build_target("t.sq", "fn main() {\nio.print(\"x\")\n}\n", "x86_64-none", false).unwrap().unwrap();
    assert_eq!(system_calls(&user).len(), system_calls(&plain).len(), "the lock adds no system call");
    let bare = common::build_target("t.sq", SHARED, "freestanding", false).unwrap().unwrap();
    assert_eq!(system_calls(&bare), Vec::<i64>::new(), "freestanding");
}

#[test]
fn an_arena_that_the_headers_cannot_say_is_refused() {
    let image = |n: &str, target: &str| common::build_target("t.sq", &format!("@arena({n})\nfn main() {{\nio.print(\"hi\")\n}}\n"), target, false).unwrap();
    // The fields of a PE image are 32 bits wide.
    for n in ["4294950912", "4294967296", "140737488355328"] {
        let e = image(n, "uefi-x86_64").unwrap_err().join("\n");
        assert!(e.contains("smaller than 4 GiB") && e.contains("@arena"), "{n}: {e}");
    }
    assert!(image("1073741824", "uefi-x86_64").is_ok());
    // And no target adds to a size that no address space has.
    for target in ["uefi-x86_64", "x86_64-none", "freestanding", "freestanding-riscv64"] {
        for n in ["9223372036854775807", "9223372036854771711"] {
            let e = image(n, target).unwrap_err().join("\n");
            assert!(e.contains("does not fit in the address space") && !e.contains("overflow"), "{target} {n}: {e}");
        }
    }
}
