fn main() {
    let n = std::env::args().nth(1).unwrap().parse::<usize>().unwrap();
    let mut x: i64 = 12345;
    let mut xs: Vec<i64> = Vec::new();
    for _ in 0..n {
        x = (x * 1103515245 + 12345) % 2147483648;
        xs.push(x);
    }
    xs.sort();
    let mut h: i64 = 0;
    for v in &xs {
        h = (h * 31 + v) % 1000000007;
    }
    println!("{} {} {} {}", xs[0], xs[n / 2], xs[n - 1], h);
}
