//! Program databases for Windows debuggers (`siq build -g`): a PDB (MSF 7.0 container) that WinDbg and
//! Visual Studio read next to the executable, which names it in its debug directory (`pe::link`).
//!
//! The streams: the PDB information (version, GUID and age the executable's `RSDS` record repeats, and
//! `/names`), empty type streams (TPI, IPI: functions have no type), the DBI stream (one module `siq`
//! with its section contribution, the section map, the source files, the PE section headers in a
//! stream of their own), the module's symbols (`S_GPROC32` per function) and C13 line information
//! (`DEBUG_S_LINES` per function, `DEBUG_S_FILECHKSMS`), the string table `/names`, and the global
//! and public symbols (`S_PROCREF`, `S_PUB32`) with their hash tables.

use crate::dwarf::Debug;

const BLOCK: usize = 4096;
/// Hidden code in a CodeView line table (no source line).
const NO_LINE: u32 = 0xF0_0F00;

fn u16le(o: &mut Vec<u8>, v: u16) {
    o.extend(v.to_le_bytes());
}
fn u32le(o: &mut Vec<u8>, v: u32) {
    o.extend(v.to_le_bytes());
}
fn cstr(o: &mut Vec<u8>, s: &str) {
    o.extend(s.as_bytes());
    o.push(0);
}
fn align4(o: &mut Vec<u8>) {
    while o.len() % 4 != 0 {
        o.push(0);
    }
}

/// The hash of names in PDB hash tables (`hashStringV1` in LLVM).
pub fn hash_v1(s: &str) -> u32 {
    let b = s.as_bytes();
    let mut h = 0u32;
    let words = b.len() / 4;
    for k in 0..words {
        h ^= u32::from_le_bytes(b[4 * k..4 * k + 4].try_into().unwrap());
    }
    let mut at = 4 * words;
    if b.len() - at >= 2 {
        h ^= u16::from_le_bytes([b[at], b[at + 1]]) as u32;
        at += 2;
    }
    if b.len() - at == 1 {
        h ^= b[at] as u32;
    }
    h |= 0x2020_2020;
    h ^= h >> 11;
    h ^ (h >> 16)
}

/// A CodeView symbol record: its length, kind and contents, padded to 4 bytes.
fn record(o: &mut Vec<u8>, kind: u16, body: &[u8]) {
    let total = (4 + body.len()).next_multiple_of(4);
    u16le(o, (total - 2) as u16);
    u16le(o, kind);
    o.extend(body);
    o.resize(o.len() + total - 4 - body.len(), 0);
}

/// A string table (`/names`, the DBI's edit-and-continue names): the strings, then a hash table
/// of their offsets. Returns the table and the offset of each string.
fn string_table(strings: &[String]) -> (Vec<u8>, Vec<u32>) {
    let mut buf = vec![0u8];
    let mut offs = vec![];
    for s in strings {
        offs.push(buf.len() as u32);
        cstr(&mut buf, s);
    }
    let n = strings.len() as u32;
    let buckets = n * 4 / 3 + 1;
    let mut table = vec![0u32; buckets as usize];
    for (s, &off) in strings.iter().zip(&offs) {
        let mut k = (hash_v1(s) % buckets) as usize;
        while table[k] != 0 {
            k = (k + 1) % buckets as usize;
        }
        table[k] = off;
    }
    let mut o = vec![];
    u32le(&mut o, 0xEFFE_EFFE);
    u32le(&mut o, 1);
    u32le(&mut o, buf.len() as u32);
    o.extend(&buf);
    u32le(&mut o, buckets);
    for t in table {
        u32le(&mut o, t);
    }
    u32le(&mut o, n);
    (o, offs)
}

