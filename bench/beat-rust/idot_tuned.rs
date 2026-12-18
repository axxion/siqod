// Class 8 (control, 9.183), hand-tuned Rust: four independent partial sums over chunks of 4 (an integer sum may be
// regrouped; the result is the same).
#[inline(never)]
fn dot(x: &[i64], y: &[i64]) -> i64 {
    let mut s = [0i64; 4];
    let (cx, cy) = (x.chunks_exact(4), y.chunks_exact(4));
    let (rx, ry) = (cx.remainder(), cy.remainder());
    for (a, b) in cx.zip(cy) {
        for l in 0..4 {
            s[l] += a[l] * b[l];
        }
    }
    let mut t = s[0] + s[1] + s[2] + s[3];
    for (a, b) in rx.iter().zip(ry) {
        t += a * b;
    }
    t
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
