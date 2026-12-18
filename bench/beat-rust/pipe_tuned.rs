// Class 5 (9.183), hand-tuned Rust: the fused hand loop, one pass, nothing allocated.
use std::env;

fn run(mode: &str, xs: &[i64], r: i64) -> i64 {
    let mut t: i64 = 0;
    match mode {
        "chain" => {
            for &x in xs {
                let y = x * 3 + r;
                if y % 3 != 0 {
                    t += y;
                }
            }
        }
        "maps" => {
            for &x in xs {
                let y = (x + r) * 3;
                if (y & 1) == 0 {
                    t += y >> 1;
                }
            }
        }
        _ => {
            for &x in xs {
                if x % 3 != 0 {
                    t += x;
                }
                let y = x + r;
                if y % 3 != 0 {
                    t += y;
                }
            }
        }
    }
    t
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
