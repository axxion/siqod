//! PE32+ (Windows x64) executable writer.
//!
//! Layout: headers, `.text` (code and read-only data), `.idata` (import
//! directory, lookup and address tables), `.data` (zero-initialized runtime
//! state), `.reloc` (an empty base-relocation
//! block: the code is position independent, so the image supports ASLR without
//! fixups). Timestamps are zero so identical input yields identical output.

use crate::x64::{DATA_SYM, RelocKind, Reloc};

const IMAGE_BASE: u64 = 0x1_4000_0000;
const SECTION_ALIGN: u32 = 0x1000;
const FILE_ALIGN: u32 = 0x200;

fn align(v: u32, a: u32) -> u32 {
    v.div_ceil(a) * a
}

struct Out(Vec<u8>);

impl Out {
    fn u8(&mut self, v: u8) {
        self.0.push(v);
    }
    fn u16(&mut self, v: u16) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    fn u32(&mut self, v: u32) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    fn u64(&mut self, v: u64) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    fn pad_to(&mut self, n: usize) {
        self.0.resize(n, 0);
    }
}

pub struct Image<'a> {
    pub code: &'a [u8],
    pub relocs: &'a [Reloc],
    pub entry: usize,
    /// DLL name and the functions imported from it; relocation symbol `i`
    /// refers to the `i`-th function across all DLLs, in order.
    pub imports: &'a [(&'a str, Vec<&'a str>)],
    /// Size of the zero-initialized writable data section.
    pub data_size: u32,
}

