// Double-precision floating-point sum reduction over a slice.
use std::hint::black_box;

#[inline(never)]
pub fn kernel(xs: &[f64]) -> f64 {
    let mut acc: f64 = 0.0;
    for i in 0..xs.len() {
        acc += xs[i];
    }
    acc
}

fn main() {
    let n: usize = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(1024);
    let mut xs = Vec::with_capacity(n);
    for i in 0..n as i64 {
        xs.push(((i * 19 + 5) % 97) as f64 * 0.125);
    }
    println!("{}", kernel(black_box(&xs)).to_bits());
}