/// The hash table of a global or public symbol stream over `syms` (offset in the symbol record
/// stream, name): 4096 buckets by `hash_v1`, a bitmap of the used ones and where each starts.
fn gsi_hash(syms: &[(u32, String)]) -> Vec<u8> {
    let mut buckets: Vec<Vec<(u32, &str)>> = vec![vec![]; 4096];
    for (off, name) in syms {
        buckets[(hash_v1(name) % 4096) as usize].push((*off, name));
    }
    let mut records = vec![];
    let mut bitmap = vec![0u32; 129];
    let mut starts = vec![];
    for (i, b) in buckets.iter_mut().enumerate() {
        if b.is_empty() {
            continue;
        }
        b.sort_by(|x, y| (x.1.len(), x.1).cmp(&(y.1.len(), y.1)));
        bitmap[i / 32] |= 1 << (i % 32);
        starts.push(12 * (records.len() / 8) as u32);
        for (off, _) in b.iter() {
            u32le(&mut records, off + 1);
            u32le(&mut records, 1);
        }
    }
    let mut o = vec![];
    u32le(&mut o, 0xFFFF_FFFF);
    u32le(&mut o, 0xEFFE_0000 + 19_990_810);
    u32le(&mut o, records.len() as u32);
    u32le(&mut o, 4 * (bitmap.len() + starts.len()) as u32);
    o.extend(records);
    for w in bitmap {
        u32le(&mut o, w);
    }
    for s in starts {
        u32le(&mut o, s);
    }
    o
}

/// The rows of a function's line table: (offset in the function, file index, line), the prologue
/// taking the body's first line.
fn function_lines(d: &Debug, f: &crate::dwarf::Func) -> Vec<(u32, u32, u32)> {
    let body: Vec<(u32, u32, u32)> = d.lines.iter().filter(|r| r.0 >= f.start && r.0 < f.end).copied().collect();
    let first = body.iter().find(|r| r.2 != 0).map(|r| (r.1, r.2)).unwrap_or((0, 0));
    let mut rows = vec![(0, first.0, first.1)];
    if body.first().is_none_or(|r| r.0 > f.body) && f.body > f.start {
        rows.push((f.body - f.start, first.0, first.1));
    }
    for &(at, file, line) in &body {
        if rows.last().is_some_and(|r| r.0 == at - f.start) {
            rows.pop();
        }
        rows.push((at - f.start, file, line));
    }
    rows.into_iter().map(|(at, file, line)| (at, file.max(1) - 1, if line == 0 { NO_LINE } else { line })).collect()
}

