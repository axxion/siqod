// collatz.rs: longest Collatz chain below 3,000,000 (twin of collatz.sq)
fn collatz_len(mut n: i64) -> i64 {
    let mut steps: i64 = 0;
    while n != 1 {
        if n % 2 == 0 {
            n = n / 2;
        } else {
            n = 3 * n + 1;
        }
        steps += 1;
    }
    steps
}

fn main() {
    let limit: i64 = std::env::args()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(3_000_000);
    let mut best_n: i64 = 1;
    let mut best_len: i64 = 0;
    for i in 1..limit {
        let len = collatz_len(i);
        if len > best_len {
            best_len = len;
            best_n = i;
        }
    }
    println!("{} {}", best_n, best_len);
}
