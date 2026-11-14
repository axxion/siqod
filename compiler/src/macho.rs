//! Mach-O (macOS AArch64) executable writer.
//!
//! macOS programs must be dynamically linked to libSystem, and Apple Silicon
//! runs only signed code. The image has four segments: `__PAGEZERO`;
//! `__TEXT` with the headers and the code, which starts on a page so that
//! `adrp` page offsets computed by the assembler hold; `__DATA` with one
//! import slot per libSystem (or foreign) function, bound by dyld at load
//! through chained fixups, followed by the zero-filled runtime state; and
//! `__LINKEDIT` with the fixups and an ad-hoc code signature (a SHA-256
//! CodeDirectory over every 4 KiB of the file before it, as `ld` writes it).

use crate::x64::{DATA_SYM, Reloc, RelocKind};

/// Segments are aligned to the 16 KiB pages of Apple Silicon.
const PAGE: u64 = 0x4000;
const BASE: u64 = 0x1_0000_0000;
const HEADER: usize = 32;

/// The identifier in the code signature.
const IDENT: &str = "siqod";

fn put16(o: &mut Vec<u8>, v: u16) {
    o.extend_from_slice(&v.to_le_bytes());
}

fn put32(o: &mut Vec<u8>, v: u32) {
    o.extend_from_slice(&v.to_le_bytes());
}

fn put64(o: &mut Vec<u8>, v: u64) {
    o.extend_from_slice(&v.to_le_bytes());
}

fn name16(o: &mut Vec<u8>, name: &str) {
    let mut b = name.as_bytes().to_vec();
    b.resize(16, 0);
    o.extend_from_slice(&b);
}

#[allow(clippy::too_many_arguments)]
fn segment(o: &mut Vec<u8>, name: &str, vmaddr: u64, vmsize: u64, fileoff: u64, filesize: u64, prot: u32, nsects: u32) {
    put32(o, 0x19); // LC_SEGMENT_64
    put32(o, 72 + 80 * nsects);
    name16(o, name);
    put64(o, vmaddr);
    put64(o, vmsize);
    put64(o, fileoff);
    put64(o, filesize);
    put32(o, prot);
    put32(o, prot);
    put32(o, nsects);
    put32(o, 0);
}

#[allow(clippy::too_many_arguments)]
fn section(o: &mut Vec<u8>, name: &str, seg: &str, addr: u64, size: u64, offset: u32, align: u32, flags: u32) {
    name16(o, name);
    name16(o, seg);
    put64(o, addr);
    put64(o, size);
    put32(o, offset);
    put32(o, align);
    put32(o, 0);
    put32(o, 0);
    put32(o, flags);
    put32(o, 0);
    put32(o, 0);
    put32(o, 0);
}

/// The dylib that provides a library: `c` (the default) and `m` are libSystem.
pub fn dylib(lib: &str) -> String {
    match lib {
        "c" | "m" | "System" => "/usr/lib/libSystem.B.dylib".into(),
        l if l.starts_with('/') => l.to_string(),
        l if l.contains(".dylib") => format!("/usr/lib/{l}"),
        l => format!("/usr/lib/lib{l}.dylib"),
    }
}

fn cmd_size(path: &str) -> usize {
    (24 + path.len() + 1).next_multiple_of(8)
}

