// Class 6 (9.183), idiomatic Rust: a `Vec` of `Copy` structs, indexed loops.
#[derive(Clone, Copy)]
struct P {
    x: f64,
    y: f64,
    vx: f64,
    vy: f64,
}

fn step(ps: &mut Vec<P>, dt: f64) {
    for i in 0..ps.len() {
        ps[i].x = ps[i].x + ps[i].vx * dt;
        ps[i].y = ps[i].y + ps[i].vy * dt;
        if ps[i].x < 0.0 || ps[i].x > 1.0 {
            ps[i].vx = 0.0 - ps[i].vx;
        }
        if ps[i].y < 0.0 || ps[i].y > 1.0 {
            ps[i].vy = 0.0 - ps[i].vy;
        }
    }
}

fn main() {
    let div: usize = std::env::args().nth(2).and_then(|s| s.parse().ok()).unwrap_or(1);
    let n = 1000000 / div;
    let mut s: i64 = 12345;
    let mut ps: Vec<P> = Vec::new();
    for _ in 0..n {
        s = (s * 1103515245 + 12345) % 2147483648;
        let a = s as f64 / 2147483648.0;
        s = (s * 1103515245 + 12345) % 2147483648;
        let b = s as f64 / 2147483648.0;
        ps.push(P { x: a, y: b, vx: b - 0.5, vy: a - 0.5 });
    }
    for _ in 0..40 {
        step(&mut ps, 0.01);
    }
    let mut sx = 0.0f64;
    let mut sy = 0.0f64;
    for p in &ps {
        sx += p.x;
        sy += p.y;
    }
    println!("{} {}", sx.to_bits() as i64, sy.to_bits() as i64);
}
