// g07_mandelbrot.rs: Mandelbrot 1000x1000 (max 50 iters)
fn main() {
    let div: i64 = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(1);
    let size: i64 = if div > 1 { 100 } else { 1000 };
    let inv = 2.0 / size as f64;
    let mut acc: i64 = 0;
    for y in 0..size {
        let ci = y as f64 * inv - 1.0;
        let mut bit = 0;
        let mut byte_val = 0i64;
        for x in 0..size {
            let cr = x as f64 * inv - 1.5;
            let mut zr = 0.0f64;
            let mut zi = 0.0f64;
            let mut tr = 0.0f64;
            let mut ti = 0.0f64;
            let mut inside = 1i64;
            for _ in 0..50 {
                zi = 2.0 * zr * zi + ci;
                zr = tr - ti + cr;
                tr = zr * zr;
                ti = zi * zi;
                if tr + ti > 4.0 {
                    inside = 0;
                    break;
                }
            }
            byte_val = (byte_val << 1) | inside;
            bit += 1;
            if bit == 8 {
                acc = (acc * 31 + byte_val) % 1000000007;
                bit = 0;
                byte_val = 0;
            }
        }
        if bit > 0 {
            byte_val <<= 8 - bit;
            acc = (acc * 31 + byte_val) % 1000000007;
        }
    }
    println!("{}", acc);
}
