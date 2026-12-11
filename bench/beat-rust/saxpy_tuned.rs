// Class 8 (control, 9.183), hand-tuned Rust: the two passes fused into one over zipped slices (same operations per
// element, same bits), vectorised.
fn main() {
    let n = 100000usize;
    let div: usize = std::env::args().nth(2).and_then(|s| s.parse().ok()).unwrap_or(1);
    let rounds = 2000 / div;
    let mut x = vec![0.0f64; n];
    let mut y = vec![0.0f64; n];
    for i in 0..n {
        x[i] = ((i * 17 + 3) % 97) as f64 * 0.01;
        y[i] = ((i * 31 + 7) % 89) as f64 * 0.01;
    }
    for r in 0..rounds {
        let a = 0.5 + (r % 7) as f64 * 0.125;
        for (yi, &xi) in y.iter_mut().zip(&x) {
            *yi = (a * xi + *yi) * 0.5;
        }
    }
    let mut sum = 0.0;
    for &v in &y {
        sum += v;
    }
    println!("{}", sum.to_bits() as i64);
}
