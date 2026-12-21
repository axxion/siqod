// Iterative 64-bit mixing hash loop (shift-xor-multiply avalanche).
use std::hint::black_box;

#[inline(never)]
pub fn kernel(xs: &[i64]) -> i64 {
    let mut h: i64 = 0x123456789abcdef;
    for i in 0..xs.len() {
        let mut k = xs[i];
        k ^= k >> 16;
        k = k.wrapping_mul(0x45d9f3b);
        k ^= k >> 16;
        h = (h ^ k).wrapping_mul(0x100000001b3);
    }
    h
}

fn main() {
    let n: usize = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(2048);
    let mut xs = Vec::with_capacity(n);
    for i in 0..n as i64 {
        xs.push(i * 104729 + 7919);
    }
    println!("{}", kernel(black_box(&xs)));
}
