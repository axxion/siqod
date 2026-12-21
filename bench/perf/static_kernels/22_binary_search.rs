// Iterative binary search over a sorted integer slice.
use std::hint::black_box;

#[inline(never)]
pub fn kernel(xs: &[i64], target: i64) -> i64 {
    let mut lo: usize = 0;
    let mut hi: usize = xs.len();
    while lo < hi {
        let mid = lo + ((hi - lo) >> 1);
        let v = xs[mid];
        if v < target {
            lo = mid + 1;
        } else if v > target {
            hi = mid;
        } else {
            return mid as i64;
        }
    }
    -1
}

fn main() {
    let n: usize = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(2048);
    let mut xs = Vec::with_capacity(n);
    for i in 0..n as i64 {
        xs.push(i * 3);
    }
    let mut found: i64 = 0;
    for q in 0..n as i64 {
        found += kernel(black_box(&xs), black_box(q * 3));
    }
    println!("{}", found);
}
