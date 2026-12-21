// String byte scan folding ASCII uppercase letters to lowercase and summing codes.
use std::hint::black_box;

#[inline(never)]
pub fn kernel(s: &str) -> i64 {
    let bytes = s.as_bytes();
    let mut acc: i64 = 0;
    for i in 0..bytes.len() {
        let b = bytes[i];
        let c = if b >= 65 && b <= 90 { b + 32 } else { b };
        acc += c as i64;
    }
    acc
}

fn main() {
    let reps: usize = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(64);
    let text = "Hello World 12345 ABCDEF xyz!\n".repeat(reps);
    println!("{}", kernel(black_box(&text)));
}
