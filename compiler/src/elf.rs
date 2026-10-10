//! ELF64 (Linux x86-64) executable writer.
//!
//! A static, position-independent executable (`ET_DYN` without an
//! interpreter): one read+execute `PT_LOAD` segment covering headers, code and
//! read-only data, plus `PT_GNU_STACK` for a non-executable stack. The kernel
//! loads it at a random base; the code is fully RIP-relative, so no
//! relocations are needed.

const HEADER: usize = 64;
const PHDR: usize = 56;

/// Link code into an ELF executable. `entry` is an offset into `code`.
pub fn link(code: &[u8], entry: usize) -> Vec<u8> {
    let code_off = (HEADER + 2 * PHDR).next_multiple_of(16);
    let total = code_off + code.len();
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
    o.extend_from_slice(&2u16.to_le_bytes());
    o.extend_from_slice(&64u16.to_le_bytes());
    o.extend_from_slice(&0u16.to_le_bytes());
    o.extend_from_slice(&0u16.to_le_bytes());
    // PT_LOAD, read + execute, the whole file.
    let phdr = |o: &mut Vec<u8>, kind: u32, flags: u32, size: u64, align: u64| {
        o.extend_from_slice(&kind.to_le_bytes());
        o.extend_from_slice(&flags.to_le_bytes());
        o.extend_from_slice(&0u64.to_le_bytes()); // offset
        o.extend_from_slice(&0u64.to_le_bytes()); // vaddr
        o.extend_from_slice(&0u64.to_le_bytes()); // paddr
        o.extend_from_slice(&size.to_le_bytes());
        o.extend_from_slice(&size.to_le_bytes());
        o.extend_from_slice(&align.to_le_bytes());
    };
    phdr(&mut o, 1, 5, total as u64, 0x1000);
    // PT_GNU_STACK, read + write: the stack is not executable.
    phdr(&mut o, 0x6474_E551, 6, 0, 16);
    o.resize(code_off, 0);
    o.extend_from_slice(code);
    o
}

/// Compile a program into a Linux executable.
pub fn build_elf(prog: &crate::sir::Program, cx: &crate::tyctx::TyCtx) -> Result<Vec<u8>, Vec<String>> {
    let native = crate::codegen::compile(prog, cx, crate::codegen::Target::Linux)?;
    if !native.asm.relocs.is_empty() {
        return Err(vec!["Linux executables cannot have external relocations".into()]);
    }
    let entry = native.asm.label_pos(native.entry.expect("linux target has an entry")).unwrap();
    Ok(link(&native.asm.code, entry))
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
        let (prog, cx) = crate::driver::build(&file, &mut d, crate::lower::Options::default()).unwrap();
        let b = build_elf(&prog, &cx).unwrap();
        assert_eq!(&b[..4], b"\x7FELF");
        assert_eq!((b[4], b[5]), (2, 1)); // 64-bit, little endian
        assert_eq!(u16_at(&b, 16), 3); // ET_DYN
        assert_eq!(u16_at(&b, 18), 62); // x86-64
        let entry = u64_at(&b, 24) as usize;
        assert!(entry >= 176 && entry < b.len());
        assert_eq!(u16_at(&b, 56), 2); // program headers
        // PT_LOAD maps the whole file.
        assert_eq!(u64_at(&b, 64 + 32), b.len() as u64);
        // The entry point aligns the stack, then calls main: `and rsp, -16` = 48 83 E4 F0.
        assert_eq!(&b[entry..entry + 4], &[0x48, 0x83, 0xE4, 0xF0]);
        // The string literal is present as a static object.
        assert!(b.windows(2).any(|w| w == b"hi"));
    }
}
