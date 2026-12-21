// Integer linear combination across two parallel slices.
use std::hint::black_box;

#[inline(never)]
pub fn kernel(a: &[i64], b: &[i64]) -> i64 {
    let mut acc: i64 = 0;
    let n = a.len().min(b.len());
    for i in 0..n {
        acc += a[i] * 3 + b[i] * 5;
    }
    acc
}

fn main() {
    let n: usize = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(1024);
    let mut a = Vec::with_capacity(n);
    let mut b = Vec::with_capacity(n);
    for i in 0..n as i64 {
        a.push((i * 13 + 1) % 89);
        b.push((i * 29 + 7) % 83);
    }
    println!("{}", kernel(black_box(&a), black_box(&b)));
}
