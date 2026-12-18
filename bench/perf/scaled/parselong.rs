fn main() {
    let mut x = 12345u64;
    let mut xs: Vec<String> = Vec::new();
    for i in 0..200000i64 {
        x = x.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        let a = 100000000 + ((x >> 11) & 511111111);
        x = x.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        let b = 10000000 + ((x >> 11) & 89999999);
        let e = if i % 3 == 0 { (i % 40) - 20 } else { (i % 600) - 300 };
        xs.push(format!("{}.{}e{}", a, b, e));
    }
    let mut acc = 0u64;
    for _ in 0..5 {
        for s in &xs {
            acc = acc.wrapping_add(s.parse::<f64>().unwrap().to_bits());
        }
    }
    println!("{}", acc as i64);
}