/// The streams of the PDB of an image whose code (`code_len` bytes) is the first PE section, whose
/// section headers are `sections` (40 bytes each), with `guid` as its `RSDS` record has it.
pub fn streams(d: &Debug, code_len: u32, sections: &[u8], guid: [u8; 16]) -> Vec<Vec<u8>> {
    // Stream numbers.
    const MODULE: u16 = 5;
    const NAMES: u16 = 6;
    const SECTIONS: u16 = 7;
    const RECORDS: u16 = 8;
    const PUBLICS: u16 = 9;
    const GLOBALS: u16 = 10;
    const TYPE_HASH: u16 = 11;
    let nsections = (sections.len() / 40) as u16;

    // The PDB information: version 7.0, signature, age, GUID, `/names` and the VC140 feature.
    let mut info = vec![];
    u32le(&mut info, 20_000_404);
    info.extend(&guid[..4]);
    u32le(&mut info, 1);
    info.extend(guid);
    u32le(&mut info, 7);
    cstr(&mut info, "/names");
    for x in [1, 1, 1, 1, 0, 0, NAMES as u32] {
        u32le(&mut info, x);
    }
    u32le(&mut info, 20_140_508);

    // The types: one for every function (`LF_PROCEDURE`, no parameters, returning nothing, 0x1001)
    // with its empty argument list (`LF_ARGLIST`, 0x1000); no identifiers. Debuggers want a hash stream
    // for types (`TYPE_HASH`): it holds where the first type starts, no hash values.
    let mut type_records = vec![];
    for x in [6u16, 0x1201, 0, 0, 14, 0x1008, 3, 0, 0, 0, 0x1000, 0] {
        u16le(&mut type_records, x);
    }
    let type_stream = |records: &[u8], count: u32, hash: u16| {
        let mut o = vec![];
        for x in [20_040_203u32, 56, 0x1000, 0x1000 + count, records.len() as u32] {
            u32le(&mut o, x);
        }
        u16le(&mut o, hash);
        u16le(&mut o, 0xFFFF);
        let offsets = if hash == 0xFFFF { 0 } else { 8 };
        for x in [4u32, 0x3_FFFF, 0, 0, 0, offsets, offsets, 0] {
            u32le(&mut o, x);
        }
        o.extend(records);
        o
    };
    let (tpi, ipi) = (type_stream(&type_records, 2, TYPE_HASH), type_stream(&[], 0, 0xFFFF));
    let mut type_hash = vec![];
    u32le(&mut type_hash, 0x1000);
    u32le(&mut type_hash, 0);

    // `/names`: the source files.
    let (names, file_names) = string_table(&d.files);

    // The module's symbols: its name and compiler, then each function.
    let mut syms = vec![];
    u32le(&mut syms, 4); // CV_SIGNATURE_C13
    let mut body = vec![];
    u32le(&mut body, 0);
    cstr(&mut body, "siq");
    record(&mut syms, 0x1101, &body); // S_OBJNAME
    let mut body = vec![];
    u32le(&mut body, 0); // C
    u16le(&mut body, 0xD0); // x64
    body.resize(body.len() + 16, 0);
    cstr(&mut body, "siq");
    record(&mut syms, 0x113C, &body); // S_COMPILE3
    let mut procs = vec![];
    for f in &d.funcs {
        let at = syms.len() as u32;
        let size = f.end - f.start;
        let mut body = vec![];
        let end = at + (4 + 35 + f.name.len() + 1).next_multiple_of(4) as u32;
        for x in [0, end, 0, size, f.body - f.start, size.saturating_sub(1), 0x1001, f.start] {
            u32le(&mut body, x);
        }
        u16le(&mut body, 1);
        body.push(0);
        cstr(&mut body, &f.name);
        record(&mut syms, 0x1110, &body); // S_GPROC32
        debug_assert_eq!(syms.len() as u32, end);
        record(&mut syms, 0x0006, &[]); // S_END
        procs.push(at);
    }
    // Line information: the files (no checksums), then the lines of each function by file.
    let mut c13 = vec![];
    let subsection = |o: &mut Vec<u8>, kind: u32, data: &[u8]| {
        u32le(o, kind);
        u32le(o, data.len() as u32);
        o.extend(data);
        align4(o);
    };
    let mut files = vec![];
    for &off in &file_names {
        u32le(&mut files, off);
        files.extend([0, 0, 0, 0]);
    }
    subsection(&mut c13, 0xF4, &files); // DEBUG_S_FILECHKSMS
    if !d.files.is_empty() {
        for f in &d.funcs {
            let rows = function_lines(d, f);
            let mut lines = vec![];
            u32le(&mut lines, f.start);
            u16le(&mut lines, 1);
            u16le(&mut lines, 0);
            u32le(&mut lines, f.end - f.start);
            let mut k = 0;
            while k < rows.len() {
                let file = rows[k].1;
                let n = rows[k..].iter().take_while(|r| r.1 == file).count();
                u32le(&mut lines, 8 * file);
                u32le(&mut lines, n as u32);
                u32le(&mut lines, 12 + 8 * n as u32);
                for &(at, _, line) in &rows[k..k + n] {
                    u32le(&mut lines, at);
                    u32le(&mut lines, line | 1 << 31);
                }
                k += n;
            }
            subsection(&mut c13, 0xF2, &lines); // DEBUG_S_LINES
        }
    }
    let mut module = syms.clone();
    module.extend(&c13);
    u32le(&mut module, 0);

    // The symbol records: a public symbol per function, then a reference to its procedure.
    let mut records = vec![];
    let mut publics = vec![];
    let mut globals = vec![];
    for f in &d.funcs {
        let at = records.len() as u32;
        let mut body = vec![];
        u32le(&mut body, 2); // a function
        u32le(&mut body, f.start);
        u16le(&mut body, 1);
        cstr(&mut body, &f.name);
        record(&mut records, 0x110E, &body); // S_PUB32
        publics.push((at, f.name.clone(), f.start));
    }
    for (f, &p) in d.funcs.iter().zip(&procs) {
        let at = records.len() as u32;
        let mut body = vec![];
        u32le(&mut body, 0);
        u32le(&mut body, p);
        u16le(&mut body, 1);
        cstr(&mut body, &f.name);
        record(&mut records, 0x1125, &body); // S_PROCREF
        globals.push((at, f.name.clone()));
    }
    let pub_hash = gsi_hash(&publics.iter().map(|(a, n, _)| (*a, n.clone())).collect::<Vec<_>>());
    let mut by_address = publics.clone();
    by_address.sort_by_key(|p| p.2);
    let mut psi = vec![];
    for x in [pub_hash.len() as u32, 4 * by_address.len() as u32, 0, 0] {
        u32le(&mut psi, x);
    }
    u16le(&mut psi, 0);
    u16le(&mut psi, 0);
    u32le(&mut psi, 0);
    u32le(&mut psi, 0); // no section offsets follow the address map
    psi.extend(pub_hash);
    for p in &by_address {
        u32le(&mut psi, p.0);
    }
    let gsi = gsi_hash(&globals);

    // DBI: the module, its section contribution, the section map, the files, the stream of the
    // section headers.
    let contribution = |o: &mut Vec<u8>| {
        u16le(o, 1);
        u16le(o, 0);
        u32le(o, 0);
        u32le(o, code_len);
        u32le(o, 0x6000_0020);
        u16le(o, 0);
        u16le(o, 0);
        u32le(o, 0);
        u32le(o, 0);
    };
    let mut modi = vec![];
    u32le(&mut modi, 0);
    contribution(&mut modi);
    u16le(&mut modi, 0);
    u16le(&mut modi, MODULE);
    u32le(&mut modi, syms.len() as u32);
    u32le(&mut modi, 0);
    u32le(&mut modi, c13.len() as u32);
    u16le(&mut modi, d.files.len() as u16);
    u16le(&mut modi, 0);
    for _ in 0..3 {
        u32le(&mut modi, 0);
    }
    cstr(&mut modi, "siq");
    cstr(&mut modi, "siq");
    align4(&mut modi);
    let mut contributions = vec![];
    u32le(&mut contributions, 0xEFFE_0000 + 19_970_605);
    contribution(&mut contributions);
    let mut map = vec![];
    u16le(&mut map, nsections + 1);
    u16le(&mut map, nsections + 1);
    for k in 0..nsections as usize {
        let h = &sections[40 * k..40 * k + 40];
        let chars = u32::from_le_bytes(h[36..40].try_into().unwrap());
        let mut flags = 0x108u16; // a selector, 32-bit addresses
        if chars & 0x4000_0000 != 0 {
            flags |= 1;
        }
        if chars & 0x8000_0000 != 0 {
            flags |= 2;
        }
        if chars & 0x2000_0000 != 0 {
            flags |= 4;
        }
        for x in [flags, 0, 0, k as u16 + 1, 0xFFFF, 0xFFFF] {
            u16le(&mut map, x);
        }
        u32le(&mut map, 0);
        map.extend(&h[8..12]);
    }
    for x in [0x208u16, 0, 0, nsections + 1, 0xFFFF, 0xFFFF] {
        u16le(&mut map, x);
    }
    u32le(&mut map, 0);
    u32le(&mut map, 0xFFFF_FFFF);
    let mut sources = vec![];
    u16le(&mut sources, 1);
    u16le(&mut sources, d.files.len() as u16);
    u16le(&mut sources, 0);
    u16le(&mut sources, d.files.len() as u16);
    let mut buf = vec![];
    for f in &d.files {
        u32le(&mut sources, buf.len() as u32);
        cstr(&mut buf, f);
    }
    sources.extend(buf);
    align4(&mut sources);
    let (ec, _) = string_table(&[]);
    let mut dbi = vec![];
    u32le(&mut dbi, 0xFFFF_FFFF);
    u32le(&mut dbi, 19_990_903);
    u32le(&mut dbi, 1);
    for x in [GLOBALS, 0x8E00, PUBLICS, 0, RECORDS, 0] {
        u16le(&mut dbi, x);
    }
    for x in [modi.len(), contributions.len(), map.len(), sources.len(), 0, 0, 22, ec.len()] {
        u32le(&mut dbi, x as u32);
    }
    u16le(&mut dbi, 0);
    u16le(&mut dbi, 0x8664);
    u32le(&mut dbi, 0);
    for part in [&modi, &contributions, &map, &sources, &ec] {
        dbi.extend(part.iter());
    }
    for k in 0..11 {
        u16le(&mut dbi, if k == 5 { SECTIONS } else { 0xFFFF });
    }

    vec![vec![], info, tpi, dbi, ipi, module, names, sections.to_vec(), records, psi, gsi, type_hash]
}

