//! ELF64 (Linux x86-64) executable writer.
//!
//! Programs without foreign calls become static, position-independent
//! executables (`ET_DYN` without an interpreter): a read+execute `PT_LOAD` segment covering headers, code and
//! read-only data, a read+write zero-filled segment for runtime state, and
//! `PT_GNU_STACK` for a non-executable stack. The kernel loads it at a random
//! base; all addressing is RIP-relative and resolved here at link time.
//! Programs calling C are linked dynamically (`link_dynamic`).

const HEADER: usize = 64;
const PHDR: usize = 56;

/// Link code into an ELF executable. `entry` is an offset into `code`;
/// relocations may only refer to the data section.
pub fn link(code: &[u8], entry: usize, relocs: &[crate::x64::Reloc], data_size: u32) -> Result<Vec<u8>, String> {
    link_for(code, entry, relocs, data_size, false)
}

/// Segments of AArch64 images are aligned to 64 KiB, the largest page AArch64 Linux kernels use.
pub const ARM_PAGE: u64 = 0x1_0000;

/// `e_machine`: EM_X86_64, or EM_AARCH64 with `arm`.
fn machine(arm: bool) -> u16 {
    if arm { 183 } else { 62 }
}

/// The instruction `w` at address `p` with the AArch64 page relocation (`Page21`, `PageOff12`) to
/// `target` filled in.
pub fn arm_fixup(w: u32, kind: crate::x64::RelocKind, p: u64, target: u64) -> Result<u32, String> {
    match kind {
        crate::x64::RelocKind::Page21 => {
            let pages = (target >> 12) as i64 - (p >> 12) as i64;
            Ok(w | crate::a64::adr(true, 0, pages) & 0x7FFF_FFFF)
        }
        crate::x64::RelocKind::PageOff12 => {
            // A load or store scales the offset by its access size; `add` does not.
            let shift = if w & 0x3B00_0000 == 0x3900_0000 { w >> 30 } else { 0 };
            let lo = target & 0xFFF;
            if lo % (1 << shift) != 0 {
                return Err("misaligned page offset".into());
            }
            Ok(w | ((lo >> shift) as u32) << 10)
        }
        _ => Err("only AArch64 page relocations apply to AArch64 images".into()),
    }
}

