// Sieve of Eratosthenes inner marking loop with strided stores.
use std::hint::black_box;

#[inline(never)]
pub fn kernel(limit: usize, comp: &mut [i64]) -> i64 {
    let mut p = 2usize;
    while p * p <= limit {
        if comp[p] == 0 {
            let mut j = p * p;
            while j <= limit {
                comp[j] = 1;
                j += p;
            }
        }
        p += 1;
    }
    let mut count: i64 = 0;
    for i in 2..=limit {
        if comp[i] == 0 {
            count += 1;
        }
    }
    count
}

fn main() {
    let limit: usize = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(2048);
    let mut comp = vec![0i64; limit + 1];
    println!("{}", kernel(black_box(limit), black_box(&mut comp)));
}
