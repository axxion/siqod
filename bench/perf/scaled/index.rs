fn main() {
    let xs: Vec<i64> = std::hint::black_box((0..1000).collect());
    let mut t = 0i64;
    for i in 0..std::hint::black_box(50000000i64) { t += xs[std::hint::black_box((i % 1000) as usize)]; }
    println!("{}", t);
}