/// Link code into a Mach-O executable. `imports` are (library, function) per
/// import symbol; relocations refer to them or to the data section. With `debug`, the
/// image also has the functions as local symbols and the DWARF sections (`dwarf::sections`,
/// without frames: the AArch64 frames are the translation's) in a `__DWARF` segment before
/// `__LINKEDIT`, which is not loaded.
pub fn link(code: &[u8], entry: usize, relocs: &[Reloc], data_size: u32, imports: &[(String, String)], debug: Option<&crate::dwarf::Debug>) -> Result<Vec<u8>, String> {
    let mut dylibs: Vec<String> = vec![];
    for (lib, _) in imports {
        let d = dylib(lib);
        if !dylibs.contains(&d) {
            dylibs.push(d);
        }
    }
    let dwarf_names = [".debug_abbrev", ".debug_info", ".debug_line", ".debug_str"];
    let dwarf_cmd = if debug.is_some() { 72 + 80 * dwarf_names.len() } else { 0 };
    let ncmds = 11 + dylibs.len() as u32 + u32::from(debug.is_some());
    let sizeofcmds = 72 + 152 + 232 + dwarf_cmd + 72 + 16 + 24 + 80 + 32 + 24 + 24 + 16 + dylibs.iter().map(|d| cmd_size(d)).sum::<usize>();
    let code_off = (HEADER + sizeofcmds).next_multiple_of(0x1000);
    let text_size = ((code_off + code.len()) as u64).next_multiple_of(PAGE);
    // __DATA: the import slots, then the runtime state on a cache line.
    let got_size = 8 * imports.len() as u64;
    let data_off = got_size.next_multiple_of(64);
    let data_vm = BASE + text_size;
    let data_vmsize = (data_off + data_size.max(8) as u64).next_multiple_of(PAGE);
    let data_filesize = got_size.next_multiple_of(PAGE);
    // __DWARF: the sections one after the other, 8-aligned.
    let dwarf_off = text_size + data_filesize;
    let mut dwarf = vec![];
    let mut dwarf_at = vec![];
    if let Some(d) = debug {
        for (_, data) in crate::dwarf::sections(d, BASE + code_off as u64, code.len() as u64, false) {
            while dwarf.len() % 8 != 0 {
                dwarf.push(0);
            }
            dwarf_at.push((dwarf.len() as u64, data.len() as u64));
            dwarf.extend(data);
        }
    }
    let dwarf_size = (dwarf.len() as u64).next_multiple_of(PAGE);
    let link_off = dwarf_off + dwarf_size;

    // Resolve relocations: everything is PC-relative within the image.
    let mut code = code.to_vec();
    for r in relocs {
        let target = if r.sym >= DATA_SYM {
            if r.sym - DATA_SYM >= data_size.max(8) {
                return Err(format!("relocation to data offset {} past the data", r.sym - DATA_SYM));
            }
            data_vm + data_off + (r.sym - DATA_SYM) as u64
        } else if (r.sym as usize) < imports.len() {
            data_vm + 8 * r.sym as u64
        } else {
            return Err(format!("unknown import symbol {}", r.sym));
        };
        let target = (target as i64 + r.addend) as u64;
        let p = BASE + (code_off + r.offset) as u64;
        let w = u32::from_le_bytes(code[r.offset..r.offset + 4].try_into().unwrap());
        let w = match r.kind {
            RelocKind::Page21 => {
                let pages = (target >> 12) as i64 - (p >> 12) as i64;
                w | crate::a64::adr(true, 0, pages) & 0x7FFF_FFFF
            }
            RelocKind::PageOff12 => {
                // A load or store scales the offset by its access size; `add` does not.
                let shift = if w & 0x3B00_0000 == 0x3900_0000 { w >> 30 } else { 0 };
                let lo = target & 0xFFF;
                if lo % (1 << shift) != 0 {
                    return Err("misaligned page offset".into());
                }
                w | ((lo >> shift) as u32) << 10
            }
            _ => return Err("only AArch64 page relocations apply to Mach-O images".into()),
        };
        code[r.offset..r.offset + 4].copy_from_slice(&w.to_le_bytes());
    }

    // Chained fixups: one bind per import slot, chained within each 16 KiB page.
    let mut symbols = vec![0u8];
    let mut import_table = vec![];
    for (lib, name) in imports {
        let ordinal = dylibs.iter().position(|d| *d == dylib(lib)).unwrap() as u32 + 1;
        put32(&mut import_table, ordinal | (symbols.len() as u32) << 9);
        symbols.push(b'_');
        symbols.extend_from_slice(name.as_bytes());
        symbols.push(0);
    }
    let pages = got_size.div_ceil(PAGE).max(1) as usize;
    let mut fixups = vec![];
    let starts = 32u32;
    let seg_starts = 24u32; // after the count and four segment offsets, 8-aligned
    let seg_size = 22 + 2 * pages as u32;
    let imports_at = (starts + seg_starts + seg_size).next_multiple_of(4);
    let symbols_at = imports_at + import_table.len() as u32;
    put32(&mut fixups, 0);
    put32(&mut fixups, starts);
    put32(&mut fixups, imports_at);
    put32(&mut fixups, symbols_at);
    put32(&mut fixups, imports.len() as u32);
    put32(&mut fixups, 1); // DYLD_CHAINED_IMPORT
    put32(&mut fixups, 0);
    fixups.resize(starts as usize, 0);
    put32(&mut fixups, 4);
    for seg in 0..4 {
        put32(&mut fixups, if seg == 2 && !imports.is_empty() { seg_starts } else { 0 });
    }
    fixups.resize((starts + seg_starts) as usize, 0);
    put32(&mut fixups, seg_size);
    put16(&mut fixups, PAGE as u16);
    put16(&mut fixups, 6); // DYLD_CHAINED_PTR_64_OFFSET
    put64(&mut fixups, data_vm - BASE);
    put32(&mut fixups, 0);
    put16(&mut fixups, pages as u16);
    for p in 0..pages {
        put16(&mut fixups, if (p as u64) * PAGE < got_size { 0 } else { 0xFFFF });
    }
    fixups.resize(imports_at as usize, 0);
    fixups.extend_from_slice(&import_table);
    fixups.extend_from_slice(&symbols);
    while fixups.len() % 8 != 0 {
        fixups.push(0);
    }
    // The import slots: bind to import i, next slot 8 bytes on unless it starts a new page.
    let mut got = vec![];
    for i in 0..imports.len() as u64 {
        let last_in_page = i + 1 == imports.len() as u64 || (8 * (i + 1)) % PAGE == 0;
        let next = if last_in_page { 0 } else { 2 };
        put64(&mut got, 1 << 63 | next << 51 | i);
    }

    // __LINKEDIT: fixups, the symbols (with `debug`) and their names, then the signature.
    let mut nlist = vec![];
    let mut strings = vec![0u8; 8];
    if let Some(d) = debug {
        strings.truncate(1);
        for f in &d.funcs {
            put32(&mut nlist, strings.len() as u32);
            strings.extend_from_slice(f.name.as_bytes());
            strings.push(0);
            nlist.extend([0x0E, 1]); // N_SECT, local, in __text
            put16(&mut nlist, 0);
            put64(&mut nlist, BASE + (code_off + f.start as usize) as u64);
        }
        while strings.len() % 8 != 0 {
            strings.push(0);
        }
    }
    let nsyms = nlist.len() as u32 / 16;
    let fixups_off = link_off;
    let symbols_off = fixups_off + fixups.len() as u64;
    let strings_off = symbols_off + nlist.len() as u64;
    let sig_off = (strings_off + strings.len() as u64).next_multiple_of(16);
    let slots = sig_off.div_ceil(0x1000);
    let cd_size = 88 + IDENT.len() as u64 + 1 + 32 * slots;
    let sig_size = (20 + cd_size).next_multiple_of(16);
    let link_size = sig_off + sig_size - link_off;

    let mut o = Vec::with_capacity((sig_off + sig_size) as usize);
    put32(&mut o, 0xFEED_FACF);
    put32(&mut o, 0x0100_000C); // CPU_TYPE_ARM64
    put32(&mut o, 0);
    put32(&mut o, 2); // MH_EXECUTE
    put32(&mut o, ncmds);
    put32(&mut o, sizeofcmds as u32);
    put32(&mut o, 0x0020_0085); // NOUNDEFS | DYLDLINK | TWOLEVEL | PIE
    put32(&mut o, 0);
    segment(&mut o, "__PAGEZERO", 0, BASE, 0, 0, 0, 0);
    segment(&mut o, "__TEXT", BASE, text_size, 0, text_size, 5, 1);
    section(&mut o, "__text", "__TEXT", BASE + code_off as u64, code.len() as u64, code_off as u32, 4, 0x8000_0400);
    segment(&mut o, "__DATA", data_vm, data_vmsize, text_size, data_filesize, 3, 2);
    section(&mut o, "__got", "__DATA", data_vm, got_size, text_size as u32, 3, 0);
    section(&mut o, "__bss", "__DATA", data_vm + data_off, data_size.max(8) as u64, 0, 6, 1);
    let mut link_vm = data_vm + data_vmsize;
    if debug.is_some() {
        segment(&mut o, "__DWARF", link_vm, dwarf_size, dwarf_off, dwarf_size, 0, dwarf_names.len() as u32);
        for (name, &(at, size)) in dwarf_names.iter().zip(&dwarf_at) {
            section(&mut o, &format!("__{}", &name[1..]), "__DWARF", link_vm + at, size, (dwarf_off + at) as u32, 0, 0x0200_0000);
        }
        link_vm += dwarf_size;
    }
    segment(&mut o, "__LINKEDIT", link_vm, link_size.next_multiple_of(PAGE), link_off, link_size, 1, 0);
    put32(&mut o, 0x8000_0034); // LC_DYLD_CHAINED_FIXUPS
    put32(&mut o, 16);
    put32(&mut o, fixups_off as u32);
    put32(&mut o, fixups.len() as u32);
    put32(&mut o, 2); // LC_SYMTAB
    put32(&mut o, 24);
    put32(&mut o, if nsyms > 0 { symbols_off as u32 } else { 0 });
    put32(&mut o, nsyms);
    put32(&mut o, strings_off as u32);
    put32(&mut o, strings.len() as u32);
    put32(&mut o, 0xB); // LC_DYSYMTAB: the symbols are local
    put32(&mut o, 80);
    for x in [0, nsyms, nsyms, 0, nsyms, 0] {
        put32(&mut o, x);
    }
    o.resize(o.len() + 48, 0);
    put32(&mut o, 0xE); // LC_LOAD_DYLINKER
    put32(&mut o, 32);
    put32(&mut o, 12);
    let mut dyld = b"/usr/lib/dyld".to_vec();
    dyld.resize(20, 0);
    o.extend_from_slice(&dyld);
    put32(&mut o, 0x32); // LC_BUILD_VERSION: macOS 11.0
    put32(&mut o, 24);
    put32(&mut o, 1);
    put32(&mut o, 0x000B_0000);
    put32(&mut o, 0x000B_0000);
    put32(&mut o, 0);
    put32(&mut o, 0x8000_0028); // LC_MAIN
    put32(&mut o, 24);
    put64(&mut o, (code_off + entry) as u64);
    put64(&mut o, 0);
    for d in &dylibs {
        put32(&mut o, 0xC); // LC_LOAD_DYLIB
        put32(&mut o, cmd_size(d) as u32);
        put32(&mut o, 24);
        put32(&mut o, 2);
        put32(&mut o, 0x1_0000);
        put32(&mut o, 0x1_0000);
        let mut p = d.as_bytes().to_vec();
        p.resize(cmd_size(d) - 24, 0);
        o.extend_from_slice(&p);
    }
    put32(&mut o, 0x1D); // LC_CODE_SIGNATURE
    put32(&mut o, 16);
    put32(&mut o, sig_off as u32);
    put32(&mut o, sig_size as u32);
    assert_eq!(o.len(), HEADER + sizeofcmds);
    o.resize(code_off, 0);
    o.extend_from_slice(&code);
    o.resize(text_size as usize, 0);
    o.extend_from_slice(&got);
    o.resize(dwarf_off as usize, 0);
    o.extend_from_slice(&dwarf);
    o.resize(link_off as usize, 0);
    o.extend_from_slice(&fixups);
    o.extend_from_slice(&nlist);
    o.extend_from_slice(&strings);
    o.resize(sig_off as usize, 0);

    // The signature (big-endian): a SuperBlob holding one CodeDirectory.
    let be32 = |o: &mut Vec<u8>, v: u32| o.extend_from_slice(&v.to_be_bytes());
    let mut s = vec![];
    be32(&mut s, 0xFADE_0CC0);
    be32(&mut s, (20 + cd_size) as u32);
    be32(&mut s, 1);
    be32(&mut s, 0); // CSSLOT_CODEDIRECTORY
    be32(&mut s, 20);
    be32(&mut s, 0xFADE_0C02);
    be32(&mut s, cd_size as u32);
    be32(&mut s, 0x20400);
    be32(&mut s, 0x20002); // adhoc | linker-signed
    be32(&mut s, 88 + IDENT.len() as u32 + 1); // hash offset
    be32(&mut s, 88); // identifier offset
    be32(&mut s, 0); // special slots
    be32(&mut s, slots as u32);
    be32(&mut s, sig_off as u32); // code limit
    s.extend_from_slice(&[32, 2, 0, 12]); // SHA-256, 4 KiB pages
    be32(&mut s, 0);
    s.resize(s.len() + 20, 0); // scatter, team, spare, 64-bit code limit
    s.extend_from_slice(&0u64.to_be_bytes()); // executable segment: __TEXT
    s.extend_from_slice(&text_size.to_be_bytes());
    s.extend_from_slice(&1u64.to_be_bytes()); // CS_EXECSEG_MAIN_BINARY
    s.extend_from_slice(IDENT.as_bytes());
    s.push(0);
    for page in o.chunks(0x1000) {
        s.extend_from_slice(&crate::lock::sha256(page));
    }
    s.resize(sig_size as usize, 0);
    o.extend_from_slice(&s);
    Ok(o)
}

/// Compile a program into a macOS AArch64 executable.
pub fn build_macho(prog: &crate::sir::Program, cx: &mut crate::tyctx::TyCtx, opts: crate::runtime::RuntimeOptions) -> Result<Vec<u8>, Vec<String>> {
    let native = crate::codegen::compile(prog, cx, crate::codegen::Target::MacOS, opts)?;
    let entry = native.asm.label_pos(native.entry.expect("macOS target has an entry")).unwrap();
    let mut imports: Vec<(String, String)> = crate::runtime::MACOS_IMPORTS.iter().map(|n| ("c".to_string(), n.to_string())).collect();
    imports.extend(native.imports.iter().cloned());
    link(&native.asm.code, entry, &native.asm.relocs, native.data_size, &imports, opts.debug.then_some(&native.debug)).map_err(|e| vec![e])
}
