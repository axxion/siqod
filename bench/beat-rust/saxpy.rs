// Class 8 (control, 9.183), idiomatic Rust: indexed loops.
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
        for i in 0..n {
            y[i] = a * x[i] + y[i];
        }
        for i in 0..n {
            y[i] = y[i] * 0.5;
        }
    }
    let mut sum = 0.0;
    for i in 0..n {
        sum += y[i];
    }
    println!("{}", sum.to_bits() as i64);
}
