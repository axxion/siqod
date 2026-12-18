use std::hint::black_box;
#[derive(Clone, Copy)]
struct P { x: i64, y: i64 }
fn step(p: P) -> P { P { x: (p.x + p.y) % 1000003, y: p.y + 1 } }
fn main() {
    let mut p = P { x: 0, y: 1 };
    for _ in 0..200000000i64 { p = step(black_box(p)); }
    println!("{}", p.x);
}
