// Class 6 expert Rust (particles): L1-tiled loop interchange (40 steps per 2048-particle tile, exact same bits!)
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
    const TILE: usize = 2048;
    let dt = 0.01f64;
    let mut start = 0;
    while start < n {
        let end = (start + TILE).min(n);
        let xs = &mut x[start..end];
        let ys = &mut y[start..end];
        let vxs = &mut vx[start..end];
        let vys = &mut vy[start..end];
        for _ in 0..40 {
            for (((px, py), pvx), pvy) in xs.iter_mut().zip(ys.iter_mut()).zip(vxs.iter_mut()).zip(vys.iter_mut()) {
                *px = *px + *pvx * dt;
                *py = *py + *pvy * dt;
                if *px < 0.0 || *px > 1.0 { *pvx = 0.0 - *pvx; }
                if *py < 0.0 || *py > 1.0 { *pvy = 0.0 - *pvy; }
            }
        }
        start = end;
    }
    let mut sx = 0.0f64;
    let mut sy = 0.0f64;
    for i in 0..n {
        sx += x[i];
        sy += y[i];
    }
    println!("{} {}", sx.to_bits() as i64, sy.to_bits() as i64);
}
