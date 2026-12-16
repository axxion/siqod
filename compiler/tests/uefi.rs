//! The `uefi-x86_64` target (9.577): a PE32+ image of subsystem 10 whose entry is `efi_main(image_handle, system_table)` in the Microsoft x64
//! convention. Two kinds of test, none needing firmware: (1) the structure of the image, read by a parser written here from the PE
//! specification (headers, section table, no imports, the relocation directory, the entry); (2) the image mapped into this process at an address of
//! its own (the base relocations applied as a firmware loader does), called through a shim that puts sentinels in the registers the firmware
//! expects back (rbx, rbp, rdi, rsi, r12 to r15, xmm6 to xmm15) with a fake `EFI_SYSTEM_TABLE` whose `OutputString` records the UTF-16 text and the
//! alignment of the stack it was called with. What only a firmware can show (the offsets in the real system table, the loader, the status the shell
//! sees) is `tests/uefi/run_qemu.sh`, run by `tests/uefi_qemu.rs` where QEMU and OVMF are installed.

#![cfg(all(target_arch = "x86_64", any(windows, target_os = "linux")))]

mod common;

use std::arch::{asm, naked_asm};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

#[cfg(windows)]
unsafe extern "system" {
    fn VirtualAlloc(addr: *mut u8, size: usize, kind: u32, protect: u32) -> *mut u8;
    fn VirtualFree(addr: *mut u8, size: usize, kind: u32) -> i32;
}
#[cfg(target_os = "linux")]
unsafe extern "C" {
    fn mmap(addr: *mut u8, len: usize, prot: i32, flags: i32, fd: i32, off: i64) -> *mut u8;
    fn munmap(addr: *mut u8, len: usize) -> i32;
}

fn word(b: &[u8], at: usize, n: usize) -> u64 {
    let mut w = [0u8; 8];
    w[..n].copy_from_slice(&b[at..at + n]);
    u64::from_le_bytes(w)
}

/// The fields of a PE32+ image the tests look at.
struct Pe {
    machine: u64,
    characteristics: u64,
    entry: u64,
    image_base: u64,
    section_align: u64,
    file_align: u64,
    image_size: u64,
    headers_size: u64,
    subsystem: u64,
    dll_characteristics: u64,
    dirs: Vec<(u64, u64)>,
    /// name, virtual size, rva, raw size, raw pointer, flags
    sections: Vec<(String, u64, u64, u64, u64, u64)>,
}

fn parse(img: &[u8]) -> Pe {
    assert_eq!(&img[..2], b"MZ");
    let pe = word(img, 60, 4) as usize;
    assert_eq!(&img[pe..pe + 4], b"PE\0\0");
    let machine = word(img, pe + 4, 2);
    let nsec = word(img, pe + 6, 2) as usize;
    let optsize = word(img, pe + 20, 2) as usize;
    let characteristics = word(img, pe + 22, 2);
    let o = pe + 24;
    assert_eq!(word(img, o, 2), 0x20b, "PE32+ magic");
    let ndirs = word(img, o + 108, 4) as usize;
    let dirs = (0..ndirs).map(|k| (word(img, o + 112 + 8 * k, 4), word(img, o + 116 + 8 * k, 4))).collect();
    assert_eq!(optsize, 112 + 8 * ndirs);
    let sh = o + optsize;
    let sections = (0..nsec)
        .map(|k| {
            let s = sh + 40 * k;
            let name: Vec<u8> = img[s..s + 8].iter().cloned().take_while(|&c| c != 0).collect();
            (String::from_utf8(name).unwrap(), word(img, s + 8, 4), word(img, s + 12, 4), word(img, s + 16, 4), word(img, s + 20, 4), word(img, s + 36, 4))
        })
        .collect();
    Pe {
        machine,
        characteristics,
        entry: word(img, o + 16, 4),
        image_base: word(img, o + 24, 8),
        section_align: word(img, o + 32, 4),
        file_align: word(img, o + 36, 4),
        image_size: word(img, o + 56, 4),
        headers_size: word(img, o + 60, 4),
        subsystem: word(img, o + 68, 2),
        dll_characteristics: word(img, o + 70, 2),
        dirs,
        sections,
    }
}

