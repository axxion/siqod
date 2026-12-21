// 64-bit FNV-1a hash loop over string bytes using wrapping multiplication.
use std::hint::black_box;

#[inline(never)]
pub fn kernel(s: &str) -> i64 {
    let bytes = s.as_bytes();
    let mut h: i64 = 1469598103934665603;
    for i in 0..bytes.len() {
        h = (h ^ (bytes[i] as i64)).wrapping_mul(1099511628211);
    }
    h
}

fn main() {
    let reps: usize = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(64);
    let text = "deterministic systems language benchmark payload ".repeat(reps);
    println!("{}", kernel(black_box(&text)));
}
