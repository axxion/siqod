// Class 8 (control, 9.183), idiomatic Rust: iterator zip and sum (vectorised by LLVM).
#[inline(never)]
fn dot(x: &[i64], y: &[i64]) -> i64 {
    x.iter().zip(y).map(|(a, b)| a * b).sum()
}

fn main() {
    let n = 1000000usize;
    let div: usize = std::env::args().nth(2).and_then(|s| s.parse().ok()).unwrap_or(1);
    let rounds = 200 / div;
    let mut x = vec![0i64; n];
    let mut y = vec![0i64; n];
    for i in 0..n {
        x[i] = ((i * 17 + 3) % 97) as i64;
        y[i] = ((i * 31 + 7) % 89) as i64;
    }
    let mut total = 0i64;
    for r in 0..rounds {
        x[r] += 1;
        total += dot(&x, &y);
    }
    println!("{}", total);
}