/// Link into a PE32+ console executable.
pub fn link(img: &Image) -> Result<Vec<u8>, String> {
    let headers_size = align(0x40 + 4 + 20 + 240 + 4 * 40, FILE_ALIGN);
    let text_rva = SECTION_ALIGN;
    let text_size = img.code.len() as u32;
    let idata_rva = align(text_rva + text_size.max(1), SECTION_ALIGN);

    // .idata contents, built relative to idata_rva.
    let ndll = img.imports.len() as u32;
    let mut idata = Out(vec![]);
    let idt_size = (ndll + 1) * 20;
    // Lookup and address tables: one u64 per function plus a terminator, per DLL.
    let mut ilt_offs = vec![];
    let mut off = idt_size;
    for (_, funcs) in img.imports {
        ilt_offs.push(off);
        off += (funcs.len() as u32 + 1) * 8;
    }
    let iat_start = off;
    let mut iat_offs = vec![];
    for (_, funcs) in img.imports {
        iat_offs.push(off);
        off += (funcs.len() as u32 + 1) * 8;
    }
    let iat_size = off - iat_start;
    // Hint/name entries and DLL names.
    let mut names = Out(vec![]);
    let names_start = off;
    let mut fn_name_offs: Vec<Vec<u32>> = vec![];
    let mut dll_name_offs = vec![];
    for (dll, funcs) in img.imports {
        let mut v = vec![];
        for f in funcs {
            v.push(names_start + names.0.len() as u32);
            names.u16(0);
            names.0.extend_from_slice(f.as_bytes());
            names.u8(0);
            if names.0.len() % 2 == 1 {
                names.u8(0);
            }
        }
        fn_name_offs.push(v);
        dll_name_offs.push(names_start + names.0.len() as u32);
        names.0.extend_from_slice(dll.as_bytes());
        names.u8(0);
    }
    for d in 0..ndll as usize {
        idata.u32(idata_rva + ilt_offs[d]);
        idata.u32(0);
        idata.u32(0);
        idata.u32(idata_rva + dll_name_offs[d]);
        idata.u32(idata_rva + iat_offs[d]);
    }
    idata.pad_to(idt_size as usize);
    for _table in 0..2 {
        for d in 0..ndll as usize {
            for &n in &fn_name_offs[d] {
                idata.u64((idata_rva + n) as u64);
            }
            idata.u64(0);
        }
    }
    idata.0.extend_from_slice(&names.0);
    let idata_size = idata.0.len() as u32;

    // Symbol `i` -> RVA of its IAT slot.
    let mut sym_rva = vec![];
    for (d, (_, funcs)) in img.imports.iter().enumerate() {
        for k in 0..funcs.len() {
            sym_rva.push(idata_rva + iat_offs[d] + k as u32 * 8);
        }
    }

    let data_rva = align(idata_rva + idata_size, SECTION_ALIGN);
    let data_size = img.data_size.max(8);
    let reloc_rva = align(data_rva + data_size, SECTION_ALIGN);
    // One empty block: valid, and it tells the loader the image is relocatable.
    let reloc_data: Vec<u8> = [text_rva.to_le_bytes(), 8u32.to_le_bytes()].concat();
    let image_size = align(reloc_rva + reloc_data.len() as u32, SECTION_ALIGN);

    // Apply code relocations.
    let mut code = img.code.to_vec();
    for r in img.relocs {
        let target = if r.sym >= DATA_SYM {
            if r.sym - DATA_SYM >= data_size {
                return Err(format!("data offset {} is outside the data section", r.sym - DATA_SYM));
            }
            (data_rva + (r.sym - DATA_SYM)) as i64
        } else {
            *sym_rva.get(r.sym as usize).ok_or_else(|| format!("unknown import symbol {}", r.sym))? as i64
        };
        match r.kind {
            RelocKind::Rel32 => {
                let p = text_rva as i64 + r.offset as i64;
                let v = i32::try_from(target + r.addend - p).map_err(|_| "relocation out of range")?;
                code[r.offset..r.offset + 4].copy_from_slice(&v.to_le_bytes());
            }
            _ => return Err("absolute and AArch64 relocations do not apply to PE images".into()),
        }
    }

    let text_raw = align(text_size, FILE_ALIGN);
    let idata_raw = align(idata_size, FILE_ALIGN);
    // Zero-initialized: the loader fills the section, the file holds no bytes for it.
    let data_raw = 0;
    let reloc_raw = align(reloc_data.len() as u32, FILE_ALIGN);
    let text_ptr = headers_size;
    let idata_ptr = text_ptr + text_raw;
    let data_ptr = idata_ptr + idata_raw;
    let reloc_ptr = data_ptr + data_raw;

    let mut o = Out(Vec::with_capacity((reloc_ptr + reloc_raw) as usize));
    // DOS header: only `MZ` and the offset of the PE header matter.
    o.0.extend_from_slice(b"MZ");
    o.pad_to(0x3C);
    o.u32(0x40);
    o.pad_to(0x40);
    // COFF header.
    o.0.extend_from_slice(b"PE\0\0");
    o.u16(0x8664); // AMD64
    o.u16(4); // sections
    o.u32(0); // timestamp (reproducible)
    o.u32(0);
    o.u32(0);
    o.u16(240); // size of the optional header
    o.u16(0x0022); // executable, large address aware
    // Optional header (PE32+).
    o.u16(0x20B);
    o.u8(0);
    o.u8(1);
    o.u32(text_raw);
    o.u32(idata_raw + data_raw + reloc_raw);
    o.u32(align(data_size, FILE_ALIGN)); // uninitialized data
    o.u32(text_rva + img.entry as u32);
    o.u32(text_rva);
    o.u64(IMAGE_BASE);
    o.u32(SECTION_ALIGN);
    o.u32(FILE_ALIGN);
    o.u16(6); // OS version 6.0
    o.u16(0);
    o.u16(0);
    o.u16(0);
    o.u16(6); // subsystem version 6.0
    o.u16(0);
    o.u32(0);
    o.u32(image_size);
    o.u32(headers_size);
    o.u32(0); // checksum
    o.u16(3); // console subsystem
    o.u16(0x0020 | 0x0040 | 0x0100 | 0x8000); // high-entropy VA, dynamic base, NX, terminal-server aware
    o.u64(8 << 20); // stack reserve
    o.u64(64 << 10); // stack commit
    o.u64(1 << 20); // heap reserve
    o.u64(4 << 10); // heap commit
    o.u32(0);
    o.u32(16);
    let mut dirs = [(0u32, 0u32); 16];
    dirs[1] = (idata_rva, idt_size); // imports
    dirs[5] = (reloc_rva, reloc_data.len() as u32); // base relocations
    dirs[12] = (idata_rva + iat_start, iat_size); // import address table
    for (rva, size) in dirs {
        o.u32(rva);
        o.u32(size);
    }
    // Section headers.
    let section = |o: &mut Out, name: &[u8], vsize: u32, rva: u32, raw: u32, ptr: u32, flags: u32| {
        let mut n = [0u8; 8];
        n[..name.len()].copy_from_slice(name);
        o.0.extend_from_slice(&n);
        o.u32(vsize);
        o.u32(rva);
        o.u32(raw);
        o.u32(ptr);
        o.u32(0);
        o.u32(0);
        o.u16(0);
        o.u16(0);
        o.u32(flags);
    };
    section(&mut o, b".text", text_size, text_rva, text_raw, text_ptr, 0x6000_0020);
    section(&mut o, b".idata", idata_size, idata_rva, idata_raw, idata_ptr, 0xC000_0040);
    section(&mut o, b".data", data_size, data_rva, data_raw, 0, 0xC000_0080);
    section(&mut o, b".reloc", reloc_data.len() as u32, reloc_rva, reloc_raw, reloc_ptr, 0x4200_0040);
    o.pad_to(text_ptr as usize);
    o.0.extend_from_slice(&code);
    o.pad_to(idata_ptr as usize);
    o.0.extend_from_slice(&idata.0);
    o.pad_to(data_ptr as usize);
    o.pad_to(reloc_ptr as usize);
    o.0.extend_from_slice(&reloc_data);
    o.pad_to((reloc_ptr + reloc_raw) as usize);
    Ok(o.0)
}

