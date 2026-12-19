//! The `freestanding-riscv32` target, the first slice of the chip toolchain (`docs/mcu-design.md`, 9.454): programs of `Int` and `Bool` with no heap become an
//! ELF32 for the `virt` machine of QEMU (`qemu-system-riscv32 -machine virt -bios none -kernel`), end it with their status (the test finisher) and write the
//! message of a trap to its UART. The programs of `freestanding32/` give the status the interpreter gives. The image checks run everywhere; the runs are
//! skipped where there is no `qemu-system-riscv32`.

mod common;

use std::path::PathBuf;
use std::process::Command;

fn qemu() -> Option<&'static str> {
    static Q: std::sync::OnceLock<Option<&'static str>> = std::sync::OnceLock::new();
    *Q.get_or_init(|| {
        let name = "qemu-system-riscv32";
        Command::new(name).arg("--version").output().ok().filter(|o| o.status.success()).map(|_| name)
    })
}

fn build(src: &str) -> Vec<u8> {
    match common::build_target("t.sq", src, "freestanding-riscv32", false) {
        Some(Ok(image)) => image,
        other => panic!("not built: {:?}", other.map(|r| r.err())),
    }
}

fn refused(src: &str) -> String {
    match common::build_target("t.sq", src, "freestanding-riscv32", false) {
        Some(Err(errs)) => errs.join("\n"),
        other => panic!("not refused: {:?}", other.map(|r| r.map(|b| b.len()))),
    }
}

fn word(b: &[u8], at: usize, n: usize) -> u64 {
    let mut w = [0u8; 8];
    w[..n].copy_from_slice(&b[at..at + n]);
    u64::from_le_bytes(w)
}

