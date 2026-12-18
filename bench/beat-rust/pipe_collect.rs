// Class 5 (9.183), Rust with a `collect` after every stage: the shape Siqod's eager list methods have (9.185).
use std::env;

fn run(mode: &str, xs: &[i64], r: i64) -> i64 {
    match mode {
        "chain" => {
            let a: Vec<i64> = xs.iter().map(|&x| x * 3 + r).collect();
            let b: Vec<i64> = a.iter().copied().filter(|x| x % 3 != 0).collect();
            b.iter().sum()
        }
        "maps" => {
            let a: Vec<i64> = xs.iter().map(|&x| x + r).collect();
            let b: Vec<i64> = a.iter().map(|&x| x * 3).collect();
            let c: Vec<i64> = b.iter().copied().filter(|x| (x & 1) == 0).collect();
            let d: Vec<i64> = c.iter().map(|&x| x >> 1).collect();
            d.iter().sum()
        }
        _ => {
            let a: Vec<i64> = xs.iter().flat_map(|&x| vec![x, x + r]).collect();
            let b: Vec<i64> = a.iter().copied().filter(|x| x % 3 != 0).collect();
            b.iter().sum()
        }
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
