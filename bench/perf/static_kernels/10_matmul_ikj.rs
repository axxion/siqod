// Dense matrix multiply in i-k-j loop order for contiguous inner writes.
use std::hint::black_box;

#[inline(never)]
pub fn kernel(n: usize, a: &[f64], b: &[f64], c: &mut [f64]) {
    for i in 0..n {
        let row = i * n;
        for k in 0..n {
            let aik = a[row + k];
            let brow = k * n;
            for j in 0..n {
                c[row + j] = c[row + j] + aik * b[brow + j];
            }
        }
    }
}

fn main() {
    let n: usize = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(32);
    let mut a = Vec::with_capacity(n * n);
    let mut b = Vec::with_capacity(n * n);
    let mut c = vec![0.0f64; n * n];
    for i in 0..(n * n) as i64 {
        a.push(((i * 17 + 3) % 97) as f64 * 0.0625);
        b.push(((i * 31 + 7) % 89) as f64 * 0.0625);
    }
    kernel(black_box(n), black_box(&a), black_box(&b), black_box(&mut c));
    let mut sum: f64 = 0.0;
    for v in &c {
        sum += *v;
    }
    println!("{}", sum.to_bits());
}
