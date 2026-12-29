//! `siq build --lib` (5.12w1 for Windows, 5.12w2 for Linux and macOS): a shared library made of the `@export(c)` functions of a program.
//! The image is checked as a loader reads it (headers, export table, base relocations, imports), then loaded and called by code that is
//! not Siqod: this test, which declares the loader's functions itself and calls the exports through `extern "C"` function types, as a C
//! program would (no C compiler is used or needed).
#![allow(dead_code)]

mod common;

use std::path::{Path, PathBuf};

fn u16_at(b: &[u8], at: usize) -> usize {
    u16::from_le_bytes([b[at], b[at + 1]]) as usize
}

fn u32_at(b: &[u8], at: usize) -> usize {
    u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]]) as usize
}

fn u64_at(b: &[u8], at: usize) -> u64 {
    u64::from_le_bytes(b[at..at + 8].try_into().unwrap())
}

struct Section {
    name: String,
    vsize: usize,
    rva: usize,
    raw: usize,
    ptr: usize,
    flags: usize,
}

/// A PE32+ image as the loader reads it.
struct Pe {
    bytes: Vec<u8>,
    machine: usize,
    sections: Vec<Section>,
    characteristics: usize,
    dll_characteristics: usize,
    entry: usize,
    base: u64,
    image_size: usize,
    dirs: Vec<(usize, usize)>,
}

fn parse(bytes: Vec<u8>) -> Pe {
    assert_eq!(&bytes[0..2], b"MZ");
    let pe = u32_at(&bytes, 60);
    assert_eq!(&bytes[pe..pe + 4], b"PE\0\0");
    let machine = u16_at(&bytes, pe + 4);
    let nsec = u16_at(&bytes, pe + 6);
    let opt_size = u16_at(&bytes, pe + 20);
    let characteristics = u16_at(&bytes, pe + 22);
    let opt = pe + 24;
    assert_eq!(u16_at(&bytes, opt), 0x20b, "PE32+");
    let entry = u32_at(&bytes, opt + 16);
    let base = u64_at(&bytes, opt + 24);
    let image_size = u32_at(&bytes, opt + 56);
    let dll_characteristics = u16_at(&bytes, opt + 70);
    let ndirs = u32_at(&bytes, opt + 108);
    let dirs = (0..ndirs).map(|k| (u32_at(&bytes, opt + 112 + 8 * k), u32_at(&bytes, opt + 116 + 8 * k))).collect();
    let mut sections = vec![];
    for k in 0..nsec {
        let s = opt + opt_size + 40 * k;
        let name = String::from_utf8_lossy(&bytes[s..s + 8]).trim_end_matches('\0').to_string();
        sections.push(Section { name, vsize: u32_at(&bytes, s + 8), rva: u32_at(&bytes, s + 12), raw: u32_at(&bytes, s + 16), ptr: u32_at(&bytes, s + 20), flags: u32_at(&bytes, s + 36) });
    }
    Pe { bytes, machine, sections, characteristics, dll_characteristics, entry, base, image_size, dirs }
}

impl Pe {
    fn section_of(&self, rva: usize) -> &Section {
        self.sections.iter().find(|s| rva >= s.rva && rva < s.rva + s.vsize.max(1)).unwrap_or_else(|| panic!("rva {rva:#x} is in no section"))
    }

    fn file_at(&self, rva: usize) -> usize {
        let s = self.section_of(rva);
        assert!(rva - s.rva < s.raw, "rva {rva:#x} is in the zero part of {}", s.name);
        s.ptr + (rva - s.rva)
    }

    fn cstr(&self, rva: usize) -> String {
        let at = self.file_at(rva);
        let end = self.bytes[at..].iter().position(|&c| c == 0).unwrap();
        String::from_utf8(self.bytes[at..at + end].to_vec()).unwrap()
    }

    /// (name, ordinal, rva of the function), read from the export directory the way `GetProcAddress` does.
    fn exports(&self) -> (String, Vec<(String, usize, usize)>) {
        let (rva, size) = self.dirs[0];
        assert!(rva != 0 && size >= 40, "no export directory");
        let d = self.file_at(rva);
        let b = &self.bytes;
        let (name, base, nfuncs, nnames) = (self.cstr(u32_at(b, d + 12)), u32_at(b, d + 16), u32_at(b, d + 20), u32_at(b, d + 24));
        let (funcs, names, ords) = (self.file_at(u32_at(b, d + 28)), self.file_at(u32_at(b, d + 32)), self.file_at(u32_at(b, d + 36)));
        assert_eq!(base, 1);
        let mut out = vec![];
        for k in 0..nnames {
            let ord = u16_at(b, ords + 2 * k);
            assert!(ord < nfuncs);
            out.push((self.cstr(u32_at(b, names + 4 * k)), base + ord, u32_at(b, funcs + 4 * ord)));
        }
        (name, out)
    }

    /// The names imported, by DLL.
    fn imports(&self) -> Vec<(String, Vec<String>)> {
        let (rva, _) = self.dirs[1];
        let mut at = self.file_at(rva);
        let mut out = vec![];
        loop {
            let (lookup, name, _addr) = (u32_at(&self.bytes, at), u32_at(&self.bytes, at + 12), u32_at(&self.bytes, at + 16));
            if name == 0 {
                break;
            }
            let mut fns = vec![];
            let mut t = self.file_at(lookup);
            while u64_at(&self.bytes, t) != 0 {
                fns.push(self.cstr(u64_at(&self.bytes, t) as usize + 2));
                t += 8;
            }
            out.push((self.cstr(name), fns));
            at += 20;
        }
        out
    }

    /// The positions (RVAs) the base relocations name, with the type of each; every block is a multiple of 4 bytes and inside the directory.
    fn relocations(&self) -> Vec<(usize, usize)> {
        let (rva, size) = self.dirs[5];
        let mut out = vec![];
        if rva == 0 {
            return out;
        }
        let at = self.file_at(rva);
        let mut k = 0;
        while k < size {
            let (page, block) = (u32_at(&self.bytes, at + k), u32_at(&self.bytes, at + k + 4));
            assert!(block >= 8 && block % 4 == 0 && k + block <= size, "block of {block} bytes at {k} of {size}");
            for e in 0..(block - 8) / 2 {
                let v = u16_at(&self.bytes, at + k + 8 + 2 * e);
                if v >> 12 != 0 {
                    out.push((page + (v & 0xfff), v >> 12));
                }
            }
            k += block;
        }
        out
    }
}

