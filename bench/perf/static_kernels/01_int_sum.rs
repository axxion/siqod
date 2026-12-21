// Integer reduction loop over a slice of 64-bit integers.
use std::hint::black_box;

#[inline(never)]
pub fn kernel(xs: &[i64]) -> i64 {
    if xs.is_empty() {
        return 0;
    }
    let mut acc: i64 = 0;
    for i in 0..xs.len() {
        acc += xs[i];
    }
    acc
}

fn main() {
    let n: usize = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(1024);
    let mut xs = Vec::with_capacity(n);
    for i in 0..n as i64 {
        xs.push((i * 17 + 3) % 97);
    }
    println!("{}", kernel(black_box(&xs)));
}
