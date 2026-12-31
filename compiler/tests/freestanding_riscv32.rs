//! The `freestanding-riscv32` target, the chip toolchain (`docs/mcu-design.md`, 9.454): programs of integers (`Int` as two words, the narrow types as one), `Bool`
//! and text constants with no heap become an ELF32 for the `virt` machine of QEMU (`qemu-system-riscv32 -machine virt -bios none -kernel`), end it with their
//! status (the test finisher) and write what they print and the message of a trap to its UART. The programs of `freestanding32/` give the status and the text the
//! interpreter gives. `F32` is computed by soft-float routines of the image (no float instruction is ever written). The image checks run everywhere; the runs are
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

/// The refusals of a build with no optimizer (it folds a program that takes no input into its result, and what was refused with it).
fn refused_unoptimized(src: &str) -> String {
    match common::build_target_with("t.sq", src, "freestanding-riscv32", &["--no-opt"]) {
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

/// The interpreter's run: what it printed, the message of its trap and its status (a trap is 101, the exit code of a `main` that returns an `Int` is that value
/// modulo 256 on Linux).
fn interpreted_run(src: &str) -> (String, Option<String>, i32) {
    let (out, trap, status) = common::interp_status(src, &[]).unwrap_or_else(|| panic!("the interpreter did not run the program"));
    (out, trap, status & 255)
}

fn interpreted(src: &str) -> i32 {
    interpreted_run(src).2
}

/// The image of `src` run under QEMU and the interpreter: the same status, and the same text on the UART (what the program printed, then the message of its trap).
fn same_as_interpreter(name: &str, src: &str) {
    let (status, uart) = boot(&build(src));
    let (out, trap, istatus) = interpreted_run(src);
    let expected = match trap {
        Some(m) => format!("{out}error: {m}\n"),
        None => out,
    };
    assert_eq!((status, uart), (istatus, expected), "{name}");
}

const CALLS: &str = include_str!("freestanding32/calls.sq");
const ARITH: &str = include_str!("freestanding32/arith.sq");
const EDGE: &str = include_str!("freestanding32/edge.sq");
const FRAME: &str = include_str!("freestanding32/frame.sq");
const NOALLOC: &str = include_str!("freestanding32/noalloc.sq");
const TEXT: &str = include_str!("freestanding32/text.sq");
const STACKARGS: &str = include_str!("freestanding32/stackargs.sq");
const NARROW: &str = include_str!("freestanding32/narrow.sq");
const F32: &str = include_str!("freestanding32/f32.sq");
/// The digests of `f32.sq` for `F32_COUNT` pairs a group, from the exact reference of `freestanding32/tools` (`f32digest.py`), which shares no code with the compiler.
const F32_DIGESTS: &str = include_str!("freestanding32/f32_digests.txt");
const F32_COUNT: usize = 20000;

/// The narrow integer types: name, width, signed.
const NARROW_TYPES: [(&str, u32, bool); 6] = [("I8", 8, true), ("U8", 8, false), ("I16", 16, true), ("U16", 16, false), ("I32", 32, true), ("U32", 32, false)];

/// `narrow.sq` for one type.
fn narrow_program(ty: &str, bits: u32, signed: bool) -> String {
    let (lo, hi, off): (i64, i64, i64) = if signed { (-(1 << (bits - 1)), (1 << (bits - 1)) - 1, 1 << (bits - 1)) } else { (0, (1i64 << bits) - 1, 0) };
    let neg = if signed { "r=mix(r,(-a).to[Int]())" } else { "r=mix(r,0)" };
    let hsub = if signed { "(ha-hb)" } else { "((ha+hb)-hb)" };
    NARROW
        .replace("HSUB", hsub)
        .replace("TY", ty)
        .replace("BITS", &bits.to_string())
        .replace("MASK", &((1i64 << bits) - 1).to_string())
        .replace("OFF", &off.to_string())
        .replace("LO", &format!("({lo})"))
        .replace("HI", &hi.to_string())
        .replace("NEG", neg)
        .replace("SQ", &(1i64 << ((bits - 1) / 2)).to_string())
}

/// ELF32, little endian, RISC-V, a read-and-execute segment at the start of the RAM of the machine entered at its first word and a read-only one after it for the
/// texts, no segment writable, no flags (soft float, no compressed instructions written), and the symbol table of the functions.
#[test]
fn the_image_is_an_elf32_for_riscv() {
    let image = build(CALLS);
    assert_eq!(&image[..4], b"\x7fELF");
    assert_eq!((image[4], image[5], image[6]), (1, 1, 1), "32-bit, little endian, version 1");
    assert_eq!(word(&image, 16, 2), 2, "an executable file");
    assert_eq!(word(&image, 18, 2), 243, "RISC-V");
    assert_eq!(word(&image, 36, 4), 0, "no flags: no compressed instructions, soft float");
    assert_eq!((word(&image, 40, 2), word(&image, 42, 2), word(&image, 44, 2), word(&image, 46, 2)), (52, 32, 2, 40));
    let (p_off, vaddr, paddr, filesz, memsz, flags) = (word(&image, 52 + 4, 4), word(&image, 52 + 8, 4), word(&image, 52 + 12, 4), word(&image, 52 + 16, 4), word(&image, 52 + 20, 4), word(&image, 52 + 24, 4));
    assert_eq!((vaddr, paddr), (0x8000_0000, 0x8000_0000));
    assert_eq!((filesz, memsz, flags), (filesz, filesz, 5), "read and execute, never writable");
    assert_eq!(word(&image, 24, 4), vaddr, "entered at the first word");
    assert!(p_off as usize + filesz as usize <= image.len() && filesz % 4 == 0);
    // The texts follow the code, read only; no segment is both writable and executable (none is writable).
    let ro = 52 + 32;
    let (r_off, r_vaddr, r_filesz, r_memsz, r_flags) = (word(&image, ro + 4, 4), word(&image, ro + 8, 4), word(&image, ro + 16, 4), word(&image, ro + 20, 4), word(&image, ro + 24, 4));
    assert_eq!((r_vaddr, r_off), (vaddr + filesz, p_off + filesz), "right after the code");
    assert_eq!((r_memsz, r_flags & 3), (r_filesz, 0), "read only");
    assert!(r_filesz > 0 && r_off as usize + r_filesz as usize <= image.len());
    // `_start` begins with `lui sp, 0x80200`.
    assert_eq!(word(&image, p_off as usize, 4), 0x8020_0137);
    // The section headers: null, .text, .rodata, .symtab, .strtab, .shstrtab; the names of the functions are in the string table (the fifth section).
    let (shoff, shnum, shstr) = (word(&image, 32, 4) as usize, word(&image, 48, 2), word(&image, 50, 2));
    assert_eq!((shnum, shstr), (6, 5));
    let text = &image[shoff + 40 * 4 + 16..];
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
    let mut images = vec![build(EDGE.replace("BYTE", "0").as_str()), build(TEXT), build(STACKARGS)];
    images.extend(NARROW_TYPES.iter().map(|&(t, b, s)| build(&narrow_program(t, b, s))));
    let f32_image = build(&F32.replace("COUNT", "3"));
    // The optimizer folds a program whose loops are short into its result: this one must really carry the routines, or the scan below says nothing about them.
    assert!(has_symbol(&f32_image, "__f32div") && has_symbol(&f32_image, "__f32sqrt"));
    images.push(f32_image);
    for image in images {
        let p_off = word(&image, 52 + 4, 4) as usize;
        let filesz = word(&image, 52 + 16, 4) as usize;
        for k in 0..filesz / 4 {
            let w = word(&image, p_off + 4 * k, 4) as u32;
            // Only the major opcodes of loads, op-imm, auipc, stores, op, lui, branches, jalr, jal; 32-bit instructions (low bits 11), none compressed. The segment holds
            // code only: the texts are in the next one.
            let op = w & 0x7f;
            assert!([0x03, 0x13, 0x17, 0x23, 0x33, 0x37, 0x63, 0x67, 0x6f].contains(&op), "word {k:#x} = {w:#010x}");
            // The M extension has funct7 = 1 on op (0x33); nothing here uses a funct7 other than 0, 1 and 0x20.
            if op == 0x33 {
                assert!([0, 1, 0x20].contains(&(w >> 25)), "{w:#010x}");
            }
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

/// Text constants (printed, passed, returned, kept in block parameters, measured, read byte by byte) and arguments beyond the eight registers give the output and
/// the status of the interpreter.
#[test]
fn text_and_stack_arguments_equal_the_interpreter() {
    if qemu().is_none() {
        eprintln!("skipped: no qemu-system-riscv32");
        return;
    }
    same_as_interpreter("text", TEXT);
    same_as_interpreter("stack arguments", STACKARGS);
}

/// Every operation of every narrow integer type (one word each) on random values and on the edges of the type, and the conversions between the types, give the
/// interpreter's 64-bit digest, written as 16 hexadecimal digits.
#[test]
fn narrow_integers_equal_the_interpreter() {
    if qemu().is_none() {
        eprintln!("skipped: no qemu-system-riscv32");
        return;
    }
    for (ty, bits, signed) in NARROW_TYPES {
        let src = narrow_program(ty, bits, signed);
        let (status, uart) = boot(&build(&src));
        let (out, trap, istatus) = interpreted_run(&src);
        assert_eq!((trap, istatus), (None, 0), "{ty}");
        assert_eq!(out.trim().len(), 16, "{ty}: a digest of 16 digits: {out}");
        assert_eq!((status, uart), (0, out), "{ty}");
    }
}

/// A trap writes its message to the UART and ends the machine with 101, as the other targets do; the messages are the interpreter's, numbers included.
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
        ("b<<(z+64)", "shift by 64 is out of range for a 64-bit integer"),
        ("b>>(z-1)", "shift by -1 is out of range for a 64-bit integer"),
        ("b<<(b+z)", "shift by 4611686018427387904 is out of range for a 64-bit integer"),
        ("(0-b-b)>>(0-b-b)", "shift by -9223372036854775808 is out of range for a 64-bit integer"),
    ] {
        let src = format!("{prelude}{body}\n}}\n");
        let (status, uart) = boot(&build(&src));
        assert_eq!((status, uart.as_str()), (101, format!("error: {message}\n").as_str()), "{body}");
        let (_, trap, istatus) = interpreted_run(&src);
        assert_eq!((istatus, trap.as_deref()), (101, Some(message)), "{body}");
    }
    // An index out of range of a text names the index and the length.
    let src = "fn main()->Int{\nlet s=\"abc\"\nvar i=0\nwhile i<7{\ni+=1\n}\ns.byte_at(i)\n}\n";
    same_as_interpreter("byte_at", src);
    let src = "fn main()->Int{\nlet s=\"abc\"\nvar i=0\nwhile i<7{\ni+=1\n}\ns.byte_at(i-8)\n}\n";
    same_as_interpreter("byte_at negative", src);
}

/// The narrow types trap as the interpreter does: an overflow names the type, a conversion that does not fit names the number and the type, a shift names its count
/// and the width, a division by zero is the same.
#[test]
fn narrow_integers_trap_like_the_interpreter() {
    if qemu().is_none() {
        eprintln!("skipped: no qemu-system-riscv32");
        return;
    }
    let mut cases: Vec<(String, String)> = Vec::new();
    for (ty, bits, signed) in NARROW_TYPES {
        let (lo, hi): (i64, i64) = if signed { (-(1 << (bits - 1)), (1 << (bits - 1)) - 1) } else { (0, (1i64 << bits) - 1) };
        let prelude = format!(
            "fn zero(n:Int)->Int{{\nvar i=0\nwhile i<n{{\ni+=1\n}}\ni-n\n}}\nfn main()->Int{{\nlet z=zero(5)\nlet mx=({hi}+z).to[{ty}]()\nlet mn=({lo}+z).to[{ty}]()\nlet one=(1+z).to[{ty}]()\nlet zt=z.to[{ty}]()\n"
        );
        let mut bodies: Vec<String> = vec!["(mx+one).to[Int]()".into(), "(mn-one).to[Int]()".into(), "(mx*(one+one)).to[Int]()".into(), format!("({}+z).to[{ty}]().to[Int]()", hi + 1), format!("({}+z).to[{ty}]().to[Int]()", lo - 1)];
        if signed {
            bodies.push("(-mn).to[Int]()".into());
            bodies.push("(mn/((z-1).to[".to_string() + ty + "]())).to[Int]()");
        }
        if ty == "I8" || ty == "U32" {
            bodies.push(format!("(mx<<(z+{bits})).to[Int]()"));
            bodies.push("(mx>>(z-1)).to[Int]()".into());
            bodies.push("(mx/zt).to[Int]()".into());
            bodies.push("(mx%zt).to[Int]()".into());
        }
        for body in bodies {
            cases.push((format!("{ty} {body}"), format!("{prelude}{body}\n}}\n")));
        }
    }
    for (name, src) in cases {
        let (_, trap, istatus) = interpreted_run(&src);
        assert_eq!(istatus, 101, "{name}: the interpreter traps");
        same_as_interpreter(&name, &src);
        assert!(trap.is_some(), "{name}");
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

/// The names of the symbols of an image (the string table of its symbol table).
fn symbol_names(image: &[u8]) -> Vec<u8> {
    let shoff = word(image, 32, 4) as usize;
    let text = &image[shoff + 40 * 4 + 16..];
    let (stroff, strsize) = (word(text, 0, 4) as usize, word(text, 4, 4) as usize);
    image[stroff..stroff + strsize].to_vec()
}

fn has_symbol(image: &[u8], name: &str) -> bool {
    let needle = format!("\0{name}\0");
    symbol_names(image).windows(needle.len()).any(|w| w == needle.as_bytes())
}

/// `F32` has no float unit: `+ - * /`, `sqrt`, the comparisons, `abs`, the negation and the conversions to and from the integer types are routines of the image (the
/// compiler writes the same words the vectors of `freestanding32/tools` run on a small RV32IM interpreter), written only when a program uses them. The digests of
/// `f32.sq` (every operation on `F32_COUNT` pairs of random operands and on the edge values, written as 16 hexadecimal digits a group) are the interpreter's and the
/// exact reference's.
#[test]
fn soft_f32_equals_the_interpreter_and_the_exact_reference() {
    let src = F32.replace("COUNT", &F32_COUNT.to_string());
    let image = build(&src);
    for name in ["__f32add", "__f32mul", "__f32div", "__f32sqrt", "__f32cmp", "__f32toi", "__f32fromi", "__f32pack"] {
        assert!(has_symbol(&image, name), "no routine {name}");
    }
    if qemu().is_none() {
        eprintln!("skipped: no qemu-system-riscv32");
        return;
    }
    let (status, uart) = boot(&image);
    let (out, trap, istatus) = interpreted_run(&src);
    assert_eq!((trap, istatus), (None, 0));
    assert_eq!(out.lines().count(), 8, "{out}");
    assert_eq!((status, uart.as_str()), (0, out.as_str()), "the image against the interpreter");
    assert_eq!(out, F32_DIGESTS.replace("\r\n", "\n"), "the interpreter against the exact reference");
}

/// A program that uses no `F32` has none of the routines (its image is the one it was before they existed); a program that uses one carries it and the rounding it
/// shares, nothing else.
#[test]
fn soft_f32_routines_are_written_only_when_used() {
    let plain = build(CALLS);
    for name in ["__f32add", "__f32mul", "__f32div", "__f32sqrt", "__f32cmp", "__f32toi", "__f32fromi", "__f32pack"] {
        assert!(!has_symbol(&plain, name), "{name} in a program without F32");
    }
    let src = "fn zero(n:Int)->Int{\nvar i=0\nwhile i<n{\ni+=1\n}\ni-n\n}\nfn main()->Int{\nlet z=zero(3000000)\nlet a=(7+z).to[F32]()\nlet b=(3+z).to[F32]()\n(a*b).to[Int]()\n}\n";
    let image = build(src);
    for (name, wanted) in [("__f32mul", true), ("__f32pack", true), ("__f32fromi", true), ("__f32toi", true), ("__f32add", false), ("__f32div", false), ("__f32sqrt", false), ("__f32cmp", false)] {
        assert_eq!(has_symbol(&image, name), wanted, "{name}");
    }
    if qemu().is_none() {
        eprintln!("skipped: no qemu-system-riscv32 (the symbol checks above ran)");
        return;
    }
    same_as_interpreter("multiply", src);
}

/// `F32` as a value: constants, parameters and results (more than eight words go on the stack), loops, block parameters, negation, `abs`, `sqrt`, the comparisons
/// in branches, and the conversions with their traps (a NaN, an infinity or a value out of range does not fit: `a float does not fit in T`).
#[test]
fn soft_f32_programs_and_traps_equal_the_interpreter() {
    if qemu().is_none() {
        eprintln!("skipped: no qemu-system-riscv32");
        return;
    }
    let prelude = "fn zero(n:Int)->Int{\nvar i=0\nwhile i<n{\ni+=1\n}\ni-n\n}\nfn f(x:Int)->F32{\n(x).to[F32]()\n}\n";
    let mut cases: Vec<(String, String)> = Vec::new();
    // Programs: the status is a number computed from `F32` values.
    cases.push((
        "newton".into(),
        format!("{prelude}fn root(x:F32)->F32{{\nvar g=x\nvar i=0\nwhile i<12{{\ng=(g+x/g)*0.5\ni+=1\n}}\ng\n}}\nfn main()->Int{{\nlet z=zero(3000000)\nlet r=root(f(2+z))\nlet s=r.sqrt()\n(r*1000.0).to[Int]()+(s*1000.0).to[Int]()\n}}\n"),
    ));
    cases.push((
        "harmonic".into(),
        format!("{prelude}fn main()->Int{{\nlet z=zero(3000000)\nvar s:F32=0.0\nvar k=1+z\nwhile k<=100{{\ns=s+1.0/f(k)\nk+=1\n}}\n(s*10000.0).to[Int]()&255\n}}\n"),
    ));
    cases.push((
        "stack arguments".into(),
        format!("{prelude}fn many(a:F32,b:F32,c:F32,d:F32,e:F32,g:F32,h:F32,i:F32,j:F32,k:F32,l:F32)->F32{{\n((a-b)*c+(d-e)*g)/(h+i)-(j*k)+l\n}}\nfn main()->Int{{\nlet z=zero(3000000)\nlet x=f(1+z)\nlet r=many(x,f(2),f(3),f(4),f(5),f(6),f(7),f(8),f(9),f(10),f(11))\n(r*256.0).to[Int]()&255\n}}\n"),
    ));
    cases.push((
        "negation, abs, compare".into(),
        format!("{prelude}fn main()->Int{{\nlet z=zero(3000000)\nlet a=f(5+z)\nlet b=-a\nvar n=0\nif b<a{{\nn+=1\n}}\nif b.abs()==a{{\nn+=2\n}}\nif a!=b{{\nn+=4\n}}\nlet nan=f(z)/f(z)\nif nan==nan{{\nn+=8\n}}\nif nan!=nan{{\nn+=16\n}}\nif nan<a or nan>=a{{\nn+=64\n}}\nif -f(z)==f(z){{\nn+=32\n}}\nn\n}}\n"),
    ));
    cases.push((
        "narrow conversions".into(),
        format!("{prelude}fn main()->Int{{\nlet z=zero(3000000)\nlet a:U8=(200+z).to[U8]()\nlet b:I8=(-100+z).to[I8]()\nlet c:U32=(4000000000+z).to[U32]()\nlet d:I32=(-2000000000+z).to[I32]()\nlet s=a.to[F32]()+b.to[F32]()+c.to[F32]()+d.to[F32]()\nlet t=(-0.75+f(z)).to[I32]()\nlet u=(-0.75+f(z)).to[U8]()\n(s/f(1000000)).to[Int]()+t.to[Int]()+u.to[Int]()\n}}\n"),
    ));
    cases.push((
        "literals".into(),
        format!("{prelude}fn main()->Int{{\nlet z=zero(3000000)\nlet c:F32=0.1+f(z)\nlet d:F32=3.14159274+f(z)\nlet e:F32=0.000000000000000000000000000000000000000000001+f(z)\nlet h:F32=340282346638528859811704183484516925440.0+f(z)\nlet s=c*10000000.0+d*1000.0+(e+e)*f(7)*1000000000.0+(h/h)\n(s/1000.0).to[Int]()&255\n}}\n"),
    ));
    // Traps: the interpreter's message.
    for (name, body) in [
        ("1e24 to Int", "let m=f(1000000+z)\n(m*m*m*m).to[Int]()"),
        ("2^63 to Int", "let m=f(4611686018427387904+z)\n(m+m).to[Int]()"),
        ("nan to Int", "(f(z)/f(z)).to[Int]()"),
        ("infinity to I32", "(f(1+z)/f(z)).to[I32]().to[Int]()"),
        ("negative infinity to U32", "(f(-1+z)/f(z)).to[U32]().to[Int]()"),
        ("2^31 to I32", "f(2147483648+z).to[I32]().to[Int]()"),
        ("-2^31-256 to I32", "(f(-2147483648+z)-f(256)).to[I32]().to[Int]()"),
        ("-1.5 to U8", "(f(z)-1.5).to[U8]().to[Int]()"),
        ("256 to U8", "f(256+z).to[U8]().to[Int]()"),
        ("128 to I8", "f(128+z).to[I8]().to[Int]()"),
        ("65536 to U16", "f(65536+z).to[U16]().to[Int]()"),
        ("4294967296 to U32", "f(4294967296+z).to[U32]().to[Int]()"),
    ] {
        cases.push((name.into(), format!("{prelude}fn main()->Int{{\nlet z=zero(3000000)\n{body}\n}}\n")));
    }
    for (name, src) in cases {
        // The optimizer evaluates a short loop at build time (and with it the whole program): the count of `zero` is large enough that it does not.
        assert!(symbol_names(&build(&src)).windows(5).any(|w| w == b"\0__f3"), "{name}: the program was folded, no routine");
        same_as_interpreter(&name, &src);
    }
    // The traps are traps in the interpreter too.
    let (_, trap, status) = interpreted_run(&format!("{prelude}fn main()->Int{{\nlet z=zero(3000000)\n(f(z)/f(z)).to[Int]()\n}}\n"));
    assert_eq!((status, trap.as_deref()), (101, Some("a float does not fit in Int")));
}

/// What the target has not is refused with a line that names it, at build time, never miscompiled.
#[test]
fn what_the_target_lacks_is_refused() {
    let e = refused("fn main(){\nlet n=5\nprint(\"n is {n}\")\n}\n");
    assert!(e.contains("E0218") && e.contains("calls the runtime function `show`"), "{e}");
    let e = refused("fn main(){\nvar xs:List[Int]=[]\nfor i in 0..5{\nxs.push(i)\n}\nproc.exit(xs.len())\n}\n");
    assert!(e.contains("List[Int]"), "{e}");
    // A program that takes no input is folded into its result by the optimizer, with whatever it would have been refused for: these are built without it.
    let e = refused_unoptimized("fn pick(n:Int)->Str{\nmatch n{\n0=>\"x\"\n_=>\"y\"\n}\n}\nfn main(){\nif pick(0)==pick(1){\nprint(\"same\")\n}\n}\n");
    assert!(e.contains("E0218") && e.contains("`eq`"), "{e}");
    let e = refused("fn main(){\nio.eprint(\"e\")\n}\n");
    assert!(e.contains("E0218") && e.contains("`io.eprint`"), "{e}");
    let e = refused_unoptimized("fn main()->Int{\nlet a:U64=5\n(a+a).to[Int]()\n}\n");
    assert!(e.contains("E0218") && e.contains("U64"), "{e}");
    let e = refused_unoptimized("fn main()->Int{\nlet f=1.5\n(f+f).to[Int]()\n}\n");
    assert!(e.contains("E0218") && e.contains("Float"), "{e}");
    // `F32` is soft, `Float` (F64) is refused by name, and so is everything of `F32` that goes through it: `%` (`fmod`), `floor`, `fma`.
    for body in ["let b:F32=2.5\n(a%b).to[Int]()", "a.to[Float]().to[Int]()", "a.floor().to[Int]()", "F32.fma(a,a,a).to[Int]()"] {
        let e = refused_unoptimized(&format!("fn main()->Int{{\nlet a:F32=1.5\n{body}\n}}\n"));
        assert!(e.contains("E0218") && e.contains("`Float`"), "{body}: {e}");
    }
    let e = refused("fn main()->Int{\nlet a:F32=1.5\nprint(\"a is {a}\")\n0\n}\n");
    assert!(e.contains("E0218") && e.contains("`concat`"), "{e}");
}

/// A program whose text is `text` bytes and whose recursion is `depth` calls of a frame of some 300 bytes: status 0 when the text is the same before and after it.
fn large_text(text: usize, depth: usize) -> String {
    let mut body = String::from("var a0=n+1\n");
    let mut sum = String::from("a0");
    for k in 1..32 {
        body.push_str(&format!("var a{k}=a{}+2\n", k - 1));
        sum.push_str(&format!("+a{k}"));
    }
    format!(
        "const BIG=\"{}\"\nfn sum_bytes(s:Str)->Int{{\nvar i=0\nvar h=0\nwhile i<s.byte_len(){{\nh=(h*31+s.byte_at(i))%1000003\ni+=1\n}}\nh\n}}\nfn fill(n:Int)->Int{{\n{body}if n<=0{{\nreturn 0\n}}\nlet r=fill(n-1)\n{sum}+r\n}}\nfn main()->Int{{\nlet before=sum_bytes(BIG)\nlet _r=fill({depth})\nif before==sum_bytes(BIG){{0}}else{{1}}\n}}\n",
        "A".repeat(text)
    )
}

/// The stack of an image is above all of it: an image that reaches into the MiB under 0x80200000 gets its stack higher, so that no frame lies in its texts, and
/// recursion past that stack still traps. An image that leaves no room in the RAM of the machine is refused.
#[test]
fn the_stack_is_above_the_image_whatever_its_size() {
    for text in [1_000, 1_040_000, 1_048_576, 1_100_000, 3_000_000] {
        let image = build(&large_text(text, 10));
        let ro = 52 + 32;
        let end = word(&image, ro + 8, 4) + word(&image, ro + 20, 4);
        let entry = word(&image, word(&image, 52 + 4, 4) as usize, 4);
        assert_eq!(entry & 0xfff, 0x137, "`_start` begins with `lui sp`");
        let top = entry & 0xffff_f000;
        assert!(top >= 0x8020_0000 && top - 0x10_0000 >= end + 4096, "{text}: stack top {top:#x}, image end {end:#x}");
        if end + 4096 <= 0x8010_0000 {
            assert_eq!(top, 0x8020_0000, "{text}");
        }
    }
    if qemu().is_none() {
        eprintln!("skipped: no qemu-system-riscv32 (the image checks above ran)");
        return;
    }
    for (text, depth) in [(1_040_000, 3000), (1_100_000, 3300)] {
        let (status, uart) = boot(&build(&large_text(text, depth)));
        assert_eq!((status, uart.as_str()), (0, ""), "{text}");
    }
    let (status, uart) = boot(&build(&large_text(1_100_000, 100_000)));
    assert_eq!((status, uart.as_str()), (101, "error: stack overflow: recursion too deep for the stack of the image\n"));
}
