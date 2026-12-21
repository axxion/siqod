// 256-bin frequency histogram with indirect indexed updates.
use std::hint::black_box;

#[inline(never)]
pub fn kernel(data: &[i64], bins: &mut [i64]) {
    for i in 0..data.len() {
        let b = (data[i] & 255) as usize;
        bins[b] += 1;
    }
}

fn main() {
    let n: usize = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(4096);
    let mut data = Vec::with_capacity(n);
    for i in 0..n as i64 {
        data.push((i * 73 + 19) & 255);
    }
    let mut bins = vec![0i64; 256];
    kernel(black_box(&data), black_box(&mut bins));
    let mut acc: i64 = 0;
    for i in 0..256 {
        acc += bins[i] * (i as i64 + 1);
    }
    println!("{}", acc);
}
