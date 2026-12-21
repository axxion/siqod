// Single-pass minimum and maximum scan over an integer slice.
use std::hint::black_box;

#[inline(never)]
pub fn kernel(xs: &[i64]) -> i64 {
    if xs.is_empty() {
        return 0;
    }
    let mut lo = xs[0];
    let mut hi = xs[0];
    for i in 1..xs.len() {
        let v = xs[i];
        if v < lo {
            lo = v;
        }
        if v > hi {
            hi = v;
        }
    }
    hi - lo
}

fn main() {
    let n: usize = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(1024);
    let mut xs = Vec::with_capacity(n);
    for i in 0..n as i64 {
        xs.push(((i * 37 + 11) % 1009) - 500);
    }
    println!("{}", kernel(black_box(&xs)));
}