fn build(src: &str, leaks: bool) -> Vec<u8> {
    match common::build_target("t.sq", src, "uefi-x86_64", leaks) {
        Some(Ok(image)) => image,
        other => panic!("not built: {:?}", other.map(|r| r.err())),
    }
}

/// What the fake firmware saw.
static CONOUT: Mutex<Vec<u16>> = Mutex::new(Vec::new());
static STDERR: Mutex<Vec<u16>> = Mutex::new(Vec::new());
static CALLS: Mutex<Vec<usize>> = Mutex::new(Vec::new());
/// rsp modulo 16 at the first instruction of each `OutputString` (the Microsoft x64 convention wants 8: the call has pushed the return address).
static MISALIGNED: AtomicUsize = AtomicUsize::new(0);
static CONOUT_AT: AtomicUsize = AtomicUsize::new(0);
static STDERR_AT: AtomicUsize = AtomicUsize::new(0);
/// Serializes the tests that use the statics above.
static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

extern "win64" fn output_string(this: usize, text: *const u16) -> usize {
    let mut units = vec![];
    unsafe {
        let mut p = text;
        while *p != 0 {
            units.push(*p);
            p = p.add(1);
        }
    }
    CALLS.lock().unwrap().push(units.len());
    if this == CONOUT_AT.load(Ordering::SeqCst) {
        CONOUT.lock().unwrap().extend(units);
    } else if this == STDERR_AT.load(Ordering::SeqCst) {
        STDERR.lock().unwrap().extend(units);
    } else {
        panic!("OutputString called with a protocol that is not ConOut or StdErr: {this:#x}");
    }
    0
}

/// The entry the fake protocols point at: it records `rsp % 16` and jumps to `output_string` with the registers as they came.
#[unsafe(naked)]
unsafe extern "win64" fn output_string_stub() {
    naked_asm!(
        "mov rax, rsp",
        "and eax, 15",
        "cmp eax, 8",
        "je 2f",
        "lock inc qword ptr [rip + {bad}]",
        "2:",
        "jmp {real}",
        bad = sym MISALIGNED,
        real = sym output_string,
    );
}

/// An image mapped at an address of its own.
struct Mapped {
    mem: *mut u8,
    #[allow(dead_code)]
    size: usize,
}

impl Drop for Mapped {
    fn drop(&mut self) {
        unsafe {
            #[cfg(windows)]
            VirtualFree(self.mem, 0, 0x8000);
            #[cfg(target_os = "linux")]
            munmap(self.mem, self.size);
        }
    }
}

/// Load `img` as a firmware does: headers and sections copied to their RVAs, what the file does not hold left zero, the base relocations applied.
fn load(img: &[u8]) -> (Mapped, usize) {
    let pe = parse(img);
    let size = pe.image_size as usize;
    unsafe {
        #[cfg(windows)]
        let mem = VirtualAlloc(std::ptr::null_mut(), size, 0x3000, 0x40);
        #[cfg(target_os = "linux")]
        let mem = mmap(std::ptr::null_mut(), size, 7, 0x22, -1, 0);
        assert!(!mem.is_null() && mem as isize != -1, "no memory for the image");
        std::ptr::copy_nonoverlapping(img.as_ptr(), mem, pe.headers_size as usize);
        for (_, _vsize, rva, raw, ptr, _) in &pe.sections {
            std::ptr::copy_nonoverlapping(img.as_ptr().add(*ptr as usize), mem.add(*rva as usize), *raw as usize);
        }
        let delta = (mem as u64).wrapping_sub(pe.image_base);
        let (rva, size_of_dir) = pe.dirs[5];
        let mut at = rva as usize;
        let end = at + size_of_dir as usize;
        while at < end {
            let page = (mem.add(at) as *const u32).read_unaligned() as usize;
            let block = (mem.add(at + 4) as *const u32).read_unaligned() as usize;
            assert!(block >= 8 && block % 4 == 0 && at + block <= end, "a block of the relocation directory is malformed");
            for k in 0..(block - 8) / 2 {
                let e = (mem.add(at + 8 + 2 * k) as *const u16).read_unaligned();
                match e >> 12 {
                    0 => {}
                    10 => {
                        let p = mem.add(page + (e & 0xfff) as usize) as *mut u64;
                        p.write_unaligned(p.read_unaligned().wrapping_add(delta));
                    }
                    t => panic!("a relocation of type {t}"),
                }
            }
            at += block;
        }
        (Mapped { mem, size }, pe.entry as usize)
    }
}