/// `link` for x86-64 or, with `arm`, AArch64 (`linux-arm64`): there the code starts on a 4 KiB page,
/// as the `adrp` offsets of the assembler assume, the data on a 64 KiB page, and relocations are
/// page relocations.
pub fn link_for(code: &[u8], entry: usize, relocs: &[crate::x64::Reloc], data_size: u32, arm: bool) -> Result<Vec<u8>, String> {
    let code_off = if arm { 0x1000 } else { (HEADER + 3 * PHDR).next_multiple_of(16) };
    let page = if arm { ARM_PAGE } else { 0x1000 };
    let total = code_off + code.len();
    let data_vaddr = (total as u64).next_multiple_of(page);
    let mut code = code.to_vec();
    for r in relocs {
        let ok = r.sym >= crate::x64::DATA_SYM && r.sym - crate::x64::DATA_SYM < data_size.max(8) && (arm || r.kind == crate::x64::RelocKind::Rel32);
        if !ok {
            return Err(format!("unsupported relocation to symbol {}", r.sym));
        }
        let target = data_vaddr as i64 + (r.sym - crate::x64::DATA_SYM) as i64;
        let p = (code_off + r.offset) as i64;
        if arm {
            let w = u32::from_le_bytes(code[r.offset..r.offset + 4].try_into().unwrap());
            let w = arm_fixup(w, r.kind, p as u64, (target + r.addend) as u64)?;
            code[r.offset..r.offset + 4].copy_from_slice(&w.to_le_bytes());
            continue;
        }
        let v = i32::try_from(target + r.addend - p).map_err(|_| "relocation out of range")?;
        code[r.offset..r.offset + 4].copy_from_slice(&v.to_le_bytes());
    }
    let mut o = Vec::with_capacity(total);
    // ELF header.
    o.extend_from_slice(&[0x7F, b'E', b'L', b'F', 2, 1, 1, 0]);
    o.resize(16, 0);
    o.extend_from_slice(&3u16.to_le_bytes()); // ET_DYN
    o.extend_from_slice(&machine(arm).to_le_bytes());
    o.extend_from_slice(&1u32.to_le_bytes());
    o.extend_from_slice(&((code_off + entry) as u64).to_le_bytes());
    o.extend_from_slice(&(HEADER as u64).to_le_bytes()); // program headers
    o.extend_from_slice(&0u64.to_le_bytes()); // no section headers
    o.extend_from_slice(&0u32.to_le_bytes());
    o.extend_from_slice(&(HEADER as u16).to_le_bytes());
    o.extend_from_slice(&(PHDR as u16).to_le_bytes());
    o.extend_from_slice(&3u16.to_le_bytes());
    o.extend_from_slice(&64u16.to_le_bytes());
    o.extend_from_slice(&0u16.to_le_bytes());
    o.extend_from_slice(&0u16.to_le_bytes());
    // PT_LOAD, read + execute, the whole file.
    let phdr = |o: &mut Vec<u8>, kind: u32, flags: u32, vaddr: u64, filesz: u64, memsz: u64, align: u64| {
        o.extend_from_slice(&kind.to_le_bytes());
        o.extend_from_slice(&flags.to_le_bytes());
        o.extend_from_slice(&0u64.to_le_bytes()); // offset
        o.extend_from_slice(&vaddr.to_le_bytes());
        o.extend_from_slice(&vaddr.to_le_bytes());
        o.extend_from_slice(&filesz.to_le_bytes());
        o.extend_from_slice(&memsz.to_le_bytes());
        o.extend_from_slice(&align.to_le_bytes());
    };
    phdr(&mut o, 1, 5, 0, total as u64, total as u64, page);
    // Writable runtime state: nothing in the file, zero-filled by the kernel.
    phdr(&mut o, 1, 6, data_vaddr, 0, data_size.max(8) as u64, page);
    // PT_GNU_STACK, read + write: the stack is not executable.
    phdr(&mut o, 0x6474_E551, 6, 0, 0, 0, 16);
    o.resize(code_off, 0);
    o.extend_from_slice(&code);
    Ok(o)
}

/// Compile a program into a Linux executable for `target` (`Linux` or `LinuxArm64`): static unless
/// it calls foreign functions.
pub fn build_elf(prog: &crate::sir::Program, cx: &mut crate::tyctx::TyCtx, target: crate::codegen::Target, opts: crate::runtime::RuntimeOptions) -> Result<Vec<u8>, Vec<String>> {
    let native = crate::codegen::compile(prog, cx, target, opts)?;
    let arm = target == crate::codegen::Target::LinuxArm64;
    let entry = native.asm.label_pos(native.entry.expect("linux target has an entry")).unwrap();
    let mut image = if native.imports.is_empty() {
        link_for(&native.asm.code, entry, &native.asm.relocs, native.data_size, arm).map_err(|e| vec![e])?
    } else {
        link_dynamic(&native.asm.code, entry, &native.asm.relocs, native.data_size, &native.imports, arm).map_err(|e| vec![e])?
    };
    if opts.debug {
        add_debug(&mut image, entry, native.asm.code.len(), &native.debug, !arm);
    }
    Ok(image)
}

/// Compile a program into a `freestanding` image: a static ELF executable without system calls whose
/// entry (`_start`, a function) returns the status in rax and the address of the console in rdx.
pub fn build_freestanding(prog: &crate::sir::Program, cx: &mut crate::tyctx::TyCtx, opts: crate::runtime::RuntimeOptions) -> Result<Vec<u8>, Vec<String>> {
    let native = crate::codegen::compile(prog, cx, crate::codegen::Target::Freestanding, opts)?;
    let entry = native.asm.label_pos(native.entry.expect("freestanding target has an entry")).unwrap();
    let mut image = link(&native.asm.code, entry, &native.asm.relocs, native.data_size).map_err(|e| vec![e])?;
    if opts.debug {
        add_debug(&mut image, entry, native.asm.code.len(), &native.debug, true);
    }
    Ok(image)
}

