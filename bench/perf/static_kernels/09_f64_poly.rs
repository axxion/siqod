// Horner polynomial evaluation accumulated over a slice of floats.
use std::hint::black_box;

#[inline(never)]
pub fn kernel(xs: &[f64], c0: f64, c1: f64, c2: f64, c3: f64) -> f64 {
    let mut acc: f64 = 0.0;
    for i in 0..xs.len() {
        let x = xs[i];
        let p = ((c3 * x + c2) * x + c1) * x + c0;
        acc += p;
    }
    acc
}

fn main() {
    let n: usize = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(1024);
    let mut xs = Vec::with_capacity(n);
    for i in 0..n as i64 {
        xs.push(((i * 13 + 7) % 64) as f64 * 0.03125);
    }
    println!("{}", kernel(black_box(&xs), black_box(1.0), black_box(0.5), black_box(0.25), black_box(0.125)).to_bits());
}
