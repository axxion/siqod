// Bit population count and leading-zero reduction over a slice of integers.
use std::hint::black_box;

#[inline(never)]
pub fn kernel(xs: &[i64]) -> i64 {
    let mut acc: i64 = 0;
    for i in 0..xs.len() {
        let v = xs[i];
        acc += v.count_ones() as i64 + v.leading_zeros() as i64;
    }
    acc
}

fn main() {
    let n: usize = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(1024);
    let mut xs = Vec::with_capacity(n);
    let mut s: i64 = 1234567;
    for _ in 0..n {
        s = s.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        xs.push(s);
    }
    println!("{}", kernel(black_box(&xs)));
}