/// Append section headers to an image `link` or `link_dynamic` wrote, for debuggers and tools: the
/// code as `.text`, the DWARF sections (`dwarf::sections`) and a symbol table of the functions. None
/// of them is loaded. `entry` is the entry point's offset in the code, which tells where the code
/// starts (file offsets are addresses). AArch64 images have no `.debug_frame` (`frames` false): their
/// frames are those of the translation, as in Mach-O images.
pub fn add_debug(o: &mut Vec<u8>, entry: usize, code_len: usize, d: &crate::dwarf::Debug, frames: bool) {
    let base = u64::from_le_bytes(o[24..32].try_into().unwrap()) - entry as u64;
    let mut shstr = vec![0u8];
    let mut name = |s: &str| {
        let at = shstr.len() as u32;
        shstr.extend(s.as_bytes());
        shstr.push(0);
        at
    };
    // (name, type, flags, address, offset, size, link, info, alignment, entry size)
    let mut headers: Vec<(u32, u32, u64, u64, u64, u64, u32, u32, u64, u64)> = vec![(0, 0, 0, 0, 0, 0, 0, 0, 0, 0)];
    headers.push((name(".text"), 1, 6, base, base, code_len as u64, 0, 0, 16, 0));
    let put = |o: &mut Vec<u8>, data: &[u8], align: usize| {
        while o.len() % align != 0 {
            o.push(0);
        }
        let at = o.len() as u64;
        o.extend(data);
        at
    };
    for (n, data) in crate::dwarf::sections(d, base, code_len as u64, frames) {
        let at = put(o, &data, 8);
        let flags = if n == ".debug_str" { 0x30 } else { 0 };
        headers.push((name(n), 1, flags, 0, at, data.len() as u64, 0, 0, 1, u64::from(n == ".debug_str")));
    }
    // The functions as local symbols of `.text`.
    let mut strtab = vec![0u8];
    let mut symtab = vec![0u8; 24];
    for f in &d.funcs {
        put32(&mut symtab, strtab.len() as u32);
        strtab.extend(f.name.as_bytes());
        strtab.push(0);
        symtab.push(2); // STB_LOCAL, STT_FUNC
        symtab.push(0);
        put16(&mut symtab, 1);
        put64(&mut symtab, base + f.start as u64);
        put64(&mut symtab, (f.end - f.start) as u64);
    }
    let symtab_index = headers.len() as u32;
    let at = put(o, &symtab, 8);
    headers.push((name(".symtab"), 2, 0, 0, at, symtab.len() as u64, symtab_index + 1, d.funcs.len() as u32 + 1, 8, 24));
    let at = put(o, &strtab, 1);
    headers.push((name(".strtab"), 3, 0, 0, at, strtab.len() as u64, 0, 0, 1, 0));
    let shstrndx = headers.len() as u16;
    let n = name(".shstrtab");
    let at = put(o, &shstr, 1);
    headers.push((n, 3, 0, 0, at, shstr.len() as u64, 0, 0, 1, 0));
    while o.len() % 8 != 0 {
        o.push(0);
    }
    let shoff = o.len() as u64;
    for (name, kind, flags, addr, offset, size, link, info, align, entsize) in &headers {
        put32(o, *name);
        put32(o, *kind);
        put64(o, *flags);
        put64(o, *addr);
        put64(o, *offset);
        put64(o, *size);
        put32(o, *link);
        put32(o, *info);
        put64(o, *align);
        put64(o, *entsize);
    }
    o[40..48].copy_from_slice(&shoff.to_le_bytes());
    o[60..62].copy_from_slice(&(headers.len() as u16).to_le_bytes());
    o[62..64].copy_from_slice(&shstrndx.to_le_bytes());
}

/// The dynamic loader of x86-64 Linux.
pub const INTERPRETER: &str = "/lib64/ld-linux-x86-64.so.2";
/// The dynamic loader of AArch64 Linux.
pub const ARM_INTERPRETER: &str = "/lib/ld-linux-aarch64.so.1";