const NAMES: &[&str] = &[
    "add_i32", "checked_add", "compare", "deep", "divide", "dot", "fact", "fill", "flip", "half", "make_buffer", "mixed", "narrow", "next_char", "release", "scale", "squares_total", "stretch", "sum10",
    "sum6", "swap", "three", "wide",
];

fn mathlib() -> PathBuf {
    common::root().join("compiler/tests/dll/mathlib.sq")
}

/// The DLL of `mathlib.sq`, built for Windows (`target`, on any host), once for the tests that only read it.
fn windows_dll(target: &str) -> Vec<u8> {
    let dir = common::scratch("dll-image");
    let o = common::siq_in(&dir, &["build", &mathlib().to_string_lossy(), "--target", target, "--lib", "-o", "mathlib.dll"]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    let bytes = std::fs::read(dir.join("mathlib.dll")).unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    bytes
}

/// The headers of the DLL are what a loader needs, and the export table is a table `GetProcAddress` can search.
#[test]
fn a_dll_has_the_headers_and_the_export_table_of_a_library() {
    for (target, machine) in [("windows", 0x8664), ("windows-arm64", 0xAA64)] {
        check_dll(target, machine);
    }
}

fn check_dll(target: &str, machine: usize) {
    let bytes = windows_dll(target);
    let again = windows_dll(target);
    assert!(bytes == again, "two builds differ");
    let pe = parse(bytes);
    assert_eq!(pe.machine, machine, "{target}");
    assert_eq!(pe.characteristics & 0x2000, 0x2000, "IMAGE_FILE_DLL");
    assert_eq!(pe.characteristics & 0x0002, 0x0002, "an executable image");
    assert_eq!(pe.characteristics & 0x0020, 0x0020, "addresses above 2 GiB");
    assert_eq!(pe.dll_characteristics & 0x0040, 0x0040, "dynamic base: the loader may move the image");
    assert_eq!(pe.dll_characteristics & 0x0100, 0x0100, "no execute of data");
    assert_eq!(pe.dll_characteristics & 0x8000, 0, "terminal server aware is for programs");
    assert_eq!(pe.base, 0x1_8000_0000, "the base of a DLL");
    let names: Vec<&str> = pe.sections.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, [".text", ".idata", ".edata", ".data", ".reloc"], "no manifest: it is for a program");
    let mut last = 0;
    for s in &pe.sections {
        assert!(s.rva % 4096 == 0 && s.rva >= last, "{}: rva {:#x}", s.name, s.rva);
        assert!(s.raw % 512 == 0 && s.ptr % 512 == 0, "{}: raw {:#x} at {:#x}", s.name, s.raw, s.ptr);
        assert!(s.ptr + s.raw <= pe.bytes.len() || s.raw == 0, "{} is cut", s.name);
        last = s.rva + s.vsize.max(1);
    }
    assert!(pe.image_size >= last && pe.image_size % 4096 == 0);
    let text = &pe.sections[0];
    assert_eq!(text.flags & 0x2000_0020, 0x2000_0020, "code that may be executed");
    assert!(pe.entry >= text.rva && pe.entry < text.rva + text.vsize, "DllMain is in the code");
    let (dll_name, exports) = pe.exports();
    assert_eq!(dll_name, "mathlib.dll");
    let mut want: Vec<&str> = NAMES.to_vec();
    want.extend(["siq_live_objects", "siq_trap_count", "siq_trap_message"]);
    want.sort();
    let got: Vec<&str> = exports.iter().map(|e| e.0.as_str()).collect();
    assert_eq!(got, want, "the names in byte order: the loader searches them in two");
    for (k, e) in exports.iter().enumerate() {
        assert_eq!(e.1, k + 1, "ordinals follow the order of the names");
        assert!(e.2 >= text.rva && e.2 < text.rva + text.vsize, "{} is outside the code", e.0);
    }
    let (rva, size) = pe.dirs[0];
    let edata = pe.section_of(rva);
    assert_eq!(edata.name, ".edata");
    assert!(rva + size <= edata.rva + edata.vsize);
    assert_eq!(pe.imports(), vec![("kernel32.dll".to_string(), pe.imports()[0].1.clone())], "kernel32 only");
    assert!(pe.imports()[0].1.contains(&"VirtualAlloc".to_string()));
    assert_eq!(pe.dirs[2], (0, 0), "no resources");
    // The code is position independent: nothing is recorded, and the table is the one empty block that says the image may move.
    assert!(pe.relocations().is_empty());
    assert!(pe.dirs[5].0 != 0 && pe.dirs[5].1 == 8);
}