/// The MSF container of `streams`: the superblock, the free block map, the streams' blocks, the
/// stream directory and the block that lists the directory's blocks.
pub fn msf(streams: &[Vec<u8>]) -> Vec<u8> {
    // Blocks 1 and 2 (and every 4096th block after them) belong to the free block maps.
    let mut next = 3usize;
    let mut take = |n: usize| -> Vec<u32> {
        let mut out = vec![];
        while out.len() < n {
            if next % BLOCK != 1 && next % BLOCK != 2 {
                out.push(next as u32);
            }
            next += 1;
        }
        out
    };
    let blocks: Vec<Vec<u32>> = streams.iter().map(|s| take(s.len().div_ceil(BLOCK))).collect();
    let mut dir = vec![];
    u32le(&mut dir, streams.len() as u32);
    for s in streams {
        u32le(&mut dir, s.len() as u32);
    }
    for b in &blocks {
        for &x in b {
            u32le(&mut dir, x);
        }
    }
    let dir_blocks = take(dir.len().div_ceil(BLOCK));
    let map_block = take(1)[0];
    let count = next;
    let mut o = vec![0u8; count * BLOCK];
    let put = |o: &mut Vec<u8>, block: u32, data: &[u8]| {
        let at = block as usize * BLOCK;
        o[at..at + data.len()].copy_from_slice(data);
    };
    let mut sb = b"Microsoft C/C++ MSF 7.00\r\n\x1aDS\0\0\0".to_vec();
    for x in [BLOCK as u32, 1, count as u32, dir.len() as u32, 0, map_block] {
        u32le(&mut sb, x);
    }
    put(&mut o, 0, &sb);
    // The free block map: a bit per block, set when it is free (none is, below the end).
    let mut fpm = vec![0xFFu8; BLOCK];
    for b in 0..count.min(8 * BLOCK) {
        fpm[b / 8] &= !(1 << (b % 8));
    }
    put(&mut o, 1, &fpm);
    put(&mut o, 2, &fpm);
    for (s, b) in streams.iter().zip(&blocks) {
        for (k, chunk) in s.chunks(BLOCK).enumerate() {
            put(&mut o, b[k], chunk);
        }
    }
    for (k, chunk) in dir.chunks(BLOCK).enumerate() {
        put(&mut o, dir_blocks[k], chunk);
    }
    let mut list = vec![];
    for &b in &dir_blocks {
        u32le(&mut list, b);
    }
    put(&mut o, map_block, &list);
    o
}

