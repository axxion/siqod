fn sum(xs: &[i64]) -> i64 {
    let mut t = 0i64;
    for i in 0..xs.len() { t += xs[i]; }
    t
}
fn main() {
    let xs: Vec<i64> = std::hint::black_box((0..1000).collect());
    let mut t = 0i64;
    for r in 0..std::hint::black_box(100000i64) { t += sum(std::hint::black_box(&xs)) - r; }
    println!("{}", t);
}
