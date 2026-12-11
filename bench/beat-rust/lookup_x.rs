// Class 1 expert Rust: single contiguous query arena (L1-resident), fused (slot, val) table, wrapping hash arithmetic
static KEYS_HDR: [&str; 20] = ["host", "accept", "accept-encoding", "accept-language", "authorization", "cache-control", "connection", "content-length", "content-type", "cookie", "date", "etag", "expires", "if-none-match", "last-modified", "location", "origin", "referer", "server", "user-agent"];
static DISP_HDR: [u8; 16] = [0, 0, 0, 0, 1, 1, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0];
static SLOTS_HDR: [(&str, i64); 64] = [
    ("", 0), ("", 0), ("", 0), ("", 0), ("", 0), ("", 0), ("", 0), ("content-length", 8),
    ("", 0), ("", 0), ("", 0), ("if-none-match", 14), ("date", 11), ("", 0), ("accept-encoding", 3), ("", 0),
    ("", 0), ("origin", 17), ("user-agent", 20), ("etag", 12), ("", 0), ("", 0), ("", 0), ("", 0),
    ("host", 1), ("", 0), ("", 0), ("", 0), ("", 0), ("", 0), ("", 0), ("", 0),
    ("", 0), ("", 0), ("cache-control", 6), ("", 0), ("", 0), ("", 0), ("location", 16), ("expires", 13),
    ("", 0), ("", 0), ("referer", 18), ("", 0), ("server", 19), ("", 0), ("accept-language", 4), ("cookie", 10),
    ("", 0), ("", 0), ("content-type", 9), ("", 0), ("authorization", 5), ("", 0), ("", 0), ("accept", 2),
    ("connection", 7), ("", 0), ("", 0), ("", 0), ("", 0), ("", 0), ("", 0), ("last-modified", 15),
];

