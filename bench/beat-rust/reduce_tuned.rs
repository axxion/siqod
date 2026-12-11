// Class 7 (9.183), hand-tuned Rust: the same fixed cut and the same bits, but the parts are dealt to the threads in
// contiguous blocks (no atomic counter, no lock: each thread writes its own slice of the partials).
fn par_reduce(xs: &[f64], threads: usize) -> f64 {
    let n = xs.len();
    let size = if n <= 1024 { 1 } else { (n + 1023) / 1024 };
    let parts = (n + size - 1) / size;
    let mut partial = vec![0.0f64; parts];
    let t = threads.min(parts).max(1);
    let per = (parts + t - 1) / t;
    if t == 1 {
        for (i, p) in partial.iter_mut().enumerate() {
            let lo = i * size;
            *p = xs[lo..(lo + size).min(n)].iter().fold(0.0, |a, &b| a + b);
        }
    } else {
        std::thread::scope(|s| {
            for (k, block) in partial.chunks_mut(per).enumerate() {
                s.spawn(move || {
                    for (j, p) in block.iter_mut().enumerate() {
                        let lo = (k * per + j) * size;
                        *p = xs[lo..(lo + size).min(n)].iter().fold(0.0, |a, &b| a + b);
                    }
                });
            }
        });
    }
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
    let first = par_reduce(&xs, threads);
    for _ in 1..20 {
        let s = par_reduce(std::hint::black_box(&xs), threads);
        assert_eq!(s.to_bits(), first.to_bits());
    }
    println!("{}", first.to_bits() as i64);
}
