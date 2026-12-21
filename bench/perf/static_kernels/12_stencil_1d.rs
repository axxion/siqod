// Three-point 1D stencil computing weighted neighbor averages.
use std::hint::black_box;

#[inline(never)]
pub fn kernel(a: &[f64], out: &mut [f64]) {
    let n = a.len().min(out.len());
    if n < 3 {
        return;
    }
    for i in 1..(n - 1) {
        out[i] = 0.25 * a[i - 1] + 0.5 * a[i] + 0.25 * a[i + 1];
    }
}

fn main() {
    let n: usize = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(1024);
    let mut a = Vec::with_capacity(n);
    let mut out = vec![0.0f64; n];
    for i in 0..n as i64 {
        a.push(((i * 29 + 5) % 97) as f64 * 0.125);
    }
    kernel(black_box(&a), black_box(&mut out));
    let mut sum: f64 = 0.0;
    for v in &out {
        sum += *v;
    }
    println!("{}", sum.to_bits());
}
