// String scan counting occurrences of a target ASCII byte.
use std::hint::black_box;

#[inline(never)]
pub fn kernel(s: &str, target: u8) -> i64 {
    let bytes = s.as_bytes();
    let mut count: i64 = 0;
    for i in 0..bytes.len() {
        if bytes[i] == target {
            count += 1;
        }
    }
    count
}

fn main() {
    let reps: usize = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(64);
    let text = "the quick brown fox jumps over the lazy dog; 0123456789\n".repeat(reps);
    println!("{}", kernel(black_box(&text), black_box(111)));
}