/// The base relocations are real: a DLL linked from code that holds an absolute address (`siq selfcheck-pe`, the code of the language has none)
/// names the place in `.reloc`, with the encoding of a loader's blocks.
#[test]
fn the_base_relocations_name_every_absolute_address() {
    let dir = common::scratch("dll-reloc");
    let o = common::siq_in(&dir, &["selfcheck-pe", "check.dll"]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    let lines: Vec<&str> = o.stdout.lines().collect();
    assert_eq!(lines[1], "one 12 bytes: page 4096, block 12, entry 40968, padding 0");
    assert_eq!(lines[2], "three 24 bytes: page 4096, block 12, entries 40968 40976, then page 8192, block 12, entry 40964");
    assert_eq!(lines[3], "none 8 bytes: page 4096, block 8");
    let pe = parse(std::fs::read(dir.join("check.dll")).unwrap());
    let data = pe.sections.iter().find(|s| s.name == ".data").unwrap().rva;
    let text = pe.sections[0].rva;
    assert_eq!(pe.relocations(), vec![(text + 8, 10)], "one DIR64 at the slot");
    // The slot holds the address the image would have at its base: the data's place and the addend.
    assert_eq!(u64_at(&pe.bytes, pe.file_at(text + 8)), pe.base + data as u64 + 16);
    let (_, exports) = pe.exports();
    assert_eq!(exports.iter().map(|e| e.0.as_str()).collect::<Vec<_>>(), ["entry", "slot"]);
    let _ = std::fs::remove_dir_all(&dir);
}

/// The ELF hash of `DT_HASH`, written out here as the System V ABI gives it (not shared with the compiler).
fn elf_hash(name: &str) -> u32 {
    let mut h: u32 = 0;
    for c in name.bytes() {
        h = (h << 4).wrapping_add(c as u32);
        let g = h & 0xf000_0000;
        if g != 0 {
            h ^= g >> 24;
        }
        h &= !g;
    }
    h
}

/// A shared object for Linux as the loader of glibc reads it: `ET_DYN`, the program headers, `PT_DYNAMIC`, and the exported names found through `DT_HASH` the way
/// `dlsym` finds them (a bucket, then the chain), each a function of the code segment; the soname, the initial and final functions.
#[test]
fn a_shared_object_has_the_tables_the_loader_searches() {
    for (target, machine, page) in [("linux", 62, 4096), ("linux-arm64", 183, 65536)] {
        check_shared_object(target, machine, page);
    }
}

fn check_shared_object(target: &str, machine: usize, page: u64) {
    let dir = common::scratch("so-image");
    let o = common::siq_in(&dir, &["build", &mathlib().to_string_lossy(), "--target", target, "--lib", "-o", "libmath.so"]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    let b = std::fs::read(dir.join("libmath.so")).unwrap();
    let again = {
        let o = common::siq_in(&dir, &["build", &mathlib().to_string_lossy(), "--target", target, "--lib", "-o", "libmath.so"]);
        assert_eq!(o.status, 0);
        std::fs::read(dir.join("libmath.so")).unwrap()
    };
    assert!(b == again, "two builds differ");
    assert_eq!(&b[0..4], b"\x7fELF");
    assert_eq!((b[4], b[5], b[7]), (2, 1, 0), "64-bit, little-endian, System V");
    assert_eq!(u16_at(&b, 16), 3, "ET_DYN");
    assert_eq!(u16_at(&b, 18), machine, "{target}: machine");
    assert_eq!(u64_at(&b, 24), 0, "no entry point: a library");
    let phoff = u64_at(&b, 32) as usize;
    let (phentsize, phnum) = (u16_at(&b, 54), u16_at(&b, 56));
    let mut loads = vec![];
    let mut dynamic = None;
    let mut stack = None;
    for k in 0..phnum {
        let h = phoff + k * phentsize;
        let (kind, flags, off, vaddr, filesz, memsz, align) = (u32_at(&b, h), u32_at(&b, h + 4), u64_at(&b, h + 8), u64_at(&b, h + 16), u64_at(&b, h + 32), u64_at(&b, h + 40), u64_at(&b, h + 48));
        match kind {
            1 => {
                assert!(memsz >= filesz && off + filesz <= b.len() as u64);
                assert_eq!(off % align, vaddr % align, "file offset and address agree modulo the page");
                assert_eq!(align, page, "{target}: the largest page of the kernels of the target");
                loads.push((flags, vaddr, memsz, off));
            }
            2 => dynamic = Some((off as usize, filesz as usize)),
            0x6474e551 => stack = Some(flags),
            other => panic!("program header of kind {other:#x}"),
        }
    }
    assert_eq!(loads.len(), 2);
    assert_eq!(loads[0].0, 5, "read and execute");
    assert_eq!(loads[1].0, 6, "read and write");
    assert!(loads[1].1 / page > (loads[0].1 + loads[0].2 - 1) / page, "{target}: the two segments share no page");
    assert_eq!(stack, Some(6), "the stack is not executable");
    let (doff, dsize) = dynamic.unwrap();
    let mut tags = std::collections::HashMap::new();
    let mut k = 0;
    loop {
        let (tag, val) = (u64_at(&b, doff + k), u64_at(&b, doff + k + 8));
        if tag == 0 {
            break;
        }
        tags.insert(tag, val as usize);
        k += 16;
        assert!(k < dsize);
    }
    let (hash, strtab, symtab, strsz) = (tags[&4], tags[&5], tags[&6], tags[&10]);
    assert_eq!(tags[&11], 24, "DT_SYMENT");
    assert_eq!(tags[&8], 0, "no relocations: the library imports nothing");
    assert!(!tags.contains_key(&1), "no DT_NEEDED: raw system calls, no C library");
    let cstr = |at: usize| -> String {
        let e = b[at..].iter().position(|&c| c == 0).unwrap();
        String::from_utf8(b[at..at + e].to_vec()).unwrap()
    };
    assert_eq!(cstr(strtab + tags[&14]), "libmath.so", "DT_SONAME");
    let (nbucket, nchain) = (u32_at(&b, hash), u32_at(&b, hash + 4));
    let lookup = |name: &str| -> Option<usize> {
        let mut i = u32_at(&b, hash + 8 + 4 * (elf_hash(name) as usize % nbucket));
        while i != 0 {
            assert!(i < nchain);
            let sym = symtab + 24 * i;
            if cstr(strtab + u32_at(&b, sym)) == name {
                assert_eq!(b[sym + 4], 0x12, "a global function");
                assert_eq!(u16_at(&b, sym + 6), 5, ".text");
                return Some(u64_at(&b, sym + 8) as usize);
            }
            i = u32_at(&b, hash + 8 + 4 * nbucket + 4 * i);
        }
        None
    };
    assert!(strtab + strsz <= b.len());
    for name in NAMES.iter().chain(&["siq_live_objects", "siq_trap_count", "siq_trap_message"]) {
        let at = lookup(name).unwrap_or_else(|| panic!("`{name}` is not found through DT_HASH"));
        assert!(at >= loads[0].1 as usize && at < loads[0].1 as usize + loads[0].2 as usize, "{name} is outside the code segment");
    }
    assert_eq!((lookup("no_such_function"), lookup("main")), (None, None));
    let (init, fini) = (tags[&12], tags[&13]);
    assert!(init != fini && init < loads[0].2 as usize && fini < loads[0].2 as usize);
    let _ = std::fs::remove_dir_all(&dir);
}

fn uleb_at(b: &[u8], at: &mut usize) -> usize {
    let (mut v, mut shift) = (0usize, 0);
    loop {
        let c = b[*at];
        *at += 1;
        v |= ((c & 0x7f) as usize) << shift;
        if c & 0x80 == 0 {
            return v;
        }
        shift += 7;
    }
}

/// The names in an export trie (dyld's format: terminal size, terminal information, children as edge text and offset), with the address of each.
fn trie_names(b: &[u8], base: usize, size: usize) -> Vec<(String, usize)> {
    fn walk(b: &[u8], base: usize, size: usize, node: usize, prefix: &str, out: &mut Vec<(String, usize)>) {
        assert!(node < size, "node {node} is outside the trie of {size} bytes");
        let mut at = base + node;
        let terminal = uleb_at(b, &mut at);
        if terminal > 0 {
            let mut t = at;
            let flags = uleb_at(b, &mut t);
            assert_eq!(flags, 0, "a regular symbol");
            out.push((prefix.to_string(), uleb_at(b, &mut t)));
        }
        at += terminal;
        let children = b[at] as usize;
        at += 1;
        for _ in 0..children {
            let e = b[at..].iter().position(|&c| c == 0).unwrap();
            let edge = String::from_utf8(b[at..at + e].to_vec()).unwrap();
            at += e + 1;
            let child = uleb_at(b, &mut at);
            walk(b, base, size, child, &format!("{prefix}{edge}"), out);
        }
    }
    let mut out = vec![];
    walk(b, base, size, 0, "", &mut out);
    out
}

/// A dynamic library for macOS as dyld reads it: `MH_DYLIB` with no `__PAGEZERO` and no `LC_MAIN`, `LC_ID_DYLIB`, the chained fixups, an export trie that names every
/// export with an underscore and an address inside `__text`, the same names in the symbol table as external symbols, and an ad-hoc signature that covers the file.
#[test]
fn a_dynamic_library_has_the_commands_and_the_export_trie_dyld_reads() {
    let dir = common::scratch("dylib-image");
    let o = common::siq_in(&dir, &["build", &mathlib().to_string_lossy(), "--target", "macos", "--lib", "-o", "libmath.dylib"]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    let b = std::fs::read(dir.join("libmath.dylib")).unwrap();
    let again = {
        let o = common::siq_in(&dir, &["build", &mathlib().to_string_lossy(), "--target", "macos", "--lib", "-o", "libmath.dylib"]);
        assert_eq!(o.status, 0);
        std::fs::read(dir.join("libmath.dylib")).unwrap()
    };
    assert!(b == again, "two builds differ");
    assert_eq!(u32_at(&b, 0), 0xfeedfacf, "64-bit Mach-O");
    assert_eq!(u32_at(&b, 4), 0x0100000c, "arm64");
    assert_eq!(u32_at(&b, 12), 6, "MH_DYLIB");
    let (ncmds, sizeofcmds, flags) = (u32_at(&b, 16), u32_at(&b, 20), u32_at(&b, 24));
    assert_eq!(flags & 0x200000, 0, "a library is not a position independent executable");
    assert_eq!(flags & 0x85, 0x85, "no undefined symbols, dyld links it, two-level names");
    let mut at = 32;
    let mut cmds = vec![];
    for _ in 0..ncmds {
        let (cmd, size) = (u32_at(&b, at), u32_at(&b, at + 4));
        assert!(size >= 8 && size % 8 == 0, "command {cmd:#x} of {size} bytes");
        cmds.push((cmd, at, size));
        at += size;
    }
    assert_eq!(at, 32 + sizeofcmds);
    let kinds: Vec<u32> = cmds.iter().map(|c| c.0 as u32).collect();
    assert!(!kinds.contains(&0x80000028), "no LC_MAIN");
    let segments: Vec<String> = cmds.iter().filter(|c| c.0 == 0x19).map(|c| String::from_utf8_lossy(&b[c.1 + 8..c.1 + 24]).trim_end_matches('\0').to_string()).collect();
    assert_eq!(segments, ["__TEXT", "__DATA", "__LINKEDIT"], "no __PAGEZERO");
    let text = cmds.iter().find(|c| c.0 == 0x19).unwrap();
    assert_eq!(u64_at(&b, text.1 + 24), 0, "the library is at address 0");
    let sect = text.1 + 72;
    let (text_addr, text_size) = (u64_at(&b, sect + 32) as usize, u64_at(&b, sect + 40) as usize);
    let id = cmds.iter().find(|c| c.0 == 0xd).expect("LC_ID_DYLIB");
    let name_at = id.1 + u32_at(&b, id.1 + 8);
    let e = b[name_at..].iter().position(|&c| c == 0).unwrap();
    assert_eq!(String::from_utf8_lossy(&b[name_at..name_at + e]), "libmath.dylib");
    let trie = cmds.iter().find(|c| c.0 as u32 == 0x80000033).expect("LC_DYLD_EXPORTS_TRIE");
    let (toff, tsize) = (u32_at(&b, trie.1 + 8), u32_at(&b, trie.1 + 12));
    let mut names = trie_names(&b, toff, tsize);
    names.sort();
    let mut want: Vec<String> = NAMES.iter().map(|n| format!("_{n}")).collect();
    want.extend(["_siq_live_objects", "_siq_trap_count", "_siq_trap_message"].map(String::from));
    want.sort();
    assert_eq!(names.iter().map(|n| n.0.clone()).collect::<Vec<_>>(), want);
    for (n, addr) in &names {
        assert!(*addr >= text_addr && *addr < text_addr + text_size && addr % 4 == 0, "{n} at {addr:#x} is outside __text");
    }
    // The symbol table has them as external symbols of section 1 at the same addresses.
    let sym = cmds.iter().find(|c| c.0 == 2).unwrap();
    let (symoff, nsyms, stroff) = (u32_at(&b, sym.1 + 8), u32_at(&b, sym.1 + 12), u32_at(&b, sym.1 + 16));
    let mut syms = vec![];
    for k in 0..nsyms {
        let s = symoff + 16 * k;
        assert_eq!((b[s + 4], b[s + 5]), (0x0f, 1), "N_EXT | N_SECT in section 1");
        let n = stroff + u32_at(&b, s);
        let e = b[n..].iter().position(|&c| c == 0).unwrap();
        syms.push((String::from_utf8_lossy(&b[n..n + e]).into_owned(), u64_at(&b, s + 8) as usize));
    }
    syms.sort();
    assert_eq!(syms, names);
    // The signature is the last thing in the file and holds a SHA-256 of every 4 KiB page before it (an ad-hoc one: Apple Silicon runs nothing else).
    let sig = cmds.iter().find(|c| c.0 == 0x1d).unwrap();
    let (soff, ssize) = (u32_at(&b, sig.1 + 8), u32_at(&b, sig.1 + 12));
    assert_eq!(soff + ssize, b.len());
    assert_eq!(&b[soff..soff + 4], &[0xfa, 0xde, 0x0c, 0xc0], "a SuperBlob");
    let _ = std::fs::remove_dir_all(&dir);
}

/// What `--lib` refuses, with the reason.
#[test]
fn a_library_is_refused_where_it_cannot_be_made() {
    let dir = common::scratch("dll-refuse");
    let lib = dir.join("lib.sq");
    std::fs::write(&lib, "@export(c)\npub fn one() -> Int {\n    1\n}\n").unwrap();
    let build = |args: &[&str]| {
        let mut a = vec!["build", "lib.sq"];
        a.extend_from_slice(args);
        common::siq_in(&dir, &a)
    };
    let o = build(&["--target", "windows", "--lib", "--check-leaks"]);
    assert_eq!(o.status, 1);
    assert!(o.stderr.contains("`--check-leaks` is for programs"), "{}", o.stderr);
    let o = build(&["--target", "wasm", "--lib"]);
    assert_eq!(o.status, 1);
    assert!(o.stderr.contains("`--lib` writes a shared library"), "{}", o.stderr);
    std::fs::write(&lib, "pub fn two() -> Int {\n    2\n}\n").unwrap();
    let o = build(&["--target", "windows", "--lib"]);
    assert_eq!(o.status, 1);
    assert!(o.stderr.contains("a library has no `@export(c)` function"), "{}", o.stderr);
    std::fs::write(&lib, "@export(c)\npub fn siq_trap_count() -> Int {\n    2\n}\n").unwrap();
    let o = build(&["--target", "windows", "--lib"]);
    assert_eq!(o.status, 1);
    assert!(o.stderr.contains("`siq_trap_count` is a name of the runtime of a library"), "{}", o.stderr);
    std::fs::write(&lib, "@export(c)\npub fn total(n: Int) -> Int !async {\n    let xs: List[Int] = [1, 2, 3]\n    n + xs.par_map(|x| x * x).sum()\n}\n").unwrap();
    let o = build(&["--target", "windows", "--lib"]);
    assert_eq!(o.status, 1);
    assert!(o.stderr.contains("a library cannot start threads"), "{}", o.stderr);
    // A program with `main` and a library with exports are two builds of the same text: `--lib` leaves `main` out.
    std::fs::write(&lib, "use std.io\n@export(c)\npub fn one() -> Int {\n    1\n}\npub fn main() !io {\n    io.print(\"x\")\n}\n").unwrap();
    let o = build(&["--target", "windows", "--lib", "-g", "-o", "both.dll"]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    assert!(dir.join("both.pdb").exists(), "-g writes the program database of a library too");
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(any(windows, unix))]
mod live {
    use super::*;
    use std::ffi::c_void;

    #[cfg(windows)]
    unsafe extern "system" {
        fn LoadLibraryA(name: *const u8) -> *mut c_void;
        fn GetProcAddress(module: *mut c_void, name: *const u8) -> *mut c_void;
        fn FreeLibrary(module: *mut c_void) -> i32;
        fn GetModuleHandleA(name: *const u8) -> *mut c_void;
    }

    #[cfg(unix)]
    #[link(name = "dl")]
    unsafe extern "C" {
        fn dlopen(name: *const u8, flags: i32) -> *mut c_void;
        fn dlsym(module: *mut c_void, name: *const u8) -> *mut c_void;
        fn dlclose(module: *mut c_void) -> i32;
    }

    /// RTLD_NOW, and RTLD_NOLOAD (does the process hold the library already?).
    #[cfg(unix)]
    const NOW: i32 = 2;
    #[cfg(all(unix, target_os = "macos"))]
    const NOLOAD: i32 = 0x10;
    #[cfg(all(unix, not(target_os = "macos")))]
    const NOLOAD: i32 = 4;

    unsafe extern "C" {
        fn qsort(base: *mut i64, n: usize, size: usize, compare: *const c_void);
    }

    pub struct Lib(pub *mut c_void);
    unsafe impl Send for Lib {}
    unsafe impl Sync for Lib {}

    impl Lib {
        pub fn open(path: &Path) -> Lib {
            let c = format!("{}\0", path.display());
            #[cfg(windows)]
            let h = unsafe { LoadLibraryA(c.as_ptr()) };
            #[cfg(unix)]
            let h = unsafe { dlopen(c.as_ptr(), NOW) };
            assert!(!h.is_null(), "loading {} failed", path.display());
            Lib(h)
        }

        /// The function `name` as a function type `F` (a pointer to the C entry).
        pub unsafe fn get<F: Copy>(&self, name: &str) -> F {
            let c = format!("{name}\0");
            #[cfg(windows)]
            let p = unsafe { GetProcAddress(self.0, c.as_ptr()) };
            #[cfg(unix)]
            let p = unsafe { dlsym(self.0, c.as_ptr()) };
            assert!(!p.is_null(), "{name} is not exported");
            assert_eq!(std::mem::size_of::<F>(), std::mem::size_of::<*mut c_void>());
            unsafe { std::mem::transmute_copy(&p) }
        }

        pub fn has(&self, name: &str) -> bool {
            let c = format!("{name}\0");
            #[cfg(windows)]
            let p = unsafe { GetProcAddress(self.0, c.as_ptr()) };
            #[cfg(unix)]
            let p = unsafe { dlsym(self.0, c.as_ptr()) };
            !p.is_null()
        }

        pub fn close(self) -> bool {
            #[cfg(windows)]
            return unsafe { FreeLibrary(self.0) != 0 };
            #[cfg(unix)]
            return unsafe { dlclose(self.0) == 0 };
        }
    }

    /// Is the library at `path` in the process?
    pub fn is_loaded(path: &Path) -> bool {
        #[cfg(windows)]
        {
            let c = format!("{}\0", path.file_name().unwrap().to_string_lossy());
            !unsafe { GetModuleHandleA(c.as_ptr()) }.is_null()
        }
        #[cfg(unix)]
        {
            let c = format!("{}\0", path.display());
            let h = unsafe { dlopen(c.as_ptr(), NOLOAD) };
            if !h.is_null() {
                unsafe { dlclose(h) };
            }
            !h.is_null()
        }
    }

    #[repr(C)]
    #[derive(Clone, Copy, Debug, PartialEq)]
    pub struct Vec2 {
        pub x: f64,
        pub y: f64,
    }

    #[repr(C)]
    #[derive(Clone, Copy, Debug, PartialEq)]
    pub struct Pair {
        pub a: i32,
        pub b: i32,
    }

    #[repr(C)]
    #[derive(Clone, Copy, Debug, PartialEq)]
    pub struct Big {
        pub a: i64,
        pub b: i64,
        pub c: i64,
    }

    pub fn build(tag: &str) -> (PathBuf, PathBuf) {
        let dir = common::scratch(tag);
        let name = format!("{tag}.{}", if cfg!(windows) { "dll" } else if cfg!(target_os = "macos") { "dylib" } else { "so" });
        let o = common::siq_in(&dir, &["build", &mathlib().to_string_lossy(), "--lib", "-o", &name]);
        assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
        let dll = dir.join(name);
        (dir, dll)
    }

    /// Every export, called with edge arguments through the C convention.
    pub fn call_everything(lib: &Lib) {
        unsafe {
            let add: extern "C" fn(i32, i32) -> i32 = lib.get("add_i32");
            assert_eq!((add(2, 3), add(i32::MIN, 0), add(-1, -1), add(i32::MAX, 0), add(i32::MIN + 1, -1)), (5, i32::MIN, -2, i32::MAX, i32::MIN));
            // Narrow arguments arrive in the low bits of a register whose upper bits are the caller's business: the library extends them as it must.
            let narrow: extern "C" fn(i64, i64, i64, i64) -> i64 = lib.get("narrow");
            let junk = 0x1234_5678_9abc_0000u64 as i64;
            assert_eq!(narrow(junk | 0xff, junk | 0xff, junk | 0xfffe, junk | 0xffff), -1_000_000 + 2_550_000 - 200 + 65535);
            assert_eq!(narrow(junk | 0x7f, junk, junk | 0xff80, junk), 127_000_000 - 12_800);
            let wide: extern "C" fn(u32, i64) -> i64 = lib.get("wide");
            assert_eq!((wide(u32::MAX, i64::MIN / 2), wide(0, i64::MAX)), (u32::MAX as i64 + i64::MIN / 2, i64::MAX));
            let flip: extern "C" fn(i64) -> i64 = lib.get("flip");
            assert_eq!(flip(junk | 1) & 0xff, 0);
            assert_eq!(flip(junk) & 0xff, 1);
            let next: extern "C" fn(u32) -> u32 = lib.get("next_char");
            assert_eq!((next('a' as u32), next(0x1F600), next(0x10FFFF)), ('b' as u32, 0x1F601, 0x10FFFF));
            let scale: extern "C" fn(f64, f64) -> f64 = lib.get("scale");
            assert_eq!((scale(1.5, 4.0), scale(-0.0, 3.0).is_sign_negative(), scale(f64::INFINITY, 0.5), scale(1e300, 1e10)), (6.0, true, f64::INFINITY, f64::INFINITY));
            assert!(scale(f64::NAN, 1.0).is_nan());
            let half: extern "C" fn(f32) -> f32 = lib.get("half");
            assert_eq!((half(3.0), half(f32::MAX)), (1.5, f32::MAX / 2.0));
            let sum6: extern "C" fn(i64, i64, i64, i64, i64, i64) -> i64 = lib.get("sum6");
            assert_eq!((sum6(1, 2, 3, 4, 5, 6), sum6(-1, -1, -1, -1, -1, -1)), (91, -21));
            let mixed: extern "C" fn(i64, f64, i64, f64, i64) -> f64 = lib.get("mixed");
            assert_eq!(mixed(1, 2.0, 3, 4.0, 5), 54321.0);
            let fact: extern "C" fn(i64) -> i64 = lib.get("fact");
            assert_eq!((fact(0), fact(1), fact(20)), (1, 1, 2432902008176640000));
            let sum10: extern "C" fn(i64, i64, i64, i64, i64, i64, i64, i64, i64, i64) -> i64 = lib.get("sum10");
            assert_eq!(sum10(1, 2, 3, 4, 5, 6, 7, 8, 9, 10), 385);
            let three: extern "C" fn(i64) -> Big = lib.get("three");
            assert_eq!(three(7), Big { a: 7, b: 14, c: 21 });
            let stretch: extern "C" fn(Vec2, f64) -> Vec2 = lib.get("stretch");
            assert_eq!(stretch(Vec2 { x: 3.0, y: 4.0 }, 2.0), Vec2 { x: 6.0, y: 8.0 });
            let mut v: Vec<i64> = (0..500i64).map(|k| (k * 48271 + 11) % 65537 - 30000).collect();
            let mut want = v.clone();
            want.sort();
            let compare: *const c_void = lib.get("compare");
            qsort(v.as_mut_ptr(), v.len(), 8, compare);
            assert_eq!(v, want, "the C library sorts with an export as its comparison");
            let dot: extern "C" fn(Vec2, Vec2) -> f64 = lib.get("dot");
            assert_eq!(dot(Vec2 { x: 1.0, y: 2.0 }, Vec2 { x: 3.0, y: 4.0 }), 11.0);
            let swap: extern "C" fn(Pair) -> Pair = lib.get("swap");
            assert_eq!(swap(Pair { a: 1, b: -2 }), Pair { a: -2, b: 1 });
            // The host owns this buffer: the library writes the bytes it is told to and not one more.
            let fill: extern "C" fn(*mut u8, i64, i64) -> i64 = lib.get("fill");
            let mut buf = vec![0xAAu8; 300];
            let sum = fill(buf[8..].as_mut_ptr(), 260, 250);
            let want: Vec<u8> = (0..260).map(|k| ((250 + k) % 256) as u8).collect();
            assert_eq!(&buf[8..268], &want[..]);
            assert!(buf[..8].iter().chain(&buf[268..]).all(|&b| b == 0xAA));
            assert_eq!(sum, want.iter().map(|&b| b as i64).sum::<i64>());
            assert_eq!(fill(buf.as_mut_ptr(), 0, 0), 0);
            // The library's own memory goes back to the library.
            let make: extern "C" fn(i64) -> *mut u8 = lib.get("make_buffer");
            let release: extern "C" fn(*mut u8) = lib.get("release");
            let p = make(16);
            assert!(!p.is_null() && std::slice::from_raw_parts(p, 16).iter().all(|&b| b == 7));
            release(p);
            let live: extern "C" fn() -> i64 = lib.get("siq_live_objects");
            let before = live();
            let squares: extern "C" fn(i64) -> i64 = lib.get("squares_total");
            assert_eq!((squares(0), squares(1000)), (0, 332_833_500));
            assert_eq!(live(), before, "the list a call builds is freed by the call");
        }
    }
}

/// A DLL built by `siq build --lib` is loaded by code that is not Siqod and every export is called: numbers of every width, `Bool`, `Char`, `Float`, `F32`, more
/// arguments than registers, structs by value, buffers in both directions; it is freed and loaded again, and two copies are loaded at once.
#[cfg(any(windows, unix))]
#[test]
fn a_dll_is_loaded_called_unloaded_and_loaded_again_by_a_c_caller() {
    use live::*;
    let (dir, dll) = build("dll-load");
    let lib = Lib::open(&dll);
    call_everything(&lib);
    assert!(lib.close());
    assert!(!is_loaded(&dll), "the library is gone from the process");
    // Again, and a copy next to it under another name (the second is moved from the preferred base).
    let copy = dir.join(if cfg!(windows) { "mathlib2.dll" } else if cfg!(target_os = "macos") { "mathlib2.dylib" } else { "mathlib2.so" });
    std::fs::copy(&dll, &copy).unwrap();
    for round in 0..3 {
        let _ = round;
        let a = Lib::open(&dll);
        let b = Lib::open(&copy);
        assert_ne!(a.0, b.0);
        call_everything(&a);
        call_everything(&b);
        // Each copy has its own runtime: a trap in one is not counted in the other (where traps are contained: not on macOS).
        #[cfg(not(target_os = "macos"))]
        unsafe {
            let add_a: extern "C" fn(i32, i32) -> i32 = a.get("checked_add");
            let count_a: extern "C" fn() -> i64 = a.get("siq_trap_count");
            let count_b: extern "C" fn() -> i64 = b.get("siq_trap_count");
            assert_eq!((add_a(i32::MAX, 1), count_a(), count_b()), (0, 1, 0), "round {round}");
        }
        assert!(a.close() && b.close());
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// A trap in a call does not end the host (it is contained at the entry of the export: the call gives 0 and the runtime of the library says what happened), a deep
/// recursion and a division by zero too; the library goes on after it. On Windows and Linux; not on macOS.
#[cfg(any(windows, all(unix, not(target_os = "macos"))))]
#[test]
fn a_trap_in_a_call_does_not_end_the_host() {
    use live::*;
    let (dir, dll) = build("dll-trap");
    let lib = Lib::open(&dll);
    unsafe {
        let add: extern "C" fn(i32, i32) -> i32 = lib.get("checked_add");
        let divide: extern "C" fn(i64, i64) -> i64 = lib.get("divide");
        let fact: extern "C" fn(i64) -> i64 = lib.get("fact");
        let count: extern "C" fn() -> i64 = lib.get("siq_trap_count");
        let text: extern "C" fn() -> *const std::ffi::c_char = lib.get("siq_trap_message");
        let message = || std::ffi::CStr::from_ptr(text()).to_string_lossy().into_owned();
        assert_eq!((add(1, 2), count()), (3, 0));
        assert_eq!((add(i32::MAX, 1), count(), message().as_str()), (0, 1, "integer overflow: does not fit in I32"));
        assert_eq!(add(4, 5), 9, "the library goes on");
        assert_eq!((divide(7, 0), count(), message().as_str()), (0, 2, "division by zero"));
        assert_eq!((divide(7, 2), fact(21), count()), (3, 0, 3), "21! does not fit in 64 bits");
        assert_eq!(message(), "integer overflow: does not fit in Int");
        assert_eq!(fact(5), 120);
        // A trap many times over leaves the stack where it was (the entry gives its record back each time).
        for _ in 0..20_000 {
            assert_eq!(add(i32::MIN, -1), 0);
        }
        assert_eq!(count(), 3 + 20_000);
        #[cfg(target_arch = "aarch64")]
        {
            // The whole of a struct is 0, not its first register only.
            let stretch: extern "C" fn(Vec2, f64) -> Vec2 = lib.get("stretch");
            assert_eq!(stretch(Vec2 { x: 3.0, y: 4.0 }, -1.0), Vec2 { x: 0.0, y: 0.0 });
            assert_eq!(message(), "a negative factor");
        }
    }
    assert!(lib.close());
    let _ = std::fs::remove_dir_all(&dir);
}

/// Calls from several threads, one after the other in effect: the library takes one caller at a time (an owner word), so the allocator has one user.
#[cfg(any(windows, unix))]
#[test]
fn calls_from_several_threads_are_taken_one_at_a_time() {
    use live::*;
    let (dir, dll) = build("dll-threads");
    let lib = std::sync::Arc::new(Lib::open(&dll));
    let mut workers = vec![];
    for t in 0..8i64 {
        let lib = lib.clone();
        workers.push(std::thread::spawn(move || unsafe {
            let squares: extern "C" fn(i64) -> i64 = lib.get("squares_total");
            let add: extern "C" fn(i32, i32) -> i32 = lib.get("checked_add");
            for k in 0..300 {
                assert_eq!(squares(100 + t), (0..100 + t).map(|x| x * x).sum::<i64>());
                if cfg!(not(target_os = "macos")) && k % 100 == 7 {
                    assert_eq!(add(i32::MAX, 1), 0);
                }
            }
        }));
    }
    for w in workers {
        w.join().unwrap();
    }
    unsafe {
        let count: extern "C" fn() -> i64 = lib.get("siq_trap_count");
        let live: extern "C" fn() -> i64 = lib.get("siq_live_objects");
        assert_eq!(count(), if cfg!(target_os = "macos") { 0 } else { 8 * 3 });
        let _ = live();
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// The library is the program's own memory too: loaded and freed many times, the process does not grow (the chunks of the allocator go back at `DLL_PROCESS_DETACH`, or
/// when `dlclose` runs the `DT_FINI` function). Not on macOS: a `.dylib` has no unload hook (the item 5.12w2 says so).
#[cfg(any(windows, all(unix, not(target_os = "macos"))))]
#[test]
fn unloading_gives_the_memory_back() {
    use live::*;
    let (dir, dll) = build("dll-memory");
    let working_set = || -> usize {
        #[cfg(windows)]
        {
            // The private bytes of this process, from the system's counters (`K32GetProcessMemoryInfo`, in kernel32).
            #[repr(C)]
            struct Counters {
                cb: u32,
                faults: u32,
                peak_ws: usize,
                ws: usize,
                peak_paged: usize,
                paged: usize,
                peak_nonpaged: usize,
                nonpaged: usize,
                pagefile: usize,
                peak_pagefile: usize,
            }
            unsafe extern "system" {
                fn K32GetProcessMemoryInfo(p: *mut c_void, c: *mut Counters, cb: u32) -> i32;
                fn GetCurrentProcess() -> *mut c_void;
            }
            use std::ffi::c_void;
            let mut c = Counters { cb: std::mem::size_of::<Counters>() as u32, faults: 0, peak_ws: 0, ws: 0, peak_paged: 0, paged: 0, peak_nonpaged: 0, nonpaged: 0, pagefile: 0, peak_pagefile: 0 };
            assert!(unsafe { K32GetProcessMemoryInfo(GetCurrentProcess(), &mut c, c.cb) } != 0);
            c.pagefile
        }
        #[cfg(unix)]
        {
            // The size of the address space: a chunk that stays mapped is 1 MiB of it.
            let statm = std::fs::read_to_string("/proc/self/statm").unwrap();
            statm.split_whitespace().next().unwrap().parse::<usize>().unwrap() * 4096
        }
    };
    let cycle = || {
        let lib = Lib::open(&dll);
        unsafe {
            let squares: extern "C" fn(i64) -> i64 = lib.get("squares_total");
            assert_eq!(squares(100), 328_350);
        }
        assert!(lib.close());
    };
    for _ in 0..5 {
        cycle();
    }
    let before = working_set();
    for _ in 0..200 {
        cycle();
    }
    let after = working_set();
    // 200 loads: a chunk of the allocator is 1 MiB, so a leak would be 200 MiB; the rest is noise of the system.
    assert!(after < before + 32 * 1024 * 1024, "private bytes grew from {before} to {after}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The exit of the item: a Siqod program loads the DLL with `ffi.open`, finds the exports with `lib.symbol`, calls them through `@fnptr` functions, frees the library
/// and loads it again (its runtime starts again: the count of traps is the library's own).
#[cfg(any(windows, unix))]
#[test]
fn a_siqod_program_opens_the_library_and_calls_it_through_function_pointers() {
    let (dir, dll) = live::build("dll-host");
    let exe = dir.join("host.exe");
    let o = common::siq_in(&dir, &["build", &common::root().join("compiler/tests/dll/host.sq").to_string_lossy(), "-o", &exe.to_string_lossy()]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    let traps = cfg!(not(target_os = "macos"));
    let ran = common::run_exe_env(&exe, &[], &[("SIQ_DLL_LIB", dll.as_os_str()), ("SIQ_DLL_TRAPS", std::ffi::OsStr::new(if traps { "1" } else { "0" }))]);
    assert_eq!(ran.status.code(), Some(0), "{}", String::from_utf8_lossy(&ran.stderr));
    let round = |n: u32| {
        let t = if traps { "traps 2 integer overflow: does not fit in Int\n" } else { "" };
        format!("round {n}: missing true\nadd 5 -2147483648 0\nscale 6.0\nfact 2432902008176640000 0\n{t}fill 4080 240 255 0 15\n")
    };
    assert_eq!(common::text(&ran.stdout), format!("{}{}missing library: err\n", round(1), round(2)));
    let _ = std::fs::remove_dir_all(&dir);
}

/// A library that uses a module of the standard library with `@export(c)` functions of its own (`std.window`'s procedure and callbacks, which the system calls) exports its own
/// functions and the three of the runtime, and nothing of the module's.
#[test]
fn the_standard_library_exports_are_not_the_libraries() {
    let dir = common::scratch("dll-std-exports");
    std::fs::write(dir.join("uw.sq"), "use std.window\n\n@export(c)\npub fn one() -> Int {\n    1\n}\n\npub fn open_it() -> Int !ui {\n    match window.open_with(\"x\", 10, 10, false) {\n        ok(_) => 1\n        err(_) => 0\n    }\n}\n").unwrap();
    let o = common::siq_in(&dir, &["build", "uw.sq", "--target", "windows", "--lib", "-o", "uw.dll"]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    let (_, exports) = parse(std::fs::read(dir.join("uw.dll")).unwrap()).exports();
    let names: Vec<&str> = exports.iter().map(|e| e.0.as_str()).collect();
    assert_eq!(names, ["one", "siq_live_objects", "siq_trap_count", "siq_trap_message"]);
    let _ = std::fs::remove_dir_all(&dir);
}

/// `siq build FILE --lib` with no `-o` writes the file a host expects: `NAME.dll`, `libNAME.so`, `libNAME.dylib` (`reload.plugin_file`).
#[test]
fn the_default_name_of_a_library_is_the_one_a_host_looks_for() {
    let dir = common::scratch("dll-default-name");
    std::fs::write(dir.join("logic.sq"), "@export(c)\npub fn one() -> Int {\n    1\n}\n").unwrap();
    for (target, want) in [("windows", "logic.dll"), ("windows-arm64", "logic.dll"), ("linux", "liblogic.so"), ("linux-arm64", "liblogic.so"), ("macos", "liblogic.dylib")] {
        let o = common::siq_in(&dir, &["build", "logic.sq", "--target", target, "--lib"]);
        assert_eq!(o.status, 0, "{target}: {}{}", o.stdout, o.stderr);
        assert!(dir.join(want).exists(), "{target}: {want} is not there");
    }
    let host = if cfg!(windows) { "logic.dll" } else if cfg!(target_os = "macos") { "liblogic.dylib" } else { "liblogic.so" };
    assert!(dir.join(host).exists());
    let _ = std::fs::remove_dir_all(&dir);
}

/// A host has handlers of signals, and most run on the stack of the thread they interrupt (no `SA_ONSTACK`): the system writes their frame below the stack pointer. In translated code (AArch64) the
/// stack of Siqod is at another register, so the real stack pointer has to stay below it, or the handler writes over the frames of the library (it did, on macOS, until 2026-12-29).
#[cfg(unix)]
#[test]
fn a_signal_of_the_host_in_the_middle_of_a_call_leaves_the_frames_alone() {
    use live::*;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    unsafe extern "C" {
        fn signal(n: i32, handler: extern "C" fn(i32)) -> usize;
        fn pthread_self() -> usize;
        fn pthread_kill(thread: usize, n: i32) -> i32;
    }
    static HITS: AtomicUsize = AtomicUsize::new(0);
    extern "C" fn on_signal(_: i32) {
        let mut room = [0x5au8; 512];
        std::hint::black_box(&mut room);
        HITS.fetch_add(1, Ordering::Relaxed);
    }
    const SIGURG: i32 = if cfg!(target_os = "macos") { 16 } else { 23 };
    let (dir, dll) = build("dll-signals");
    let lib = Lib::open(&dll);
    let deep: extern "C" fn(i64) -> i64 = unsafe { lib.get("deep") };
    let squares: extern "C" fn(i64) -> i64 = unsafe { lib.get("squares_total") };
    unsafe { signal(SIGURG, on_signal) };
    let me = unsafe { pthread_self() };
    let stop = std::sync::Arc::new(AtomicBool::new(false));
    let kicker = {
        let stop = stop.clone();
        std::thread::spawn(move || {
            while !stop.load(Ordering::Relaxed) {
                unsafe { pthread_kill(me, SIGURG) };
                std::thread::sleep(std::time::Duration::from_micros(50));
            }
        })
    };
    let begin = std::time::Instant::now();
    let mut wrong = 0;
    while HITS.load(Ordering::Relaxed) < 2000 && begin.elapsed().as_secs() < 60 {
        wrong += (deep(200) != 60300) as usize + (squares(500) != 41_541_750) as usize;
    }
    stop.store(true, Ordering::Relaxed);
    kicker.join().unwrap();
    assert_eq!(wrong, 0);
    assert!(HITS.load(Ordering::Relaxed) >= 500, "too few signals to say anything: {}", HITS.load(Ordering::Relaxed));
    assert!(lib.close());
    let _ = std::fs::remove_dir_all(&dir);
}
