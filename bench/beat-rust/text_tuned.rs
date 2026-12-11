// Class 2 (9.183), hand-tuned Rust: one reused line buffer written by hand (no `format!`), the fields found by scanning
// the bytes, keys packed into two 64-bit words (no allocation for a key), a multiplicative hasher in place of SipHash.
use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hasher};

#[derive(Default)]
struct Fx(u64);
impl Hasher for Fx {
    fn finish(&self) -> u64 {
        self.0.rotate_left(26)
    }
    fn write(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.0 = (self.0.rotate_left(5) ^ b as u64).wrapping_mul(0x517cc1b727220a95);
        }
    }
    fn write_u64(&mut self, i: u64) {
        self.0 = (self.0.rotate_left(5) ^ i).wrapping_mul(0x517cc1b727220a95);
    }
}
// A key of at most 16 bytes without a zero byte, as two little-endian words.
type Map = HashMap<(u64, u64), i64, BuildHasherDefault<Fx>>;

fn pack(b: &[u8]) -> (u64, u64) {
    let mut k = [0u8; 16];
    k[..b.len()].copy_from_slice(b);
    (u64::from_le_bytes(k[..8].try_into().unwrap()), u64::from_le_bytes(k[8..].try_into().unwrap()))
}

fn key_len(k: &(u64, u64)) -> i64 {
    (k.0.to_le_bytes().iter().chain(k.1.to_le_bytes().iter()).filter(|&&b| b != 0).count()) as i64
}

fn put_num(buf: &mut Vec<u8>, mut v: i64, width: usize) {
    let start = buf.len();
    buf.resize(start + width, b'0');
    let mut i = start + width;
    while v > 0 {
        i -= 1;
        buf[i] = b'0' + (v % 10) as u8;
        v /= 10;
    }
}

fn lines(div: i64) -> i64 {
    let mut words: Vec<[u8; 8]> = Vec::new();
    let mut s: i64 = 12345;
    for _ in 0..4096 {
        let mut w = [0u8; 8];
        for c in w.iter_mut() {
            s = (s * 1103515245 + 12345) % 2147483648;
            *c = 97 + ((s >> 8) % 26) as u8;
        }
        words.push(w);
    }
    let mut counts: Map = Map::default();
    let mut total_len: i64 = 0;
    let mut hits: i64 = 0;
    let mut line: Vec<u8> = Vec::with_capacity(64);
    let mut joined: Vec<u8> = Vec::with_capacity(64);
    for _ in 0..(500000 / div) {
        s = (s * 1103515245 + 12345) % 2147483648;
        let a = s % 10000000;
        s = (s * 1103515245 + 12345) % 2147483648;
        let b = s % 100000000;
        line.clear();
        put_num(&mut line, a, 7);
        line.push(b' ');
        line.extend_from_slice(&words[((s >> 4) % 4096) as usize]);
        line.push(b' ');
        line.extend_from_slice(&words[((s >> 9) % 4096) as usize]);
        line.push(b' ');
        line.extend_from_slice(&words[((s >> 14) % 4096) as usize]);
        line.push(b' ');
        put_num(&mut line, b, 8);
        let mut f = [(0usize, 0usize); 5];
        let (mut k, mut st) = (0, 0);
        for (i, &c) in line.iter().enumerate() {
            if c == b' ' {
                f[k] = (st, i);
                k += 1;
                st = i + 1;
            }
        }
        f[k] = (st, line.len());
        let (lo, hi) = f[1];
        *counts.entry(pack(&line[lo..hi])).or_insert(0) += 1;
        joined.clear();
        for (n, j) in [3usize, 2, 1, 0].iter().enumerate() {
            if n > 0 {
                joined.push(b',');
            }
            joined.extend_from_slice(&line[f[*j].0..f[*j].1]);
        }
        total_len += (line.len() + joined.len() + 5) as i64;
        if joined.windows(2).any(|w| w == b"aa") {
            hits += 1;
        }
    }
    let sq: i64 = counts.values().map(|v| v * v).sum();
    counts.len() as i64 * 1000003 + sq + total_len + hits * 31
}

fn keys(div: i64) -> i64 {
    let mut counts: Map = Map::default();
    for i in 0..(2000000 / div) {
        let mut buf = [0u8; 16];
        buf[0] = b'k';
        let mut n = 1;
        let v = (i * 7919) % 50021;
        if v == 0 {
            buf[1] = b'0';
            n = 2;
        } else {
            let mut digits = [0u8; 8];
            let mut d = 0;
            let mut t = v;
            while t > 0 {
                digits[d] = b'0' + (t % 10) as u8;
                d += 1;
                t /= 10;
            }
            while d > 0 {
                d -= 1;
                buf[n] = digits[d];
                n += 1;
            }
        }
        let _ = n;
        *counts.entry((u64::from_le_bytes(buf[..8].try_into().unwrap()), u64::from_le_bytes(buf[8..].try_into().unwrap()))).or_insert(0) += 1;
    }
    let sq: i64 = counts.iter().map(|(k, v)| v * v + key_len(k)).sum();
    counts.len() as i64 * 1000003 + sq
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let div: i64 = a.get(1).and_then(|s| s.parse().ok()).unwrap_or(1);
    if a[0] == "lines" {
        println!("{}", lines(div));
    } else {
        println!("{}", keys(div));
    }
}