#[cfg(test)]
mod tests {
    use super::*;

    fn u32_at(b: &[u8], at: usize) -> u32 {
        u32::from_le_bytes(b[at..at + 4].try_into().unwrap())
    }

    /// The executable's debug directory names the PDB by GUID, age and file name; the PDB's streams
    /// are where its directory says, and its information stream has the same GUID.
    #[test]
    fn the_executable_and_its_database_agree() {
        let src = "use std.io\nfn sq(n: Int) !io {\n    io.print(\"{n}\")\n    if n > 1 {\n        sq(n - 1)\n    }\n}\npub fn main() !io {\n    sq(3)\n}\n";
        let file = crate::source::SourceFile::new("t.sq", src);
        let mut d = vec![];
        let (prog, mut cx) = crate::driver::build(&file, &mut d, crate::lower::Options::default()).unwrap();
        let (exe, pdb) = crate::pe::build_exe_and_pdb(&prog, &mut cx, crate::runtime::RuntimeOptions { debug: true, ..Default::default() }, "t.pdb").unwrap();
        // Data directory 6 (debug) in the optional header, then the record it points to.
        let (rva, size) = (u32_at(&exe, 0x40 + 24 + 112 + 48), u32_at(&exe, 0x40 + 24 + 112 + 52));
        assert_eq!(size, 28);
        let file_at = |rva: u32| (rva - 0x1000 + 0x200) as usize;
        let dir = file_at(rva);
        assert_eq!(u32_at(&exe, dir + 12), 2); // CodeView
        let cv = u32_at(&exe, dir + 24) as usize;
        assert_eq!(&exe[cv..cv + 4], b"RSDS");
        assert_eq!(&exe[cv + 24..cv + 30], b"t.pdb\0");
        assert_eq!(&pdb[..24], b"Microsoft C/C++ MSF 7.00");
        // The stream directory: its blocks are listed in the block the superblock names.
        let block = u32_at(&pdb, 32) as usize;
        let dir_block = u32_at(&pdb, 4096 * u32_at(&pdb, 52) as usize) as usize;
        let dir = &pdb[block * dir_block..];
        assert_eq!(u32_at(dir, 0), 12);
        let info_block = u32_at(dir, 4 + 4 * 12) as usize;
        let info = &pdb[block * info_block..];
        assert_eq!(u32_at(info, 0), 20_000_404);
        assert_eq!(&info[12..28], &exe[cv + 4..cv + 20]);
    }
}