/// Compile a program into a Windows executable.
pub fn build_exe(prog: &crate::sir::Program, cx: &mut crate::tyctx::TyCtx, opts: crate::runtime::RuntimeOptions) -> Result<Vec<u8>, Vec<String>> {
    let native = crate::codegen::compile(prog, cx, crate::codegen::Target::Windows, opts)?;
    let entry = native.asm.label_pos(native.entry.expect("windows target has an entry")).unwrap();
    let (imports, remap) = group_imports(&native.imports);
    let base = crate::runtime::WINDOWS_IMPORTS.len() as u32;
    let mut relocs = native.asm.relocs.clone();
    for r in &mut relocs {
        if r.sym >= base && r.sym < crate::x64::DATA_SYM {
            r.sym = remap[(r.sym - base) as usize];
        }
    }
    let imports: Vec<(&str, Vec<&str>)> = imports.iter().map(|(d, fs)| (d.as_str(), fs.iter().map(String::as_str).collect())).collect();
    link(&Image { code: &native.asm.code, relocs: &relocs, entry, imports: &imports, data_size: native.data_size }).map_err(|e| vec![e])
}

/// The DLL providing a library: `c` is the C runtime.
fn dll(lib: &str) -> String {
    let lib = lib.to_ascii_lowercase();
    match lib.as_str() {
        "c" => "msvcrt.dll".into(),
        l if l.ends_with(".dll") => lib,
        _ => format!("{lib}.dll"),
    }
}

/// Import table: kernel32 (the runtime's functions first), then the other
/// DLLs in order of first use. Returns the table and, for each foreign
/// function, its symbol index in it.
fn group_imports(foreign: &[(String, String)]) -> (Vec<(String, Vec<String>)>, Vec<u32>) {
    let mut table: Vec<(String, Vec<String>)> = vec![("kernel32.dll".into(), crate::runtime::WINDOWS_IMPORTS.iter().map(|s| s.to_string()).collect())];
    for (lib, name) in foreign {
        let d = dll(lib);
        match table.iter_mut().find(|(n, _)| *n == d) {
            Some((_, fs)) => {
                if !fs.contains(name) {
                    fs.push(name.clone());
                }
            }
            None => table.push((d, vec![name.clone()])),
        }
    }
    let remap = foreign
        .iter()
        .map(|(lib, name)| {
            let d = dll(lib);
            let mut index = 0;
            for (n, fs) in &table {
                if *n == d {
                    return index + fs.iter().position(|f| f == name).unwrap() as u32;
                }
                index += fs.len() as u32;
            }
            unreachable!()
        })
        .collect();
    (table, remap)
}
