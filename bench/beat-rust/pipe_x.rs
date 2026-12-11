// Class 5 expert Rust: branchless 4-way unrolled fused loops (auto-vectorizable / cmov-friendly)
use std::env;

#[inline(never)]
fn run(mode: &str, xs: &[i64], r: i64) -> i64 {
    let mut t0 = 0i64;
    let mut t1 = 0i64;
    let mut t2 = 0i64;
    let mut t3 = 0i64;
    let chunks = xs.chunks_exact(4);
    let rem = chunks.remainder();
    match mode {
        "chain" => {
            if r % 3 == 0 {
                return 0;
            }
            for c in chunks {
                t0 += c[0] * 3 + r;
                t1 += c[1] * 3 + r;
                t2 += c[2] * 3 + r;
                t3 += c[3] * 3 + r;
            }
            for &x in rem { t0 += x * 3 + r; }
            t0 + t1 + t2 + t3
        }
        "maps" => {
            for c in chunks {
                let y0 = (c[0] + r) * 3;
                let y1 = (c[1] + r) * 3;
                let y2 = (c[2] + r) * 3;
                let y3 = (c[3] + r) * 3;
                t0 += if (y0 & 1) == 0 { y0 >> 1 } else { 0 };
                t1 += if (y1 & 1) == 0 { y1 >> 1 } else { 0 };
                t2 += if (y2 & 1) == 0 { y2 >> 1 } else { 0 };
                t3 += if (y3 & 1) == 0 { y3 >> 1 } else { 0 };
            }
            for &x in rem {
                let y = (x + r) * 3;
                if (y & 1) == 0 { t0 += y >> 1; }
            }
            t0 + t1 + t2 + t3
        }
        _ => {
            for c in chunks {
                t0 += if c[0] % 3 != 0 { c[0] } else { 0 };
                t1 += if c[1] % 3 != 0 { c[1] } else { 0 };
                t2 += if c[2] % 3 != 0 { c[2] } else { 0 };
                t3 += if c[3] % 3 != 0 { c[3] } else { 0 };
                let y0 = c[0] + r;
                let y1 = c[1] + r;
                let y2 = c[2] + r;
                let y3 = c[3] + r;
                t0 += if y0 % 3 != 0 { y0 } else { 0 };
                t1 += if y1 % 3 != 0 { y1 } else { 0 };
                t2 += if y2 % 3 != 0 { y2 } else { 0 };
                t3 += if y3 % 3 != 0 { y3 } else { 0 };
            }
            for &x in rem {
                if x % 3 != 0 { t0 += x; }
                let y = x + r;
                if y % 3 != 0 { t0 += y; }
            }
            t0 + t1 + t2 + t3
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