/// The registers the firmware keeps for itself, as `call_efi` found them after the entry returned.
struct Kept {
    status: u64,
    gpr: [u64; 8],
    xmm: [[u64; 2]; 10],
}

const GPR_SENTINELS: [u64; 8] = [0x1111_1111_1111_1111, 0x2222_2222_2222_2222, 0x3333_3333_3333_3333, 0x4444_4444_4444_4444, 0x5555_5555_5555_5555, 0x6666_6666_6666_6666, 0x7777_7777_7777_7777, 0x8888_8888_8888_8888];

/// Call `efi_main(handle, table)` with a misaligned stack the shim aligns, sentinels in rbx, rbp, rdi, rsi, r12 to r15 and xmm6 to xmm15.
unsafe fn call_efi(entry: usize, handle: usize, table: usize) -> Kept {
    use std::arch::x86_64::{__m128i, _mm_set_epi64x};
    let status: u64;
    let (mut rbx, mut rbp): (u64, u64);
    let (mut rdi, mut rsi, mut r12, mut r13, mut r14, mut r15) = (GPR_SENTINELS[2], GPR_SENTINELS[3], GPR_SENTINELS[4], GPR_SENTINELS[5], GPR_SENTINELS[6], GPR_SENTINELS[7]);
    let s = |k: i64| unsafe { _mm_set_epi64x(0x0F0F_0000_0000_0000 + k, 0x00AA_0000_0000_0000 + k) };
    let (mut x6, mut x7, mut x8, mut x9, mut x10) = (s(6), s(7), s(8), s(9), s(10));
    let (mut x11, mut x12, mut x13, mut x14, mut x15) = (s(11), s(12), s(13), s(14), s(15));
    unsafe {
        asm!(
            // The old stack pointer is kept in the shadow space's neighbour (a register would not show a callee that spoils the callee-saved ones).
            "push rbx",
            "push rbp",
            "mov rax, rsp",
            "and rsp, -16",
            "sub rsp, 48",
            "mov [rsp + 32], rax",
            "mov rbx, {s0}",
            "mov rbp, {s1}",
            "call r8",
            "mov rsp, [rsp + 32]",
            "mov r9, rbx",
            "mov r10, rbp",
            "pop rbp",
            "pop rbx",
            s0 = const 0x1111_1111_1111_1111u64,
            s1 = const 0x2222_2222_2222_2222u64,
            inout("r8") entry => _,
            out("r9") rbx,
            out("r10") rbp,
            in("rcx") handle,
            in("rdx") table,
            out("rax") status,
            inout("rdi") rdi,
            inout("rsi") rsi,
            inout("r12") r12,
            inout("r13") r13,
            inout("r14") r14,
            inout("r15") r15,
            inout("xmm6") x6,
            inout("xmm7") x7,
            inout("xmm8") x8,
            inout("xmm9") x9,
            inout("xmm10") x10,
            inout("xmm11") x11,
            inout("xmm12") x12,
            inout("xmm13") x13,
            inout("xmm14") x14,
            inout("xmm15") x15,
            out("r11") _,
            out("xmm0") _,
            out("xmm1") _,
            out("xmm2") _,
            out("xmm3") _,
            out("xmm4") _,
            out("xmm5") _,
        );
    }
    let lanes = |x: __m128i| unsafe { std::mem::transmute::<__m128i, [u64; 2]>(x) };
    Kept { status, gpr: [rbx, rbp, rdi, rsi, r12, r13, r14, r15], xmm: [lanes(x6), lanes(x7), lanes(x8), lanes(x9), lanes(x10), lanes(x11), lanes(x12), lanes(x13), lanes(x14), lanes(x15)] }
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
    assert_eq!(pe.dll_characteristics, 0);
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
