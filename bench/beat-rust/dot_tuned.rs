// Class 8 (control, 9.183), hand-tuned Rust: a plain loop over slices of equal length (no bounds tests). The order of the
// additions is the one of the Siqod program, so the bits are the same; it cannot be vectorised without changing them.
#[inline(never)]
fn dot(x: &[f64], y: &[f64]) -> f64 {
    let y = &y[..x.len()];
    let mut s = 0.0;
    for i in 0..x.len() {
        s += x[i] * y[i];
    }
    s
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
