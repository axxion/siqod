// In-place double-precision SAXPY (y[i] = alpha * x[i] + y[i]).
use std::hint::black_box;

#[inline(never)]
pub fn kernel(alpha: f64, x: &[f64], y: &mut [f64]) {
    let n = x.len().min(y.len());
    for i in 0..n {
        y[i] = alpha * x[i] + y[i];
    }
}

fn main() {
    let n: usize = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(1024);
    let mut x = Vec::with_capacity(n);
    let mut y = Vec::with_capacity(n);
    for i in 0..n as i64 {
        x.push(((i * 17 + 3) % 97) as f64 * 0.125);
        y.push(((i * 23 + 1) % 83) as f64 * 0.0625);
    }
    kernel(black_box(1.5), black_box(&x), black_box(&mut y));
    let mut sum: f64 = 0.0;
    for i in 0..n {
        sum += y[i];
    }
    println!("{}", sum.to_bits());
}
