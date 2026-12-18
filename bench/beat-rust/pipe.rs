// Class 5 (9.183), idiomatic Rust: one iterator chain, no allocation between stages.
use std::env;

fn run(mode: &str, xs: &[i64], r: i64) -> i64 {
    match mode {
        "chain" => xs.iter().map(|&x| x * 3 + r).filter(|x| x % 3 != 0).sum(),
        "maps" => xs.iter().map(|&x| x + r).map(|x| x * 3).filter(|x| (x & 1) == 0).map(|x| x >> 1).sum(),
        _ => xs.iter().flat_map(|&x| [x, x + r]).filter(|x| x % 3 != 0).sum(),
    }
}

fn main() {
    let a: Vec<String> = env::args().skip(1).collect();
    let mode = a[0].as_str();
    let div: usize = a.get(1).and_then(|s| s.parse().ok()).unwrap_or(1);
    let n = 1000000 / div;
    let mut xs: Vec<i64> = Vec::with_capacity(n);
    let mut s: i64 = 12345;
    for _ in 0..n {
        s = (s * 1103515245 + 12345) % 2147483648;
        xs.push(s % 1000);
    }
    let mut acc: i64 = 0;
    for r in 0..30 {
        acc += run(mode, &xs, r);
    }
    println!("{}", acc);
}