static KEYS_TICK: [&str; 100] = ["CXMQ", "YIXT", "TRSD", "QYHF", "FIWH", "COWI", "EWUS", "YEUT", "XLAR", "XEVY", "ERNU", "MKPG", "OGYM", "XSAB", "FQVE", "ZKWP", "XHOS", "DAHP", "GHZV", "JQDL", "FENT", "OKXG", "QYJT", "LOJU", "QDBP", "KCKG", "VXJQ", "DECA", "VMVK", "GWLR", "CEYE", "KOLR", "NNRO", "GKIK", "SNMH", "ABMN", "SKBC", "ZUXQ", "PKIH", "GBBY", "FPUZ", "FWOL", "KLQG", "VRDS", "OGSZ", "FWGF", "OGYE", "BHWH", "UJYY", "CKNM", "HDHW", "LZLS", "ZYGO", "SUUC", "CYHN", "SPQY", "SQQR", "ASZX", "EODT", "OZXL", "WTCT", "LEWR", "HHBG", "KVLZ", "BSRT", "FVUE", "CEHC", "VJQO", "YPRE", "NPTX", "VNXJ", "RHLE", "OIBC", "IZWB", "TSKH", "VJWB", "HLRP", "OTPW", "URUV", "MVHQ", "KKTJ", "ELEU", "LMWC", "QJEK", "QJGK", "ZXCB", "PPWU", "MFEP", "LYGY", "PHJF", "KYGT", "CBNR", "YBYZ", "TPOC", "RVNB", "VLAE", "KIUJ", "LHRD", "LWRC", "BMZY"];
static DISP_TICK: [u8; 64] = [0, 1, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 1, 0, 0, 1, 1, 0, 2, 0, 3, 0, 4, 0, 2, 2, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 13, 0, 0, 0, 2, 1, 0, 0, 4, 0, 0, 3, 0, 0, 0, 0, 0, 0, 5, 0, 0, 0, 0, 0, 0, 0, 1, 1];
static SLOTS_TICK: [(&str, i64); 256] = [
    ("MFEP", 88), ("", 0), ("", 0), ("", 0), ("IZWB", 74), ("", 0), ("KYGT", 91), ("SKBC", 37),
    ("", 0), ("SQQR", 57), ("", 0), ("JQDL", 20), ("CEYE", 31), ("", 0), ("", 0), ("", 0),
    ("", 0), ("YIXT", 2), ("", 0), ("", 0), ("", 0), ("COWI", 6), ("NNRO", 33), ("", 0),
    ("", 0), ("", 0), ("UJYY", 49), ("", 0), ("ZUXQ", 38), ("SPQY", 56), ("", 0), ("QJGK", 85),
    ("", 0), ("", 0), ("RVNB", 95), ("", 0), ("TPOC", 94), ("FVUE", 66), ("", 0), ("", 0),
    ("", 0), ("", 0), ("", 0), ("", 0), ("", 0), ("VLAE", 96), ("HDHW", 51), ("", 0),
    ("FIWH", 5), ("", 0), ("", 0), ("", 0), ("", 0), ("MVHQ", 80), ("", 0), ("GWLR", 30),
    ("", 0), ("EWUS", 7), ("", 0), ("XEVY", 10), ("", 0), ("OIBC", 73), ("ELEU", 82), ("", 0),
    ("", 0), ("", 0), ("", 0), ("", 0), ("WTCT", 61), ("", 0), ("YPRE", 69), ("DAHP", 18),
    ("", 0), ("", 0), ("", 0), ("KVLZ", 64), ("GBBY", 40), ("VJQO", 68), ("", 0), ("", 0),
    ("", 0), ("", 0), ("KIUJ", 97), ("LWRC", 99), ("", 0), ("BSRT", 65), ("", 0), ("", 0),
    ("ZXCB", 86), ("LHRD", 98), ("", 0), ("XHOS", 17), ("", 0), ("OGYM", 13), ("PHJF", 90), ("", 0),
    ("", 0), ("", 0), ("", 0), ("", 0), ("", 0), ("BMZY", 100), ("NPTX", 70), ("", 0),
    ("", 0), ("LYGY", 89), ("", 0), ("", 0), ("CEHC", 67), ("", 0), ("EODT", 59), ("", 0),
    ("FWOL", 42), ("", 0), ("VMVK", 29), ("", 0), ("", 0), ("", 0), ("YEUT", 8), ("GHZV", 19),
    ("", 0), ("", 0), ("", 0), ("URUV", 79), ("", 0), ("OTPW", 78), ("HLRP", 77), ("", 0),
    ("", 0), ("KKTJ", 81), ("ZKWP", 16), ("QJEK", 84), ("", 0), ("", 0), ("", 0), ("GKIK", 34),
    ("", 0), ("LZLS", 52), ("", 0), ("XLAR", 9), ("CKNM", 50), ("OZXL", 60), ("LOJU", 24), ("TRSD", 3),
    ("FWGF", 46), ("", 0), ("RHLE", 72), ("HHBG", 63), ("", 0), ("BHWH", 48), ("", 0), ("", 0),
    ("", 0), ("PKIH", 39), ("", 0), ("QDBP", 25), ("CBNR", 92), ("OKXG", 22), ("", 0), ("", 0),
    ("", 0), ("", 0), ("VNXJ", 71), ("", 0), ("", 0), ("", 0), ("", 0), ("", 0),
    ("", 0), ("", 0), ("", 0), ("", 0), ("KCKG", 26), ("", 0), ("ASZX", 58), ("", 0),
    ("MKPG", 12), ("", 0), ("DECA", 28), ("", 0), ("", 0), ("", 0), ("", 0), ("OGSZ", 45),
    ("", 0), ("LEWR", 62), ("FENT", 21), ("", 0), ("VRDS", 44), ("VJWB", 76), ("", 0), ("", 0),
    ("CYHN", 55), ("", 0), ("", 0), ("", 0), ("PPWU", 87), ("", 0), ("", 0), ("", 0),
    ("", 0), ("", 0), ("", 0), ("", 0), ("CXMQ", 1), ("", 0), ("", 0), ("TSKH", 75),
    ("FPUZ", 41), ("", 0), ("KOLR", 32), ("", 0), ("", 0), ("", 0), ("", 0), ("", 0),
    ("", 0), ("ERNU", 11), ("", 0), ("QYJT", 23), ("", 0), ("OGYE", 47), ("", 0), ("", 0),
    ("QYHF", 4), ("", 0), ("KLQG", 43), ("", 0), ("", 0), ("", 0), ("", 0), ("", 0),
    ("ZYGO", 53), ("SNMH", 35), ("", 0), ("", 0), ("", 0), ("VXJQ", 27), ("LMWC", 83), ("FQVE", 15),
    ("XSAB", 14), ("YBYZ", 93), ("", 0), ("ABMN", 36), ("", 0), ("", 0), ("", 0), ("", 0),
    ("SUUC", 54), ("", 0), ("", 0), ("", 0), ("", 0), ("", 0), ("", 0), ("", 0),
];

