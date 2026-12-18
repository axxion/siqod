fn main() {
    let (a, b) = (std::hint::black_box(40000i64), 4000i64);
    let mut t = 0i64;
    for i in 0..a { for j in 0..b { t += (i * j) % 7; } }
    println!("{}", t);
}
