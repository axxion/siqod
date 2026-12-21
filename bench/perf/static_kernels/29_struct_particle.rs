// Struct array traversal updating 4-field float particles with wall bounce.
use std::hint::black_box;

pub struct Particle {
    pub x: f64,
    pub y: f64,
    pub vx: f64,
    pub vy: f64,
}

#[inline(never)]
pub fn kernel(ps: &mut [Particle], dt: f64) {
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
    let n: usize = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(1024);
    let mut ps = Vec::with_capacity(n);
    for i in 0..n as i64 {
        let a = ((i * 17 + 3) % 100) as f64 * 0.01;
        let b = ((i * 31 + 7) % 100) as f64 * 0.01;
        ps.push(Particle { x: a, y: b, vx: b - 0.5, vy: a - 0.5 });
    }
    kernel(black_box(&mut ps), black_box(0.01));
    let mut sx = 0.0f64;
    for p in &ps {
        sx += p.x + p.y;
    }
    println!("{}", sx.to_bits());
}
