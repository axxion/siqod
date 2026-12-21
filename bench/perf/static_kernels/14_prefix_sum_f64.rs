// In-place inclusive prefix sum over a slice of floats.
use std::hint::black_box;

#[inline(never)]
pub fn kernel(a: &mut [f64]) {
    for i in 1..a.len() {
        a[i] = a[i] + a[i - 1];
    }
}

fn main() {
    let n: usize = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(1024);
    let mut a = Vec::with_capacity(n);
    for i in 0..n as i64 {
        a.push(((i * 11 + 3) % 31) as f64 * 0.25);
    }
    kernel(black_box(&mut a));
    println!("{}", a[n - 1].to_bits());
}
