// DJB2 hash loop over an integer byte stream using shift and wrapping add.
use std::hint::black_box;

#[inline(never)]
pub fn kernel(data: &[i64]) -> i64 {
    let mut h: i64 = 5381;
    for i in 0..data.len() {
        h = (h.wrapping_shl(5).wrapping_add(h)).wrapping_add(data[i]);
    }
    h
}

fn main() {
    let n: usize = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(2048);
    let mut data = Vec::with_capacity(n);
    for i in 0..n as i64 {
        data.push((i * 41 + 13) & 255);
    }
    println!("{}", kernel(black_box(&data)));
}
