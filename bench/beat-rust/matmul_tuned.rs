// Class 8 (control, 9.183), hand-tuned Rust: row slices zipped, no bounds tests, the inner loop vectorised
// (each element still adds in the order of k, so the bits equal the plain loops').
#[inline(never)]
fn matmul(n: usize, a: &[f64], b: &[f64], c: &mut [f64]) {
    for (arow, crow) in a.chunks_exact(n).zip(c.chunks_exact_mut(n)) {
        for (&aik, brow) in arow.iter().zip(b.chunks_exact(n)) {
            for (cj, &bj) in crow.iter_mut().zip(brow) {
                *cj += aik * bj;
            }
        }
    }
}

fn main() {
    let div: usize = std::env::args().nth(2).and_then(|s| s.parse().ok()).unwrap_or(1);
    let n: usize = std::hint::black_box((512 / div).max(8));
    let mut a = vec![0.0f64; n * n];
    let mut b = vec![0.0f64; n * n];
    let mut c = vec![0.0f64; n * n];
    for i in 0..(n * n) {
        a[i] = ((i * 17 + 3) % 97) as f64 * 0.01;
        b[i] = ((i * 31 + 7) % 89) as f64 * 0.01;
    }
    matmul(n, &a, &b, &mut c);
    let mut sum = 0.0;
    for &x in &c {
        sum += x;
    }
    println!("{}", sum.to_bits() as i64);
}
