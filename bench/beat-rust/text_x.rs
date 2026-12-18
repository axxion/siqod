// Class 2 expert Rust: pre-sized HashMap, stack [u8; 64] line buffer, 2-digit table, single u64 key for `keys`
use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hasher};

#[derive(Default)]
struct Fx(u64);
impl Hasher for Fx {
    fn finish(&self) -> u64 { self.0.rotate_left(26) }
    fn write(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.0 = (self.0.rotate_left(5) ^ b as u64).wrapping_mul(0x517cc1b727220a95);
        }
    }
    fn write_u64(&mut self, i: u64) {
        self.0 = (self.0.rotate_left(5) ^ i).wrapping_mul(0x517cc1b727220a95);
    }
}
type Map64 = HashMap<u64, i64, BuildHasherDefault<Fx>>;

static DIGITS2: &[u8; 200] = b"00010203040506070809101112131415161718192021222324252627282930313233343536373839404142434445464748495051525354555657585960616263646566676869707172737475767778798081828384858687888990919293949596979899";

#[inline(always)]
fn put_fixed(buf: &mut [u8], mut v: u32) {
    let mut i = buf.len();
    while i >= 2 {
        i -= 2;
        let d = ((v % 100) * 2) as usize;
        v /= 100;
        buf[i] = DIGITS2[d];
        buf[i + 1] = DIGITS2[d + 1];
    }
    if i == 1 {
        buf[0] = b'0' + (v % 10) as u8;
    }
}

fn lines(div: i64) -> i64 {
    let mut words: Vec<[u8; 8]> = Vec::with_capacity(4096);
    let mut s: i64 = 12345;
    for _ in 0..4096 {
        let mut w = [0u8; 8];
        for c in w.iter_mut() {
            s = (s * 1103515245 + 12345) % 2147483648;
            *c = 97 + ((s >> 8) % 26) as u8;
        }
        words.push(w);
    }
    let mut counts: Map64 = Map64::with_capacity_and_hasher(8192, Default::default());
    let mut total_len: i64 = 0;
    let mut hits: i64 = 0;
    let mut line = [b' '; 43];
    let mut joined = [b','; 34];
    for _ in 0..(500000 / div) {
        s = (s * 1103515245 + 12345) % 2147483648;
        let a = (s % 10000000) as u32;
        s = (s * 1103515245 + 12345) % 2147483648;
        let b = (s % 100000000) as u32;
        put_fixed(&mut line[0..7], a);
        line[8..16].copy_from_slice(&words[((s >> 4) % 4096) as usize]);
        line[17..25].copy_from_slice(&words[((s >> 9) % 4096) as usize]);
        line[26..34].copy_from_slice(&words[((s >> 14) % 4096) as usize]);
        put_fixed(&mut line[35..43], b);
        // Find space-delimited fields in the 43-byte line
        let mut f = [(0usize, 0usize); 5];
        let (mut k, mut st) = (0usize, 0usize);
        for (i, &c) in line.iter().enumerate() {
            if c == b' ' {
                f[k] = (st, i);
                k += 1;
                st = i + 1;
            }
        }
        f[k] = (st, line.len());
        let key = u64::from_le_bytes(line[f[1].0..f[1].1].try_into().unwrap());
        if let Some(v) = counts.get_mut(&key) {
            *v += 1;
        } else {
            counts.insert(key, 1);
        }
        let mut pos = 0usize;
        for (n, &j) in [3usize, 2, 1, 0].iter().enumerate() {
            if n > 0 {
                joined[pos] = b',';
                pos += 1;
            }
            let sl = &line[f[j].0..f[j].1];
            joined[pos..pos + sl.len()].copy_from_slice(sl);
            pos += sl.len();
        }
        total_len += (line.len() + pos + 5) as i64;
        if joined[..pos].windows(2).any(|w| w == b"aa") {
            hits += 1;
        }
    }
    let sq: i64 = counts.values().map(|v| v * v).sum();
    counts.len() as i64 * 1000003 + sq + total_len + hits * 31
}

fn keys(div: i64) -> i64 {
    let mut counts: Map64 = Map64::with_capacity_and_hasher(65536, Default::default());
    for i in 0..(2000000 / div) {
        let mut buf = [0u8; 8];
        buf[0] = b'k';
        let mut v = ((i * 7919) % 50021) as u32;
        if v == 0 {
            buf[1] = b'0';
        } else {
            let mut tmp = [0u8; 6];
            let mut d = 0usize;
            while v >= 100 {
                let idx = ((v % 100) * 2) as usize;
                v /= 100;
                tmp[d] = DIGITS2[idx + 1];
                tmp[d + 1] = DIGITS2[idx];
                d += 2;
            }
            if v >= 10 {
                let idx = (v * 2) as usize;
                tmp[d] = DIGITS2[idx + 1];
                tmp[d + 1] = DIGITS2[idx];
                d += 2;
            } else {
                tmp[d] = b'0' + v as u8;
                d += 1;
            }
            let mut p = 1usize;
            while d > 0 {
                d -= 1;
                buf[p] = tmp[d];
                p += 1;
            }
        }
        let k = u64::from_le_bytes(buf);
        if let Some(c) = counts.get_mut(&k) {
            *c += 1;
        } else {
            counts.insert(k, 1);
        }
    }
    let sq: i64 = counts.iter().map(|(&k, &v)| {
        let len = k.to_le_bytes().iter().filter(|&&b| b != 0).count() as i64;
        v * v + len
    }).sum();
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
