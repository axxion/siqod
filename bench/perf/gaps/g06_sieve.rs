// g06_sieve.rs: Sieve of Eratosthenes up to 10,000,000 using Vec<u8>
fn main() {
    let div: usize = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(1);
    let n = 10000000 / div;
    let mut is_comp = vec![0u8; n + 1];
    let mut p = 2usize;
    while p * p <= n {
        if is_comp[p] == 0 {
            let mut m = p * p;
            while m <= n {
                is_comp[m] = 1;
                m += p;
            }
        }
        p += 1;
    }
    let mut count = 0i64;
    let mut sum = 0i64;
    for i in 2..=n {
        if is_comp[i] == 0 {
            count += 1;
            sum = (sum + i as i64) % 1000000007;
        }
    }
    println!("{} {}", count, sum);
}
