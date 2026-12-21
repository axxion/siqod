// In-place insertion sort with inner shift loop.
use std::hint::black_box;

#[inline(never)]
pub fn kernel(xs: &mut [i64]) {
    let n = xs.len();
    for i in 1..n {
        let key = xs[i];
        let mut j = i as isize - 1;
        while j >= 0 && xs[j as usize] > key {
            xs[(j + 1) as usize] = xs[j as usize];
            j -= 1;
        }
        xs[(j + 1) as usize] = key;
    }
}

fn main() {
    let n: usize = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(256);
    let mut xs = Vec::with_capacity(n);
    for i in 0..n as i64 {
        xs.push((i * 137 + 29) % 1009);
    }
    kernel(black_box(&mut xs));
    println!("{}", xs[0] + xs[n - 1]);
}
