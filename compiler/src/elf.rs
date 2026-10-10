//! ELF64 (Linux x86-64) executable writer.
//!
//! A static, position-independent executable (`ET_DYN` without an
//! interpreter): a read+execute `PT_LOAD` segment covering headers, code and
//! read-only data, a read+write zero-filled segment for runtime state, and
//! `PT_GNU_STACK` for a non-executable stack. The kernel loads it at a random
//! base; all addressing is RIP-relative and resolved here at link time.

const HEADER: usize = 64;
const PHDR: usize = 56;

/// Link code into an ELF executable. `entry` is an offset into `code`;
/// relocations may only refer to the data section.
pub fn link(code: &[u8], entry: usize, relocs: &[crate::x64::Reloc], data_size: u32) -> Result<Vec<u8>, String> {
    let code_off = (HEADER + 3 * PHDR).next_multiple_of(16);
    let total = code_off + code.len();
    let data_vaddr = (total as u64).next_multiple_of(0x1000);
    let mut code = code.to_vec();
    for r in relocs {
        let ok = r.sym >= crate::x64::DATA_SYM && r.sym - crate::x64::DATA_SYM < data_size.max(8) && r.kind == crate::x64::RelocKind::Rel32;
        if !ok {
            return Err(format!("unsupported relocation to symbol {}", r.sym));
        }
        let target = data_vaddr as i64 + (r.sym - crate::x64::DATA_SYM) as i64;
        let p = (code_off + r.offset) as i64;
        let v = i32::try_from(target + r.addend - p).map_err(|_| "relocation out of range")?;
        code[r.offset..r.offset + 4].copy_from_slice(&v.to_le_bytes());
    }
    let mut o = Vec::with_capacity(total);
    // ELF header.
    o.extend_from_slice(&[0x7F, b'E', b'L', b'F', 2, 1, 1, 0]);
    o.resize(16, 0);
    o.extend_from_slice(&3u16.to_le_bytes()); // ET_DYN
    o.extend_from_slice(&62u16.to_le_bytes()); // EM_X86_64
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
    phdr(&mut o, 1, 5, 0, total as u64, total as u64, 0x1000);
    // Writable runtime state: nothing in the file, zero-filled by the kernel.
    phdr(&mut o, 1, 6, data_vaddr, 0, data_size.max(8) as u64, 0x1000);
    // PT_GNU_STACK, read + write: the stack is not executable.
    phdr(&mut o, 0x6474_E551, 6, 0, 0, 0, 16);
    o.resize(code_off, 0);
    o.extend_from_slice(&code);
    Ok(o)
}

/// Compile a program into a Linux executable.
pub fn build_elf(prog: &crate::sir::Program, cx: &mut crate::tyctx::TyCtx, opts: crate::runtime::RuntimeOptions) -> Result<Vec<u8>, Vec<String>> {
    let native = crate::codegen::compile(prog, cx, crate::codegen::Target::Linux, opts)?;
    let entry = native.asm.label_pos(native.entry.expect("linux target has an entry")).unwrap();
    link(&native.asm.code, entry, &native.asm.relocs, native.data_size).map_err(|e| vec![e])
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
        let b = build_elf(&prog, &mut cx, Default::default()).unwrap();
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
}
