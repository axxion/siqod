// g11_base64.rs: Base64 encode + decode of 16 MiB (std-only Rust)
const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

fn encode_b64(src: &[u8]) -> String {
    let mut out = Vec::with_capacity((src.len() + 2) / 3 * 4);
    let chunks = src.chunks_exact(3);
    let rem = chunks.remainder();
    for c in chunks {
        let v = ((c[0] as u32) << 16) | ((c[1] as u32) << 8) | (c[2] as u32);
        out.push(TABLE[((v >> 18) & 63) as usize]);
        out.push(TABLE[((v >> 12) & 63) as usize]);
        out.push(TABLE[((v >> 6) & 63) as usize]);
        out.push(TABLE[(v & 63) as usize]);
    }
    if rem.len() == 1 {
        let v = (rem[0] as u32) << 16;
        out.push(TABLE[((v >> 18) & 63) as usize]);
        out.push(TABLE[((v >> 12) & 63) as usize]);
        out.push(b'=');
        out.push(b'=');
    } else if rem.len() == 2 {
        let v = ((rem[0] as u32) << 16) | ((rem[1] as u32) << 8);
        out.push(TABLE[((v >> 18) & 63) as usize]);
        out.push(TABLE[((v >> 12) & 63) as usize]);
        out.push(TABLE[((v >> 6) & 63) as usize]);
        out.push(b'=');
    }
    String::from_utf8(out).unwrap()
}

fn decode_b64(src: &str) -> Vec<u8> {
    let mut lut = [255u8; 256];
    for (i, &c) in TABLE.iter().enumerate() {
        lut[c as usize] = i as u8;
    }
    let bytes = src.as_bytes();
    let mut out = Vec::with_capacity(bytes.len() / 4 * 3);
    for c in bytes.chunks_exact(4) {
        let a = lut[c[0] as usize] as u32;
        let b = lut[c[1] as usize] as u32;
        out.push(((a << 2) | (b >> 4)) as u8);
        if c[2] != b'=' {
            let d = lut[c[2] as usize] as u32;
            out.push((((b & 15) << 4) | (d >> 2)) as u8);
            if c[3] != b'=' {
                let e = lut[c[3] as usize] as u32;
                out.push((((d & 3) << 6) | e) as u8);
            }
        }
    }
    out
}

fn main() {
    let div: usize = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(1);
    let n = (16 * 1024 * 1024) / div;
    let mut b = vec![0u8; n];
    for i in 0..n {
        b[i] = ((i * 73 + 19) & 255) as u8;
    }
    let enc = encode_b64(&b);
    let dec = decode_b64(&enc);
    let mut h: i64 = 7;
    let mut i = 0;
    while i < dec.len() {
        h = (h * 31 + dec[i] as i64) % 1000000007;
        i += 64;
    }
    println!("{} {} {}", enc.len(), dec.len(), h);
}
