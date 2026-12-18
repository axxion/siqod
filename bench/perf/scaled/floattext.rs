fn main() {
    let mut x = 12345u64;
    let mut total = 0usize;
    for i in 0..1000000u64 {
        x = x.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        let v = if i % 3 == 0 { f64::from_bits(x) } else if i % 3 == 1 { i as f64 * 0.37 } else { i as f64 / 1000.0 };
        total += format!("{:?}", v).len();
    }
    println!("{}", total);
}
