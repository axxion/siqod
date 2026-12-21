// Branchy integer loop counting Collatz steps for a single start value.
use std::hint::black_box;

#[inline(never)]
pub fn kernel(start: i64) -> i64 {
    let mut x = start;
    let mut steps: i64 = 0;
    while x > 1 {
        if (x & 1) == 0 {
            x >>= 1;
        } else {
            x = x * 3 + 1;
        }
        steps += 1;
    }
    steps
}

fn main() {
    let n: i64 = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(100);
    let mut total: i64 = 0;
    for i in 1..=n {
        total += kernel(black_box(i));
    }
    println!("{}", total);
}
