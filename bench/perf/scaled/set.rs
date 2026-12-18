fn main() {
    let mut xs: Vec<i64> = vec![0; 1000];
    let n = std::hint::black_box(20000000i64);
    for i in 0..n { let k = std::hint::black_box((i % 1000) as usize); xs[k] = i; }
    println!("{}", xs[0]);
    println!("{}", xs[999]);
}