#[inline(always)]
fn phash_hdr(k: &str) -> i64 {
    let b = k.as_bytes();
    let n = b.len();
    if n == 0 { return 0; }
    let x = (n as i64) | ((b[0] as i64) << 8) | ((b[n - 1] as i64) << 16) | ((b[n >> 1] as i64) << 24);
    let d = DISP_HDR[(((x.wrapping_mul(1640531527)) >> 20) & 15) as usize] as i64;
    let s = ((((x.wrapping_add(d)).wrapping_mul(1103515245)) >> 12) & 63) as usize;
    let (slot, val) = SLOTS_HDR[s];
    if slot.len() == n && slot.as_bytes() == b { val } else { 0 }
}

#[inline(always)]
fn phash_tick(k: &str) -> i64 {
    let b = k.as_bytes();
    let n = b.len();
    if n != 4 { return 0; }
    let x = 4i64 | ((b[0] as i64) << 8) | ((b[3] as i64) << 16) | ((b[2] as i64) << 24);
    let d = DISP_TICK[(((x.wrapping_mul(1640531527)) >> 20) & 63) as usize] as i64;
    let s = ((((x.wrapping_add(d)).wrapping_mul(1103515245)) >> 12) & 255) as usize;
    let (slot, val) = SLOTS_TICK[s];
    if slot.as_bytes() == b { val } else { 0 }
}

fn queries_arena(keys: &[&str]) -> (String, Vec<(usize, usize)>) {
    let n = keys.len();
    let mut buf = String::with_capacity(4096 * 16);
    let mut spans = Vec::with_capacity(4096);
    let mut s: i64 = 12345;
    for _ in 0..4096 {
        s = (s * 1103515245 + 12345) % 2147483648;
        let i = ((s >> 8) % (2 * n as i64)) as usize;
        let start = buf.len();
        if i < n {
            buf.push_str(keys[i]);
        } else {
            buf.push_str(keys[i - n]);
            buf.push('_');
        }
        spans.push((start, buf.len()));
    }
    (buf, spans)
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let mode = a[0].as_str();
    let div: usize = a.get(1).and_then(|s| s.parse().ok()).unwrap_or(1);
    let n = 6000000 / div;
    let hdr = mode.starts_with("hdr");
    let keys: &[&str] = if hdr { &KEYS_HDR } else { &KEYS_TICK };
    let (buf, spans) = queries_arena(keys);
    let qs: Vec<&str> = spans.iter().map(|&(lo, hi)| &buf[lo..hi]).collect();
    let mut total: i64 = 0;
    if hdr {
        for i in 0..n { total += phash_hdr(qs[i & 4095]); }
    } else {
        for i in 0..n { total += phash_tick(qs[i & 4095]); }
    }
    println!("{}", total);
}
