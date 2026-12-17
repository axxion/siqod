// Class 8 (9.214), idiomatic Rust: the fixed tree of Siqod's `List[Float].dot` with `chunks_exact(4)`: four accumulators, the tail added to the first,
// (a0 + a1) + (a2 + a3). Same bits as the Siqod program.
#[inline(never)]
fn dot(x: &[f64], y: &[f64]) -> f64 {
    let (mut a0, mut a1, mut a2, mut a3) = (0.0f64, 0.0f64, 0.0f64, 0.0f64);
    let cx = x.chunks_exact(4);
    let cy = y.chunks_exact(4);
    let (rx, ry) = (cx.remainder(), cy.remainder());
    for (p, q) in cx.zip(cy) {
        a0 += p[0] * q[0];
        a1 += p[1] * q[1];
        a2 += p[2] * q[2];
        a3 += p[3] * q[3];
    }
    for (p, q) in rx.iter().zip(ry) {
        a0 += p * q;
    }
    (a0 + a1) + (a2 + a3)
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
