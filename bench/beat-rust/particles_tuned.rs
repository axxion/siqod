// Class 6 (9.183), hand-tuned Rust: one array per field (structure of arrays), the step over zipped slices (no bounds
// tests, vectorisable), the same operations per element.
fn step(x: &mut [f64], y: &mut [f64], vx: &mut [f64], vy: &mut [f64], dt: f64) {
    for (((x, y), vx), vy) in x.iter_mut().zip(y.iter_mut()).zip(vx.iter_mut()).zip(vy.iter_mut()) {
        *x = *x + *vx * dt;
        *y = *y + *vy * dt;
        if *x < 0.0 || *x > 1.0 {
            *vx = 0.0 - *vx;
        }
        if *y < 0.0 || *y > 1.0 {
            *vy = 0.0 - *vy;
        }
    }
}

fn main() {
    let div: usize = std::env::args().nth(2).and_then(|s| s.parse().ok()).unwrap_or(1);
    let n = 1000000 / div;
    let mut s: i64 = 12345;
    let (mut x, mut y, mut vx, mut vy) = (Vec::with_capacity(n), Vec::with_capacity(n), Vec::with_capacity(n), Vec::with_capacity(n));
    for _ in 0..n {
        s = (s * 1103515245 + 12345) % 2147483648;
        let a = s as f64 / 2147483648.0;
        s = (s * 1103515245 + 12345) % 2147483648;
        let b = s as f64 / 2147483648.0;
        x.push(a);
        y.push(b);
        vx.push(b - 0.5);
        vy.push(a - 0.5);
    }
    for _ in 0..40 {
        step(&mut x, &mut y, &mut vx, &mut vy, 0.01);
    }
    let mut sx = 0.0f64;
    let mut sy = 0.0f64;
    for i in 0..n {
        sx += x[i];
        sy += y[i];
    }
    println!("{} {}", sx.to_bits() as i64, sy.to_bits() as i64);
}
