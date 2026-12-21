// Double-precision dot product of two equal-length slices.
use std::hint::black_box;

#[inline(never)]
pub fn kernel(a: &[f64], b: &[f64]) -> f64 {
    let mut acc: f64 = 0.0;
    let n = a.len().min(b.len());
    for i in 0..n {
        acc += a[i] * b[i];
    }
    acc
}

fn main() {
    let n: usize = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(1024);
    let mut a = Vec::with_capacity(n);
    let mut b = Vec::with_capacity(n);
    for i in 0..n as i64 {
        a.push(((i * 17 + 3) % 97) as f64 * 0.125);
        b.push(((i * 31 + 7) % 89) as f64 * 0.0625);
    }
    println!("{}", kernel(black_box(&a), black_box(&b)).to_bits());
}
