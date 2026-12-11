// Class 7 (9.183), the form most Rust code takes and the one that is NOT reproducible: one contiguous slice and one
// partial sum per thread, the partials added at the end. Its sum has different bits with a different number of threads
// (the harness shows its time and does not compare its checksum). Threads: environment variable BR_THREADS.
fn par_sum(xs: &[f64], threads: usize) -> f64 {
    let t = threads.max(1);
    let per = (xs.len() + t - 1) / t;
    let mut partial = vec![0.0f64; t];
    std::thread::scope(|s| {
        for (k, p) in partial.iter_mut().enumerate() {
            let lo = (k * per).min(xs.len());
            let hi = ((k + 1) * per).min(xs.len());
            let part = &xs[lo..hi];
            s.spawn(move || {
                *p = part.iter().fold(0.0, |a, &b| a + b);
            });
        }
    });
    partial.iter().fold(0.0, |a, &b| a + b)
}

fn main() {
    let div: usize = std::env::args().nth(2).and_then(|s| s.parse().ok()).unwrap_or(1);
    let threads: usize = std::env::var("BR_THREADS").ok().and_then(|s| s.parse().ok()).unwrap_or(1);
    let n = 10000000 / div;
    let mut xs: Vec<f64> = Vec::with_capacity(n);
    for i in 0..n {
        xs.push(((i * 7919 + 13) % 10007) as f64 * 0.001 + 0.1);
    }
    let first = par_sum(&xs, threads);
    for _ in 1..20 {
        let s = par_sum(std::hint::black_box(&xs), threads);
        assert_eq!(s.to_bits(), first.to_bits());
    }
    println!("{}", first.to_bits() as i64);
}
