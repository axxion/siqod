// Class 8 (control, 9.183), idiomatic Rust: iterator zip, sequential sum.
#[inline(never)]
fn dot(x: &[f64], y: &[f64]) -> f64 {
    x.iter().zip(y).map(|(a, b)| a * b).fold(0.0, |s, p| s + p)
}

fn main() {
    let n = 1000000usize;
    let div: usize = std::env::args().nth(2).and_then(|s| s.parse().ok()).unwrap_or(1);
    let rounds = 100 / div;
    let mut x = vec![0.0f64; n];
    let mut y = vec![0.0f64; n];
    for i in 0..n {
        x[i] = ((i * 17 + 3) % 97) as f64 * 0.01;
        y[i] = ((i * 31 + 7) % 89) as f64 * 0.01;
    }
    let mut total = 0.0;
    for r in 0..rounds {
        x[r] += 1.0;
        total += dot(&x, &y);
    }
    println!("{}", total.to_bits() as i64);
}
