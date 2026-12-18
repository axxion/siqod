// Class 8 (control, 9.183), hand-tuned Rust: portable SHA-256 with a 16-word circular schedule computed on the fly and the
// rounds unrolled by eight (no register shuffle: the names rotate instead), no bounds tests.
const K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5, 0xd807aa98, 0x12835b01,
    0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc,
    0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147,
    0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116, 0x1e376c08,
    0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3, 0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208,
    0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

macro_rules! round {
    ($a:ident, $b:ident, $c:ident, $d:ident, $e:ident, $f:ident, $g:ident, $h:ident, $k:expr, $w:expr) => {
        let t1 = $h
            .wrapping_add($e.rotate_right(6) ^ $e.rotate_right(11) ^ $e.rotate_right(25))
            .wrapping_add(($e & $f) ^ (!$e & $g))
            .wrapping_add($k)
            .wrapping_add($w);
        let t2 = ($a.rotate_right(2) ^ $a.rotate_right(13) ^ $a.rotate_right(22)).wrapping_add(($a & $b) ^ ($a & $c) ^ ($b & $c));
        $d = $d.wrapping_add(t1);
        $h = t1.wrapping_add(t2);
    };
}

#[inline(never)]
fn compress(h: &mut [u32; 8], block: &[u8; 64]) {
    let mut w = [0u32; 16];
    for i in 0..16 {
        w[i] = u32::from_be_bytes([block[4 * i], block[4 * i + 1], block[4 * i + 2], block[4 * i + 3]]);
    }
    let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = *h;
    let mut i = 0;
    while i < 64 {
        if i >= 16 {
            for j in 0..16 {
                let x = w[(j + 1) & 15];
                let y = w[(j + 14) & 15];
                let s0 = x.rotate_right(7) ^ x.rotate_right(18) ^ (x >> 3);
                let s1 = y.rotate_right(17) ^ y.rotate_right(19) ^ (y >> 10);
                w[j] = w[j].wrapping_add(s0).wrapping_add(w[(j + 9) & 15]).wrapping_add(s1);
            }
        }
        round!(a, b, c, d, e, f, g, hh, K[i], w[0]);
        round!(hh, a, b, c, d, e, f, g, K[i + 1], w[1]);
        round!(g, hh, a, b, c, d, e, f, K[i + 2], w[2]);
        round!(f, g, hh, a, b, c, d, e, K[i + 3], w[3]);
        round!(e, f, g, hh, a, b, c, d, K[i + 4], w[4]);
        round!(d, e, f, g, hh, a, b, c, K[i + 5], w[5]);
        round!(c, d, e, f, g, hh, a, b, K[i + 6], w[6]);
        round!(b, c, d, e, f, g, hh, a, K[i + 7], w[7]);
        round!(a, b, c, d, e, f, g, hh, K[i + 8], w[8]);
        round!(hh, a, b, c, d, e, f, g, K[i + 9], w[9]);
        round!(g, hh, a, b, c, d, e, f, K[i + 10], w[10]);
        round!(f, g, hh, a, b, c, d, e, K[i + 11], w[11]);
        round!(e, f, g, hh, a, b, c, d, K[i + 12], w[12]);
        round!(d, e, f, g, hh, a, b, c, K[i + 13], w[13]);
        round!(c, d, e, f, g, hh, a, b, K[i + 14], w[14]);
        round!(b, c, d, e, f, g, hh, a, K[i + 15], w[15]);
        i += 16;
    }
    for (x, y) in h.iter_mut().zip([a, b, c, d, e, f, g, hh]) {
        *x = x.wrapping_add(y);
    }
}

fn sha256(data: &[u8]) -> [u8; 32] {
    let mut h: [u32; 8] = [0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19];
    let mut chunks = data.chunks_exact(64);
    for block in &mut chunks {
        compress(&mut h, block.try_into().unwrap());
    }
    let mut tail = chunks.remainder().to_vec();
    tail.push(0x80);
    while tail.len() % 64 != 56 {
        tail.push(0);
    }
    tail.extend_from_slice(&((data.len() as u64) * 8).to_be_bytes());
    for block in tail.chunks_exact(64) {
        compress(&mut h, block.try_into().unwrap());
    }
    let mut out = [0u8; 32];
    for (i, v) in h.iter().enumerate() {
        out[4 * i..4 * i + 4].copy_from_slice(&v.to_be_bytes());
    }
    out
}

fn pattern(units: usize) -> Vec<u8> {
    let mut unit = Vec::with_capacity(1024);
    let mut x: i64 = 12345;
    for _ in 0..1024 {
        x = (x * 1103515245 + 12345) & 0x7fffffff;
        unit.push(((x >> 16) & 255) as u8);
    }
    let mut v = Vec::with_capacity(units * 1024);
    for _ in 0..units {
        v.extend_from_slice(&unit);
    }
    v
}

fn main() {
    let div: usize = std::env::args().nth(2).and_then(|s| s.parse().ok()).unwrap_or(1);
    let data = pattern((1024 / div).max(1));
    let mut d = sha256(&data);
    for _ in 1..16 {
        d = sha256(std::hint::black_box(&data));
    }
    let hex: String = d.iter().map(|b| format!("{:02x}", b)).collect();
    println!("{}", hex);
}
