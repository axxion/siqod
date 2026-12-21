// Bitwise XOR and rotate-left accumulation loop over integers.
use std::hint::black_box;

#[inline(never)]
pub fn kernel(xs: &[i64]) -> i64 {
    let mut acc: i64 = 0;
    for i in 0..xs.len() {
        acc = (acc ^ xs[i]).rotate_left(7);
    }
    acc
}

fn main() {
    let n: usize = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(1024);
    let mut xs = Vec::with_capacity(n);
    let mut s: i64 = 987654321;
    for _ in 0..n {
        s = s.wrapping_mul(6364136223846793005).wrapping_add(1);
        xs.push(s);
    }
    println!("{}", kernel(black_box(&xs)));
}
