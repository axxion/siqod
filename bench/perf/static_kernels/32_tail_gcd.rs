// Tail-recursive Euclidean GCD exercising tail-call optimization.
use std::hint::black_box;

#[inline(never)]
pub fn kernel(a: i64, b: i64) -> i64 {
    if b == 0 {
        a
    } else {
        kernel(b, a % b)
    }
}

fn main() {
    let n: i64 = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(512);
    let mut acc: i64 = 0;
    for i in 1..=n {
        acc += kernel(black_box(i * 97 + 13), black_box(i * 41 + 7));
    }
    println!("{}", acc);
}
