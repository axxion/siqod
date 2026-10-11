fn main() {
    let mut xs: Vec<i64> = Vec::new();
    for i in 0..std::hint::black_box(20000000i64) { xs.push(i); }
    println!("{}", xs.len());
    println!("{}", xs[19999999]);
}