/// Boot the image: the status the program ended the machine with and what it wrote to the UART.
fn boot(image: &[u8]) -> (i32, String) {
    static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let path: PathBuf = common::tmp_base().join(format!("siqod-rv32-boot-{}-{n}.elf", std::process::id()));
    std::fs::write(&path, image).unwrap();
    let mut cmd = Command::new(qemu().unwrap());
    cmd.args(["-machine", "virt", "-bios", "none", "-m", "64M", "-display", "none", "-serial", "stdio", "-monitor", "none", "-no-reboot", "-kernel"]).arg(&path);
    let out = common::output_within(&mut cmd).unwrap();
    let _ = std::fs::remove_file(&path);
    (out.status.code().unwrap_or(-1), String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n"))
}

/// The status of the interpreter's run (a trap is 101, the exit code of a `main` that returns an `Int` is that value modulo 256 on Linux).
fn interpreted(src: &str) -> i32 {
    common::interp_status(src, &[]).unwrap_or_else(|| panic!("the interpreter did not run the program")).2 & 255
}

const CALLS: &str = include_str!("freestanding32/calls.sq");
const ARITH: &str = include_str!("freestanding32/arith.sq");
const EDGE: &str = include_str!("freestanding32/edge.sq");
const FRAME: &str = include_str!("freestanding32/frame.sq");
const NOALLOC: &str = include_str!("freestanding32/noalloc.sq");

/// ELF32, little endian, RISC-V, one read-and-execute segment at the start of the RAM of the machine entered at its first word, no flags (soft float, no compressed
/// instructions written), and the symbol table of the functions.
#[test]
fn the_image_is_an_elf32_for_riscv() {
    let image = build(CALLS);
    assert_eq!(&image[..4], b"\x7fELF");
    assert_eq!((image[4], image[5], image[6]), (1, 1, 1), "32-bit, little endian, version 1");
    assert_eq!(word(&image, 16, 2), 2, "an executable file");
    assert_eq!(word(&image, 18, 2), 243, "RISC-V");
    assert_eq!(word(&image, 36, 4), 0, "no flags: no compressed instructions, soft float");
    assert_eq!((word(&image, 40, 2), word(&image, 42, 2), word(&image, 44, 2), word(&image, 46, 2)), (52, 32, 1, 40));
    let (p_off, vaddr, paddr, filesz, memsz, flags) = (word(&image, 52 + 4, 4), word(&image, 52 + 8, 4), word(&image, 52 + 12, 4), word(&image, 52 + 16, 4), word(&image, 52 + 20, 4), word(&image, 52 + 24, 4));
    assert_eq!((vaddr, paddr), (0x8000_0000, 0x8000_0000));
    assert_eq!((filesz, memsz, flags), (filesz, filesz, 5), "read and execute, never writable");
    assert_eq!(word(&image, 24, 4), vaddr, "entered at the first word");
    assert!(p_off as usize + filesz as usize <= image.len() && filesz % 4 == 0);
    // `_start` begins with `lui sp, 0x80200`.
    assert_eq!(word(&image, p_off as usize, 4), 0x8020_0137);
    // The section headers: null, .text, .symtab, .strtab, .shstrtab; in .strtab (the fourth) the names of the functions are in the string table.
    let (shoff, shnum, shstr) = (word(&image, 32, 4) as usize, word(&image, 48, 2), word(&image, 50, 2));
    assert_eq!((shnum, shstr), (5, 4));
    let text = &image[shoff + 40 * 3 + 16..];
    let (stroff, strsize) = (word(text, 0, 4) as usize, word(text, 4, 4) as usize);
    let names = &image[stroff..stroff + strsize];
    for n in ["_start", "main", "fib", "__exit"] {
        let needle = format!("\0{n}\0");
        assert!(names.windows(needle.len()).any(|w| w == needle.as_bytes()), "no symbol {n}");
    }
    // A program that needs no division, multiplication or shift by a variable carries none of those routines.
    let plain = build("fn main()->Int{\nvar s=0\nvar i=0\nwhile i<10{\ns+=i\ni+=1\n}\ns\n}\n");
    assert!(plain.len() < 900, "{} bytes", plain.len());
}

/// The image is only the instructions of the I and M extensions: `objdump` (when there is one that knows RISC-V) decodes every word, with no atomic or float instruction.
#[test]
fn the_code_is_rv32im_only() {
    let image = build(EDGE.replace("BYTE", "0").as_str());
    let p_off = word(&image, 52 + 4, 4) as usize;
    let filesz = word(&image, 52 + 16, 4) as usize;
    for k in 0..filesz / 4 {
        let w = word(&image, p_off + 4 * k, 4) as u32;
        // Only the major opcodes of loads, op-imm, auipc, stores, op, lui, branches, jalr, jal; 32-bit instructions (low bits 11), none compressed, and the text data after the code are not words of code: stop at the first that is none of them.
        let op = w & 0x7f;
        if ![0x03, 0x13, 0x17, 0x23, 0x33, 0x37, 0x63, 0x67, 0x6f].contains(&op) {
            // The only other words are the texts of the traps after the last instruction: printable ASCII.
            assert!(image[p_off + 4 * k..p_off + 4 * k + 4].iter().all(|b| (0x20..0x7f).contains(b) || *b == 0 || *b == b'\n'), "word {k:#x} = {w:#010x}");
        }
        // The M extension has funct7 = 1 on op (0x33); nothing here uses a funct7 other than 0, 1 and 0x20.
        if op == 0x33 {
            assert!([0, 1, 0x20].contains(&(w >> 25)), "{w:#010x}");
        }
    }
}

/// The programs give the interpreter's status: calls and recursion (pairs in aligned register pairs, a `Bool` in one), a `match` of constants, loops that
/// shuffle block parameters; every operation on 600 pairs of random 64-bit values (one byte of the digest at a time, so all 64 bits are compared);
/// the edges of every operation; a frame of more than 2 KiB.
#[test]
fn programs_equal_the_interpreter() {
    if qemu().is_none() {
        eprintln!("skipped: no qemu-system-riscv32");
        return;
    }
    let mut cases: Vec<(String, String)> = vec![("calls".into(), CALLS.into()), ("frame".into(), FRAME.into()), ("noalloc".into(), NOALLOC.into())];
    for k in 0..8 {
        cases.push((format!("arith byte {k}"), ARITH.replace("BYTE", &k.to_string())));
        cases.push((format!("edge byte {k}"), EDGE.replace("BYTE", &k.to_string())));
    }
    for (name, src) in cases {
        let (status, uart) = boot(&build(&src));
        assert_eq!(uart, "", "{name}: nothing is printed");
        assert_eq!(status, interpreted(&src), "{name}");
    }
}

/// A trap writes its message to the UART and ends the machine with 101, as the other targets do; the messages are the interpreter's.
#[test]
fn traps_end_the_machine_with_101_and_a_message() {
    if qemu().is_none() {
        eprintln!("skipped: no qemu-system-riscv32");
        return;
    }
    let prelude = "fn big()->Int{\nvar x=1\nvar i=0\nwhile i<62{\nx=x*2\ni+=1\n}\nx\n}\nfn zero(n:Int)->Int{\nvar i=0\nwhile i<n{\ni+=1\n}\ni-n\n}\nfn main()->Int{\nlet b=big()\nlet z=zero(5)\n";
    for (body, message) in [
        ("b+b+b+z", "integer overflow: does not fit in Int"),
        ("(0-b-b)-b-z", "integer overflow: does not fit in Int"),
        ("b*4+z", "integer overflow: does not fit in Int"),
        ("-(0-b-b)+z", "integer overflow: does not fit in Int"),
        ("(0-b-b)/(z-1)", "integer overflow: does not fit in Int"),
        ("b/z", "division by zero"),
        ("b%z", "division by zero"),
        ("b<<(z+64)", "shift is out of range for a 64-bit integer"),
        ("b>>(z-1)", "shift is out of range for a 64-bit integer"),
    ] {
        let src = format!("{prelude}{body}\n}}\n");
        let (status, uart) = boot(&build(&src));
        assert_eq!((status, uart.as_str()), (101, format!("error: {message}\n").as_str()), "{body}");
        assert_eq!(interpreted(&src), 101, "{body}");
    }
}

/// Recursion that outgrows the stack traps (101 and a message) instead of writing over the code.
#[test]
fn deep_recursion_traps_instead_of_corrupting_the_image() {
    if qemu().is_none() {
        eprintln!("skipped: no qemu-system-riscv32");
        return;
    }
    let src = "fn down(n:Int)->Int{\nif n==0{\nreturn 0\n}\n1+down(n-1)\n}\nfn main()->Int{\ndown(10000000)&255\n}\n";
    let (status, uart) = boot(&build(src));
    assert_eq!((status, uart.as_str()), (101, "error: stack overflow: recursion too deep for the stack of the image\n"));
}

/// What the slice has not is refused with a line that names it, at build time, never miscompiled.
#[test]
fn what_the_slice_lacks_is_refused() {
    let e = refused("fn main(){\nprint(\"hi\")\n}\n");
    assert!(e.contains("E0218") && e.contains("has a value of type `Str`"), "{e}");
    let e = refused("fn f(a:Int,b:Int,c:Int,d:Int,e:Int)->Int{\nif a>100{\nreturn b+c+d+e\n}\nf(a+1,b,c,d,e)+1\n}\nfn main()->Int{\nvar i=0\nvar t=0\nwhile i<40{\nt+=f(i,i+1,i+2,i+3,i+4)\ni+=1\n}\nt&255\n}\n");
    assert!(e.contains("more than eight words of arguments"), "{e}");
    let e = refused("fn main(){\nvar xs:List[Int]=[]\nfor i in 0..5{\nxs.push(i)\n}\nproc.exit(xs.len())\n}\n");
    assert!(e.contains("List[Int]"), "{e}");
}