/// Shared objects providing a library: `c` is the C runtime, including its math part.
fn shared_objects(lib: &str) -> Vec<String> {
    match lib {
        "c" => vec!["libc.so.6".into(), "libm.so.6".into()],
        "m" => vec!["libm.so.6".into()],
        l if l.contains(".so") => vec![l.to_string()],
        l => vec![format!("lib{l}.so")],
    }
}

fn put16(o: &mut Vec<u8>, v: u16) {
    o.extend_from_slice(&v.to_le_bytes());
}

fn put32(o: &mut Vec<u8>, v: u32) {
    o.extend_from_slice(&v.to_le_bytes());
}

fn put64(o: &mut Vec<u8>, v: u64) {
    o.extend_from_slice(&v.to_le_bytes());
}

/// Link into a dynamically linked, position-independent executable.
///
/// One read+execute segment holds the headers, the interpreter path, the
/// symbol, string, hash and relocation tables, and the code. One read+write
/// segment holds the dynamic section, the global offset table (one slot per
/// foreign function, filled by the loader before the entry point runs, as
/// `DF_BIND_NOW` asks) and the zero-filled runtime state. Code reaches a
/// foreign function with `call [rip + slot]`. With `arm` the image is for AArch64, laid out as
/// `link_for` lays out its static ones.
pub fn link_dynamic(code: &[u8], entry: usize, relocs: &[crate::x64::Reloc], data_size: u32, imports: &[(String, String)], arm: bool) -> Result<Vec<u8>, String> {
    const PHNUM: usize = 6;
    let interpreter = if arm { ARM_INTERPRETER } else { INTERPRETER };
    let page = if arm { ARM_PAGE as usize } else { 0x1000 };
    let n = imports.len();
    // String table: needed objects, then symbol names.
    let mut dynstr = vec![0u8];
    let mut add_str = |s: &str| {
        let at = dynstr.len() as u32;
        dynstr.extend_from_slice(s.as_bytes());
        dynstr.push(0);
        at
    };
    let mut needed: Vec<String> = vec![];
    for (lib, _) in imports {
        for so in shared_objects(lib) {
            if !needed.contains(&so) {
                needed.push(so);
            }
        }
    }
    let needed_at: Vec<u32> = needed.iter().map(|s| add_str(s)).collect();
    let names_at: Vec<u32> = imports.iter().map(|(_, f)| add_str(f)).collect();

    // Read+execute segment layout (file offsets equal addresses).
    let interp_off = HEADER + PHNUM * PHDR;
    let dynsym_off = (interp_off + interpreter.len() + 1).next_multiple_of(8);
    let dynstr_off = dynsym_off + 24 * (n + 1);
    let hash_off = (dynstr_off + dynstr.len()).next_multiple_of(8);
    let rela_off = (hash_off + 4 * (3 + n + 1)).next_multiple_of(8);
    let code_off = (rela_off + 24 * n).next_multiple_of(if arm { 0x1000 } else { 16 });
    let rx_end = code_off + code.len();
    // Read+write segment: starts on a page, in the file and in memory.
    let rw_off = rx_end.next_multiple_of(page);
    let dynamic_size = 16 * (needed.len() + 13);
    let got = rw_off + dynamic_size;
    let data = (got + 8 * n).next_multiple_of(16);
    let rw_filesz = got + 8 * n - rw_off;
    let rw_memsz = data + data_size.max(8) as usize - rw_off;

    let mut code = code.to_vec();
    for r in relocs {
        let target = if r.sym >= crate::x64::DATA_SYM && r.sym - crate::x64::DATA_SYM < data_size.max(8) {
            data + (r.sym - crate::x64::DATA_SYM) as usize
        } else if (r.sym as usize) < n {
            got + 8 * r.sym as usize
        } else {
            return Err(format!("unsupported relocation to symbol {}", r.sym));
        };
        let p = (code_off + r.offset) as i64;
        if arm {
            let w = u32::from_le_bytes(code[r.offset..r.offset + 4].try_into().unwrap());
            let w = arm_fixup(w, r.kind, p as u64, (target as i64 + r.addend) as u64)?;
            code[r.offset..r.offset + 4].copy_from_slice(&w.to_le_bytes());
            continue;
        }
        if r.kind != crate::x64::RelocKind::Rel32 {
            return Err("only RIP-relative relocations are supported".into());
        }
        let v = i32::try_from(target as i64 + r.addend - p).map_err(|_| "relocation out of range")?;
        code[r.offset..r.offset + 4].copy_from_slice(&v.to_le_bytes());
    }

    let mut o: Vec<u8> = Vec::with_capacity(rw_off + rw_filesz);
    o.extend_from_slice(&[0x7F, b'E', b'L', b'F', 2, 1, 1, 0]);
    o.resize(16, 0);
    put16(&mut o, 3); // ET_DYN
    put16(&mut o, machine(arm));
    put32(&mut o, 1);
    put64(&mut o, (code_off + entry) as u64);
    put64(&mut o, HEADER as u64);
    put64(&mut o, 0);
    put32(&mut o, 0);
    put16(&mut o, HEADER as u16);
    put16(&mut o, PHDR as u16);
    put16(&mut o, PHNUM as u16);
    put16(&mut o, 64);
    put16(&mut o, 0);
    put16(&mut o, 0);
    let phdr = |o: &mut Vec<u8>, kind: u32, flags: u32, off: usize, filesz: usize, memsz: usize, align: u64| {
        put32(o, kind);
        put32(o, flags);
        for _ in 0..3 {
            put64(o, off as u64); // offset, vaddr, paddr
        }
        put64(o, filesz as u64);
        put64(o, memsz as u64);
        put64(o, align);
    };
    let interp_len = interpreter.len() + 1;
    phdr(&mut o, 6, 4, HEADER, PHNUM * PHDR, PHNUM * PHDR, 8); // PT_PHDR
    phdr(&mut o, 3, 4, interp_off, interp_len, interp_len, 1); // PT_INTERP
    phdr(&mut o, 1, 5, 0, rx_end, rx_end, page as u64); // PT_LOAD r-x
    phdr(&mut o, 1, 6, rw_off, rw_filesz, rw_memsz, page as u64); // PT_LOAD rw-
    phdr(&mut o, 2, 6, rw_off, dynamic_size, dynamic_size, 8); // PT_DYNAMIC
    phdr(&mut o, 0x6474_E551, 6, 0, 0, 0, 16); // PT_GNU_STACK
    o.extend_from_slice(interpreter.as_bytes());
    o.push(0);
    // Symbols: the null symbol, then one undefined global function per import.
    o.resize(dynsym_off + 24, 0);
    for at in &names_at {
        put32(&mut o, *at);
        o.push(0x12); // STB_GLOBAL, STT_FUNC
        o.push(0);
        put16(&mut o, 0); // SHN_UNDEF
        put64(&mut o, 0);
        put64(&mut o, 0);
    }
    o.extend_from_slice(&dynstr);
    // Hash table with one bucket: nothing is looked up in the executable.
    o.resize(hash_off, 0);
    put32(&mut o, 1);
    put32(&mut o, n as u32 + 1);
    for _ in 0..n + 2 {
        put32(&mut o, 0);
    }
    // One R_X86_64_GLOB_DAT (R_AARCH64_GLOB_DAT) per slot.
    o.resize(rela_off, 0);
    for i in 0..n {
        put64(&mut o, (got + 8 * i) as u64);
        put64(&mut o, ((i as u64 + 1) << 32) | if arm { 1025 } else { 6 });
        put64(&mut o, 0);
    }
    o.resize(code_off, 0);
    o.extend_from_slice(&code);
    // Dynamic section, then the zeroed GOT.
    o.resize(rw_off, 0);
    let mut dt = |tag: u64, val: u64| {
        put64(&mut o, tag);
        put64(&mut o, val);
    };
    for at in &needed_at {
        dt(1, *at as u64); // DT_NEEDED
    }
    dt(4, hash_off as u64); // DT_HASH
    dt(5, dynstr_off as u64); // DT_STRTAB
    dt(6, dynsym_off as u64); // DT_SYMTAB
    dt(10, dynstr.len() as u64); // DT_STRSZ
    dt(11, 24); // DT_SYMENT
    dt(7, rela_off as u64); // DT_RELA
    dt(8, 24 * n as u64); // DT_RELASZ
    dt(9, 24); // DT_RELAENT
    dt(30, 8); // DT_FLAGS: DF_BIND_NOW
    dt(0x6fff_fffb, 0x0800_0001); // DT_FLAGS_1: DF_1_NOW | DF_1_PIE
    dt(21, 0); // DT_DEBUG
    dt(0, 0); // DT_NULL
    debug_assert_eq!(o.len(), rw_off + dynamic_size - 16);
    o.resize(rw_off + rw_filesz, 0);
    Ok(o)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn u16_at(b: &[u8], o: usize) -> u16 {
        u16::from_le_bytes(b[o..o + 2].try_into().unwrap())
    }
    fn u64_at(b: &[u8], o: usize) -> u64 {
        u64::from_le_bytes(b[o..o + 8].try_into().unwrap())
    }

    #[test]
    fn headers_describe_the_image() {
        let file = crate::source::SourceFile::new("t.sq", "use std.io\npub fn main() !io {\n    io.print(\"hi\")\n}\n");
        let mut d = vec![];
        let (prog, mut cx) = crate::driver::build(&file, &mut d, crate::lower::Options::default()).unwrap();
        let b = build_elf(&prog, &mut cx, crate::codegen::Target::Linux, Default::default()).unwrap();
        assert_eq!(&b[..4], b"\x7FELF");
        assert_eq!((b[4], b[5]), (2, 1)); // 64-bit, little endian
        assert_eq!(u16_at(&b, 16), 3); // ET_DYN
        assert_eq!(u16_at(&b, 18), 62); // x86-64
        let entry = u64_at(&b, 24) as usize;
        assert!(entry >= 232 && entry < b.len());
        assert_eq!(u16_at(&b, 56), 3); // program headers
        // PT_LOAD maps the whole file.
        assert_eq!(u64_at(&b, 64 + 32), b.len() as u64);
        // The entry point saves the initial stack (`mov [rip + d], rsp` = 48 89 25 d32),
        // then aligns it: `and rsp, -16` = 48 83 E4 F0.
        assert_eq!(&b[entry..entry + 3], &[0x48, 0x89, 0x25]);
        assert_eq!(&b[entry + 7..entry + 11], &[0x48, 0x83, 0xE4, 0xF0]);
        // The string literal is present as a static object.
        assert!(b.windows(2).any(|w| w == b"hi"));
    }

    /// `-g` appends what debuggers read after the image, which stays the same: section headers for the
    /// code, the DWARF sections and the symbols of the functions.
    #[test]
    fn debug_information_follows_the_image() {
        let src = "use std.io\nfn sq(n: Int) !io {\n    io.print(\"{n}\")\n    if n > 1 {\n        sq(n - 1)\n    }\n}\npub fn main() !io {\n    sq(3)\n}\n";
        let file = crate::source::SourceFile::new("t.sq", src);
        let mut d = vec![];
        let (prog, mut cx) = crate::driver::build(&file, &mut d, crate::lower::Options::default()).unwrap();
        let plain = build_elf(&prog, &mut cx, crate::codegen::Target::Linux, Default::default()).unwrap();
        let b = build_elf(&prog, &mut cx, crate::codegen::Target::Linux, crate::runtime::RuntimeOptions { debug: true, ..Default::default() }).unwrap();
        assert_eq!(&b[..40], &plain[..40]);
        assert_eq!(&b[64..plain.len()], &plain[64..]);
        let (shoff, shnum, shstrndx) = (u64_at(&b, 40) as usize, u16_at(&b, 60) as usize, u16_at(&b, 62) as usize);
        let u32_at = |o: usize| u32::from_le_bytes(b[o..o + 4].try_into().unwrap());
        let header = |i: usize| shoff + 64 * i;
        let names = u64_at(&b, header(shstrndx) + 24) as usize;
        let name = |i: usize| {
            let o = names + u32_at(header(i)) as usize;
            String::from_utf8(b[o..o + b[o..].iter().position(|&c| c == 0).unwrap()].to_vec()).unwrap()
        };
        let all: Vec<String> = (0..shnum).map(name).collect();
        assert_eq!(all, ["", ".text", ".debug_abbrev", ".debug_info", ".debug_line", ".debug_str", ".debug_frame", ".symtab", ".strtab", ".shstrtab"]);
        // `.text` is the code, where the entry point is.
        let (text, size) = (u64_at(&b, header(1) + 24), u64_at(&b, header(1) + 32));
        assert!((text..text + size).contains(&u64_at(&b, 24)));
        // The symbols name the functions.
        let (strtab, sym) = (u64_at(&b, header(8) + 24) as usize, u64_at(&b, header(7) + 24) as usize);
        let syms: Vec<String> = (1..u64_at(&b, header(7) + 32) as usize / 24)
            .map(|k| {
                let o = strtab + u32_at(sym + 24 * k) as usize;
                String::from_utf8(b[o..o + b[o..].iter().position(|&c| c == 0).unwrap()].to_vec()).unwrap()
            })
            .collect();
        assert!(syms.contains(&"main".to_string()) && syms.contains(&"sq".to_string()), "{syms:?}");
    }

    /// The dynamic executable as the loader reads it: program headers, the
    /// interpreter, needed objects, symbols, and one relocation per GOT slot.
    #[test]
    fn dynamic_executables_describe_their_imports() {
        let src = "@link(\"m\")\nextern \"c\" {\n    fn cbrt(x: Float) -> Float\n}\nextern \"c\" {\n    fn labs(x: I64) -> I64\n}\npub fn main() !ffi !unsafe {\n    unsafe {\n        let _a = labs(-1)\n        let _b = cbrt(8.0)\n    }\n}\n";
        let file = crate::source::SourceFile::new("t.sq", src);
        let mut d = vec![];
        let (prog, mut cx) = crate::driver::build(&file, &mut d, crate::lower::Options::default()).unwrap();
        let b = build_elf(&prog, &mut cx, crate::codegen::Target::Linux, Default::default()).unwrap();
        let u32_at = |o: usize| u32::from_le_bytes(b[o..o + 4].try_into().unwrap());
        let phnum = u16_at(&b, 56) as usize;
        let ph = |kind: u32| (0..phnum).map(|i| 64 + 56 * i).find(|&o| u32_at(o) == kind).map(|o| (u64_at(&b, o + 8) as usize, u64_at(&b, o + 32) as usize));
        // PT_PHDR comes first and covers the headers.
        assert_eq!(u32_at(64), 6);
        let (interp, len) = ph(3).unwrap();
        assert_eq!(&b[interp..interp + len], b"/lib64/ld-linux-x86-64.so.2\0");
        let (dynamic, size) = ph(2).unwrap();
        let entries: Vec<(u64, u64)> = (0..size / 16).map(|i| (u64_at(&b, dynamic + 16 * i), u64_at(&b, dynamic + 16 * i + 8))).collect();
        let get = |tag: u64| entries.iter().find(|e| e.0 == tag).map(|e| e.1 as usize).unwrap();
        let cstr = |o: usize| std::str::from_utf8(&b[o..o + b[o..].iter().position(|&c| c == 0).unwrap()]).unwrap().to_string();
        let strtab = get(5);
        let needed: Vec<String> = entries.iter().filter(|e| e.0 == 1).map(|e| cstr(strtab + e.1 as usize)).collect();
        assert_eq!(needed, ["libc.so.6", "libm.so.6"]);
        // Each relocation is a GLOB_DAT naming an undefined function symbol.
        let (rela, relasz, symtab) = (get(7), get(8), get(6));
        let mut names = vec![];
        for i in 0..relasz / 24 {
            let info = u64_at(&b, rela + 24 * i + 8);
            assert_eq!(info & 0xFFFF_FFFF, 6);
            let sym = symtab + 24 * (info >> 32) as usize;
            assert_eq!(b[sym + 4], 0x12);
            names.push(cstr(strtab + u32_at(sym) as usize));
        }
        names.sort();
        assert_eq!(names, ["cbrt", "labs"]);
        assert_eq!(get(30), 8, "DF_BIND_NOW");
    }
}
