// g01_str_format.rs: idiomatic std-only Rust twin
fn main() {
    let div: i64 = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(1);
    let n = 100000 / div;
    let mut s: i64 = 12345;
    let mut acc: i64 = 0;
    for i in 0..n {
        s = (s * 1103515245 + 12345) % 2147483648;
        let code = 200 + (s % 5) * 100;
        let ms = (s >> 8) % 9999;
        let rec = format!("ts={} status={} path=/api/v1/item/{} latency_ms={} ok={}", 1700000000 + i, code, s % 10000, ms, code < 400);
        let b = rec.as_bytes();
        acc = (acc * 31 + b.len() as i64 + b[0] as i64 + b[b.len() - 1] as i64) % 1000000007;
    }
    println!("{}", acc);
}
